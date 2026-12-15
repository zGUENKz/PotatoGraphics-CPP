use std::io::{self, Write};
use std::path::PathBuf;

const VERSION: &str = "0.3.0";
const NVAPI_OK: i32 = 0;

#[cfg(windows)]
mod nvapi {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path};
    use std::ptr;
    use std::os::raw::c_void;

    type Handle = *mut c_void;
    type QueryInterface = unsafe extern "system" fn(u32) -> *const c_void;
    type Initialize = unsafe extern "system" fn() -> i32;
    type Unload = unsafe extern "system" fn() -> i32;
    type CreateSession = unsafe extern "system" fn(*mut Handle) -> i32;
    type DestroySession = unsafe extern "system" fn(Handle) -> i32;
    type LoadSettings = unsafe extern "system" fn(Handle) -> i32;
    type SaveSettings = unsafe extern "system" fn(Handle) -> i32;
    type FileSettings = unsafe extern "system" fn(Handle, *const u16) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> Handle;
        fn GetProcAddress(module: Handle, name: *const i8) -> *mut c_void;
        fn FreeLibrary(module: Handle) -> i32;
    }

    struct Api {
        module: Handle,
        unload: Unload,
        create: CreateSession,
        destroy: DestroySession,
        load: LoadSettings,
        save: SaveSettings,
        save_file: FileSettings,
        load_file: FileSettings,
    }

    impl Api {
        unsafe fn open() -> Result<Self, String> {
            let mut module = ptr::null_mut();
            for name in ["nvapi64.dll", "nvapi.dll"] {
                let wide: Vec<u16> = OsStr::new(name).encode_wide().chain(Some(0)).collect();
                module = LoadLibraryW(wide.as_ptr());
                if !module.is_null() { break; }
            }
            if module.is_null() { return Err("NVIDIA NVAPI DLL not found. Install/update the NVIDIA driver.".into()); }
            let query_ptr = GetProcAddress(module, b"nvapi_QueryInterface\0".as_ptr() as *const i8);
            if query_ptr.is_null() {
                FreeLibrary(module);
                return Err("NvAPI_QueryInterface export not found.".into());
            }
            let query: QueryInterface = std::mem::transmute(query_ptr);
            unsafe fn get<T: Copy>(q: QueryInterface, id: u32, label: &str) -> Result<T, String> {
                let p = q(id);
                if p.is_null() { return Err(format!("NVAPI function unavailable: {label}")); }
                Ok(std::mem::transmute_copy(&p))
            }
            let init: Initialize = get(query, 0x0150e828, "Initialize")?;
            let status = init();
            if status != 0 { FreeLibrary(module); return Err(format!("NvAPI_Initialize failed: {status}")); }
            let api = Self {
                module,
                unload: get(query, 0xd22bdd7e, "Unload")?,
                create: get(query, 0x0694d52e, "DRS_CreateSession")?,
                destroy: get(query, 0xdad9cff8, "DRS_DestroySession")?,
                load: get(query, 0x375dbd6b, "DRS_LoadSettings")?,
                save: get(query, 0xfcbc7e14, "DRS_SaveSettings")?,
                save_file: get(query, 0x2be25df8, "DRS_SaveSettingsToFile")?,
                load_file: get(query, 0xd3ede889, "DRS_LoadSettingsFromFile")?,
            };
            Ok(api)
        }

        fn with_session<T>(&self, f: impl FnOnce(Handle) -> Result<T, String>) -> Result<T, String> {
            unsafe {
                let mut session: Handle = ptr::null_mut();
                let status = (self.create)(&mut session);
                if status != 0 { return Err(format!("DRS_CreateSession failed: {status}")); }
                let loaded = (self.load)(session);
                if loaded != 0 {
                    (self.destroy)(session);
                    return Err(format!("DRS_LoadSettings failed: {loaded}"));
                }
                let result = f(session);
                (self.destroy)(session);
                result
            }
        }

        fn wide_path(path: &Path) -> Result<Vec<u16>, String> {
            if path.as_os_str().to_string_lossy().contains('\0') { return Err("Invalid file path.".into()); }
            Ok(path.as_os_str().encode_wide().chain(Some(0)).collect())
        }

        pub fn backup(&self, path: &Path) -> Result<(), String> {
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let wide = Self::wide_path(path)?;
            self.with_session(|s| unsafe {
                let status = (self.save_file)(s, wide.as_ptr());
                if status == 0 { Ok(()) } else { Err(format!("DRS_SaveSettingsToFile failed: {status}")) }
            })
        }

        pub fn restore(&self, path: &Path) -> Result<(), String> {
            if !path.is_file() { return Err(format!("Backup file not found: {}", path.display())); }
            let wide = Self::wide_path(path)?;
            self.with_session(|s| unsafe {
                let status = (self.load_file)(s, wide.as_ptr());
                if status != 0 { return Err(format!("DRS_LoadSettingsFromFile failed: {status}")); }
                let saved = (self.save)(s);
                if saved == 0 { Ok(()) } else { Err(format!("DRS_SaveSettings failed: {saved}")) }
            })
        }
    }

    impl Drop for Api {
        fn drop(&mut self) { unsafe { (self.unload)(); FreeLibrary(self.module); } }
    }

    pub fn status() -> Result<(), String> {
        let api = unsafe { Api::open()? };
        api.with_session(|_| Ok(()))?;
        println!("NVIDIA NVAPI: initialized successfully");
        println!("NVIDIA DRS: session created and driver settings loaded");
        Ok(())
    }

    pub fn backup(path: &Path) -> Result<(), String> { unsafe { Api::open()?.backup(path) } }
    pub fn restore(path: &Path) -> Result<(), String> { unsafe { Api::open()?.restore(path) } }
}

#[cfg(not(windows))]
mod nvapi {
    use std::path::Path;
    pub fn status() -> Result<(), String> { Err("NVAPI DRS is supported only on Windows.".into()) }
    pub fn backup(_: &Path) -> Result<(), String> { status() }
    pub fn restore(_: &Path) -> Result<(), String> { status() }
}

fn default_backup() -> PathBuf {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Documents").join("PotatoGraphics").join("nvidia-driver-backup.nvdrs")
}
fn pause() {
    print!("\nPress Enter to return...");
    let _ = io::stdout().flush();
    let mut s = String::new();
    let _ = io::stdin().read_line(&mut s);
}
fn show_result(result: Result<(), String>) {
    match result { Ok(()) => println!("\nOperation completed successfully."), Err(e) => println!("\nERROR: {e}") }
}
fn confirm(prompt: &str) -> bool {
    print!("{prompt} [y/N]: ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    io::stdin().read_line(&mut answer).is_ok() && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}
fn menu() {
    loop {
        println!("\n================================");
        println!("       POTATO GRAPHICS v{VERSION}");
        println!("================================");
        println!("[1] NVIDIA / DRS status");
        println!("[2] Backup NVIDIA driver profiles");
        println!("[3] Restore NVIDIA driver profiles");
        println!("[4] VALORANT preset (coming next)");
        println!("[5] About");
        println!("[0] Exit");
        print!("Select: ");
        let _ = io::stdout().flush();
        let mut choice = String::new();
        if io::stdin().read_line(&mut choice).is_err() { break; }
        match choice.trim() {
            "1" => { show_result(nvapi::status()); pause(); }
            "2" => {
                let path = default_backup();
                println!("Backup destination: {}", path.display());
                if confirm("Export current NVIDIA driver profiles to this file?") {
                    show_result(nvapi::backup(&path));
                    if path.is_file() { println!("Backup saved: {}", path.display()); }
                } else { println!("Cancelled; no changes made."); }
                pause();
            }
            "3" => {
                let path = default_backup();
                println!("Backup source: {}", path.display());
                println!("WARNING: Restoring imports the saved NVIDIA driver profile database.");
                if confirm("Restore this backup and save it to the NVIDIA driver?") {
                    show_result(nvapi::restore(&path));
                } else { println!("Cancelled; no changes made."); }
                pause();
            }
            "4" => { println!("VALORANT preset is not implemented yet. No settings were changed."); pause(); }
            "5" => {
                println!("Potato Graphics {VERSION}");
                println!("Lightweight Rust CLI using NVIDIA's NVAPI DRS interface.");
                println!("No third-party Rust crates. Backup/restore requires a supported NVIDIA driver.");
                pause();
            }
            "0" | "q" | "Q" => { println!("Goodbye!"); break; }
            _ => { println!("Invalid option."); pause(); }
        }
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => menu(),
        Some("help" | "--help" | "-h") => println!("Potato Graphics {VERSION}\nUsage: potato-graphics.exe [help|version|status|backup|restore]"),
        Some("version" | "--version") => println!("{VERSION}"),
        Some("status") => show_result(nvapi::status()),
        Some("backup") => {
            let path = args.next().map(PathBuf::from).unwrap_or_else(default_backup);
            show_result(nvapi::backup(&path));
            println!("Backup path: {}", path.display());
        }
        Some("restore") => {
            let path = args.next().map(PathBuf::from).unwrap_or_else(default_backup);
            if confirm("This will import the backup into NVIDIA driver profiles. Continue?") {
                show_result(nvapi::restore(&path));
            } else { println!("Cancelled."); }
        }
        Some(other) => { eprintln!("Unknown command: {other}"); std::process::exit(2); }
    }
}
