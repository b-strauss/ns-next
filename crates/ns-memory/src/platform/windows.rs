//! `VirtualAlloc` reserves and commits, `VirtualFree` decommits and releases,
//! `VirtualProtect` protects -- Strongtalk's `ReservedSpace`/`VirtualSpace`
//! shape (prior-art/strongtalk/vm/runtime/os_nt.cpp:403-414). Windows accounts
//! every commit, so a commit the system cannot back fails here as a value.
//!
//! The code zone is two address ranges reserved as placeholders, into both
//! of which each chunk's pagefile-backed section is mapped, one view
//! executable and one writable, so no page is ever writable and executable
//! at once (docs/design/execution.md, "Executable memory"), and a chunk
//! given back takes its commit charge with it (`CodeMapping`).

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PROC_NOT_FOUND, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MEM_ADDRESS_REQUIREMENTS, MEM_COMMIT, MEM_DECOMMIT, MEM_EXTENDED_PARAMETER,
    MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE, MEM_REPLACE_PLACEHOLDER, MEM_RESERVE,
    MEM_RESERVE_PLACEHOLDER, MEMORY_MAPPED_VIEW_ADDRESS, MemExtendedParameterAddressRequirements,
    PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_NOACCESS, PAGE_PROTECTION_FLAGS,
    PAGE_READWRITE, SEC_RESERVE, UNMAP_VIEW_OF_FILE_FLAGS, VIRTUAL_ALLOCATION_TYPE, VirtualAlloc,
    VirtualFree, VirtualProtect,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThreadStackLimits, SetThreadStackGuarantee,
};
use windows_sys::core::BOOL;

use crate::Protection;

fn system_info() -> SYSTEM_INFO {
    // SAFETY: `SYSTEM_INFO` is plain data, for which all-zero is a valid value.
    let mut information: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: `GetSystemInfo` writes the structure it is given and nothing else.
    unsafe { GetSystemInfo(&mut information) };
    information
}

/// Read once: a constant of the process, which every full collection asks
/// for several times (each reservation's shrink), a system call each time.
pub(crate) fn page_size() -> usize {
    static PAGE_SIZE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *PAGE_SIZE.get_or_init(|| system_info().dwPageSize as usize)
}

/// A reservation's base and size are multiples of this, 64 KiB on every
/// current Windows, larger than a page. Read once, as the page size is.
pub(crate) fn reservation_granularity() -> usize {
    static GRANULARITY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *GRANULARITY.get_or_init(|| system_info().dwAllocationGranularity as usize)
}

fn last_error() -> i32 {
    // SAFETY: `GetLastError` reads the calling thread's last-error value.
    unsafe { GetLastError() as i32 }
}

/// # Safety
/// None beyond the call itself; the answer is a fresh reservation no one else holds.
pub(crate) unsafe fn reserve(bytes: usize) -> Result<NonNull<u8>, i32> {
    // SAFETY: reserving with a null address asks the system to pick one; it
    // touches no memory the program owns.
    let address = unsafe { VirtualAlloc(std::ptr::null(), bytes, MEM_RESERVE, PAGE_NOACCESS) };
    NonNull::new(address.cast::<u8>()).ok_or_else(last_error)
}

/// # Safety
/// `address..address + bytes` lies inside one reservation this crate made and
/// is page-aligned.
pub(crate) unsafe fn commit(address: *mut u8, bytes: usize) -> Result<(), i32> {
    // SAFETY: the caller guarantees the range is inside our reservation;
    // committing already-committed pages keeps their contents.
    let answer =
        unsafe { VirtualAlloc(address.cast::<c_void>(), bytes, MEM_COMMIT, PAGE_READWRITE) };
    if answer.is_null() {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// # Safety
/// As for `commit`, and no reference into the range is alive.
pub(crate) unsafe fn decommit(address: *mut u8, bytes: usize) -> Result<(), i32> {
    // SAFETY: the caller guarantees the range is ours and unborrowed.
    if unsafe { VirtualFree(address.cast::<c_void>(), bytes, MEM_DECOMMIT) } == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// # Safety
/// As for `decommit`, and the range is committed.
pub(crate) unsafe fn protect(
    address: *mut u8,
    bytes: usize,
    protection: Protection,
) -> Result<(), i32> {
    let flags = match protection {
        Protection::NoAccess => PAGE_NOACCESS,
        Protection::ReadWrite => PAGE_READWRITE,
    };
    let mut previous: PAGE_PROTECTION_FLAGS = 0;
    // SAFETY: the caller guarantees the range is ours, committed and unborrowed.
    if unsafe { VirtualProtect(address.cast::<c_void>(), bytes, flags, &mut previous) } == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// # Safety
/// `address` is the base of a reservation this crate made, and nothing refers into it.
pub(crate) unsafe fn release(address: *mut u8, _bytes: usize) {
    // SAFETY: the caller guarantees this is our reservation's base and that it
    // is no longer used; `MEM_RELEASE` requires a size of zero.
    let answer = unsafe { VirtualFree(address.cast::<c_void>(), 0, MEM_RELEASE) };
    debug_assert!(
        answer != 0,
        "VirtualFree(MEM_RELEASE) failed: {}",
        last_error()
    );
}

/// Windows delivers no signals; what it writes below the stack pointer at a
/// fault is a small constant, which it does not publish.
pub(crate) fn signal_frame_bytes() -> usize {
    0
}

/// The lowest address of the running thread's stack a frame may use: the
/// stack's reserved lower limit (`GetCurrentThreadStackLimits`) raised by
/// what the system keeps below the last usable page -- the guard page,
/// the page under it, which is never committed, and the guarantee the
/// thread keeps for its stack-overflow handler (`SetThreadStackGuarantee`
/// asked with 0, which answers the guarantee and changes nothing).
pub(crate) fn thread_stack_lowest_usable_address() -> Option<usize> {
    let mut lowest = 0usize;
    let mut highest = 0usize;
    // SAFETY: `GetCurrentThreadStackLimits` writes the two words it is
    // given and nothing else.
    unsafe { GetCurrentThreadStackLimits(&mut lowest, &mut highest) };
    if lowest == 0 || highest <= lowest {
        return None;
    }
    let mut guarantee = 0u32;
    // An unknown guarantee is an unknown bound: no answer, which runs
    // interpreted, rather than one that may promise the guarantee's pages.
    // SAFETY: with a value of 0 the call writes the current guarantee into
    // the word it is given and changes nothing.
    if unsafe { SetThreadStackGuarantee(&mut guarantee) } == 0 {
        return None;
    }
    lowest
        .checked_add(2 * page_size())
        .and_then(|address| address.checked_add(guarantee as usize))
}

/// The protection of the code zone's executable view. It never includes
/// write, which is what keeps a stray store from rewriting code that runs.
const EXECUTABLE_VIEW_PROTECTION: PAGE_PROTECTION_FLAGS = PAGE_EXECUTE_READ;

/// The code zone is committed and given back in chunks of this many bytes,
/// each a pagefile-backed section of its own mapped into both views. A
/// section's committed pages stay charged until the section goes, so the
/// chunk is the unit in which the zone gives its commit charge back. ZGC
/// maps its heap the same way, in granules of 2 MiB
/// (`prior-art/jdk/src/hotspot/os/windows/gc/z/zMapper_windows.cpp`); the
/// zone's 16 MiB by default and its stubs at the base, a few KiB, take a
/// finer unit, and a chunk is still sixteen times the reservation
/// granularity, so a zone of the default size makes sixteen sections.
pub(crate) const CODE_CHUNK_BYTES: usize = 1 << 20;

/// A code zone's size is a multiple of this: whole chunks.
pub(crate) fn code_reservation_granularity() -> usize {
    CODE_CHUNK_BYTES
}

/// What the code zone commits and gives back at a time: a chunk.
pub(crate) fn code_commit_granularity() -> usize {
    CODE_CHUNK_BYTES
}

/// Each view of a code zone is one mapping per chunk.
pub(crate) fn code_mapping_granularity() -> Option<usize> {
    Some(CODE_CHUNK_BYTES)
}

use crate::code_zone::PLACEHOLDER_REQUIREMENT;

type VirtualAlloc2Function = unsafe extern "system" fn(
    HANDLE,
    *const c_void,
    usize,
    VIRTUAL_ALLOCATION_TYPE,
    u32,
    *mut MEM_EXTENDED_PARAMETER,
    u32,
) -> *mut c_void;
type MapViewOfFile3Function = unsafe extern "system" fn(
    HANDLE,
    HANDLE,
    *const c_void,
    u64,
    usize,
    VIRTUAL_ALLOCATION_TYPE,
    u32,
    *mut MEM_EXTENDED_PARAMETER,
    u32,
) -> MEMORY_MAPPED_VIEW_ADDRESS;
type UnmapViewOfFile2Function =
    unsafe extern "system" fn(HANDLE, MEMORY_MAPPED_VIEW_ADDRESS, UNMAP_VIEW_OF_FILE_FLAGS) -> BOOL;

/// The three calls placeholders take, which `KernelBase.dll` exports from
/// Windows 10 version 1803 on. Resolved at run time, as HotSpot resolves
/// them (`prior-art/jdk/src/hotspot/os/windows/gc/z/zSyscall_windows.cpp:74-81`),
/// so that a system without them refuses the zone when it is made, with
/// the requirement named, rather than the process at its start.
#[derive(Clone, Copy)]
struct PlaceholderCalls {
    virtual_alloc2: VirtualAlloc2Function,
    map_view_of_file3: MapViewOfFile3Function,
    unmap_view_of_file2: UnmapViewOfFile2Function,
}

/// The calls, looked up once per process.
fn placeholder_calls() -> Option<PlaceholderCalls> {
    static CALLS: OnceLock<Option<PlaceholderCalls>> = OnceLock::new();
    *CALLS.get_or_init(|| {
        let name: Vec<u16> = "KernelBase.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the name is a terminated UTF-16 string; `KernelBase.dll`
        // is loaded into every Win32 process, and the handle is not freed.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if module.is_null() {
            return None;
        }
        // SAFETY: each name is a terminated C string, the module is live.
        let (virtual_alloc2, map_view_of_file3, unmap_view_of_file2) = unsafe {
            (
                GetProcAddress(module, c"VirtualAlloc2".as_ptr().cast())?,
                GetProcAddress(module, c"MapViewOfFile3".as_ptr().cast())?,
                GetProcAddress(module, c"UnmapViewOfFile2".as_ptr().cast())?,
            )
        };
        // SAFETY: each address is the export of that name, whose signature
        // the Windows SDK declares as the function type it is cast to
        // (`windows-sys`'s own declarations of the three); a function
        // pointer of one ABI cast to another of the same ABI.
        Some(unsafe {
            PlaceholderCalls {
                virtual_alloc2: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    VirtualAlloc2Function,
                >(virtual_alloc2),
                map_view_of_file3: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    MapViewOfFile3Function,
                >(map_view_of_file3),
                unmap_view_of_file2: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    UnmapViewOfFile2Function,
                >(unmap_view_of_file2),
            }
        })
    })
}

/// Whether this system can make a code zone: `Err` names what it lacks.
pub(crate) fn code_zone_support() -> Result<(), &'static str> {
    placeholder_calls()
        .map(|_| ())
        .ok_or(PLACEHOLDER_REQUIREMENT)
}

/// Any committed page of the executable view's first `committed` bytes is
/// writable, as the system reports its protection now (`VirtualQuery`), so
/// that a commit which left the view writable is caught, not only a
/// mapping asked for with write.
#[cfg(test)]
pub(crate) fn executable_view_is_writable(mapping: &CodeMapping, committed: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_WRITECOPY, PAGE_WRITECOPY, VirtualQuery,
    };
    let writable_protections = [
        PAGE_READWRITE,
        PAGE_WRITECOPY,
        PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY,
    ];
    // The modifier bits (guard, no-cache, write-combine) sit above the base
    // protection's byte.
    let base_protection_mask: PAGE_PROTECTION_FLAGS = 0xFF;
    let mut offset = 0;
    while offset < committed {
        let address = mapping.executable.as_ptr().wrapping_add(offset);
        // SAFETY: `MEMORY_BASIC_INFORMATION` is plain data, for which all-zero
        // is a valid value.
        let mut information: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: querying an address inside our own view reads nothing the
        // program owns and writes only the structure it is given.
        let written = unsafe {
            VirtualQuery(
                address.cast::<c_void>(),
                &mut information,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        assert!(written != 0, "VirtualQuery failed: {}", last_error());
        if information.State == MEM_COMMIT
            && writable_protections.contains(&(information.Protect & base_protection_mask))
        {
            return true;
        }
        let region_end = information.BaseAddress as usize + information.RegionSize;
        offset = region_end - mapping.executable.as_ptr() as usize;
    }
    false
}

/// Whether the address space at `address` is free: neither reserved nor
/// committed, as the system reports it now (`VirtualQuery`).
#[cfg(test)]
pub(crate) fn is_free(address: *const u8) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_FREE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: `MEMORY_BASIC_INFORMATION` is plain data, for which all-zero
    // is a valid value.
    let mut information: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query reads nothing the program owns and writes only the
    // structure it is given.
    let written = unsafe {
        VirtualQuery(
            address.cast::<c_void>(),
            &mut information,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    assert!(written != 0, "VirtualQuery failed: {}", last_error());
    information.State == MEM_FREE
}

/// The two views of one code zone: two address ranges of the zone's size,
/// each reserved as placeholders, one per chunk (`CODE_CHUNK_BYTES`), and
/// the sections of the chunks committed so far, each mapped into both at
/// the same offset -- read and execute in one, read and write in the
/// other -- in place of its placeholders. ZGC's shape
/// (`zMapper_windows.cpp:62-75`, `:258-310`), and HotSpot's
/// placeholders (`prior-art/jdk/src/hotspot/os/windows/os_windows.cpp:3594-3639`).
pub(crate) struct CodeMapping {
    pub(crate) executable: NonNull<u8>,
    pub(crate) writable: NonNull<u8>,
    calls: PlaceholderCalls,
    /// The sizes of the cage's regions the two views lie in, executable
    /// first, when they lie in a cage: unmapping coalesces each region's
    /// placeholders back into one rather than releasing them.
    caged: Option<[usize; 2]>,
    /// The section of each chunk, by chunk, null for one not mapped: the
    /// chunk's two views keep it alive, and the handle is closed when they
    /// are unmapped, which frees its pages and their commit charge.
    sections: RefCell<Vec<HANDLE>>,
}

impl CodeMapping {
    /// The executable and the writable address of chunk `chunk`.
    pub(crate) fn chunk_addresses(&self, chunk: usize) -> (*mut u8, *mut u8) {
        let offset = chunk * CODE_CHUNK_BYTES;
        (
            self.executable.as_ptr().wrapping_add(offset),
            self.writable.as_ptr().wrapping_add(offset),
        )
    }

    /// How many chunks' sections are open. For tests.
    #[cfg(all(test, target_arch = "x86_64"))]
    pub(crate) fn open_sections(&self) -> usize {
        self.sections
            .borrow()
            .iter()
            .filter(|section| !section.is_null())
            .count()
    }
}

/// Reserves `bytes` of address space as one placeholder, split into one
/// placeholder per chunk, so that each chunk's view replaces exactly one.
///
/// # Safety
/// `bytes` is a positive multiple of `CODE_CHUNK_BYTES`.
unsafe fn reserve_placeholders(calls: PlaceholderCalls, bytes: usize) -> Result<NonNull<u8>, i32> {
    // SAFETY: reserving a placeholder with a null address asks the system to
    // pick one; it touches no memory the program owns.
    let base = unsafe {
        (calls.virtual_alloc2)(
            GetCurrentProcess(),
            std::ptr::null(),
            bytes,
            MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
            PAGE_NOACCESS,
            std::ptr::null_mut(),
            0,
        )
    };
    let base = NonNull::new(base.cast::<u8>()).ok_or_else(last_error)?;
    // Each split takes the next chunk off the front of the placeholder that
    // is left; the last chunk is what remains (`zMapper_windows.cpp:258-268`).
    for chunk in 0..bytes / CODE_CHUNK_BYTES - 1 {
        // SAFETY: the range lies at the front of the placeholder just
        // reserved, which nothing maps; splitting changes only placeholders.
        let split = unsafe {
            VirtualFree(
                base.as_ptr()
                    .wrapping_add(chunk * CODE_CHUNK_BYTES)
                    .cast::<c_void>(),
                CODE_CHUNK_BYTES,
                MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
            )
        };
        if split == 0 {
            let code = last_error();
            // SAFETY: the placeholders are ours and nothing maps them.
            unsafe { release_placeholders(base, bytes) };
            return Err(code);
        }
    }
    Ok(base)
}

/// Releases the placeholders of `bytes` from `base`, one per chunk.
///
/// # Safety
/// `base` is a range `reserve_placeholders` made, `bytes` long, whose
/// chunks are all placeholders again: no view is mapped into it.
unsafe fn release_placeholders(base: NonNull<u8>, bytes: usize) {
    for chunk in 0..bytes / CODE_CHUNK_BYTES {
        // SAFETY: the caller guarantees each chunk is a placeholder of ours
        // that nothing maps; a placeholder never split off is released by
        // the first call and the later ones fail harmlessly.
        unsafe {
            VirtualFree(
                base.as_ptr()
                    .wrapping_add(chunk * CODE_CHUNK_BYTES)
                    .cast::<c_void>(),
                0,
                MEM_RELEASE,
            )
        };
    }
}

/// # Safety
/// None beyond the call itself; the answer is two fresh ranges no one else
/// holds. `bytes` is a positive multiple of `CODE_CHUNK_BYTES`.
pub(crate) unsafe fn map_code(bytes: usize) -> Result<CodeMapping, i32> {
    // `code_zone_support` refused the zone before this is called.
    let calls = placeholder_calls().ok_or(ERROR_PROC_NOT_FOUND as i32)?;
    // SAFETY: `bytes` is a positive multiple of a chunk, as the caller
    // guarantees.
    let executable = unsafe { reserve_placeholders(calls, bytes) }?;
    // SAFETY: as above.
    let writable = match unsafe { reserve_placeholders(calls, bytes) } {
        Ok(writable) => writable,
        Err(code) => {
            // SAFETY: the executable range was reserved just above and
            // nothing maps it.
            unsafe { release_placeholders(executable, bytes) };
            return Err(code);
        }
    };
    Ok(CodeMapping {
        executable,
        writable,
        calls,
        caged: None,
        sections: RefCell::new(vec![std::ptr::null_mut(); bytes / CODE_CHUNK_BYTES]),
    })
}

/// Whether a code zone's two views may lie in a cage: on Windows, always.
pub(crate) const CODE_ZONE_IN_CAGE: bool = true;

/// `map_code`, the two views placed at the starts of two of a cage's
/// regions, each one placeholder of its capacity: the front `bytes` of
/// each split into one placeholder per chunk, the rest left one.
///
/// # Safety
/// Both regions lie inside one cage this crate reserved, are claimed by
/// the caller alone and are each one placeholder of its capacity;
/// `bytes` is a positive multiple of `CODE_CHUNK_BYTES` within both.
pub(crate) unsafe fn map_code_in_cage(
    executable: *mut u8,
    executable_capacity: usize,
    writable: *mut u8,
    writable_capacity: usize,
    bytes: usize,
) -> Result<CodeMapping, i32> {
    let calls = placeholder_calls().ok_or(ERROR_PROC_NOT_FOUND as i32)?;
    let executable = NonNull::new(executable).ok_or(0)?;
    let writable = NonNull::new(writable).ok_or(0)?;
    // SAFETY: as the caller guarantees.
    unsafe { split_into_chunks(executable, executable_capacity, bytes) }?;
    // SAFETY: as the caller guarantees.
    if let Err(code) = unsafe { split_into_chunks(writable, writable_capacity, bytes) } {
        // SAFETY: the executable region's placeholders were split just
        // above and nothing maps them. A coalesce refused too leaves the
        // chunks apart, which the next claim's split refuses and the
        // cage's release frees (`release_cage`).
        let _ = unsafe { coalesce_placeholders(executable, executable_capacity) };
        return Err(code);
    }
    Ok(CodeMapping {
        executable,
        writable,
        calls,
        caged: Some([executable_capacity, writable_capacity]),
        sections: RefCell::new(vec![std::ptr::null_mut(); bytes / CODE_CHUNK_BYTES]),
    })
}

/// Splits the front `bytes` of the placeholder of `capacity` at `base`
/// into one placeholder per chunk, front first, as `reserve_placeholders`
/// does; when `bytes` is less than `capacity`, the rest stays one.
/// Coalesces what it split back into one on a refusal.
///
/// # Safety
/// `base` starts a placeholder of ours `capacity` long that nothing maps,
/// and `bytes` is a positive multiple of `CODE_CHUNK_BYTES` within it.
unsafe fn split_into_chunks(base: NonNull<u8>, capacity: usize, bytes: usize) -> Result<(), i32> {
    let splits = bytes / CODE_CHUNK_BYTES - usize::from(bytes == capacity);
    for chunk in 0..splits {
        // SAFETY: the chunk lies at the front of what is left of the
        // placeholder, which nothing maps; splitting changes only placeholders.
        let split = unsafe {
            VirtualFree(
                base.as_ptr()
                    .wrapping_add(chunk * CODE_CHUNK_BYTES)
                    .cast::<c_void>(),
                CODE_CHUNK_BYTES,
                MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
            )
        };
        if split == 0 {
            let code = last_error();
            if chunk > 0 {
                // SAFETY: the chunks split before this one and the rest
                // are adjacent placeholders of ours that nothing maps. A
                // coalesce refused too leaves them apart, as in
                // `map_code_in_cage`.
                let _ = unsafe { coalesce_placeholders(base, capacity) };
            }
            return Err(code);
        }
    }
    Ok(())
}

/// `MEM_COALESCE_PLACEHOLDERS`, which `windows-sys` does not declare: with
/// `MEM_RELEASE`, `VirtualFree` merges the adjacent placeholders that make
/// up exactly the range it is given into one
/// (<https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualfree>).
const MEM_COALESCE_PLACEHOLDERS: u32 = 0x1;

/// Merges the placeholders that make up the `capacity` bytes at `base`
/// back into one. A range of one chunk is one placeholder already and is
/// left as it is. An error leaves the placeholders apart, which only the
/// cage's release frees (`release_cage`).
///
/// # Safety
/// The range is exactly a run of two or more adjacent placeholders of
/// ours that nothing maps, or one chunk.
unsafe fn coalesce_placeholders(base: NonNull<u8>, capacity: usize) -> Result<(), i32> {
    if capacity <= CODE_CHUNK_BYTES {
        return Ok(());
    }
    // SAFETY: as the caller guarantees.
    let answer = unsafe {
        VirtualFree(
            base.as_ptr().cast::<c_void>(),
            capacity,
            MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS,
        )
    };
    if answer == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// Reserves a cage of `size` bytes aligned to `size` as one placeholder,
/// the alignment asked of `VirtualAlloc2` as HotSpot asks it
/// (`prior-art/jdk/src/hotspot/os/windows/os_windows.cpp:3451-3483`).
///
/// # Safety
/// None beyond the call itself; `size` is a power of two, a multiple of
/// the allocation granularity.
pub(crate) unsafe fn reserve_cage(size: usize) -> Result<NonNull<u8>, i32> {
    let calls = placeholder_calls().ok_or(ERROR_PROC_NOT_FOUND as i32)?;
    let mut requirements = MEM_ADDRESS_REQUIREMENTS {
        LowestStartingAddress: std::ptr::null_mut(),
        HighestEndingAddress: std::ptr::null_mut(),
        Alignment: size,
    };
    let mut parameter = MEM_EXTENDED_PARAMETER::default();
    // The parameter's type lies in the low bits of its bit field.
    parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
    parameter.Anonymous2.Pointer = (&raw mut requirements).cast::<c_void>();
    // SAFETY: reserving a placeholder with a null address asks the system to
    // pick one; the one parameter points at requirements that live across
    // the call; it touches no memory the program owns.
    let base = unsafe {
        (calls.virtual_alloc2)(
            GetCurrentProcess(),
            std::ptr::null(),
            size,
            MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
            PAGE_NOACCESS,
            &mut parameter,
            1,
        )
    };
    NonNull::new(base.cast::<u8>()).ok_or_else(last_error)
}

/// The end of the address space a process may reserve in: one past the
/// highest application address the system reports. Read once: a constant
/// of the process, which every cage asks for.
pub(crate) fn user_address_space_end() -> Option<usize> {
    static END: OnceLock<Option<usize>> = OnceLock::new();
    *END.get_or_init(|| {
        system_info()
            .lpMaximumApplicationAddress
            .addr()
            .checked_add(1)
    })
}

/// Reserves a cage of `size` bytes as one placeholder exactly at
/// `address`, refused where anything lies in the range.
///
/// # Safety
/// None beyond the call itself; `address` and `size` are multiples of the
/// allocation granularity.
pub(crate) unsafe fn reserve_cage_at(address: usize, size: usize) -> Result<NonNull<u8>, i32> {
    let calls = placeholder_calls().ok_or(ERROR_PROC_NOT_FOUND as i32)?;
    let requested = std::ptr::without_provenance::<c_void>(address);
    // SAFETY: reserving a placeholder at a requested address either takes
    // free address space there or is refused; it touches no memory the
    // program owns.
    let base = unsafe {
        (calls.virtual_alloc2)(
            GetCurrentProcess(),
            requested,
            size,
            MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
            PAGE_NOACCESS,
            std::ptr::null_mut(),
            0,
        )
    };
    let base = NonNull::new(base.cast::<u8>()).ok_or_else(last_error)?;
    if base.as_ptr().addr() == address {
        Ok(base)
    } else {
        // SAFETY: the placeholder was reserved just above and nothing refers
        // into it.
        unsafe { VirtualFree(base.as_ptr().cast::<c_void>(), 0, MEM_RELEASE) };
        Err(0)
    }
}

/// Splits the cage's placeholder into one per piece, front first, so that
/// each region can be claimed and each gap released on its own. On a
/// refusal it releases the whole cage itself: each piece split off, then
/// the one placeholder left, and no address past it, which another thread
/// may have been given meanwhile.
///
/// # Safety
/// `base` is a cage `reserve_cage` or `reserve_cage_at` made, `size`
/// long, still one placeholder, and `pieces` cover it in ascending order.
pub(crate) unsafe fn divide_cage(
    base: NonNull<u8>,
    size: usize,
    pieces: &[std::ops::Range<usize>],
) -> Result<(), i32> {
    for (index, piece) in pieces[..pieces.len().saturating_sub(1)].iter().enumerate() {
        // SAFETY: the piece lies at the front of what is left of the
        // cage's placeholder, which nothing maps.
        let split = unsafe {
            VirtualFree(
                base.as_ptr().wrapping_add(piece.start).cast::<c_void>(),
                piece.len(),
                MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
            )
        };
        if split == 0 {
            let code = last_error();
            // SAFETY: the pieces before `index` are placeholders of their
            // own, and the rest one placeholder starting at this piece;
            // nothing claims or maps any of them.
            unsafe { release_cage(base, size, &pieces[..=index]) };
            return Err(code);
        }
    }
    Ok(())
}

/// Releases every placeholder and region of the cage's `size` bytes: each
/// piece once divided, the words page among them (`Cage::words_page`), and
/// whatever a failed give-back left apart inside a piece -- a code zone's
/// chunk placeholders its coalesce did not merge, a region still reserved
/// -- so that none stays reserved for the process's life. Every
/// allocation is found before any is released: once one is, another
/// thread may reserve its range, which the walk must not meet.
///
/// # Safety
/// `base` is a cage `reserve_cage` or `reserve_cage_at` made, `size`
/// long, each of whose bytes lies in a placeholder or a region of it, and
/// nothing refers into any of them.
pub(crate) unsafe fn release_cage(
    base: NonNull<u8>,
    size: usize,
    _pieces: &[std::ops::Range<usize>],
) {
    use windows_sys::Win32::System::Memory::{MEM_FREE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let start = base.as_ptr().addr();
    let mut allocations = Vec::new();
    let mut address = start;
    while address < start + size {
        // SAFETY: `MEMORY_BASIC_INFORMATION` is plain data, for which
        // all-zero is a valid value.
        let mut information: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query reads nothing the program owns and writes only
        // the structure it is given.
        let written = unsafe {
            VirtualQuery(
                base.as_ptr().wrapping_add(address - start).cast::<c_void>(),
                &mut information,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if written == 0 || information.RegionSize == 0 {
            break;
        }
        let allocation = information.AllocationBase.addr();
        if information.State != MEM_FREE
            && allocation >= start
            && allocations.last() != Some(&allocation)
        {
            allocations.push(allocation);
        }
        address = information.BaseAddress.addr() + information.RegionSize;
    }
    for allocation in allocations {
        // SAFETY: as the caller guarantees: each is a placeholder or a
        // region of the cage, which nothing refers into.
        unsafe {
            VirtualFree(
                base.as_ptr()
                    .wrapping_add(allocation - start)
                    .cast::<c_void>(),
                0,
                MEM_RELEASE,
            )
        };
    }
}

/// Replaces a region's placeholder with an ordinary reservation, which
/// commits, decommits and protects as one `reserve` made does.
///
/// # Safety
/// The range is exactly one placeholder of a cage of ours, which nothing
/// maps or claims.
pub(crate) unsafe fn claim_region(address: *mut u8, bytes: usize) -> Result<(), i32> {
    let calls = placeholder_calls().ok_or(ERROR_PROC_NOT_FOUND as i32)?;
    // SAFETY: as the caller guarantees; the reservation replaces exactly
    // the placeholder.
    let answer = unsafe {
        (calls.virtual_alloc2)(
            GetCurrentProcess(),
            address.cast::<c_void>(),
            bytes,
            MEM_RESERVE | MEM_REPLACE_PLACEHOLDER,
            PAGE_NOACCESS,
            std::ptr::null_mut(),
            0,
        )
    };
    if answer.is_null() {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// Gives a region back to the cage: its pages decommitted, which frees
/// them and their commit charge, and the reservation turned back into the
/// placeholder it replaced. An error leaves the region a reservation,
/// which a claim cannot take, and the caller keeps it claimed; the cage's
/// release frees it (`release_cage`).
///
/// # Safety
/// The range is a region `claim_region` claimed, and nothing refers into it.
pub(crate) unsafe fn return_region(address: *mut u8, bytes: usize) -> Result<(), i32> {
    #[cfg(test)]
    if super::give_back_refused() {
        return Err(0);
    }
    // SAFETY: as the caller guarantees; decommitting pages never committed
    // changes nothing. Its failure needs no answer of its own: the release
    // below frees every page of the range, committed or not.
    let _ = unsafe { VirtualFree(address.cast::<c_void>(), bytes, MEM_DECOMMIT) };
    // SAFETY: as above; the reservation is one `claim_region` made from a
    // placeholder, which this makes it again.
    let returned = unsafe {
        VirtualFree(
            address.cast::<c_void>(),
            bytes,
            MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER,
        )
    };
    if returned == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// Maps chunk `chunk`: a fresh section, `SEC_RESERVE` as ZGC creates its
/// paging file mappings (`zMapper_windows.cpp:90-113`), mapped into both
/// views in place of their placeholders, then committed through the
/// writable view and protected read and execute in the executable one.
///
/// # Safety
/// `chunk` lies inside the mapping and is not mapped.
unsafe fn map_chunk(mapping: &CodeMapping, chunk: usize) -> Result<HANDLE, i32> {
    let (executable, writable) = mapping.chunk_addresses(chunk);
    let size = u32::try_from(CODE_CHUNK_BYTES).map_err(|_| 0)?;
    // SAFETY: a pagefile-backed, unnamed section touches no memory the
    // program owns; its maximum protection admits both views.
    let section = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            std::ptr::null(),
            PAGE_EXECUTE_READWRITE | SEC_RESERVE,
            0,
            size,
            std::ptr::null(),
        )
    };
    if section.is_null() {
        return Err(last_error());
    }
    let map = |address: *mut u8, protection: PAGE_PROTECTION_FLAGS| {
        // SAFETY: `address` is the start of one of our chunk placeholders,
        // a chunk long, which the view replaces; the section is live.
        let view = unsafe {
            (mapping.calls.map_view_of_file3)(
                section,
                GetCurrentProcess(),
                address.cast::<c_void>(),
                0,
                CODE_CHUNK_BYTES,
                MEM_REPLACE_PLACEHOLDER,
                protection,
                std::ptr::null_mut(),
                0,
            )
        };
        if view.Value.is_null() {
            Err(last_error())
        } else {
            Ok(())
        }
    };
    let mapped = map(executable, EXECUTABLE_VIEW_PROTECTION).and_then(|()| {
        map(writable, PAGE_READWRITE).inspect_err(|_| {
            // SAFETY: the executable view was mapped just above.
            unsafe { unmap_chunk_view(mapping, executable) };
        })
    });
    if let Err(code) = mapped {
        // SAFETY: the handle is the section just created; no view of it
        // is left.
        unsafe { CloseHandle(section) };
        return Err(code);
    }
    // SAFETY: both views map the chunk now, a chunk long each.
    match unsafe { commit_chunk(executable, writable) } {
        Ok(()) => Ok(section),
        Err(code) => {
            // SAFETY: both views were mapped above, the section is ours.
            unsafe { unmap_chunk(mapping, executable, writable, section) };
            Err(code)
        }
    }
}

/// Commits a mapped chunk's pages through the writable view, and protects
/// them read and execute in the executable one.
///
/// # Safety
/// Both addresses start a chunk mapped from the same section.
unsafe fn commit_chunk(executable: *mut u8, writable: *mut u8) -> Result<(), i32> {
    // SAFETY: the range is the writable view of one mapped chunk;
    // committing through one view commits the section's pages behind both.
    let answer = unsafe {
        VirtualAlloc(
            writable.cast::<c_void>(),
            CODE_CHUNK_BYTES,
            MEM_COMMIT,
            PAGE_READWRITE,
        )
    };
    if answer.is_null() {
        return Err(last_error());
    }
    let mut previous: PAGE_PROTECTION_FLAGS = 0;
    // SAFETY: the same pages, now committed, through the executable view;
    // the protection names read and execute only.
    let protected = unsafe {
        VirtualProtect(
            executable.cast::<c_void>(),
            CODE_CHUNK_BYTES,
            EXECUTABLE_VIEW_PROTECTION,
            &mut previous,
        )
    };
    if protected == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// Unmaps one view of a chunk, leaving its placeholder.
///
/// # Safety
/// `address` starts a view of a chunk of `mapping`, which nothing refers
/// into.
unsafe fn unmap_chunk_view(mapping: &CodeMapping, address: *mut u8) {
    // SAFETY: the caller guarantees the view is ours and unused.
    let answer = unsafe {
        (mapping.calls.unmap_view_of_file2)(
            GetCurrentProcess(),
            MEMORY_MAPPED_VIEW_ADDRESS {
                Value: address.cast::<c_void>(),
            },
            MEM_PRESERVE_PLACEHOLDER,
        )
    };
    debug_assert!(answer != 0, "UnmapViewOfFile2 failed: {}", last_error());
}

/// Unmaps both views of a chunk, leaving their placeholders, and closes
/// its section, which frees its pages and their commit charge.
///
/// # Safety
/// Both addresses start the views of one chunk of `mapping` mapped from
/// `section`, which nothing refers into.
unsafe fn unmap_chunk(
    mapping: &CodeMapping,
    executable: *mut u8,
    writable: *mut u8,
    section: HANDLE,
) {
    // SAFETY: the caller guarantees both views are ours and unused, and
    // the handle is their section's, which no other view keeps.
    unsafe {
        unmap_chunk_view(mapping, executable);
        unmap_chunk_view(mapping, writable);
        CloseHandle(section);
    }
}

/// Maps and commits every chunk of `offset..offset + bytes` not mapped
/// yet: a chunk is committed whole when it is mapped.
///
/// # Safety
/// `offset..offset + bytes` lies inside the mapping's zone and is
/// chunk-aligned, and no reference into it is alive.
pub(crate) unsafe fn commit_code(
    mapping: &CodeMapping,
    offset: usize,
    bytes: usize,
) -> Result<(), i32> {
    let mut sections = mapping.sections.borrow_mut();
    for chunk in offset / CODE_CHUNK_BYTES..(offset + bytes).div_ceil(CODE_CHUNK_BYTES) {
        if sections[chunk].is_null() {
            // SAFETY: the chunk lies inside the mapping, and is not mapped.
            sections[chunk] = unsafe { map_chunk(mapping, chunk) }?;
        }
    }
    Ok(())
}

/// Gives back every mapped chunk of `offset..offset + bytes`: both its
/// views unmapped back to placeholders and its section closed, so that
/// its pages and their commit charge go. Answers true: the system took
/// them back.
///
/// # Safety
/// `offset..offset + bytes` lies inside the mapping's zone and is
/// chunk-aligned, and no reference into it is alive.
pub(crate) unsafe fn decommit_code(
    mapping: &CodeMapping,
    offset: usize,
    bytes: usize,
) -> Result<bool, i32> {
    let mut sections = mapping.sections.borrow_mut();
    for chunk in offset / CODE_CHUNK_BYTES..(offset + bytes).div_ceil(CODE_CHUNK_BYTES) {
        let section = std::mem::replace(&mut sections[chunk], std::ptr::null_mut());
        if !section.is_null() {
            let (executable, writable) = mapping.chunk_addresses(chunk);
            // SAFETY: the chunk is mapped from `section`, and the caller
            // guarantees nothing refers into it.
            unsafe { unmap_chunk(mapping, executable, writable, section) };
        }
    }
    Ok(true)
}

/// Unmaps a zone's views: whether a caged zone's regions are each one
/// placeholder again, which only then may be claimed again.
///
/// # Safety
/// `mapping` is a live mapping this crate made, `bytes` long, and nothing
/// refers into it.
pub(crate) unsafe fn unmap_code(mapping: &CodeMapping, bytes: usize) -> bool {
    // SAFETY: the whole zone is ours and unused, as the caller guarantees.
    let _ = unsafe { decommit_code(mapping, 0, bytes) };
    match mapping.caged {
        None => {
            for base in [mapping.executable, mapping.writable] {
                // SAFETY: every chunk is a placeholder again, mapped by nothing.
                unsafe { release_placeholders(base, bytes) };
            }
            true
        }
        Some([executable_capacity, writable_capacity]) => {
            // A refused coalesce leaves the chunks apart, as the system's
            // refusal would.
            #[cfg(test)]
            if super::give_back_refused() {
                return false;
            }
            let mut returned = true;
            for (base, capacity) in [
                (mapping.executable, executable_capacity),
                (mapping.writable, writable_capacity),
            ] {
                // SAFETY: every chunk is a placeholder again, mapped by
                // nothing, and with the rest of the region they make it up.
                returned &= unsafe { coalesce_placeholders(base, capacity) }.is_ok();
            }
            returned
        }
    }
}

/// Nothing: the two views are separate addresses, so no thread switches
/// between writing and executing.
pub(crate) fn begin_code_write() {}

/// As `begin_code_write`.
pub(crate) fn end_code_write() {}

/// Makes code just written through the writable view visible to the
/// instruction fetch at `address`, its executable address. x64 keeps its
/// instruction cache coherent with stores, so there it does nothing.
///
/// # Safety
/// `address..address + bytes` lies inside a live executable view.
#[cfg(target_arch = "aarch64")]
pub(crate) unsafe fn flush_instruction_cache(address: *const u8, bytes: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the caller guarantees the range is mapped; flushing reads
    // nothing and writes nothing the program owns.
    let answer =
        unsafe { FlushInstructionCache(GetCurrentProcess(), address.cast::<c_void>(), bytes) };
    debug_assert!(
        answer != 0,
        "FlushInstructionCache failed: {}",
        last_error()
    );
}

/// As above: x64 needs no flush.
///
/// # Safety
/// None.
#[cfg(not(target_arch = "aarch64"))]
pub(crate) unsafe fn flush_instruction_cache(_address: *const u8, _bytes: usize) {}

/// What Windows and the processor say of this process's shadow stack
/// (https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-process_mitigation_user_shadow_stack_policy).
#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShadowStack {
    /// The policy asks for it.
    pub enabled: bool,
    /// The processor does it: a policy may ask in vain.
    pub in_force: bool,
    /// Every mismatch is fatal, not only one in code marked compatible.
    pub strict: bool,
    /// Only another process may mark this one's code compatible or name
    /// addresses in it.
    pub set_from_outside_only: bool,
}

/// This process's shadow stack; `None` on a Windows that knows no such
/// policy, before 10 version 2004, and so has none.
#[cfg(target_arch = "x86_64")]
pub fn shadow_stack() -> Option<ShadowStack> {
    use windows_sys::Win32::System::SystemServices::PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY;
    use windows_sys::Win32::System::Threading::{
        GetProcessMitigationPolicy, ProcessUserShadowStackPolicy,
    };
    /// `EnableUserShadowStack`, `EnableUserShadowStackStrictMode` and
    /// `CetDynamicApisOutOfProcOnly`, by their places among the bits.
    const ENABLED: u32 = 1 << 0;
    const STRICT_MODE: u32 = 1 << 4;
    const SET_FROM_OUTSIDE_ONLY: u32 = 1 << 8;
    // SAFETY: plain data, for which all-zero is a valid value.
    let mut policy: PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY = unsafe { std::mem::zeroed() };
    // SAFETY: the call writes the structure it is given, whose size it is
    // told.
    let answered = unsafe {
        GetProcessMitigationPolicy(
            GetCurrentProcess(),
            ProcessUserShadowStackPolicy,
            std::ptr::from_mut(&mut policy).cast::<c_void>(),
            size_of::<PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY>(),
        )
    };
    if answered == 0 {
        return None;
    }
    // SAFETY: every bit pattern is a valid `Flags`.
    let flags = unsafe { policy.Anonymous.Flags };
    let mut pointer = 0u64;
    // SAFETY: `rdsspq rax` reads the shadow stack's pointer and does
    // nothing, `rax` staying 0, where none is in force (Intel SDM volume
    // 2B, "RDSSPD/RDSSPQ -- Read Shadow Stack Pointer").
    unsafe {
        std::arch::asm!(
            "rdsspq rax",
            inout("rax") pointer,
            options(nomem, nostack, preserves_flags)
        );
    }
    Some(ShadowStack {
        enabled: flags & ENABLED != 0,
        in_force: pointer != 0,
        strict: flags & STRICT_MODE != 0,
        set_from_outside_only: flags & SET_FROM_OUTSIDE_ONLY != 0,
    })
}

/// Whether the shadow stack is in force in its strict mode, in which every
/// return that does not match it ends the process; in the default mode one
/// does so only in code marked compatible, which machine code is not.
///
/// The strict mode counts where it is only audited, too
/// (`AuditUserShadowStack`), though a mismatch is then not fatal: Windows
/// writes an event into its log for each, machine code would make one at
/// every frame it leaves otherwise than by its return, and who audits the
/// mode wants to see the program as it runs under it.
#[cfg(target_arch = "x86_64")]
pub(crate) fn shadow_stack_refuses_rewritten_returns() -> bool {
    shadow_stack().is_some_and(|stack| stack.in_force && stack.strict)
}

/// Windows has no JIT and no shadow stack of a process on another
/// processor.
#[cfg(not(target_arch = "x86_64"))]
pub(crate) fn shadow_stack_refuses_rewritten_returns() -> bool {
    false
}
