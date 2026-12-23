//! The processor's shadow stack: a second, protected list of return
//! addresses, with which it compares every return. Whether one is in force
//! under which a return address machine code rewrites on its stack ends the
//! process decides whether the JIT runs at all
//! (docs/design/execution.md, "Standing optimized frames", "Conditions").

use std::sync::OnceLock;

use crate::platform;

/// Starts a command under a mitigation policy, a shadow stack's among them,
/// which only the system call that creates a process can ask for. Here for
/// the tests of this crate and of `ns-cli`, a crate without `unsafe` code.
#[cfg(windows)]
#[doc(hidden)]
pub use crate::platform::policy_child::{
    SHADOW_STACK_ALWAYS_ON, SHADOW_STACK_STRICT, a_process_can_have_a_shadow_stack,
    output_under_a_policy,
};
/// What `refuses_rewritten_returns` decides from on Windows, for the tests
/// that try each mode.
#[cfg(all(windows, target_arch = "x86_64"))]
#[doc(hidden)]
pub use crate::platform::windows::{ShadowStack, shadow_stack};

/// Whether a return to an address other than the one its call pushed ends
/// this process: a shadow stack is in force, and strictly. On Linux every
/// active one is strict, on x86_64 and on AArch64; on Windows only the
/// strict mode is, the default one taking a mismatch in code not marked
/// compatible, which machine code never is. `false` where the system knows
/// no shadow stack.
///
/// Asked of the system once per process, on the thread that asks first: a
/// shadow stack is switched on by the loader before the program runs, and
/// every thread inherits it.
pub fn refuses_rewritten_returns() -> bool {
    static REFUSES: OnceLock<bool> = OnceLock::new();
    *REFUSES.get_or_init(|| {
        crate::reach::record(crate::reach::Reach::Platform);
        // A debug build's test hook: a strict shadow stack on a system or a
        // processor without one, so that what a host does under one is
        // tested everywhere.
        #[cfg(debug_assertions)]
        if std::env::var_os("NS_NEXT_SIMULATE_STRICT_SHADOW_STACK")
            .is_some_and(|value| value == "1")
        {
            return true;
        }
        platform::shadow_stack_refuses_rewritten_returns()
    })
}

#[cfg(test)]
mod tests {
    use super::refuses_rewritten_returns;

    /// The test binary is no more marked for a shadow stack than `ns-next`
    /// is, so a process started as usual has none that is strict.
    // spec: vm.machine.no-strict-shadow-stack
    #[test]
    fn a_process_started_as_usual_has_no_strict_shadow_stack() {
        assert!(!refuses_rewritten_returns());
    }

    /// The kernel lists a thread's active features in `/proc`, a second
    /// answer to the same question
    /// (https://docs.kernel.org/arch/x86/shstk.html, "Proc Status"). The
    /// child asks glibc for a shadow stack whatever the binary's marks say
    /// (https://sourceware.org/glibc/manual/latest/html_node/Hardware-Capability-Tunables.html);
    /// it gets one only where the processor, the kernel and glibc have it.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    // spec: vm.machine.no-strict-shadow-stack
    #[test]
    fn the_answer_is_the_one_the_kernel_shows() {
        const TUNABLES: &str = "GLIBC_TUNABLES";
        const ASKED: &str = "glibc.cpu.x86_shstk=on";
        let status = std::fs::read_to_string("/proc/thread-self/status").expect("the status");
        let active = status
            .lines()
            .filter_map(|line| line.strip_prefix("x86_Thread_features:"))
            .any(|features| features.split_whitespace().any(|name| name == "shstk"));
        let asked = std::env::var(TUNABLES).is_ok_and(|value| value == ASKED);
        println!("a shadow stack is active: {active}, glibc asked for one: {asked}");
        assert_eq!(refuses_rewritten_returns(), active);
        if asked {
            return;
        }
        let child = std::process::Command::new(std::env::current_exe().expect("this binary"))
            .args([
                "--exact",
                "shadow_stack::tests::the_answer_is_the_one_the_kernel_shows",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(TUNABLES, ASKED)
            .output()
            .expect("a child");
        let written = String::from_utf8_lossy(&child.stdout);
        println!("the child: {written}");
        assert!(child.status.success(), "{:?}: {written}", child.status);
        assert!(written.contains("1 passed"), "the child ran: {written}");
    }
}
