//! The debugger's remote: the half of the debugging API that a host hands
//! to another thread -- the agent that speaks to an IDE -- and the
//! commands and events that pass between it and the VM
//! (`docs/design/debugger.md`, decisions 1, 7 and 9). Nothing here holds a
//! `Value`, a `Root`, a handle or a `Symbol`: each is meaningful only on
//! the VM's thread, so everything that crosses is text and numbers, and a
//! value is named by a `ValueId` the stop that handed it out resolves.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::Attachments;
use crate::heap::machine_words::{MachineWord, MachineWords};
use crate::heap::{DEBUGGER_COMMANDS, DEBUGGER_PAUSE};
use crate::trace_events::CodeListing;

/// What the agent asks of the VM. `Continue`, the steps, `RunToPosition`,
/// `StackTrace`, `Variables`, `FrameCode`, `Children`, `ModuleText`, `Evaluate`,
/// `SetVariable`, `RestartFrame`, `ForceReturn`, `StepInTargets`,
/// `StepIntoTarget`, `Mark`, `InstanceCounts`, `Instances` and
/// `Referrers` are served only while the program is stopped; one that
/// arrives while it runs is refused (`Event::Refused`). `Terminate` is
/// served either way. An agent waits for `Event::Stopped` before it sends
/// a command only a stop serves: one sent right after `DebugRemote::pause`
/// is refused or served depending on whether a safepoint drains the queue
/// before the stop or the stop serves it. A command is served by the run
/// it arrives during; one queued while no run executes, or still queued
/// when a run ends, is dropped and answered by `Event::Refused`, its
/// reason that no run executes. A configuration command --
/// `SetBreakpoints`, `SetMethodBreakpoints`, `SetStepFilters`,
/// `SetExceptionBreakpoints`, `Unmark` -- is served wherever commands are
/// taken instead: at a safepoint while the program runs, at a stop, and
/// when a run starts or ends, for one queued between runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// The stopped program goes on.
    Continue,
    /// The stopped program goes on to the next statement start of the top
    /// frame -- not of a recursive call of its body, which runs past --
    /// or, once the frame returns, to the place its caller goes on at:
    /// the index after the instruction the caller stands at, mid-statement.
    /// Answered by `Event::Continued`, then `Event::Stopped` with
    /// `StopReason::Step`, whose `returned` is the value the frame's last
    /// call answered; any other stop before -- a breakpoint, a pause --
    /// ends the step and reports its own reason.
    StepOver,
    /// As `StepOver`, or the first statement start of a frame the top
    /// frame pushes meanwhile, the callee of a send no primitive or leaf
    /// answered.
    StepInto,
    /// The stopped program goes on to the place the top frame's caller
    /// goes on at once the frame returns, as `StepOver` does past its
    /// last statement.
    StepOut,
    /// The stopped program goes on to the statement `offset` names in the
    /// module `module` names, resolved as a line breakpoint is
    /// (`SetBreakpoints`) and taken in any activation, or to the next
    /// stop of any other reason before it: either ends it. Answered by
    /// `Event::Continued`, then `Event::Stopped` with `StopReason::Step`,
    /// or, for a position that resolves to no statement -- its module not
    /// built, no statement at or after the offset -- by `Event::Refused`,
    /// the program still stopped.
    RunToPosition { module: ModuleName, offset: u32 },
    /// The run ends as an uncaught termination does: every pending
    /// `ensure:` block runs, and the host's send answers the error
    /// "the debugger terminated the program".
    Terminate,
    /// `count` of the stopped program's activations, innermost first, from the
    /// `start`th: what is asked for is read, however deep the stack is.
    StackTrace { start: usize, count: usize },
    /// The variables of the stopped program's activation at index `frame`
    /// of the stack trace.
    Variables { frame: usize },
    /// The code of the stopped program's activation at index `frame` of
    /// the stack trace (`docs/design/developer-tool.md`, decision 15):
    /// its body's bytecode, and the machine code it goes on in, if any.
    /// Answered by `Event::FrameCode`, or by `Event::Refused` for a frame
    /// index past the stack (`"no frame at that index"`).
    FrameCode { frame: usize },
    /// `count` of the children of a value the stop handed out, from the
    /// `start`th.
    Children {
        value: ValueId,
        start: usize,
        count: usize,
    },
    /// Replaces every line breakpoint of the module `module` names -- a
    /// program's or a shipped one, as `FrameLocation::module` names it --
    /// by `breakpoints`, each at a byte offset into the
    /// module's current text. Each resolves to the first statement start
    /// at or after its offset in any body of the module, and every body
    /// with a statement of that same span stops there: an inlined block's
    /// copy in its home and its fallback closure alike. Each is set
    /// afresh, under a new id and its hits counted from none, whether or
    /// not the module's set held it before. Answered by
    /// `Event::Breakpoints`.
    SetBreakpoints {
        module: ModuleName,
        breakpoints: Vec<LineBreakpoint>,
    },
    /// Replaces the step filters: the frames no step stops in
    /// (`docs/design/debugger.md`, decision 16). `shipped` filters every
    /// body of the shipped modules, and `classes` the bodies of each class
    /// declaration it names and of every declaration nested in one. A
    /// step that would stop in a filtered frame goes on as a step into
    /// until it stops in an unfiltered one; a breakpoint in filtered code
    /// stops all the same, and a step begun in a filtered frame steps in
    /// that frame. Until the first, the shipped modules are filtered and
    /// no class is. Answered by `Event::StepFiltersSet`.
    SetStepFilters {
        shipped: bool,
        classes: Vec<ClassName>,
    },
    /// Replaces every method breakpoint by these. Each stops every
    /// activation of its method at the method's entry -- its first
    /// statement start -- and at each of its exits: before each of its
    /// returns -- the body's own, and the non-local returns of the blocks
    /// the compiler lowered inline in it, so that both lowerings stop
    /// there alike -- and, for a method left otherwise, by an unwind or
    /// by the non-local return of another block of its own, at the next
    /// place the program reaches. A method of a module not built yet, or one its class does
    /// not declare, is not verified until a module's build or an install
    /// declares it; an install sets each again on the method's new body.
    /// Answered by `Event::MethodBreakpoints`.
    SetMethodBreakpoints(Vec<MethodBreakpoint>),
    /// Replaces the exception breakpoints (`docs/design/debugger.md`,
    /// "Exceptions"). `uncaught` stops an exception no handler takes, where
    /// the search, having found none, is about to send `defaultAction`;
    /// `caught` stops one a handler takes, where the search is about to
    /// run the handler; either only for an exception whose class is, or
    /// inherits from, a class declaration `classes` names, or for every
    /// exception when `classes` is empty. `halt` stops a `Halt` no handler
    /// takes, which going on resumes with nil; with `halt` off, a `Halt` is
    /// an exception as any other. Until the first, `uncaught` and `halt`
    /// are on, `caught` is off and no class is named. Answered by
    /// `Event::ExceptionBreakpointsSet`.
    SetExceptionBreakpoints {
        uncaught: bool,
        caught: bool,
        halt: bool,
        classes: Vec<ClassName>,
    },
    /// The current text of the module `module` names -- a program's, as
    /// `FrameLocation::module` names it, or a shipped one, built or not;
    /// one exact module, so that a name without a version that covers
    /// built modules of several versions is answered `ModuleTextAnswer::None` --
    /// unless `known_revision` is the revision the answer
    /// would carry. `known_revision` is the revision of a
    /// `ModuleTextAnswer::Text` the agent holds for this very module; an
    /// agent keeps a revision only beside a `Text`, since the revision
    /// counts every install and every build of a module's root class, and
    /// a `None` answered at one revision says nothing of the next. Served
    /// only while the program is stopped, as `StackTrace` is, so that the
    /// agent reads a text only where it reads positions in it. Answered by
    /// `Event::ModuleText`.
    ModuleText {
        module: ModuleName,
        known_revision: Option<u64>,
    },
    /// Evaluates `expression` -- a code body, temporaries then statements,
    /// assigning with `::` -- as a block standing in the frame at index
    /// `frame` of the stack trace (`docs/design/debugger.md`, decision 8):
    /// it reads and writes the frame's variables, and its implicit
    /// receiver sends reach what the frame's method's would. It runs on
    /// the stopped program's thread above every frame, going past every
    /// breakpoint it meets, and the program stays stopped. Served only
    /// while the program is stopped; answered by `Event::Evaluated`, or by
    /// `Event::Refused` for:
    /// - a frame index past the stack (`"no frame at that index"`);
    /// - a frame of the core library (`"the frame is the core
    ///   library's"`);
    /// - a frame whose source is not known (`"the frame's source is not
    ///   known"`);
    /// - an expression that does not compile (`"the expression does not
    ///   compile: <message>"`);
    /// - an expression holding a `^`, nested blocks included (`"a ^
    ///   cannot leave an evaluation"`);
    /// - an expression that assigns a name that is no assignable variable
    ///   of the frame -- `self`, a parameter, an immutable local --
    ///   (`"<name> is not assignable"`);
    /// - an expression that assigns a variable a block may already hold a
    ///   copy of (`"<name> is captured by a block made before this
    ///   point"`; `docs/design/debugger.md`, "Assigning a captured
    ///   variable");
    /// - an expression that assigns a vector variable whose frame has not
    ///   made its vector yet (`"<name> does not exist yet at this
    ///   point"`; "A vector not made yet");
    /// - an expression that reads or assigns a variable the variables view
    ///   shows as not available (`"<name> is not available here"`; "A
    ///   variable not available");
    /// - an evaluation the activation stack has no room to push (`"the
    ///   stack has no room for the evaluation"`);
    /// - any expression at a stop the debugger's termination makes, in an
    ///   `ensure:` block the termination runs (`"the program is
    ///   terminating"`; "Continuing and terminating").
    ///
    /// `checked`, the editor's hover, runs the expression interpreted in a
    /// run loop of its own, which never enters machine code
    /// (`docs/design/debugger.md`, "Evaluation"); an unchecked one runs as
    /// the program does.
    Evaluate {
        frame: usize,
        expression: String,
        checked: bool,
    },
    /// Sets the variable `name` of the frame at index `frame` of the stack
    /// trace to what `expression`, one expression, answers, evaluated as
    /// `Evaluate` evaluates the assignment `name:: expression`, built
    /// around the parsed expression. Served only while the program is
    /// stopped; answered by `Event::VariableSet`, by `Event::Evaluated`
    /// with the error the expression ended with, or by `Event::Refused`
    /// for what `Evaluate` refuses, a name that is not an assignable
    /// variable of the frame -- `"<name> is not assignable"` -- and a
    /// variable a block may already hold a copy of -- `"<name> is captured
    /// by a block made before this point"` (`docs/design/debugger.md`,
    /// "Assigning a captured variable") -- and a vector variable whose
    /// vector does not exist yet -- `"<name> does not exist yet at this
    /// point"` -- and a variable not available -- `"<name> is not
    /// available here"`.
    SetVariable {
        frame: usize,
        name: String,
        expression: String,
    },
    /// Aborts the running evaluation -- an `Evaluate`'s, a `SetVariable`'s
    /// or a breakpoint condition's or log expression's -- as a pause does
    /// (`docs/design/debugger.md`, "Evaluation", "Aborting"), but in
    /// sequence with the other commands, so that it never outlives the
    /// evaluation it was meant for: served at the next safepoint of the
    /// evaluation, it is answered by `Event::AbortTaken`, and the
    /// evaluation's own answer follows once the unwind to its base ended
    /// -- `Event::Evaluated(Evaluation::Aborted)` for an `Evaluate` or a
    /// `SetVariable`, the stop an aborted condition makes for one --
    /// unless a `Terminate` ends the run first. Where no evaluation runs
    /// -- at a stop, the evaluation it was meant for already answered,
    /// while the program runs, or after another `AbortEvaluation` drained
    /// at the same safepoint took the abort -- it is moot, answered by
    /// `Event::Refused` (`"no evaluation runs"`), and leaves nothing
    /// armed.
    AbortEvaluation,
    /// Runs the frame at index `frame` of the stack trace again from its
    /// start: every frame above it is unwound, its `ensure:` and
    /// `ifCurtailed:` blocks run, and the frame's named temporaries are
    /// `nil` again, its arguments and a block's copied values kept --
    /// its indirection vector too, its elements `nil`, so that a block
    /// its first run made sees the second's (`docs/design/debugger.md`,
    /// "Restart frame and force return"). Answered by `Event::Continued`,
    /// then the stop at the frame's first statement start, a step into's
    /// (`StopReason::Step`), or any other stop the program makes first;
    /// refused, the program still stopped, for a frame index past the
    /// stack, a frame of the core library and a stop during the
    /// debugger's termination (`"the program is terminating"`).
    RestartFrame { frame: usize },
    /// Makes the frame at index `frame` of the stack trace return `value`
    /// -- a value the stop handed out, `nil` when `None` -- to its sender
    /// at once: every frame above it is unwound, its `ensure:` and
    /// `ifCurtailed:` blocks run, and its sender takes the value as it
    /// takes the frame's own return's, a superclass clause's value
    /// checked as the class it must be. An initializer's frame answers
    /// its instance, as its end does, the slots it did not initialize
    /// `nil`. Answered by `Event::Continued`, then the stop where the
    /// sender goes on, a step out's (`StopReason::Step`), or any other
    /// stop the program makes first; refused, the program still stopped,
    /// for a frame index past the stack, a frame of the core library, a
    /// value the stop did not hand out and a value given for an
    /// initializer's frame -- `"an initializer returns self"` -- and a
    /// stop during the debugger's termination (`"the program is
    /// terminating"`).
    ForceReturn {
        frame: usize,
        value: Option<ValueId>,
    },
    /// The places a smart step into from the top frame may stop at
    /// (`docs/design/debugger.md`, decision 3, "Smart step into a
    /// block"): the sends of the frame's statement from where it stands
    /// to the statement's end, in the order they run, then the block
    /// literals those sends take that run as closures. An inlinable form
    /// -- `ifTrue:`, `and:`, `whileTrue:` with literal blocks -- is no
    /// target, and neither is its block, which runs as the frame's own
    /// code: the sends its blocks hold are, once each, in the order the
    /// source writes them, the same under both lowerings. At an
    /// exception's stop, the top frame is the one a step steps from, the
    /// first shown below the exception's machinery, and its targets begin
    /// past the send it waits on. Served only while the program is
    /// stopped; answered by
    /// `Event::StepInTargets`, empty for a frame without metadata, a
    /// factory's and an initializer's at its header stop.
    StepInTargets,
    /// A step into that stops only at the target `target` names, its id
    /// among the targets `StepInTargets` answers at this stop: a send's
    /// stops at a push whose sender stands at that send, a block's at the
    /// block body's first statement start in an activation of a closure
    /// the top frame made; either stops as a step over does once the
    /// statement is done without it -- the send answered without a push,
    /// the block never run. Answered as `StepInto` is, or by
    /// `Event::Refused` for an id no target has -- `"no such target"` --
    /// the program still stopped.
    StepIntoTarget { target: u32 },
    /// Marks the value `value` names, a value the stop handed out, with
    /// `label`, by which every later evaluation of the attachment names
    /// it as `<label>_DebugLabel` and every value description shows it
    /// (`docs/design/debugger.md`, "Marking objects"): held until it is
    /// unmarked or the debugger detaches, across stops. Marking an object
    /// marked before renames it, and a label another object had moves to
    /// this one. Served only while the program is stopped; answered by
    /// `Event::Marked`, or by `Event::Refused` for a value the stop did
    /// not hand out, a withheld one -- `"the value is withheld"` -- and a
    /// label that is no identifier or ends in `_DebugLabel` --
    /// `"<label> is not a label"`.
    Mark { value: ValueId, label: String },
    /// Takes the mark `label` off the object it marks, if one does. A
    /// configuration command, served while the program runs too, so that
    /// an agent whose client left takes the client's marks off before
    /// any condition of the next client's is decided against them, and
    /// they keep their objects alive no longer; answered by
    /// `Event::Marked`.
    Unmark { label: String },
    /// How many instances each class declaration has
    /// (`docs/design/debugger.md`, "The memory view"), counted by a walk
    /// of the object space: every object it holds, those nothing reaches
    /// any more too, since a stop collects nothing. Served only while the
    /// program is stopped; answered by `Event::InstanceCounts`.
    InstanceCounts,
    /// `count` of the instances of the class declaration `class` names,
    /// from the `start`th, found as `InstanceCounts` counts them, grouped
    /// by the application they are instances of: each named `#<n>`, its
    /// place among them counted from 1, and held for the stop as every
    /// value it hands out, an instance of a class a shipped module
    /// declares withheld. Served only while the program is stopped;
    /// answered by `Event::Variables`, empty for a name no declaration
    /// with instances has.
    Instances {
        class: ClassName,
        start: usize,
        count: usize,
    },
    /// `count` of what refers to the value `value` names, a value the stop
    /// handed out, from the `start`th (`docs/design/debugger.md`, "The
    /// memory view"): first each variable of a frame of the stack trace,
    /// running or suspended into its frame object, that holds it, its
    /// receiver as `self`, innermost frame first, as `Variables` reads it
    /// -- a scratch register is no variable and counts for none -- then
    /// each object a word of which that keeps what it names alive names
    /// it, in the space's order: a closure's copied values and captured
    /// frame, a suspended or returned frame object's fields and registers,
    /// but neither an object's class word, a weak word nor an
    /// `Ephemeron`'s key. A frame object married to a running frame of the
    /// stack, or suspended as one of them, is that frame's variables,
    /// never an object of its own, and a returned frame object nothing
    /// living refers to -- the implementation's artefact, which keeps
    /// nothing alive -- is left out. An object is named and held as `Instances`
    /// names and holds them, numbered by its place in the whole answer,
    /// and withheld when a shipped module declares its class -- a closure
    /// and a frame object when the body it captured or runs is shipped --
    /// or its class has no declaration. Served only while the program is
    /// stopped; answered by `Event::Referrers`, empty for a value that is
    /// no object, or by `Event::Refused` for a value the stop did not
    /// hand out.
    Referrers {
        value: ValueId,
        start: usize,
        count: usize,
    },
}

/// A place a smart step into may stop at (`Command::StepInTargets`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepInTarget {
    /// What `Command::StepIntoTarget` names it by: its position among the
    /// targets, valid until the program goes on.
    pub id: u32,
    /// A send's selector, `at:put:`; a block's `[] in ` and the selector
    /// of the send that takes it.
    pub label: String,
    /// The first token of a send's selector, or a block's literal, in its
    /// module's current text.
    pub span: ns_syntax::Span,
    /// Whether choosing it stops at the push its send makes, or at the
    /// first statement of its block, in an activation of a closure the
    /// frame made.
    pub kind: StepInTargetKind,
}

/// What a smart step into's target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepInTargetKind {
    /// A send of the statement.
    Send,
    /// A block literal a send of the statement takes, run as a closure.
    Block,
}

/// What an evaluation answered (`Command::Evaluate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evaluation {
    /// The expression's value, held for the stop as every value it hands
    /// out.
    Value(ValueDescription),
    /// An exception no handler within the expression took, whose default
    /// action ended the evaluation as it would have ended the run: its
    /// `description` names the exception's class and gives its text, and
    /// `exception` is the exception itself -- nil for an error the VM
    /// ended the evaluation with that no exception carried.
    Error {
        description: String,
        exception: ValueDescription,
    },
    /// The evaluation was stopped before it answered.
    Aborted,
}

/// A method a method breakpoint names: by its selector, the class
/// declaration that declares it, and its side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodBreakpoint {
    /// The class declaration, as a step filter names it.
    pub class: ClassName,
    /// Whether the method is the class side's.
    pub class_side: bool,
    pub selector: String,
    /// Which of its hits stop: each entry and each exit of an activation
    /// of the method is a hit, an exit by an unwind included, counted
    /// while the debugger is attached from the moment the breakpoint is
    /// set; `None` stops at every one.
    pub hit_condition: Option<HitCondition>,
    /// An expression evaluated in the frame at each hit before the hit is
    /// counted -- at an exit by an unwind, in the frame the unwind leaves,
    /// before it is popped: only a hit at which it answers `true` is
    /// counted and decided by `hit_condition`; `None` counts every hit.
    pub condition: Option<String>,
    /// What the breakpoint logs, a logpoint's message, instead of
    /// stopping: sent as `Event::Logged` at every hit that would stop;
    /// `None` stops.
    pub log: Option<Vec<LogPart>>,
}

/// A line breakpoint as `Command::SetBreakpoints` asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineBreakpoint {
    /// A byte offset into its module's current text.
    pub offset: u32,
    /// Which of its hits stop: each time an activation reaches its
    /// statement is a hit, counted while the debugger is attached from the
    /// moment the breakpoint is set; `None` stops at every one.
    pub hit_condition: Option<HitCondition>,
    /// As `MethodBreakpoint::condition`.
    pub condition: Option<String>,
    /// As `MethodBreakpoint::log`.
    pub log: Option<Vec<LogPart>>,
}

impl LineBreakpoint {
    /// A breakpoint at `offset` that stops at every hit.
    pub fn at_offset(offset: u32) -> LineBreakpoint {
        LineBreakpoint {
            offset,
            hit_condition: None,
            condition: None,
            log: None,
        }
    }
}

/// A part of a logpoint's message (`docs/design/debugger.md`, "Hit counts
/// and temporary breakpoints").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogPart {
    /// Text logged as it is.
    Text(String),
    /// An expression evaluated in the frame at the hit, as a condition is,
    /// whose `printString` is logged.
    Expression(String),
}

/// Which hits of a breakpoint stop, by the hit's number, the first being
/// 1: DAP's `hitCondition`, counted by the VM, so that a hit that does not
/// stop costs a counter rather than a stop and a round trip to the agent
/// (`docs/design/debugger.md`, "Hit counts and temporary breakpoints").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitCondition {
    /// The hit numbered so, and no other.
    Equal(u32),
    /// Every hit after the one numbered so.
    Greater(u32),
    /// The hit numbered so and every one after it.
    GreaterOrEqual(u32),
    /// Every hit whose number is a multiple of this one; none for 0.
    Multiple(u32),
}

impl HitCondition {
    /// Whether the hit numbered `hits` stops.
    pub fn holds(self, hits: u32) -> bool {
        match self {
            HitCondition::Equal(count) => hits == count,
            HitCondition::Greater(count) => hits > count,
            HitCondition::GreaterOrEqual(count) => hits >= count,
            HitCondition::Multiple(count) => count != 0 && hits.is_multiple_of(count),
        }
    }
}

/// A module as the debugging API names it: its id and, when given, its
/// version (`docs/design/modules.md`, decision 8). Within one program an
/// id and a version name one module, so a name with a version names that
/// module, and one without names every version of its id -- a method
/// breakpoint stands in each. A program's own `Kernel` is `Kernel`, the
/// binary's `newspeak.core.Kernel`, so neither ever takes the other's
/// breakpoints, text or classes (`docs/design/debugger.md`, "The agent's
/// sources"). Whether a module is shipped is never read from its name but
/// from its root (`Mixin::shipped`): what a shipped frame withholds and
/// refuses is a capability, which no name may grant.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleName {
    /// The module's id: the one it declares, the one a project's `as`
    /// gives it, or else its root class's name.
    pub id: String,
    /// The module's version; `None` names every version of the id.
    pub version: Option<String>,
}

impl ModuleName {
    /// Every version of the id `id`, or its one module without a version.
    pub fn named(id: impl Into<String>) -> ModuleName {
        ModuleName {
            id: id.into(),
            version: None,
        }
    }

    /// The module `identity` names: its id and its version.
    pub fn of_identity(identity: &crate::modules::ModuleIdentity) -> ModuleName {
        ModuleName {
            id: identity.id.to_string(),
            version: identity.version.as_ref().map(ToString::to_string),
        }
    }

    /// Whether this name names the module `module` names: the same id,
    /// and the same version unless this name gives none.
    pub fn covers(&self, module: &ModuleName) -> bool {
        self.id == module.id && (self.version.is_none() || self.version == module.version)
    }
}

impl ModuleName {
    /// The module whose root is `root`: its identity's id and version,
    /// or, for a root a host built without an identity, its class's name.
    pub(crate) fn of_root(root: &crate::mixin::Mixin) -> ModuleName {
        match root.module_identity.as_deref() {
            Some(identity) => ModuleName::of_identity(identity),
            None => ModuleName::named(root.name.to_string()),
        }
    }

    /// Whether `root` is the root of a module this name names.
    pub(crate) fn names(&self, root: &crate::mixin::Mixin) -> bool {
        self.covers(&ModuleName::of_root(root))
    }
}

/// `<id>` or `<id>@<version>`, as every tool writes a module.
impl std::fmt::Display for ModuleName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.id)?;
        if let Some(version) = &self.version {
            write!(formatter, "@{version}")?;
        }
        Ok(())
    }
}

/// A class declaration of a module, as a step filter names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassName {
    /// The module, as `FrameLocation::module` names it.
    pub module: ModuleName,
    /// The names of the declarations from the module's root down to the
    /// class, the root's own excluded: empty for the root itself, `["A",
    /// "B"]` for `B` nested in `A`.
    pub path: Vec<String>,
}

impl Command {
    /// Asks for every activation of the stopped program.
    pub const WHOLE_STACK: Command = Command::StackTrace {
        start: 0,
        count: usize::MAX,
    };

    /// The command's name, as a refusal names it.
    pub fn name(&self) -> &'static str {
        match self {
            Command::Continue => "Continue",
            Command::StepOver => "StepOver",
            Command::StepInto => "StepInto",
            Command::StepOut => "StepOut",
            Command::RunToPosition { .. } => "RunToPosition",
            Command::Terminate => "Terminate",
            Command::StackTrace { .. } => "StackTrace",
            Command::Variables { .. } => "Variables",
            Command::FrameCode { .. } => "FrameCode",
            Command::Children { .. } => "Children",
            Command::SetBreakpoints { .. } => "SetBreakpoints",
            Command::SetStepFilters { .. } => "SetStepFilters",
            Command::SetMethodBreakpoints(_) => "SetMethodBreakpoints",
            Command::SetExceptionBreakpoints { .. } => "SetExceptionBreakpoints",
            Command::ModuleText { .. } => "ModuleText",
            Command::Evaluate { .. } => "Evaluate",
            Command::SetVariable { .. } => "SetVariable",
            Command::AbortEvaluation => "AbortEvaluation",
            Command::RestartFrame { .. } => "RestartFrame",
            Command::ForceReturn { .. } => "ForceReturn",
            Command::StepInTargets => "StepInTargets",
            Command::StepIntoTarget { .. } => "StepIntoTarget",
            Command::Mark { .. } => "Mark",
            Command::Unmark { .. } => "Unmark",
            Command::InstanceCounts => "InstanceCounts",
            Command::Instances { .. } => "Instances",
            Command::Referrers { .. } => "Referrers",
        }
    }
}

/// What the VM tells the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The program stopped at a safepoint, and serves commands until a
    /// `Continue`, a step or a `Terminate`. `returned` is, at a step's
    /// stop, the value the stepping frame's last call answered -- the
    /// first value of the stop -- with the call that answered it, and
    /// `None` otherwise. `elsewhere` is,
    /// at a step's stop, whether the step went on, before it stopped, as
    /// a step into from where the program went on rather than from the
    /// frame it was taken in -- after that frame, or its caller, returned
    /// or unwound, past a frame the step filters filter, at a handler the
    /// handler search found, or into the next run -- or whether the
    /// activation it was taken in returned while the step stepped in
    /// another frame, the creator of the fallback closure it was taken in:
    /// the stop stands in another activation, even one of the same body at
    /// the same depth on the same line, such as a block's next activation
    /// (`docs/design/debugger.md`, decision 4); `false` otherwise.
    Stopped {
        reason: StopReason,
        returned: Option<ReturnedValue>,
        elsewhere: bool,
    },
    /// The answer to `Command::StackTrace`: `frames` those from the `start`th
    /// on, `total` how many the stack has, and `shown` the index of the first
    /// that is not hidden (`FrameDescription::hidden`), which a step steps from.
    StackTrace {
        frames: Vec<FrameDescription>,
        start: usize,
        total: usize,
        shown: usize,
    },
    /// The answer to `Command::Variables`, `Command::Children` and
    /// `Command::Instances`.
    Variables(Vec<Variable>),
    /// The answer to `Command::FrameCode`: the frame's body named as the
    /// stack trace names the frame; its bytecode as
    /// `bytecode::disassemble_marked` lists it, marked at the instruction
    /// the frame stands at -- for a frame below the top, the send it
    /// waits on; and the listing of the machine code the frame goes on in
    /// once the program does -- the optimized copy it stands in, its body's
    /// lean code, or its twin for a frame reified -- marked at the return of
    /// the call it waits on. `None` for every frame a return to does not
    /// resume in machine code: the top frame, which stands at the stop's
    /// safepoint rather than at a call, a frame that runs interpreted, a
    /// suspended one, and one whose machine code is gone or not compiled yet.
    /// The listing is boxed, so
    /// that every other event stays as small as it was.
    FrameCode {
        body: String,
        bytecode: String,
        machine: Option<Box<CodeListing>>,
    },
    /// The command `command` names (`Command::name`) was not served, for
    /// `reason`.
    Refused { command: String, reason: String },
    /// The answer to `Command::Continue`: the program runs again.
    Continued,
    /// The line breakpoints of the module `module` names, in the order of
    /// their offsets: the answer to `Command::SetBreakpoints`, and sent
    /// unasked when a pending one resolves -- its module was built -- or
    /// an install moved one.
    Breakpoints {
        module: ModuleName,
        breakpoints: Vec<BreakpointState>,
    },
    /// The answer to `Command::SetStepFilters`: the filters are in effect.
    StepFiltersSet,
    /// The method breakpoints, in the order they were set: the answer to
    /// `Command::SetMethodBreakpoints`, and sent unasked when a module's
    /// build or an install verifies one or no longer declares its method.
    MethodBreakpoints(Vec<MethodBreakpointState>),
    /// The answer to `Command::SetExceptionBreakpoints`: the exception
    /// breakpoints are in effect.
    ExceptionBreakpointsSet,
    /// The answer to `Command::ModuleText`. `revision` is the interpreter's
    /// count of installs and of builds of a module's root class, the same
    /// for every module and 0 before the first: a text read at a revision
    /// is current until it is raised.
    ModuleText {
        module: ModuleName,
        revision: u64,
        text: ModuleTextAnswer,
    },
    /// The answer to `Command::Evaluate`, once the evaluation ended; the
    /// program is still stopped, at the stop it was evaluated at.
    Evaluated(Evaluation),
    /// The answer to `Command::SetVariable`: the variable as
    /// `Command::Variables` now shows it. The program is still stopped.
    VariableSet(Variable),
    /// The answer to `Command::AbortEvaluation` served while an
    /// evaluation runs: the evaluation is aborted, and its own answer
    /// follows once the unwind to its base ended
    /// (`Command::AbortEvaluation`).
    AbortTaken,
    /// The logpoint `breakpoint` was hit where it holds, and logs `text`,
    /// its message's parts joined; sent unasked, and the program goes on.
    Logged {
        breakpoint: BreakpointId,
        text: String,
    },
    /// The answer to `Command::StepInTargets`, in the order of their ids.
    StepInTargets(Vec<StepInTarget>),
    /// The answer to `Command::Mark` and `Command::Unmark`: the mark
    /// `label` is set or gone.
    Marked { label: String },
    /// The answer to `Command::InstanceCounts`: one count per class
    /// declaration with instances, the largest first, those of one count
    /// ordered by their names.
    InstanceCounts(Vec<InstanceCount>),
    /// The answer to `Command::Referrers`, in its order.
    Referrers(Vec<Referrer>),
}

/// What refers to a value (`Command::Referrers`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Referrer {
    /// An object that holds it, named `#<n>` by its place in the answer,
    /// counted from 1, and described as every value the stop hands out.
    Object(Variable),
    /// The variable `name` of the frame at index `frame` of the stack
    /// trace, running or suspended into its frame object -- `self` for its
    /// receiver -- which holds it; `frame_name` the frame's name, as the stack
    /// trace gives it.
    Stack {
        frame: usize,
        frame_name: String,
        name: String,
    },
}

/// How many instances one class declaration has (`Command::InstanceCounts`):
/// counted by declaration, never by class object, of which a declaration
/// has one per enclosing instance, so that the instances of every
/// application of it count together. A builtin class -- `String`,
/// `Array` -- is named by its declaration in the kernel; a class side's
/// instances, class objects, are not counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceCount {
    /// The declaration, as a step filter names it.
    pub class: ClassName,
    pub count: usize,
    /// Whether a shipped module declares the class, as its mixin says
    /// (`Mixin::shipped`), never its module's id.
    pub shipped: bool,
}

/// What `Event::ModuleText` says of a module's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleTextAnswer {
    /// The agent's `known_revision` is the current one.
    Unchanged,
    /// The module's current text.
    Text(String),
    /// No module of that name is built (a shipped module needs no build),
    /// or it has no text (an image built without its source).
    None,
}

/// Why the program stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// The agent asked for it (`DebugRemote::pause`).
    Pause,
    /// The program reached the statement the breakpoints `ids` stand at.
    Breakpoint { ids: Vec<BreakpointId> },
    /// A step the agent asked for (`Command::StepOver`, `StepInto`,
    /// `StepOut`, `RunToPosition`) arrived.
    Step,
    /// The program entered the method of the method breakpoint `id`, and
    /// stands at its first statement start; `others` are the other
    /// breakpoints standing there -- line breakpoints, and method
    /// breakpoints of the same method -- which this stop is for too.
    MethodEntry {
        id: BreakpointId,
        others: Vec<BreakpointId>,
    },
    /// The program leaves the method of the method breakpoint `id`: it
    /// stands at one of the method's returns, or, for a method an unwind
    /// left, at the next place the program reaches. `others` as for
    /// `MethodEntry`.
    MethodExit {
        id: BreakpointId,
        others: Vec<BreakpointId>,
    },
    /// An exception breakpoint took an exception of the class named
    /// `class_name`: one no handler takes, which going on lets
    /// `defaultAction` handle -- `caught` false -- or one a handler takes,
    /// which going on runs -- `caught` true. `description` is its
    /// `messageText` as text, or its class's name when it has none, read
    /// without running the program's code. The stack trace hides the
    /// exception's own machinery (`FrameDescription::hidden`): it shows
    /// first the frame below it, or, for a caught one, the handler about
    /// to run on top and then that frame. `exits` are the method
    /// breakpoints whose method an unwind left since the last stop, whose
    /// exit waited for the next place the program reaches -- this stop's,
    /// made before any other -- and which it reports too.
    Exception {
        class_name: String,
        description: String,
        caught: bool,
        exits: Vec<BreakpointId>,
    },
    /// A `Halt` no handler takes stopped under the `Halt` breakpoint; going
    /// on resumes it with nil, which its `halt` answers. `exits` as for
    /// `Exception`.
    Halt { exits: Vec<BreakpointId> },
    /// A condition or log expression did not compile or raised an error,
    /// which `error` describes -- the first's, when several failed --
    /// where the program reached a breakpoint's statement, or where it
    /// goes on after a method's exit by an unwind. `ids` names the
    /// breakpoints that failed first, then every other the stop is for:
    /// those that held there and the exits by an unwind it reports.
    ConditionFailed {
        ids: Vec<BreakpointId>,
        error: String,
    },
}

/// A breakpoint, by the number the VM gave it when it was set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BreakpointId(pub u32);

/// Where a line breakpoint stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointState {
    pub id: BreakpointId,
    /// The offset it was set at.
    pub offset: u32,
    /// The statement it stops at, in its module's current text; `None`
    /// while it is pending: its module is not built, or no statement
    /// starts at or after its offset.
    pub statement: Option<ns_syntax::Span>,
}

/// Where a method breakpoint stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodBreakpointState {
    pub id: BreakpointId,
    /// Whether its method is declared: `false` while its module is not
    /// built, or its class declares no such method.
    pub verified: bool,
}

/// A value a stop handed out, by its index in the stop's table; it names
/// nothing once the program goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueId(pub u32);

/// One activation of a stopped program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameDescription {
    pub kind: FrameKind,
    /// What the frame runs, as a reader names it: `Foo>>bar`,
    /// `Foo class>>bar`, `[] in Foo>>bar`, `Foo initializer`,
    /// `Foo superclass clause`, `Foo class>>new:` for a factory and
    /// `top level`, `Foo` the declaration as every tool writes a class:
    /// its module's id, `@` its version where it has one, and `/` before
    /// a class inside the module -- `com.acme.util.Util@1.0.0/Inner>>run`.
    pub name: String,
    pub program_counter: usize,
    pub source: ns_syntax::Span,
    /// Where the frame stands in its module's current text; `None` for a
    /// frame whose body has no metadata -- a module without text, or a
    /// body its current text no longer compiles to (decision 5).
    pub location: Option<FrameLocation>,
    pub receiver: ValueDescription,
    /// Whether a client shows the frame only on demand: at an exception's
    /// stop, every frame above the first one below the exception's own
    /// machinery -- `signal`, `signal:` on either side, `pass` and
    /// `Object>>doesNotUnderstand:` -- and, with step filters, above the
    /// first frame they do not filter; at a caught exception's, the handler
    /// on top, where the program stands, is shown all the same. Hidden
    /// frames stay in the trace, so that a frame's index is the same at
    /// every stop.
    pub hidden: bool,
    /// Whether the frame runs a body of a shipped module -- the step
    /// filter's test -- which a client folds away
    /// (`docs/design/debugger.md`, "Folding the shipped frames"); its
    /// receiver and variables are withheld.
    pub shipped: bool,
}

/// Where a frame stands, in the current text of its module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameLocation {
    /// The module, a program's or a shipped one; the spans count in its
    /// current text.
    pub module: ModuleName,
    /// The innermost statement whose instructions hold the frame's
    /// program counter; for a factory, the class header's factory
    /// pattern (decision 12).
    pub statement: ns_syntax::Span,
    /// The send at the frame's program counter, for a frame below the
    /// top, which waits for that send's answer.
    pub send: Option<SendLocation>,
}

/// The source of one send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendLocation {
    /// `None` where nothing in the source spells the receiver: an
    /// implicit-receiver send and a setter assignment.
    pub receiver: Option<ns_syntax::Span>,
    /// The selector's tokens, one per keyword.
    pub selector: Vec<ns_syntax::Span>,
}

/// What an activation runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameKind {
    Method { selector: String },
    Block,
    Initializer,
    SuperclassClause,
    Factory,
    TopLevel,
}

/// A named value of an activation, or a child of a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: VariableValue,
}

/// What a variable holds as the agent shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariableValue {
    /// Its value.
    Shown(ValueDescription),
    /// Nothing, for a variable that lives nowhere any more: a block's
    /// outer variable whose activation returned without keeping its
    /// registers, and that nothing captured (decision 10).
    Unavailable,
    /// Nothing yet, for a field that holds no value yet: a lazy slot
    /// whose getter has not filled it (§6.3.3), or a nested class's
    /// hidden slot before its accessor built the class. Its word is
    /// `nil`, but its value is not: it does not exist until the program
    /// asks for it, and no Newspeak code runs at a stop to compute it.
    NotComputed,
}

impl VariableValue {
    /// The value shown, if there is one.
    pub fn shown(&self) -> Option<&ValueDescription> {
        match self {
            VariableValue::Shown(value) => Some(value),
            VariableValue::Unavailable | VariableValue::NotComputed => None,
        }
    }
}

/// The value a step's last call answered, and that call as a reader
/// names it (`docs/design/debugger.md`, "The return value of the last
/// call").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnedValue {
    /// The send that answered it, in the frame it answered into: its
    /// source text on one line, each run of whitespace one space, its
    /// middle left out past 60 characters; or, where the body has no
    /// metadata -- an image built with `--strip-source` -- its selector.
    pub call: String,
    pub value: ValueDescription,
}

/// A value as the agent shows it: its id for `Command::Children`, its
/// label, its class's name, how many children it has and whether they are
/// elements, whether it is withheld and its mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueDescription {
    pub id: ValueId,
    pub label: String,
    pub class_name: String,
    pub child_count: usize,
    /// Whether its children are elements, named `[1]` up, rather than
    /// fields: an `Array`'s, by its shape.
    pub indexed: bool,
    /// Whether its way into the IDE passed through shipped code, so that
    /// it can be neither marked nor forced as a frame's return
    /// (`docs/design/debugger.md`, "Marking objects"): a shipped frame's
    /// receiver or variable, a field a shipped mixin declares, a child of
    /// a withheld value, or a value the shipped world withholds from every
    /// program -- the VM mirror and every shipped module's instance.
    pub withheld: bool,
    /// The label the object is marked with (`Command::Mark`), if it is.
    pub mark: Option<String>,
}

/// The agent's end of an attached debugger (`Interpreter::attach_debugger`),
/// which may move to another thread. Dropping it detaches the debugger: the
/// program runs on, a stopped one included, an evaluation running at a
/// stop aborted.
///
/// It is served from another thread than the one running the interpreter:
/// a stop blocks the running thread until a `Continue` or a `Terminate`
/// arrives, so a host that pauses and then runs the program on one thread
/// waits in the stop forever. An agent that pumps events on a thread of its
/// own while another sends commands splits it (`DebugRemote::into_parts`).
pub struct DebugRemote {
    control: DebugControl,
    events: DebugEvents,
}

/// The half of a remote that speaks to the VM: it pauses the program and
/// queues commands. It is `Clone`, `Send` and `Sync`, so that several
/// threads of an agent command the VM at once, each through its own handle.
///
/// The VM notices that every handle is gone where it next takes commands:
/// at a stop, whose wait for a command ends, or at the safepoint the last
/// handle's drop asks for with the commands bit, so that a program that
/// runs without a stop -- an evaluation that never ends among them, which
/// the departure aborts -- notices it too. Dropping the control alone
/// therefore detaches the debugger at the next safepoint, and dropping `DebugEvents`
/// alone at the next event the VM cannot send.
pub struct DebugControl {
    /// `None` only within `drop`, which lets it go before it arms the
    /// commands bit, so that the safepoint that finds the bit finds the
    /// channel closed.
    commands: Option<Sender<Command>>,
    /// How many handles of this control live, shared among its clones:
    /// the last one's drop arms the bit.
    handles: Arc<AtomicUsize>,
    words: MachineWords,
    /// The interpreter's arming lock: held across the two writes that arm
    /// the poll, so that the VM's clearing of a bit cannot fall between
    /// them (`Arming`).
    arming: Arc<Mutex<Attachments>>,
    /// The number of the attachment that handed this remote out, which
    /// arms only while it is current.
    attachment: u64,
}

/// The half of a remote that listens to the VM: its events, in order. It
/// moves to a thread of its own, so that a stop is heard while another
/// thread waits to send.
pub struct DebugEvents {
    events: Receiver<Event>,
}

impl DebugRemote {
    pub(crate) fn new(
        commands: Sender<Command>,
        events: Receiver<Event>,
        words: MachineWords,
        arming: Arc<Mutex<Attachments>>,
        attachment: u64,
    ) -> DebugRemote {
        DebugRemote {
            control: DebugControl {
                commands: Some(commands),
                handles: Arc::new(AtomicUsize::new(1)),
                words,
                arming,
                attachment,
            },
            events: DebugEvents { events },
        }
    }

    /// Splits the remote into the half that commands the VM and the half
    /// that hears it.
    pub fn into_parts(self) -> (DebugControl, DebugEvents) {
        (self.control, self.events)
    }

    /// As `DebugControl::pause`.
    pub fn pause(&self) {
        self.control.pause();
    }

    /// As `DebugControl::send`.
    pub fn send(&self, command: Command) {
        self.control.send(command);
    }

    /// As `DebugEvents::next_event`.
    pub fn next_event(&self, timeout: Duration) -> Option<Event> {
        self.events.next_event(timeout)
    }
}

impl DebugControl {
    /// Asks the program to stop at its next safepoint, interpreted or in
    /// machine code, a push or a loop's head; the VM answers
    /// `Event::Stopped`. A pause asked while no run executes stops the
    /// next run's first activation -- the method or block the host sent --
    /// at its first statement start.
    pub fn pause(&self) {
        self.arm(DEBUGGER_PAUSE);
    }

    /// Queues `command` for the VM: the next safepoint serves it if the
    /// program runs, the stop does if it is stopped, and the start of the
    /// next run if no run executes, which drops it unless it is a
    /// configuration command (`Command`) and answers it with a refusal.
    /// Queued before the bit is set, so that the safepoint that finds the
    /// bit finds the command, and both under the arming lock, so that a stop
    /// that took the command finds its bit too and takes that back
    /// (`Interpreter::take_back_served_commands_bit`); a remote whose VM is
    /// gone queues it nowhere.
    pub fn send(&self, command: Command) {
        let armed = self.arming.lock().unwrap_or_else(PoisonError::into_inner);
        if self
            .commands
            .as_ref()
            .is_some_and(|commands| commands.send(command).is_ok())
        {
            self.arm_under(&armed, DEBUGGER_COMMANDS);
        }
    }

    /// Sets `bit` in the request word and lowers the depth limit, so that
    /// the next poll anywhere takes the safepoint -- a compiled callee's
    /// prologue compares the limit alone. Both writes sequentially
    /// consistent, against the VM's fenced re-read
    /// (`Heap::synchronize_depth_limit`); the agent never clears a bit. A
    /// remote whose debugger is gone, detached or replaced by a later
    /// attachment, arms nothing: its bit would stop the run for another
    /// remote's debugger, or for none.
    fn arm(&self, bit: u64) {
        let armed = self.arming.lock().unwrap_or_else(PoisonError::into_inner);
        self.arm_under(&armed, bit);
    }

    /// `arm`, under the hold of the lock that guards `armed`.
    fn arm_under(&self, armed: &Attachments, bit: u64) {
        if !armed.is_current(self.attachment) {
            return;
        }
        self.words.fetch_or(MachineWord::SafepointRequested, bit);
        self.words
            .set_sequentially_consistent(MachineWord::DepthLimit, 0);
    }
}

impl Clone for DebugControl {
    fn clone(&self) -> DebugControl {
        self.handles.fetch_add(1, Ordering::Relaxed);
        DebugControl {
            commands: self.commands.clone(),
            handles: Arc::clone(&self.handles),
            words: self.words.clone(),
            arming: Arc::clone(&self.arming),
            attachment: self.attachment,
        }
    }
}

impl Drop for DebugControl {
    /// The last handle gone, the channel is closed first and the commands
    /// bit armed after, so that the next safepoint finds the departure
    /// and detaches the debugger -- every handle's sender dropped before
    /// its count is taken off, the last count's taker sees them all
    /// closed.
    fn drop(&mut self) {
        drop(self.commands.take());
        if self.handles.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.arm(DEBUGGER_COMMANDS);
        }
    }
}

impl DebugEvents {
    /// The VM's next event, waiting for at most `timeout`; `None` once it
    /// passed, or once the VM is gone.
    pub fn next_event(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }

    /// The VM's next event, waiting as long as it takes; `None` once the VM
    /// is gone, which ends an agent's pumping loop.
    pub fn recv(&self) -> Option<Event> {
        self.events.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::HitCondition;

    #[test]
    fn hit_condition_holds() {
        let table = [
            (HitCondition::Equal(2), [false, false, true, false, false]),
            (HitCondition::Equal(0), [true, false, false, false, false]),
            (HitCondition::Greater(2), [false, false, false, true, true]),
            (
                HitCondition::GreaterOrEqual(2),
                [false, false, true, true, true],
            ),
            (HitCondition::Multiple(2), [true, false, true, false, true]),
            (HitCondition::Multiple(1), [true, true, true, true, true]),
            (
                HitCondition::Multiple(0),
                [false, false, false, false, false],
            ),
        ];
        for (condition, expected) in table {
            let held: Vec<bool> = (0..=4).map(|hits| condition.holds(hits)).collect();
            assert_eq!(held, expected, "{condition:?}");
        }
    }
}
