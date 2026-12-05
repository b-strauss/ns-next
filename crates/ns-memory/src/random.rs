//! The operating system's cryptographic random source, for the debugger's
//! token and the cage's base (`Cage::reserve`), and nothing else: the
//! runtime's own generators are not secrets and never come through here.

use crate::reach;

/// The operating system refused to fill a buffer; `code` is its error number
/// (`NTSTATUS` on Windows, `errno` elsewhere).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomError {
    code: i32,
}

impl std::fmt::Display for RandomError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // An `NTSTATUS` is documented, and looked up, in hex; an `errno` in
        // decimal.
        if cfg!(windows) {
            write!(
                formatter,
                "the operating system's random source failed (NTSTATUS {:#010x})",
                self.code.cast_unsigned()
            )
        } else {
            write!(
                formatter,
                "the operating system's random source failed (error {})",
                self.code
            )
        }
    }
}

impl std::error::Error for RandomError {}

/// Fills `bytes` from the operating system's cryptographic random source.
/// Meant for the debugger's token only (the cage's base asks
/// `fill_random_without_waiting`); it either fills the whole buffer or
/// answers the system's error, never a partly filled buffer as success.
pub fn fill_random(bytes: &mut [u8]) -> Result<(), RandomError> {
    reach::record(reach::Reach::Platform);
    fill(bytes, Wait::UntilSeeded)
}

/// `fill_random`, refused rather than waiting where the source would wait
/// for its first seeding -- Linux before the kernel's generator is
/// initialized, early in a boot -- for the cage's base, which falls back
/// to the system's pick rather than hold up an interpreter's start.
/// Windows' and Apple's sources never wait.
pub(crate) fn fill_random_without_waiting(bytes: &mut [u8]) -> Result<(), RandomError> {
    reach::record(reach::Reach::Platform);
    fill(bytes, Wait::Never)
}

/// Whether a fill may wait for the source's first seeding.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wait {
    UntilSeeded,
    Never,
}

#[cfg(windows)]
fn fill(bytes: &mut [u8], _wait: Wait) -> Result<(), RandomError> {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    // The call takes a 32-bit length, so a larger buffer goes in pieces.
    for chunk in bytes.chunks_mut(u32::MAX as usize) {
        // SAFETY: `chunk` is a live, writable range of exactly the length
        // passed; a null algorithm handle with the system-preferred flag is
        // the documented form, which opens no provider.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                chunk.as_mut_ptr(),
                u32::try_from(chunk.len()).expect("a chunk fits the call's length"),
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        // NTSTATUS success is zero; every failure has the sign bit set.
        if status != 0 {
            return Err(RandomError { code: status });
        }
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn fill(bytes: &mut [u8], wait: Wait) -> Result<(), RandomError> {
    // Without waiting, a source not yet seeded answers `EAGAIN`.
    let flags = if wait == Wait::UntilSeeded {
        0
    } else {
        libc::GRND_NONBLOCK
    };
    let mut filled = 0;
    while filled < bytes.len() {
        let rest = &mut bytes[filled..];
        // SAFETY: `rest` is a live, writable range of exactly the length
        // passed, and the flags ask for the urandom source, waiting for its
        // first seeding or not.
        let count = unsafe { libc::getrandom(rest.as_mut_ptr().cast(), rest.len(), flags) };
        if count < 0 {
            let code = std::io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or_default();
            // A signal interrupted the call before it read anything.
            if code == libc::EINTR {
                continue;
            }
            return Err(RandomError { code });
        }
        // A large request may be answered short; the loop asks for the rest.
        filled += count.cast_unsigned();
    }
    Ok(())
}

/// `getentropy`, which on Apple's systems never waits: the generator is
/// seeded before any process runs.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn fill(bytes: &mut [u8], _wait: Wait) -> Result<(), RandomError> {
    /// `getentropy` refuses a request over 256 bytes.
    const LARGEST_REQUEST: usize = 256;
    for chunk in bytes.chunks_mut(LARGEST_REQUEST) {
        // SAFETY: `chunk` is a live, writable range of exactly the length
        // passed, which is within the call's 256-byte limit.
        let status = unsafe { libc::getentropy(chunk.as_mut_ptr().cast(), chunk.len()) };
        if status != 0 {
            let code = std::io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or_default();
            return Err(RandomError { code });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{RandomError, fill_random};

    #[test]
    fn fill_random_fills_a_large_buffer() {
        let mut bytes = [0u8; 1000];
        fill_random(&mut bytes).expect("the operating system answers");
        assert!(bytes.iter().any(|byte| *byte != 0));
    }

    #[test]
    fn an_empty_buffer_is_filled() {
        assert!(fill_random(&mut []).is_ok());
    }

    #[test]
    fn an_ntstatus_is_shown_in_hex() {
        let error = RandomError {
            code: 0xC000_000D_u32.cast_signed(),
        };
        let text = error.to_string();
        if cfg!(windows) {
            assert!(text.ends_with("(NTSTATUS 0xc000000d)"), "{text}");
        } else {
            assert!(text.ends_with(&format!("(error {})", error.code)), "{text}");
        }
    }

    #[test]
    fn two_fills_differ() {
        let mut first = [0u8; 16];
        let mut second = [0u8; 16];
        fill_random(&mut first).expect("the operating system answers");
        fill_random(&mut second).expect("the operating system answers");
        assert_ne!(first, second);
    }
}
