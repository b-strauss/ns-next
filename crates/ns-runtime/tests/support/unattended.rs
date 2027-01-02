//! A debugger attached whose stops nobody answers any more. Attached, one
//! stops the program at every error it does not handle, and the run waits
//! there for a command as long as the remote lives: a test whose program
//! fails would hang instead of failing, once its agent has nothing more to
//! say, or where there never was one. A debugger test that does not answer
//! every stop until its run ended goes through here.

use ns_runtime::debugger::Command;

/// Asks for no stop at an error, or at a halt.
fn stop_at_no_error() -> Command {
    Command::SetExceptionBreakpoints {
        uncaught: false,
        caught: false,
        halt: false,
        classes: Vec::new(),
    }
}

/// What an agent says last while its remote lives on, through `send`. The
/// `Continue` answers an error's stop made before the first command was
/// served, and is refused where there is none.
#[allow(dead_code, reason = "a test binary may attach without an agent alone")]
pub(crate) fn leave_unattended(send: impl Fn(Command)) {
    send(stop_at_no_error());
    send(Command::Continue);
}

/// Attaches a debugger no agent serves, for what attaching alone changes.
#[allow(dead_code, reason = "a test binary may have agents alone")]
pub(crate) fn attach_unattended(
    interpreter: &mut ns_runtime::Interpreter,
) -> ns_runtime::debugger::DebugRemote {
    let remote = interpreter.attach_debugger();
    remote.send(stop_at_no_error());
    remote
}
