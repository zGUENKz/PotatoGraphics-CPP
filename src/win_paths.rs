#[cfg(windows)]
mod windows {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }

    fn validate_file_name(file_name: &str) -> Result<(), String> {
        if file_name.is_empty()
            || file_name == "."
            || file_name == ".."
            || file_name.chars().any(|ch| matches!(ch, '\\' | '/' | ':' | '\0'))
        {
            return Err("A System32 file name must be a plain file name.".into());
        }
        Ok(())
    }

    /// Resolve a file beneath the real Windows System32 directory using the OS API.
    pub fn system32_file(file_name: &str) -> Result<PathBuf, String> {
        validate_file_name(file_name)?;

        // A 32K UTF-16 buffer accommodates the maximum extended-length Windows path.
        let mut buffer = vec![0u16; 32_768];
        let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
        if length == 0 {
            return Err("GetSystemDirectoryW failed; refusing to search for a system executable or DLL.".into());
        }
        if length as usize >= buffer.len() {
            return Err(format!(
                "GetSystemDirectoryW returned a path longer than the supported buffer ({length} UTF-16 units)."
            ));
        }

        buffer.truncate(length as usize);
        let directory = OsString::from_wide(&buffer);
        Ok(PathBuf::from(directory).join(file_name))
    }

    #[cfg(test)]
    mod tests {
        use super::validate_file_name;

        #[test]
        fn accepts_only_plain_system_file_names() {
            assert!(validate_file_name("nvapi64.dll").is_ok());
            assert!(validate_file_name("tasklist.exe").is_ok());
            assert!(validate_file_name("").is_err());
            assert!(validate_file_name("..\\tasklist.exe").is_err());
            assert!(validate_file_name("C:\\Windows\\tasklist.exe").is_err());
            assert!(validate_file_name("tasklist.exe\0").is_err());
        }
    }
}

#[cfg(windows)]
pub use windows::system32_file;

#[cfg(not(windows))]
pub fn system32_file(_file_name: &str) -> Result<std::path::PathBuf, String> {
    Err("System32 path resolution is supported only on Windows.".into())
}
