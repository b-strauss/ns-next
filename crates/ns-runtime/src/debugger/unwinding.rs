//! Restarting a frame and forcing it to return at a stop
//! (`docs/design/debugger.md`, "Restart frame and force return"). The
//! stop names the frame -- and, for a forced return, the value -- and
//! begins the step that makes the next stop; it is then left, and the run
//! loop raises the unwind it started from the top activation through the
//! one unwinder (`Served::Unwind`), which runs every `ensure:` and
//! `ifCurtailed:` block above the frame and arrives at it whatever it
//! runs (`interpreter::unwind`): no Rust frame waits for the unwind, and
//! nothing but the unwinder pops.

use super::evaluation::SHIPPED_FRAME;
use super::stack;
use super::stepping::{self, StepAction};
use super::{Command, NO_SUCH_FRAME, NO_SUCH_VALUE, Stop};
use crate::heap::{FrameReference, Heap};
use crate::interpreter::{Mutator, Signal};
use crate::types::{BuiltinClass, PendingUnwind, UnwindAction};
use crate::{Root, Value};

/// Why a value given for an initializer's forced return is refused: an
/// initializer answers its instance, as its end does.
pub(crate) const INITIALIZER_RETURNS_SELF: &str = "an initializer returns self";

/// Why a frame that dropped an argument, a copied value or its indirection
/// vector is not restarted.
pub(crate) const NOTHING_TO_START_WITH: &str =
    "the frame no longer holds the arguments it would start again with";

/// An unwind a stop started, held by the debugger from the command until
/// the run loop raises it (`Interpreter::take_started_unwind`): its frame
/// and what it does there, rooted, since the stop's handles do not outlive
/// the stop.
pub(crate) struct StartedUnwind {
    /// The frame object of the frame the unwind ends at.
    frame: Root,
    action: StartedAction,
}

/// Every frame a stop restarted, by its frame object, held in a
/// `WeakArray` so that the record keeps no frame alive: a restart begins
/// the same activation again, so a block made before it, which a later
/// evaluation of an inlined block it was made in would otherwise show its
/// temporaries to (`OuterFrame::temporary`), cannot tell the
/// evaluation it was made in from the restarted run's. Named by the frame
/// object, never by the activation's offset, which a popped activation
/// leaves for the next push to reuse
/// (`r[vm.handle.activation-never-stored]`).
#[derive(Default)]
pub(crate) struct RestartedFrames {
    /// The `WeakArray` of the frame objects; `None` before the first
    /// restart.
    frames: Option<Root>,
}

impl RestartedFrames {
    /// Whether a stop restarted `frame`.
    pub(crate) fn holds<'gc>(&self, heap: &Heap<'gc>, frame: FrameReference<'gc>) -> bool {
        self.live(heap)
            .iter()
            .any(|restarted| restarted.same(frame))
    }

    /// The frames recorded that the collector has not cleared.
    fn live<'gc>(&self, heap: &Heap<'gc>) -> Vec<FrameReference<'gc>> {
        let Some(array) = self
            .frames
            .as_ref()
            .and_then(|frames| heap.fetch(frames).as_object())
        else {
            return Vec::new();
        };
        heap.weak_array_elements(array)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|element| heap.object_frame(element.as_object()?))
            .collect()
    }
}

/// Records `frame` among `mutator`'s restarted frames, in a `WeakArray`
/// made afresh of the live ones and it, so that the record grows only by
/// the frames that still live.
fn record_restarted<'gc>(mutator: &mut Mutator<'gc>, frame: FrameReference<'gc>) {
    let restarted = &mutator.breakpoints.restarted;
    if restarted.holds(&mutator.heap, frame) {
        return;
    }
    let mut frames = restarted.live(&mutator.heap);
    frames.push(frame);
    let class = mutator.builtin_class(BuiltinClass::WeakArray);
    let array = mutator.heap.allocate_weak_array(class, frames.len());
    for (index, frame) in frames.into_iter().enumerate() {
        let object = mutator.heap.frame_object(frame);
        let written = mutator
            .heap
            .weak_array_set_element(array, index, Value::object(object));
        debug_assert!(written, "internal: a WeakArray holds its slots");
    }
    mutator.breakpoints.restarted.frames = Some(mutator.heap.stash(Value::object(array)));
}

/// What a `StartedUnwind` does at its frame.
enum StartedAction {
    Restart,
    ForceReturn(Root),
}

impl StartedUnwind {
    /// The signal that carries the unwind, raised in the top activation.
    pub(crate) fn signal<'gc>(&self, mutator: &Mutator<'gc>) -> Signal<'gc> {
        let heap = &mutator.heap;
        let target = heap
            .fetch(&self.frame)
            .as_object()
            .and_then(|object| heap.object_frame(object))
            .expect("internal: a started unwind names a frame object");
        let action = match &self.action {
            StartedAction::Restart => UnwindAction::RestartFrame,
            StartedAction::ForceReturn(value) => UnwindAction::ForceReturn(heap.fetch(value)),
        };
        Signal::Unwind(Box::new(PendingUnwind {
            target: Some(target),
            action,
        }))
    }
}

/// Starts what `command` -- a `RestartFrame` or a `ForceReturn` -- asks of
/// the frame it names of `stop`'s stack: the step that makes the next stop
/// is begun -- a restarted frame flooded for its first statement start
/// (`stepping::stop_at_restart`), a frame forced to return stepped out of,
/// so that the stop is where its sender goes on -- and the unwind is
/// answered for the run loop to raise. Refused, with the reason and
/// nothing changed, for a frame index past the stack, a frame of the core
/// library -- forcing `signal` or an `ensure:` marker to return would
/// break the kernel's own invariants -- a value the stop did not hand
/// out, a withheld one, which the frame's sender would hand the program
/// (`docs/design/debugger.md`, "Marking objects"), a value given for
/// an initializer's frame, and the restart of a frame that dropped what it
/// would start with before the debugger was attached
/// (`interpreter::unwind::can_start_again`).
pub(crate) fn start(
    mutator: &mut Mutator<'_>,
    stop: &mut Stop,
    command: &Command,
) -> Result<StartedUnwind, String> {
    let (frame, forced) = match command {
        Command::RestartFrame { frame } => (*frame, None),
        Command::ForceReturn { frame, value } => (*frame, Some(*value)),
        _ => unreachable!("internal: only a `RestartFrame` and a `ForceReturn` unwind"),
    };
    let frames = stop.frames(mutator);
    let stack_frame = frames.get(frame).ok_or(NO_SUCH_FRAME)?;
    if stack::is_shipped(mutator, stack_frame) {
        return Err(String::from(SHIPPED_FRAME));
    }
    let action = match forced {
        None if !stack::can_start_again(&mutator.heap, stack_frame) => {
            return Err(String::from(NOTHING_TO_START_WITH));
        }
        None => StartedAction::Restart,
        Some(None) => StartedAction::ForceReturn(mutator.heap.stash(Value::nil())),
        Some(Some(_)) if stack::is_initializer(&mutator.heap, stack_frame) => {
            return Err(String::from(INITIALIZER_RETURNS_SELF));
        }
        Some(Some(id)) => {
            let (value, withheld) = stop.values.fetch(mutator, id).ok_or(NO_SUCH_VALUE)?;
            if withheld {
                return Err(String::from(super::WITHHELD));
            }
            StartedAction::ForceReturn(mutator.heap.stash(value))
        }
    };
    // Read again: the value's lookup borrowed the stop.
    let frames = stop.frames(mutator);
    let stack_frame = frames.get(frame).ok_or(NO_SUCH_FRAME)?;
    match action {
        StartedAction::Restart => stepping::stop_at_restart(mutator, stack_frame),
        StartedAction::ForceReturn(_) => {
            stepping::begin(mutator, StepAction::Out, Some(stack_frame));
        }
    }
    // The frame the stop stands in leaves with the unwind or begins again:
    // the slot it stands at is not fetched again for the step to go past, nor
    // for a reach already counted.
    mutator.breakpoints.forget_the_stopped_fetch();
    let reified = stack::reified(&mut mutator.heap, stack_frame);
    let frame = mutator
        .heap
        .stash(Value::object(mutator.heap.frame_object(reified)));
    if matches!(action, StartedAction::Restart) {
        record_restarted(mutator, reified);
    }
    Ok(StartedUnwind { frame, action })
}
