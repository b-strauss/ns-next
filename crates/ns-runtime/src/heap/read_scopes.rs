//! The compiled frames that stand below frames of the interpreter, as a walk of
//! the stack reads them (`jit::held`): from what their code's description says
//! and what is kept of them, nothing written into them. A frame of optimized
//! code has scopes that are nowhere else than there.

use super::standing::KeptOfScopes;
use super::walk::{FromOutermost, PhysicalFrame, Place, RunningScope, Scope, StackPosition};
use super::{
    ActivationReference, ApplicationIndex, ClassReference, CodeId, DispatchId, FrameFields,
    FrameReference, Heap, ObjectReference, Value, Word, frame_field, frame_header, frames,
};
use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CodeKind, CompiledCode, UnwindMarker};
use crate::interpreter::inline_cache::FeedbackBase;
use crate::jit::held::AboveStanding;
use crate::jit::materialize::{Described, ScopeAt};
use crate::jit::optimizing::description::{DescribedPlace, FrameSlot, RawSlot};
use crate::types::{ActivationKind, FrameKind};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::{Bound, Range};
use std::rc::Rc;

/// The compiled frames that stand below frames of the interpreter and are read
/// (`jit::held::make_readable`), a stretch's by its number among the held ones.
///
/// Whoever walks the stack asks several questions of each frame it comes to,
/// and each names the frame by where it lies. The last one found is kept beside
/// the frames (`last`), so that a question about that one, or about the one it
/// returns to, is answered without a search: HotSpot's `frame` carries its code
/// blob along for the same reason (`prior-art/jdk`, `runtime/frame.hpp`). Only a
/// question about a frame far from the last searches, in the logarithm of what
/// is read.
#[derive(Default)]
pub(crate) struct ReadFrames {
    /// `None` of one that has none read. A row is made for the first frame read
    /// of a stretch, with those of the stretches below it, and stays until
    /// everything is forgotten (`forget_all`): whoever reads and forgets the
    /// innermost of many pays nothing for the others.
    stretches: Vec<Option<Box<ReadStretch>>>,
    /// The roomiest of the lists emptied since everything was forgotten last, for
    /// the next stretch: a signal reads the frames it goes through twice, and a
    /// list made anew copies itself each time it has to grow. None while `filled`
    /// has it.
    spare: Option<Box<ReadStretch>>,
    /// Another one emptied, of a little room: a signal from compiled code goes
    /// through two stretches, the one that runs, whose frames are read anew for
    /// each row (`jit::operations`), and the one its handler stands in.
    second: Option<Box<ReadStretch>>,
    /// The stretch a walk read last for the first time, whose list is the one that
    /// was kept, however few its frames are. It gives it back before the next
    /// stretch gets it or a roomier one is kept (`settle`), so that every other
    /// list has room for a few times its frames at most, and only one for more.
    filled: Option<u32>,
    /// Those that have some, by the interpreter's frame above.
    by_above: BTreeMap<FromOutermost, u32>,
    last: Cell<ReadAt>,
    /// Between which two places, the first included, the last frame asked about
    /// that no stretch holds lay, where none that is read does.
    between: Cell<(FromOutermost, FromOutermost)>,
    /// How many questions were answered by a search.
    #[cfg(test)]
    pub(crate) searches: Cell<u64>,
    /// How many rows of `stretches` were made or taken away.
    #[cfg(test)]
    pub(crate) rows: Cell<u64>,
    /// How many lists were made, none emptied being at hand.
    #[cfg(test)]
    pub(crate) lists: Cell<u64>,
    /// What the lists have room for, where a test has it followed.
    #[cfg(test)]
    pub(crate) followed: Option<FollowedRoom>,
}

/// The room of the lists as a test follows it, in frames.
#[cfg(test)]
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct FollowedRoom {
    /// The most frames that were read at once.
    pub(crate) read: usize,
    /// The most that all lists had room for at once.
    pub(crate) room: usize,
    /// The most that they had beyond four times the frames read then.
    pub(crate) beyond: usize,
    /// The most that one list had.
    pub(crate) largest: usize,
    /// How many frames were added, and how often one was copied since.
    pub(crate) added: usize,
    pub(crate) copied: usize,
}

/// A frame that is read: its stretch, and its number among that one's frames.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct ReadAt {
    pub(crate) stretch: u32,
    pub(crate) frame: u32,
}

/// The frames of a held stretch that are read: the topmost ones as far down as a
/// reader came, and those from a frame with a record on, which a reader found
/// there with none between read. Forgotten where the words may name what is gone
/// or has moved (`jit::held::forget_what_was_read`), and with the stretch once it
/// is returned into.
pub(crate) struct ReadStretch {
    /// The interpreter's frame above.
    above: PhysicalFrame,
    /// Where the outermost frame of the stretch may begin: none lies below.
    first: FromOutermost,
    topmost: Option<u32>,
    /// In the order they were read, run after run: frames each of which returns
    /// to the next, so that a run's lie in the stack's order.
    frames: Vec<ReadFrame>,
    /// Where each run begins.
    runs: Vec<u32>,
    /// The runs by where their topmost frames lie, once there are several.
    by_topmost: BTreeMap<FromOutermost, u32>,
}

/// How much room a list has at most for each frame it holds, but for the one that
/// has the room kept: what one has that grew for its first frame, so that none is
/// copied that only grew.
const ROOM_FOR_EACH: usize = 4;

/// The most frames `ReadFrames::second` has room for.
const ROOM_OF_THE_SECOND: usize = 16;

/// Whom a frame that is read returns to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReturnsTo {
    /// One that is not known to be read yet.
    Unread,
    /// The one of this number.
    Read(u32),
    /// The frame below the stretch, since it is the outermost; `None` of one the
    /// run loop pushed, whose header says whom it returns to.
    Below(Option<PhysicalFrame>),
}

/// A frame that is read where it stands. One of baseline code is read as the
/// interpreter's, whose header it has; into one of optimized code nothing is
/// written.
pub(crate) struct ReadFrame {
    /// The frame as the callee of the one it returns to.
    pub(crate) itself: AboveStanding,
    /// Where its callee returns to, whatever word says so now.
    pub(crate) return_address: u64,
    /// The word its callee returns by; `None` for the topmost, whose is the
    /// stretch's own (`HeldStretch::callee`), and while its callee is not read,
    /// when it need not be known, since the frame has a record.
    pub(crate) returned_by: Option<StackPosition>,
    pub(crate) returns_to: ReturnsTo,
    /// What its code says of it where it waits.
    pub(crate) described: Rc<Described>,
    /// What is kept of it beside that, where it is to leave its code.
    pub(crate) kept: Option<Rc<RefCell<KeptOfScopes>>>,
    /// Its activation where the run loop pushed it, whose header says whom it
    /// returns to.
    pub(crate) pushed: Option<ActivationReference>,
}

impl ReadFrame {
    pub(crate) fn header(&self) -> PhysicalFrame {
        self.itself.header
    }

    /// Where its register 0 lies.
    fn registers(&self) -> StackPosition {
        self.itself.registers
    }

    pub(crate) fn is_optimized(&self) -> bool {
        self.described.is_optimized()
    }
}

impl ReadStretch {
    /// The list of the stretch at `place`, of no frame yet.
    fn with_room(place: StretchPlace, frames: usize, runs: usize) -> ReadStretch {
        ReadStretch {
            above: place.above,
            first: place.first,
            topmost: None,
            frames: Vec::with_capacity(frames),
            runs: Vec::with_capacity(runs),
            by_topmost: BTreeMap::new(),
        }
    }

    /// Makes it the list of no frame, its room kept.
    fn empty(&mut self) {
        self.topmost = None;
        self.frames.clear();
        self.runs.clear();
        self.by_topmost.clear();
    }

    pub(crate) fn topmost(&self) -> Option<u32> {
        self.topmost
    }

    pub(crate) fn frame(&self, number: u32) -> &ReadFrame {
        &self.frames[number as usize]
    }

    /// Every one of them, a run's the topmost first, the runs likewise.
    pub(crate) fn frames(&self) -> impl Iterator<Item = &ReadFrame> {
        let only = self.by_topmost.is_empty().then_some(0).into_iter();
        let runs = only.chain(self.by_topmost.values().rev().copied());
        runs.flat_map(|run| &self.frames[self.run(run)])
    }

    fn run(&self, run: u32) -> Range<usize> {
        let end = self.runs.get(run as usize + 1);
        let end = end.map_or(self.frames.len(), |end| *end as usize);
        self.runs[run as usize] as usize..end
    }

    /// The next of them at `frame` or above it.
    fn at_or_above(&self, frame: FromOutermost) -> Option<u32> {
        let run = if self.by_topmost.is_empty() {
            0
        } else {
            *self.by_topmost.range(frame..).next()?.1
        };
        let run = self.run(run);
        let above = self.frames[run.clone()]
            .partition_point(|read| FromOutermost::from(read.header()) >= frame);
        let number = (run.start + above).checked_sub(1)?;
        u32::try_from(number).ok().filter(|_| above > 0)
    }

    /// The one whose own header is `frame`, which its callee does not lead to.
    fn run_at(&self, frame: PhysicalFrame) -> Option<u32> {
        let run = *self.by_topmost.get(&frame.into())?;
        Some(self.runs[run as usize])
    }

    /// Adds `read`, which the one numbered `callee` returns to.
    fn add(&mut self, read: ReadFrame, callee: Option<u32>) -> u32 {
        let number = u32::try_from(self.frames.len()).expect("the stack bounds its frames");
        let goes_on = callee.is_some_and(|callee| callee + 1 == number);
        if !goes_on {
            let run = u32::try_from(self.runs.len()).expect("no more runs than frames");
            if run == 1 {
                let first = self.frames[0].header();
                self.by_topmost.insert(first.into(), 0);
            }
            if run > 0 {
                self.by_topmost.insert(read.header().into(), run);
            }
            self.runs.push(number);
        }
        self.frames.push(read);
        number
    }
}

/// For how many stretches a collection leaves room however few are held.
const FEW_STRETCHES: usize = 64;

/// Where the frames of a held stretch lie: below the interpreter's frame `above`,
/// and none of them before `first`.
#[derive(Clone, Copy)]
pub(crate) struct StretchPlace {
    pub(crate) above: PhysicalFrame,
    pub(crate) first: FromOutermost,
}

impl ReadFrames {
    /// What is read of the stretch numbered `index`.
    pub(crate) fn stretch(&self, index: usize) -> Option<&ReadStretch> {
        self.stretches.get(index)?.as_deref()
    }

    /// The frame at `named`.
    pub(crate) fn frame(&self, named: ReadAt) -> &ReadFrame {
        let Some(stretch) = self.stretch(named.stretch as usize) else {
            unreachable!("internal: a frame that is read stands in a stretch");
        };
        stretch.frame(named.frame)
    }

    fn frame_mut(&mut self, named: ReadAt) -> &mut ReadFrame {
        let stretch = self.stretches.get_mut(named.stretch as usize);
        let Some(stretch) = stretch.and_then(Option::as_deref_mut) else {
            unreachable!("internal: a frame that is read stands in a stretch");
        };
        &mut stretch.frames[named.frame as usize]
    }

    /// The one whose own header is `frame`, if it is read.
    #[inline]
    pub(crate) fn find(&self, frame: PhysicalFrame) -> Option<ReadAt> {
        if self.by_above.is_empty() {
            return None;
        }
        let last = self.last.get();
        if let Some(stretch) = self.stretch(last.stretch as usize)
            && let Some(read) = stretch.frames.get(last.frame as usize)
        {
            if read.header() == frame {
                return Some(last);
            }
            if let ReturnsTo::Read(number) = read.returns_to
                && stretch.frame(number).header() == frame
            {
                let named = ReadAt {
                    frame: number,
                    ..last
                };
                self.last.set(named);
                return Some(named);
            }
        }
        let (from, until) = self.between.get();
        let place = FromOutermost::from(frame);
        if from <= place && place < until {
            return None;
        }
        self.search(place)
    }

    /// `find` of a frame far from the last.
    fn search(&self, place: FromOutermost) -> Option<ReadAt> {
        self.count_search();
        let mut above = (self.by_above).range((Bound::Excluded(place), Bound::Unbounded));
        let above = above.next().map(|(_, index)| *index);
        let stretch = above.and_then(|index| self.stretch(index as usize));
        if let (Some(index), Some(stretch)) = (above, stretch)
            && place >= stretch.first
        {
            let frame = stretch.at_or_above(place)?;
            let found = FromOutermost::from(stretch.frame(frame).header()) == place;
            let named = ReadAt {
                stretch: index,
                frame,
            };
            return found.then(|| {
                self.last.set(named);
                named
            });
        }
        let until = stretch.map_or(FromOutermost::INNERMOST, |stretch| stretch.first);
        let from = (self.by_above).range(..=place).next_back();
        let from = from.map_or(FromOutermost::OUTERMOST, |(above, _)| *above);
        self.between.set((from, until));
        None
    }

    fn count_search(&self) {
        #[cfg(test)]
        self.searches.set(self.searches.get() + 1);
    }

    /// The topmost frame of the stretch below `above`, the interpreter's frame,
    /// where it is read.
    fn topmost_below(&self, above: PhysicalFrame) -> Option<&ReadFrame> {
        // The stretch of the last one found, or the next further out, where the
        // walk goes on from there.
        let last = self.last.get().stretch;
        let near = [Some(last), last.checked_sub(1)].into_iter().flatten();
        let mut near = near.filter(|index| {
            (self.stretch(*index as usize)).is_some_and(|stretch| stretch.above == above)
        });
        let index = near.next().or_else(|| {
            self.count_search();
            self.by_above.get(&above.into()).copied()
        })?;
        let stretch = self.stretch(index as usize)?;
        let topmost = stretch.topmost?;
        self.last.set(ReadAt {
            stretch: index,
            frame: topmost,
        });
        Some(stretch.frame(topmost))
    }

    /// The next frame read above `frame` in the stretch numbered `index`, which
    /// is not read itself.
    pub(crate) fn next_above(&self, index: usize, frame: PhysicalFrame) -> Option<u32> {
        self.count_search();
        self.stretch(index)?.at_or_above(frame.into())
    }

    /// The one of the stretch numbered `index` whose own header is `frame` and
    /// whose callee, if it is read, is not known to return to it.
    pub(crate) fn led_to_by_none(&self, index: usize, frame: PhysicalFrame) -> Option<u32> {
        let stretch = self.stretch(index)?;
        if stretch.by_topmost.is_empty() {
            let first = stretch.frames.first()?;
            return (first.header() == frame).then_some(0);
        }
        self.count_search();
        stretch.run_at(frame)
    }

    /// Adds `read`, one of the stretch numbered `index`, which lies at `place`,
    /// and which the one numbered `callee` returns to.
    pub(crate) fn add(
        &mut self,
        index: usize,
        place: StretchPlace,
        read: ReadFrame,
        callee: Option<u32>,
    ) -> u32 {
        if self.stretches.len() <= index {
            #[cfg(test)]
            self.rows
                .update(|rows| rows + (index + 1 - self.stretches.len()) as u64);
            self.stretches.resize_with(index + 1, || None);
        }
        #[cfg(test)]
        self.follow_an_addition(index);
        if self.stretches[index].is_none() {
            self.begin(index, place);
        }
        let Some(stretch) = self.stretches[index].as_deref_mut() else {
            unreachable!("internal: its list was begun");
        };
        stretch.add(read, callee)
    }

    /// Begins the list of the stretch numbered `index`, in the room kept.
    fn begin(&mut self, index: usize, place: StretchPlace) {
        let number = u32::try_from(index).expect("no more stretches than frames");
        self.by_above.insert(place.above.into(), number);
        self.between
            .set(<(FromOutermost, FromOutermost)>::default());
        self.settle();
        self.filled = Some(number);
        #[cfg(test)]
        self.lists
            .update(|lists| lists + u64::from(self.spare.is_none() && self.second.is_none()));
        self.stretches[index] = Some(match self.spare.take().or_else(|| self.second.take()) {
            Some(mut list) => {
                (list.above, list.first) = (place.above, place.first);
                list
            }
            None => Box::new(ReadStretch::with_room(place, 0, 0)),
        });
    }

    /// Has the stretch that was given the list kept leave it, its frames moved into
    /// one of their own, where it has more room than they need, and keeps it
    /// again. They are moved once for that at most, since a stretch never gets the
    /// list kept a second time and its own grows by itself from there on: no walk,
    /// in whatever order it comes to the stretches, copies a frame more than a few
    /// times.
    fn settle(&mut self) {
        let Some(filled) = self.filled.take() else {
            return;
        };
        let Some(roomy) = &mut self.stretches[filled as usize] else {
            unreachable!("internal: a stretch that was forgotten left the list itself");
        };
        if roomy.frames.capacity() <= ROOM_FOR_EACH * roomy.frames.len() {
            return;
        }
        #[cfg(test)]
        if let Some(followed) = &mut self.followed {
            followed.copied += roomy.frames.len();
        }
        let place = StretchPlace {
            above: roomy.above,
            first: roomy.first,
        };
        let mut own = ReadStretch::with_room(place, roomy.frames.len(), roomy.runs.len());
        own.topmost = roomy.topmost.take();
        own.frames.append(&mut roomy.frames);
        own.runs.append(&mut roomy.runs);
        own.by_topmost = std::mem::take(&mut roomy.by_topmost);
        self.spare = Some(std::mem::replace(roomy, Box::new(own)));
    }

    /// Forgets what was read of the stretch numbered `index`, and keeps its list
    /// for the next, unless the one that is kept has more room.
    #[inline]
    pub(crate) fn forget(&mut self, index: usize) {
        if let Some(Some(_)) = self.stretches.get(index) {
            self.forget_read(index);
        }
    }

    /// `forget` for a stretch something was read of.
    #[cold]
    #[inline(never)]
    fn forget_read(&mut self, index: usize) {
        let Some(mut forgotten) = self.stretches[index].take() else {
            unreachable!("internal: the caller found it read");
        };
        #[cfg(test)]
        self.follow_room();
        self.by_above.remove(&forgotten.above.into());
        self.between
            .set(<(FromOutermost, FromOutermost)>::default());
        self.filled = self.filled.filter(|filled| *filled as usize != index);
        // The stretch read still has the list kept, or leaves it here.
        self.settle();
        forgotten.empty();
        let room = (self.spare.as_ref()).map_or(0, |list| list.frames.capacity());
        let other = if forgotten.frames.capacity() > room {
            self.spare.replace(forgotten)
        } else {
            Some(forgotten)
        };
        if let Some(other) = other
            && self.second.is_none()
            && other.frames.capacity() <= ROOM_OF_THE_SECOND
        {
            self.second = Some(other);
        }
    }

    /// Forgets what was read of every stretch, `held` of which there are, and
    /// gives back what was kept for more than those: as a collection does, which
    /// goes through them all itself, so that a peak lasts no longer than to the
    /// next.
    pub(crate) fn forget_all(&mut self, held: usize) {
        for index in std::mem::take(&mut self.by_above).into_values() {
            self.stretches[index as usize] = None;
        }
        self.between
            .set(<(FromOutermost, FromOutermost)>::default());
        (self.filled, self.spare, self.second) = (None, None, None);
        #[cfg(test)]
        self.rows
            .update(|rows| rows + self.stretches.len().saturating_sub(held) as u64);
        self.stretches.truncate(held);
        let room = held.max(FEW_STRETCHES);
        if self.stretches.capacity() > 4 * room {
            self.stretches.shrink_to(2 * room);
        }
    }

    #[cfg(test)]
    fn follow_an_addition(&mut self, index: usize) {
        let list = self.stretches[index].as_ref().map(|list| &list.frames);
        let grows = list.filter(|frames| frames.len() == frames.capacity());
        let copied = grows.map_or(0, Vec::len);
        let begins = list.is_none();
        if let Some(followed) = &mut self.followed {
            followed.added += 1;
            followed.copied += copied;
            if begins || copied > 0 {
                self.follow_room();
            }
        }
    }

    /// Notes what all lists have room for now.
    #[cfg(test)]
    fn follow_room(&mut self) {
        let Some(mut followed) = self.followed else {
            return;
        };
        let lists = self.stretches.iter().flatten().map(|list| &list.frames);
        let (mut read, mut room) = (0, self.room().1);
        for frames in lists {
            read += frames.len();
            room += frames.capacity();
            followed.largest = followed.largest.max(frames.capacity());
        }
        followed.read = followed.read.max(read);
        followed.room = followed.room.max(room);
        followed.beyond = followed.beyond.max(room.saturating_sub(4 * read));
        self.followed = Some(followed);
    }

    /// How many rows and how many frames there is room for beyond those read.
    #[cfg(test)]
    pub(crate) fn room(&self) -> (usize, usize) {
        let spare = self.spare.as_ref();
        let frames = spare.map_or(0, |list| list.frames.capacity());
        (self.stretches.capacity(), frames)
    }
}

impl<'gc> Heap<'gc> {
    /// What is read of the frames that stand below frames of the interpreter.
    #[inline]
    pub(crate) fn read_frames(&self) -> &ReadFrames {
        &self.stack.read_frames
    }

    /// `read_frames`, for who reads another or forgets one.
    pub(crate) fn read_frames_mut(&mut self) -> &mut ReadFrames {
        &mut self.stack.read_frames
    }

    /// Has cursors go on from the interpreter's frame above the stretch numbered
    /// `index` into its frame `topmost`.
    pub(crate) fn cross_into(&mut self, index: usize, topmost: u32) {
        let stretch = self.stack.read_frames.stretches[index].as_deref_mut();
        let Some(stretch) = stretch else {
            unreachable!("internal: its topmost frame is read");
        };
        stretch.topmost = Some(topmost);
        stretch.frames[topmost as usize].returned_by = None;
    }

    /// Says that the frame of `callee` returns, by the word at `returns_by`, to
    /// the one numbered `caller` of the same stretch: in the caller word as well
    /// of one of baseline code, which is read as the interpreter's.
    pub(crate) fn link_read(&mut self, callee: ReadAt, returns_by: StackPosition, caller: u32) {
        let frames = &mut self.stack.read_frames;
        let caller_at = ReadAt {
            frame: caller,
            ..callee
        };
        let read = frames.frame_mut(caller_at);
        read.returned_by = Some(returns_by);
        let caller_header = read.header();
        let read = frames.frame_mut(callee);
        read.returns_to = ReturnsTo::Read(caller);
        if !read.is_optimized() {
            let itself = read.itself;
            self.link_standing(itself.header, itself.registers, caller_header);
        }
    }

    /// Has whoever reads the frame at `named` find what is `kept` of it.
    pub(crate) fn read_with(&mut self, named: ReadAt, kept: &Rc<RefCell<KeptOfScopes>>) {
        let read = self.stack.read_frames.frame_mut(named);
        if read.kept.is_none() {
            read.kept = Some(Rc::clone(kept));
        }
    }

    /// The frame of optimized code whose own header is `frame`, where it stands
    /// and was read.
    #[inline]
    fn read_frame(&self, frame: PhysicalFrame) -> Option<&ReadFrame> {
        let frames = &self.stack.read_frames;
        let read = frames.frame(frames.find(frame)?);
        read.is_optimized().then_some(read)
    }

    /// What a cursor at the scope `running` stands at.
    pub(super) fn standing_scope(&self, running: RunningScope) -> Scope<'gc> {
        if self.read_frame(running.frame()).is_some() {
            return Scope::Compiled(running);
        }
        debug_assert!(
            running.is_own(),
            "internal: whoever keeps the name of an inlined scope is told of its frame's rebuilding"
        );
        #[cfg(debug_assertions)]
        self.check_is_read(running.frame());
        Scope::Standing(self.activation_handle(running.frame().offset()))
    }

    /// That `frame` is one of the interpreter's, or one of baseline code that was
    /// read: a frame that machine code called, and nobody read, has only part of a
    /// header, or none.
    #[cfg(debug_assertions)]
    fn check_is_read(&self, frame: PhysicalFrame) {
        let place = frame.offset() as usize + frame_header::RETURN_ADDRESS;
        assert!(
            self.stack.frames.committed_word(place) == frame_header::NO_RETURN_ADDRESS
                || self.stack.read_frames.find(frame).is_some(),
            "internal: whoever keeps the name of a frame that stands has it read again first"
        );
    }

    /// What a cursor stands at that came to `frame` from its callee.
    pub(super) fn innermost_scope_of(&self, frame: PhysicalFrame) -> Scope<'gc> {
        match self.read_frame(frame) {
            Some(read) => Heap::innermost_scope_read(read),
            None => Scope::Standing(self.activation_handle(frame.offset())),
        }
    }

    /// `innermost_scope_of` of `read`, one of optimized code.
    #[inline(always)]
    fn innermost_scope_read(read: &ReadFrame) -> Scope<'gc> {
        let Some(innermost) = read.described.scopes().next() else {
            unreachable!("internal: a frame of optimized code stands for its body");
        };
        Scope::Compiled(RunningScope::inlined(read.header(), innermost.number()))
    }

    /// The activation of `running` where the run loop pushed its frame and it
    /// is the frame's own body.
    pub(super) fn pushed_scope(&self, running: RunningScope) -> Option<ActivationReference> {
        if !running.is_own() {
            return None;
        }
        self.read_frame(running.frame())?.pushed
    }

    /// What a cursor stands at below `running`, one that machine code sent
    /// from; its activation instead where the run loop pushed it, whose header
    /// says what lies below. Inline into a walk's every step, as
    /// `ScopeCursor::sender` is and for the same reason.
    #[inline(always)]
    pub(super) fn scope_below(
        &self,
        running: RunningScope,
    ) -> Result<Scope<'gc>, ActivationReference> {
        let read = self.known_frame(running.frame());
        if running.is_own()
            && let Some(pushed) = read.pushed
        {
            return Err(pushed);
        }
        let mut scopes = read.described.scopes().map(|scope| scope.number());
        let _ = scopes.find(|number| *number == running.number());
        if let Some(caller) = scopes.next() {
            let caller = RunningScope::inlined(running.frame(), caller);
            return Ok(Scope::Compiled(caller));
        }
        let frames = &self.stack.read_frames;
        Ok(match read.returns_to {
            ReturnsTo::Read(caller) => {
                // The last one found is `running`'s.
                let caller = ReadAt {
                    frame: caller,
                    ..frames.last.get()
                };
                frames.last.set(caller);
                let read = frames.frame(caller);
                if read.is_optimized() {
                    Heap::innermost_scope_read(read)
                } else {
                    Scope::Standing(self.activation_handle(read.header().offset()))
                }
            }
            ReturnsTo::Below(Some(sender)) => self.innermost_scope_of(sender),
            ReturnsTo::Below(None) => {
                unreachable!("internal: a frame the run loop pushed is read by its header")
            }
            ReturnsTo::Unread => unreachable!(
                "internal: whoever walks down compiled frames that stand has the next read first"
            ),
        })
    }

    /// Whether `activation`'s header says what it is: not where its frame is one
    /// of optimized code that was read where it stands, but for what the run
    /// loop wrote there of one it pushed.
    #[cfg(debug_assertions)]
    pub(super) fn has_a_header(&self, activation: ActivationReference) -> bool {
        let read = self.read_frame(PhysicalFrame::of_header(activation.offset));
        read.is_none_or(|read| read.pushed.is_some())
    }

    /// `read_frame` of one a cursor stands at.
    #[inline(always)]
    fn known_frame(&self, frame: PhysicalFrame) -> &ReadFrame {
        let Some(read) = self.read_frame(frame) else {
            unreachable!("internal: a cursor stands at a scope that was read");
        };
        read
    }

    /// What `running`, a scope of optimized code that was read, is.
    pub(crate) fn read_scope(&self, running: RunningScope) -> ReadScope<'_, 'gc> {
        let frame = self.known_frame(running.frame());
        ReadScope {
            heap: self,
            running,
            frame,
            scope: frame.described.scope(running.number()),
        }
    }

    /// The current classes of the scopes of `frame`, by their numbers, as words
    /// that are current until the next collection; none of one that is no frame
    /// of optimized code that was read.
    pub(crate) fn read_classes(&self, frame: PhysicalFrame) -> Vec<(u16, u64)> {
        let Some(read) = self.read_frame(frame) else {
            return Vec::new();
        };
        let kept = read.kept.as_ref().map(|kept| kept.borrow());
        let kept = kept.as_ref().map_or(&[][..], |kept| &kept.classes);
        let classes = read.described.classes(self, read.registers(), kept);
        let word = |class| self.machine_word_of(Value::object(class));
        (classes.into_iter())
            .map(|(scope, class)| (scope, word(class)))
            .collect()
    }

    /// Whether `frame`, one that was read, holds the current class of its own
    /// body.
    pub(crate) fn holds_its_class(&self, frame: PhysicalFrame) -> bool {
        (self.read_frame(frame))
            .is_none_or(|read| read.described.installed.layout.kept.hold_the_class())
    }

    /// The guard and the entered level the interpreter's push of `running`, one
    /// that was read, would record (`pushed_header`).
    pub(crate) fn read_guard(&self, running: RunningScope) -> (DispatchId, ApplicationIndex) {
        let read = self.read_scope(running);
        let level = (read.current_class())
            .and_then(|class| self.class_application_index(class))
            .unwrap_or(ApplicationIndex::UNREGISTERED);
        // Nothing the code made no object of has slots.
        let guard = match read.held_receiver() {
            ReadRegister::Value(receiver) if self.receiver_has_level(receiver, level) => {
                self.dispatch_id(receiver)
            }
            _ => DispatchId::NONE,
        };
        (guard, level)
    }

    /// The word that names `frame`.
    pub(crate) fn frame_word(&self, frame: FrameReference<'gc>) -> u64 {
        Word::with_object_offset(frame.offset).bits()
    }

    /// Makes the frame object of `running`, one that was read and has none, whose
    /// receiver is `receiver` and which runs `closure`, if it runs a block: named
    /// from here on by whoever keeps it (`KeptOfScopes`).
    pub(crate) fn reify_read_scope(
        &mut self,
        running: RunningScope,
        receiver: Value<'gc>,
        closure: Option<ObjectReference<'gc>>,
    ) -> FrameReference<'gc> {
        let read = self.read_scope(running);
        let scope = read.scope;
        let code = read.code_id();
        let kind = read.kind_running(closure);
        let home = match kind {
            ActivationKind::Closure(closure) => self.closure_home(closure),
            _ => None,
        };
        // As `reify` counts them.
        let register_count = if read.retains() {
            usize::from(scope.code().argument_count) + scope.code().registers_above_header()
        } else {
            0
        };
        let fields = FrameFields {
            sender: None,
            home,
            receiver,
            current_class: read.current_class(),
            program_counter: read.program_counter() as usize,
            code: Some(code),
            kind: self.frame_kind_of_activation(kind, code),
            uncontinuable: false,
        };
        let start = read.position();
        let distance = if running.is_own() {
            0
        } else {
            let past = running.frame().header().register_at(start);
            past.expect("internal: an inlined scope's registers begin past the own body's")
        };
        let object = self.allocate_frame(fields, &[], register_count);
        self.marry(object, start, distance);
        object
    }

    /// Names the frame object `object` in the header of the frame of its scope,
    /// which was just written and whose register 0 lies at `registers`: from
    /// here on that frame is its activation, as any of the interpreter's.
    pub(crate) fn give_object_back(
        &mut self,
        header: PhysicalFrame,
        registers: StackPosition,
        object: u64,
    ) {
        let object = Word::from_bits(object);
        self.set_walked_word_of_header(header, frame_header::REIFIED, object);
        let Some(object) = object.object_offset() else {
            unreachable!("internal: what is kept of a scope that has an object is the object");
        };
        let object = self.frame_handle(object);
        if self.is_inlined(object) {
            self.marry(object, registers, 0);
        }
    }

    /// Has the scope whose object is `object` and which runs `code` keep its
    /// registers apart: each of `registers`, by its number, with the word it holds.
    pub(crate) fn keep_scope_apart(
        &mut self,
        object: FrameReference<'gc>,
        code: &CompiledCode,
        registers: &[(u16, u64)],
    ) {
        let count = usize::from(code.argument_count) + code.registers_above_header();
        self.keep_registers_apart(object, count, registers);
    }

    /// Leaves to the blocks that name them those registers of the scope kept
    /// apart in `object` that only they may still read where it stands, as a
    /// suspension does.
    pub(crate) fn leave_scope_apart_to_blocks(
        &mut self,
        object: FrameReference<'gc>,
        code: &Rc<CompiledCode>,
        (program_counter, asked): (u32, Asked),
    ) {
        self.keep_registers_asked(code, &[(program_counter, asked)]);
        let shared = (self.registers_answered(code, program_counter, asked).shared).clone();
        let super::Married::Row(row) = self.married(object) else {
            unreachable!("internal: a scope kept apart has a row");
        };
        self.suspensions.leave_to_blocks(row, shared);
    }

    /// What a scope that was set apart runs on and holds, whose object the word
    /// `object` names, and makes it one whose registers lie on the stack
    /// again, where whoever asks writes them.
    pub(crate) fn take_scope_apart(&mut self, object: u64) -> TakenScope {
        let Some(object) = Word::from_bits(object).object_offset() else {
            unreachable!("internal: what is kept of a scope that has an object is the object");
        };
        let object = self.frame_handle(object);
        let word = |value: Value<'gc>| self.store(value).bits();
        let class = self.frame_current_class(object);
        let taken = TakenScope {
            receiver: word(self.frame_receiver(object)),
            class: class.map(|class| word(Value::object(class))),
            closure: match self.frame_kind(object) {
                FrameKind::Closure(closure) => Some(word(Value::object(closure))),
                _ => None,
            },
            registers: self.registers_apart(object),
        };
        self.end_apart(object);
        taken
    }

    /// Marries `frame` to the scope whose register 0 lies at `start`: to the
    /// own body of a frame, or to one inlined, `distance` past the header of
    /// the frame that stands for it (`Married::Standing`).
    pub(crate) fn marry(
        &mut self,
        frame: FrameReference<'gc>,
        start: StackPosition,
        distance: u32,
    ) {
        let word = super::standing_word(frames::stack_offset(start.words()), distance);
        self.frame_words_mut(frame)[frame_field::MARRIED] = word.bits();
    }

    /// The scope that `frame`'s activation is, where it is on the stack: of a
    /// frame of optimized code that stands, one that was read. One the code
    /// inlined is known by its object, which is kept with the frame.
    pub(crate) fn running_scope(&self, frame: FrameReference<'gc>) -> Option<RunningScope> {
        let header = self.physical_frame_of_frame(frame)?;
        let inlined = self.read_frame(header).and_then(|read| {
            let kept = read.kept.as_ref()?.borrow();
            let object = self.frame_word(frame);
            let (number, _) = kept.objects.iter().find(|(_, each)| *each == object)?;
            Some(RunningScope::inlined(header, *number))
        });
        debug_assert!(
            inlined.is_some() || !self.is_inlined(frame),
            "internal: whoever asks which scope an object is of has its frame read first"
        );
        Some(inlined.unwrap_or(RunningScope::own_of(header)))
    }

    /// What a cursor stands at that came from `activation` to the compiled frame
    /// that called it.
    #[cold]
    #[inline(never)]
    pub(super) fn innermost_standing_below(&self, activation: ActivationReference) -> Scope<'gc> {
        self.innermost_read_below(Heap::physical_frame_of(activation))
    }

    /// What a cursor stands at that came from the frame `above` to the compiled
    /// one that called it.
    pub(super) fn innermost_read_below(&self, above: PhysicalFrame) -> Scope<'gc> {
        let Some(topmost) = self.stack.read_frames.topmost_below(above) else {
            unreachable!(
                "internal: whoever walks into compiled frames that stand has them read first"
            );
        };
        self.innermost_scope_of(topmost.header())
    }

    /// A debug build's check that the frame below `frame`, one that
    /// machine code called, was read where it stands.
    #[inline(always)]
    pub(super) fn check_frame_below_is_read(&self, frame: PhysicalFrame) {
        #[cfg(debug_assertions)]
        {
            let frames = &self.stack.read_frames;
            let read = frames.find(frame).map(|named| frames.frame(named));
            assert!(
                read.is_none_or(|read| {
                    read.is_optimized() || read.returns_to != ReturnsTo::Unread
                }),
                "internal: whoever walks down compiled frames that stand has the next read first"
            );
        }
        let _ = frame;
    }
}

/// What a scope that was set apart runs on, and each register it needs, by its
/// number (`Heap::take_scope_apart`): words, current until the next collection.
pub(crate) struct TakenScope {
    pub(crate) receiver: u64,
    pub(crate) class: Option<u64>,
    pub(crate) closure: Option<u64>,
    pub(crate) registers: Vec<(u16, u64)>,
}

/// A scope of a frame of optimized code that stands, as the code's description
/// and what is kept of the frame say it is: what a cursor at it answers.
#[derive(Clone, Copy)]
pub(crate) struct ReadScope<'heap, 'gc> {
    heap: &'heap Heap<'gc>,
    running: RunningScope,
    frame: &'heap ReadFrame,
    scope: ScopeAt<'heap>,
}

impl<'gc> ReadScope<'_, 'gc> {
    /// Where its register 0 would lie of the interpreter's frame of it.
    pub(crate) fn position(self) -> StackPosition {
        (self.frame.registers()).register(u32::from(self.scope.offset()))
    }

    /// Whether the depth limit counts it, as its frame's prologue noted for a
    /// block, the one kind of body that may be exempt.
    pub(crate) fn is_counted(self) -> bool {
        !self.running.is_own()
            || !self.runs_a_block()
            || self.heap.walked_counts(self.running.frame())
    }

    /// Its activation where the run loop pushed its frame and it is the frame's
    /// own body.
    pub(crate) fn pushed(self) -> Option<ActivationReference> {
        self.heap.pushed_scope(self.running)
    }

    pub(crate) fn code(self) -> Rc<CompiledCode> {
        Rc::clone(self.scope.code())
    }

    pub(crate) fn code_id(self) -> CodeId {
        let id = self.heap.minted_code_id(self.scope.code());
        id.expect("internal: whoever reads a frame names the bodies its scopes run")
    }

    pub(crate) fn program_counter(self) -> u32 {
        self.scope.said.program_counter
    }

    pub(crate) fn feedback_base(self) -> FeedbackBase {
        self.scope.feedback_base()
    }

    pub(crate) fn unwind_marker(self) -> Option<UnwindMarker> {
        self.scope.code().unwind_marker
    }

    /// What the word of `scope` among those kept of the frame that `listed`
    /// picks is.
    fn kept(self, listed: impl Fn(&KeptOfScopes) -> &Vec<(u16, u64)>) -> Option<u64> {
        let kept = self.frame.kept.as_ref()?.borrow();
        KeptOfScopes::found_for(listed(&kept), self.scope.number())
    }

    /// What lies at `place`. A word that names no value is a register the
    /// collector's pre-pass dropped.
    fn found_at(self, place: DescribedPlace) -> Found {
        match place {
            DescribedPlace::Tagged(slot) => {
                let slot = self.frame.registers().register(u32::from(slot.0));
                Found::Word(Word::from_bits(self.heap.walked_word(slot)))
            }
            DescribedPlace::Constant(bits) => Found::Word(Word::from_bits(bits)),
            DescribedPlace::Raw(slot) => {
                Found::Double(self.heap.walked_word(self.raw_position(slot)))
            }
            DescribedPlace::Virtual(number) => Found::Block(number),
            DescribedPlace::Register(_) | DescribedPlace::FloatRegister(_) => {
                unreachable!("internal: no value waits for a call in a machine register")
            }
        }
    }

    /// Where the raw word `slot` of its frame lies.
    fn raw_position(self, slot: RawSlot) -> StackPosition {
        let raw_area = self.frame.described.installed.layout.raw_start;
        let raw_area = self.frame.registers().register(raw_area);
        raw_area.register(u32::from(slot.0))
    }

    /// The number of `register` among those of its frame.
    pub(crate) fn number_in_frame(self, register: u16) -> u16 {
        self.scope.offset() + register
    }

    /// Whether what it runs on, its receiver and the block it runs, are
    /// objects: one that its code keeps as a raw `Float64`, or never made, is
    /// not, and whoever reads it asks first.
    pub(crate) fn runs_on_objects(self) -> bool {
        let said = self.scope.said;
        let is_object = |place| matches!(self.found_at(place), Found::Word(_));
        self.is_apart() || is_object(said.receiver) && said.runs.is_none_or(is_object)
    }

    fn object_at(self, place: DescribedPlace) -> Value<'gc> {
        let Found::Word(word) = self.found_at(place) else {
            unreachable!(
                "internal: whoever asks what a frame that stands runs on asks first whether it is \
                 made"
            );
        };
        self.heap.load(word)
    }

    /// Whether its frame was set apart: its object and what that one leads to
    /// are all there is of it then.
    pub(crate) fn is_apart(self) -> bool {
        (self.frame.kept.as_ref()).is_some_and(|kept| kept.borrow().is_apart)
    }

    /// Its frame object, where its frame was set apart.
    fn apart(self) -> Option<FrameReference<'gc>> {
        let object = self.is_apart().then(|| self.object())?;
        debug_assert!(object.is_some(), "internal: each scope set apart has one");
        object
    }

    /// Its receiver, or that the code made no object of it.
    pub(crate) fn held_receiver(self) -> ReadRegister<'gc> {
        if self.is_apart() {
            return ReadRegister::Value(self.receiver());
        }
        self.read_as(self.found_at(self.scope.said.receiver))
    }

    fn read_as(self, found: Found) -> ReadRegister<'gc> {
        match found {
            Found::Word(word) => ReadRegister::Value(self.heap.load(word)),
            Found::Double(bits) => ReadRegister::Double(bits),
            Found::Block(_) => ReadRegister::Block,
        }
    }

    /// The scope whose `MakeClosure` would have made the block it runs, where
    /// the code never made that one: one of the same frame.
    pub(crate) fn maker_of_unmade(self) -> Option<RunningScope> {
        if self.is_apart() {
            return None;
        }
        let Found::Block(number) = self.found_at(self.scope.said.runs?) else {
            return None;
        };
        let maker = self.frame.described.maker_of(number);
        Some(RunningScope::inlined(self.running.frame(), maker))
    }

    pub(crate) fn receiver(self) -> Value<'gc> {
        if let Some(object) = self.apart() {
            return self.heap.frame_receiver(object);
        }
        self.object_at(self.scope.said.receiver)
    }

    pub(crate) fn current_class(self) -> Option<ClassReference<'gc>> {
        if let Some(object) = self.apart() {
            return self.heap.frame_current_class(object);
        }
        let kept = self.frame.kept.as_ref().map(|kept| kept.borrow());
        let kept = kept.as_ref().map_or(&[][..], |kept| &kept.classes);
        let (described, number) = (&self.frame.described, self.scope.number());
        described.class_of(self.heap, self.frame.registers(), kept, number)
    }

    pub(crate) fn runs_a_block(self) -> bool {
        self.scope.code().kind == CodeKind::Block
    }

    /// The closure it runs, if it runs one.
    pub(crate) fn closure(self) -> Option<ObjectReference<'gc>> {
        if let Some(object) = self.apart() {
            return match self.heap.frame_kind(object) {
                FrameKind::Closure(closure) => Some(closure),
                _ => None,
            };
        }
        let runs = self.scope.said.runs?;
        self.object_at(runs).as_object()
    }

    pub(crate) fn kind(self) -> ActivationKind<'gc> {
        self.kind_running(self.closure())
    }

    /// What it is, which runs `closure` if it runs a block.
    fn kind_running(self, closure: Option<ObjectReference<'gc>>) -> ActivationKind<'gc> {
        if let Some(method) = self.scope.method() {
            return ActivationKind::Method(method.selector);
        }
        if let Some(closure) = closure {
            return ActivationKind::Closure(closure);
        }
        let Some(class) = self.current_class() else {
            unreachable!("internal: a body that is no method's and no block's is a class's");
        };
        match self.scope.code().kind {
            CodeKind::Method => ActivationKind::Factory(class),
            CodeKind::SuperclassClause => ActivationKind::SuperclassClause(class),
            CodeKind::Initializer => {
                // The prologue notes which of the three it is.
                let tag = self.heap.walked_flags(self.running.frame()).kind_tag;
                let Some(body) = super::initializer_body(tag) else {
                    unreachable!("internal: an initializer's frame says which it runs");
                };
                ActivationKind::Initializer(class, body)
            }
            CodeKind::Block => unreachable!("internal: a block's scope says what it runs"),
        }
    }

    /// Whether a block that names its registers by reference was made of it.
    pub(crate) fn retains(self) -> bool {
        if let Some(kept) = &self.frame.kept
            && kept.borrow().is_apart
        {
            return kept.borrow().retain.contains(&self.scope.number());
        }
        if self.running.is_own() {
            let reifies = self.frame.described.installed.reifies;
            return self.scope.said.retains
                || (reifies || self.frame.pushed.is_some())
                    && (self.heap.walked_flags(self.running.frame())).retains_registers;
        }
        self.scope.said.retains
    }

    /// The frame object made of it, if one was: while it stood, or before
    /// machine code took the frame over, which then has it in its header.
    pub(crate) fn object(self) -> Option<FrameReference<'gc>> {
        let in_header = self.running.is_own()
            && (self.frame.pushed.is_some() || self.frame.described.installed.reifies);
        let word = self.kept(|kept| &kept.objects).or_else(|| {
            in_header.then(|| {
                let header = self.running.frame();
                self.heap
                    .walked_word_of_header(header, frame_header::REIFIED)
                    .bits()
            })
        })?;
        let object = Word::from_bits(word).object_offset()?;
        Some(self.heap.frame_handle(object))
    }

    /// Where the code says `register` lies: one the scope needs, or one that a
    /// block it made may still read, in its own word. `None` for any other.
    fn described_place(self, register: u16) -> Option<DescribedPlace> {
        let said = self.scope.said;
        let found = (said.registers).binary_search_by_key(&register, |(number, _)| *number);
        found.ok().map(|index| said.registers[index].1).or_else(|| {
            let is_shared = said.shared.binary_search(&register).is_ok() && self.retains();
            is_shared.then_some(DescribedPlace::Tagged(FrameSlot(register)))
        })
    }

    /// What lies in `register` where the frame's own body needs it no more and
    /// it is an argument: the frame's sender stored it, in a slot of its own,
    /// and the code writes no argument, so that it is there until a collection
    /// drops it, as in the frame once that is the interpreter's
    /// (`jit::materialize`).
    pub(crate) fn argument_left(self, register: u16) -> Option<u64> {
        if !self.running.is_own() || register >= self.scope.code().argument_count {
            return None;
        }
        let slot = self.frame.registers().register(u32::from(register));
        let word = self.heap.walked_word(slot);
        (!Word::from_bits(word).is_dead_register()).then_some(word)
    }

    /// What a reader wrote into `register` while the frame stood.
    fn written(self, register: u16) -> Option<Word> {
        let kept = self.frame.kept.as_ref()?.borrow();
        let register = self.number_in_frame(register);
        KeptOfScopes::found_for(&kept.written, register).map(Word::from_bits)
    }

    /// Where `register` lies.
    pub(crate) fn place(self, register: u16) -> Place {
        if let Some(object) = self.apart() {
            let held = self.heap.frame_held(object, register);
            let field = held.and_then(|_| self.heap.register_field(object, register));
            return field.map_or(Place::Dead, Place::Field);
        }
        if let Some(written) = self.written(register) {
            return Place::Constant(written.bits());
        }
        let position = |slot: u16| self.frame.registers().register(u32::from(slot));
        match self.described_place(register) {
            None => Place::Dead,
            Some(DescribedPlace::Tagged(slot)) => Place::Tagged(position(slot.0)),
            Some(DescribedPlace::Constant(bits)) => Place::Constant(bits),
            Some(DescribedPlace::Virtual(number)) => Place::Virtual(number),
            Some(DescribedPlace::Raw(slot)) => Place::Raw(self.raw_position(slot)),
            Some(DescribedPlace::Register(_) | DescribedPlace::FloatRegister(_)) => {
                unreachable!("internal: no value waits for a call in a machine register")
            }
        }
    }

    /// What `register` holds, `None` for one the scope needs no more: a value,
    /// or that the code made no object of it.
    pub(crate) fn held(self, register: u16) -> Option<ReadRegister<'gc>> {
        if let Some(object) = self.apart() {
            return (self.heap.frame_held(object, register)).map(ReadRegister::Value);
        }
        let found = match self.written(register) {
            Some(written) => Found::Word(written),
            None => match self.described_place(register) {
                Some(place) => self.found_at(place),
                None => Found::Word(Word::from_bits(self.argument_left(register)?)),
            },
        };
        let is_dead = matches!(found, Found::Word(word) if word.is_dead_register());
        (!is_dead).then(|| self.read_as(found))
    }
}

/// What lies at a place of a frame of optimized code that stands.
#[derive(Clone, Copy)]
enum Found {
    Word(Word),
    /// The bits of a `Float64` the code made no object of.
    Double(u64),
    /// The point's block of this number, which the code never made.
    Block(u16),
}

/// What a register of a scope of optimized code that stands holds.
#[derive(Clone, Copy)]
pub(crate) enum ReadRegister<'gc> {
    Value(Value<'gc>),
    /// The bits of a `Float64` the code made no object of.
    Double(u64),
    /// A block the code never made.
    Block,
}

impl<'gc> ReadRegister<'gc> {
    /// The value, for whoever knows that it is one.
    pub(crate) fn made(self) -> Value<'gc> {
        match self {
            ReadRegister::Value(value) => value,
            ReadRegister::Double(_) | ReadRegister::Block => unreachable!(
                "internal: whoever reads a register of a frame that stands asks first whether its \
                 value is made"
            ),
        }
    }
}
