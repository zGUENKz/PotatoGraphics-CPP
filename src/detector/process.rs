//! Process name matching and a snapshot of already-running targets.

/// True when `path` (a full DOS or NT device path, or a bare name) has the
/// file name `target`, ignoring ASCII case.
pub fn image_matches(path: &str, target: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    !target.is_empty() && name.eq_ignore_ascii_case(target)
}

/// PIDs of running processes named `target`.
///
/// Uses a Toolhelp snapshot, which opens no handle to any listed process.
#[cfg(windows)]
pub fn running_pids(target: &str) -> Result<Vec<u32>, super::errors::DetectorError> {
    use std::ffi::c_void;

    #[repr(C)]
    struct ProcessEntry32W {
        size: u32,
        usage: u32,
        process_id: u32,
        default_heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_process_id: u32,
        base_priority: i32,
        flags: u32,
        exe_file: [u16; 260],
    }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<ProcessEntry32W>() == 568);

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    // SAFETY: the entry is zero-initialised, sized as the API requires, and the
    // snapshot handle is checked and closed exactly once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(0x2 /* TH32CS_SNAPPROCESS */, 0);
        if snapshot as isize == -1 {
            return Err(super::errors::DetectorError::from_status(
                "CreateToolhelp32Snapshot",
                GetLastError(),
            ));
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = Vec::new();
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let len = entry.exe_file.iter().position(|&c| c == 0).unwrap_or(260);
            if image_matches(&String::from_utf16_lossy(&entry.exe_file[..len]), target) {
                found.push(entry.process_id);
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        Ok(found)
    }
}
