use std::io::{self, Write};
use std::path::PathBuf;

mod logging;

macro_rules! println {
    () => {{ crate::logging::console_line(""); }};
    ($($arg:tt)*) => {{ crate::logging::console_line(&format!($($arg)*)); }};
}
macro_rules! print {
    ($($arg:tt)*) => {{ crate::logging::console_print(&format!($($arg)*)); }};
}
macro_rules! eprintln {
    () => {{ crate::logging::console_error_line(""); }};
    ($($arg:tt)*) => {{ crate::logging::console_error_line(&format!($($arg)*)); }};
}

mod launcher;
mod win_paths;

const VERSION: &str = "0.6.7";

const NVAPI_EXECUTABLE_NOT_FOUND: i32 = -166;
const NVAPI_PROFILE_NOT_FOUND: i32 = -163;
const NVAPI_SETTING_NOT_FOUND: i32 = -160;

fn preset_lod_value(preset: &str) -> Option<u32> {
    match preset {
        "low" => Some(0x08),
        "medium" => Some(0x10),
        "high" => Some(0x18),
        _ => None,
    }
}

fn is_executable_not_found(status: i32) -> bool {
    status == NVAPI_EXECUTABLE_NOT_FOUND
}

fn is_profile_not_found(status: i32) -> bool {
    status == NVAPI_PROFILE_NOT_FOUND
}

#[cfg(windows)]
mod nvapi {
    use std::{os::windows::ffi::OsStrExt, path::{Path, PathBuf}};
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
        fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
        fn GetLastError() -> u32;
        fn GetProcAddress(module: Handle, name: *const i8) -> *mut c_void;
        fn FreeLibrary(module: Handle) -> i32;
    }


    type CreateProfile = unsafe extern "system" fn(Handle, *const DrsProfile, *mut Handle) -> i32;
    type FindProfile = unsafe extern "system" fn(Handle, *const u16, *mut Handle) -> i32;
    type GetProfileInfo = unsafe extern "system" fn(Handle, Handle, *mut DrsProfile) -> i32;
    type GetBaseProfile = unsafe extern "system" fn(Handle, *mut Handle) -> i32;
    type CreateApplication = unsafe extern "system" fn(Handle, Handle, *const DrsApplication) -> i32;
    type FindApplication = unsafe extern "system" fn(Handle, *const u16, *mut Handle, *mut DrsApplication) -> i32;
    type DeleteApplicationEx = unsafe extern "system" fn(Handle, Handle, *const DrsApplication) -> i32;
    type SetSetting = unsafe extern "system" fn(Handle, Handle, *const DrsSetting) -> i32;
    type GetSetting = unsafe extern "system" fn(Handle, Handle, u32, *mut DrsSetting) -> i32;

    #[repr(C, packed(4))]
    struct DrsProfile { version:u32, name:[u16;2048], gpu_support:u32, is_predefined:u32, app_count:u32, setting_count:u32 }

    #[derive(Clone, Copy)]
    #[repr(C, packed(4))]
    struct DrsApplication {
        version:u32, is_predefined:u32, app_name:[u16;2048], friendly_name:[u16;2048],
        launcher:[u16;2048], file_in_folder:[u16;2048], flags:u32, command_line:[u16;2048]
    }

    #[repr(C)]
    union DrsValue { dword:u32, bytes:[u8;4100] }

    #[repr(C, packed(4))]
    struct DrsSetting {
        version:u32, name:[u16;2048], setting_id:u32, setting_type:u32, setting_location:u32,
        is_current_predefined:u32, is_predefined_valid:u32, predefined:DrsValue, current:DrsValue
    }

    fn wide_array(value:&str) -> [u16;2048] {
        let mut out=[0u16;2048];
        for (dst,src) in out.iter_mut().zip(value.encode_utf16()) { *dst=src; }
        out
    }

    unsafe fn decode_wide_field(field: *const [u16; 2048]) -> String {
        let raw = field.read_unaligned();
        let length = raw.iter().position(|value| *value == 0).unwrap_or(raw.len());
        String::from_utf16_lossy(&raw[..length])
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
        create_profile: CreateProfile,
        find_profile: FindProfile,
        get_profile_info: GetProfileInfo,
        get_base_profile: GetBaseProfile,
        create_application: CreateApplication,
        find_application: FindApplication,
        delete_application_ex: DeleteApplicationEx,
        set_setting: SetSetting,
        get_setting: GetSetting,
    }

    impl Api {
        unsafe fn open() -> Result<Self, String> {
            // Resolve NVAPI only from the OS-reported System32 directory and restrict
            // dependency lookup to System32. No executable-directory/current-directory
            // or PATH fallback is permitted.
            let dll_path = crate::win_paths::system32_file("nvapi64.dll")?;
            let wide: Vec<u16> = dll_path.as_os_str().encode_wide().chain(Some(0)).collect();
            const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
            let module = LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module.is_null() {
                return Err(format!(
                    "Could not load NVIDIA NVAPI from System32 at {} (Win32 error {}). Safe loading is enforced; no fallback search was attempted.",
                    dll_path.display(),
                    GetLastError()
                ));
            }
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
            // Resolve every required entry point before initialization. If one is missing,
            // release the DLL without leaving NVAPI initialized or leaking the module.
            let resolved: Result<(Initialize, Self), String> = (|| {
                let init: Initialize = get(query, 0x0150e828, "Initialize")?;
                let api = Self {
                    module,
                    unload: get(query, 0xd22bdd7e, "Unload")?,
                    create: get(query, 0x0694d52e, "DRS_CreateSession")?,
                    destroy: get(query, 0xdad9cff8, "DRS_DestroySession")?,
                    load: get(query, 0x375dbd6b, "DRS_LoadSettings")?,
                    save: get(query, 0xfcbc7e14, "DRS_SaveSettings")?,
                    save_file: get(query, 0x2be25df8, "DRS_SaveSettingsToFile")?,
                    load_file: get(query, 0xd3ede889, "DRS_LoadSettingsFromFile")?,
                    create_profile: get(query, 0xcc176068, "DRS_CreateProfile")?,
                    find_profile: get(query, 0x7e4a9a0b, "DRS_FindProfileByName")?,
                    get_profile_info: get(query, 0x61cd6fd6, "DRS_GetProfileInfo")?,
                    get_base_profile: get(query, 0xda8466a0, "DRS_GetBaseProfile")?,
                    create_application: get(query, 0x4347a9de, "DRS_CreateApplication")?,
                    find_application: get(query, 0xeee566b2, "DRS_FindApplicationByName")?,
                    delete_application_ex: get(query, 0xc5ea85a1, "DRS_DeleteApplicationEx")?,
                    set_setting: get(query, 0x577dd202, "DRS_SetSetting")?,
                    get_setting: get(query, 0x73bf8338, "DRS_GetSetting")?,
                };
                Ok((init, api))
            })();
            let (init, api) = match resolved {
                Ok(value) => value,
                Err(error) => {
                    FreeLibrary(module);
                    return Err(error);
                }
            };
            let status = init();
            if status != 0 {
                // Initialization did not succeed, so do not call NvAPI_Unload from Drop.
                std::mem::forget(api);
                FreeLibrary(module);
                return Err(format!("NvAPI_Initialize failed: {status}"));
            }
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


        pub fn apply_valorant_preset(&self, lod_value:u32) -> Result<PathBuf,String> {
            let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_secs();
            let backup=super::default_backup().parent().unwrap_or(Path::new(".")).join(format!("pre-preset-{stamp}.nvdrs"));
            if let Some(parent)=backup.parent() { std::fs::create_dir_all(parent).map_err(|e|e.to_string())?; }
            let backup_wide=Self::wide_path(&backup)?;
            let mut target_profile_name = String::new();
            let mut profile_structure_changed = false;
            self.with_session(|session| unsafe {
                let backup_status=(self.save_file)(session,backup_wide.as_ptr());
                if backup_status!=0 { return Err(format!("Automatic safety backup failed: {backup_status}. No settings were changed.")); }
                let backup_size=std::fs::metadata(&backup).map_err(|e|format!("Automatic safety backup verification failed: {e}. No settings were changed."))?.len();
                if backup_size==0 { return Err("Automatic safety backup is empty. No settings were changed.".into()); }

                let app_name=wide_array("VALORANT-Win64-Shipping.exe");
                let mut profile:Handle=ptr::null_mut();
                let mut app:DrsApplication=std::mem::zeroed();
                app.version=(std::mem::size_of::<DrsApplication>() as u32)|(4<<16);
                let found=(self.find_application)(session,app_name.as_ptr(),&mut profile,&mut app);
                let original_profile=profile;

                // Only the documented "executable not found" status permits fallback
                // profile creation. Ambiguous names and all other NVAPI errors fail closed.
                if found != 0 && !super::is_executable_not_found(found) {
                    return Err(format!(
                        "DRS_FindApplicationByName failed for VALORANT (NVAPI {found}). No profile was modified. If the executable name is ambiguous, resolve its full path before retrying."
                    ));
                }

                let mut use_fallback_profile = super::is_executable_not_found(found);
                if found == 0 {
                    let mut global_profile:Handle=ptr::null_mut();
                    let global_status=(self.get_base_profile)(session,&mut global_profile);
                    if global_status!=0 {
                        return Err(format!("DRS_GetBaseProfile failed: {global_status}. Safety backup: {}",backup.display()));
                    }
                    use_fallback_profile = original_profile == global_profile;
                    let mut info:DrsProfile=std::mem::zeroed();
                    info.version=(std::mem::size_of::<DrsProfile>() as u32)|(1<<16);
                    let info_status=(self.get_profile_info)(session,original_profile,&mut info);
                    if info_status!=0 {
                        return Err(format!("DRS_GetProfileInfo failed for VALORANT's current profile: {info_status}. Safety backup: {}",backup.display()));
                    }
                    let raw_name=std::ptr::addr_of!(info.name).read_unaligned();
                    let name_len=raw_name.iter().position(|c|*c==0).unwrap_or(raw_name.len());
                    let current_profile_name=String::from_utf16_lossy(&raw_name[..name_len]);
                    println!("VALORANT executable currently belongs to NVIDIA profile: {current_profile_name}");
                }

                if use_fallback_profile {
                    let fallback_name=wide_array("Valorant");
                    let profile_status=(self.find_profile)(session,fallback_name.as_ptr(),&mut profile);
                    if super::is_profile_not_found(profile_status) {
                        let mut new_profile:DrsProfile=std::mem::zeroed();
                        new_profile.version=(std::mem::size_of::<DrsProfile>() as u32)|(1<<16);
                        new_profile.name=fallback_name;
                        new_profile.gpu_support=1;
                        let status=(self.create_profile)(session,&new_profile,&mut profile);
                        if status!=0 { return Err(format!("DRS_CreateProfile(Valorant) failed: {status}. Safety backup: {}",backup.display())); }
                    } else if profile_status!=0 {
                        return Err(format!("DRS_FindProfileByName(Valorant) failed: {profile_status}. Safety backup: {}",backup.display()));
                    }

                    // Move the exact application record out of Global before adding it
                    // to the dedicated profile. Creating it first can fail because DRS
                    // does not allow one executable to be owned by two profiles.
                    if found == 0 {
                        let delete_status=(self.delete_application_ex)(session,original_profile,&app);
                        if delete_status!=0 {
                            return Err(format!("DRS_DeleteApplicationEx could not remove VALORANT from Global ({delete_status}). The write session was not saved; safety backup: {}",backup.display()));
                        }
                    }

                    // When moving an existing executable out of Global, preserve its
                    // complete DRS application record (launcher, file-in-folder,
                    // flags and command line) instead of rebuilding a partial record.
                    // For an executable not registered anywhere, initialize a clean record.
                    let mut new_app: DrsApplication = if found == 0 {
                        app
                    } else {
                        std::mem::zeroed()
                    };
                    new_app.version = (std::mem::size_of::<DrsApplication>() as u32) | (4 << 16);
                    if found != 0 {
                        new_app.app_name = app_name;
                        new_app.friendly_name = wide_array("VALORANT");
                    }
                    let status=(self.create_application)(session,profile,&new_app);
                    if status!=0 { return Err(format!("DRS_CreateApplication in Valorant profile failed: {status}. Safety backup: {}",backup.display())); }
                    profile_structure_changed = true;
                    target_profile_name="Valorant".to_string();
                    println!("Created/selected dedicated Valorant profile for the executable.");
                } else {
                    let mut info:DrsProfile=std::mem::zeroed();
                    info.version=(std::mem::size_of::<DrsProfile>() as u32)|(1<<16);
                    let info_status=(self.get_profile_info)(session,profile,&mut info);
                    if info_status!=0 { return Err(format!("DRS_GetProfileInfo failed: {info_status}. Safety backup: {}",backup.display())); }
                    let raw_name=std::ptr::addr_of!(info.name).read_unaligned();
                    let name_len=raw_name.iter().position(|c|*c==0).unwrap_or(raw_name.len());
                    target_profile_name=String::from_utf16_lossy(&raw_name[..name_len]);
                }

                // Keep the preset narrowly scoped to the DX texture LOD value.
                // AA transparency supersampling and Driver Controlled LOD Bias are
                // deliberately left untouched; they are not required to select an LOD preset.
                let settings=[
                    (0x00738E8Fu32,lod_value,"Texture filtering - LOD Bias (DX)"),
                ];
                println!("Preset scope: changing only Texture Filtering - LOD Bias (DX).");
                println!("AA Transparency Supersampling and Driver Controlled LOD Bias are left unchanged.");
                let mut settings_changed = profile_structure_changed;
                for (id,value,label) in settings {
                    let mut current:DrsSetting=std::mem::zeroed();
                    current.version=(std::mem::size_of::<DrsSetting>() as u32)|(1<<16);
                    let read_status=(self.get_setting)(session,profile,id,&mut current);
                    let needs_write = match read_status {
                        0 => {
                            let current_value=std::ptr::addr_of!(current.current).read_unaligned().dword;
                            current_value != value
                        }
                        super::NVAPI_SETTING_NOT_FOUND => true,
                        other => {
                            return Err(format!("DRS_GetSetting failed before applying 0x{id:08X}: {other}. No setting write was attempted. Safety backup: {}",backup.display()));
                        }
                    };
                    if needs_write {
                        let mut setting:DrsSetting=std::mem::zeroed();
                        setting.version=(std::mem::size_of::<DrsSetting>() as u32)|(1<<16);
                        setting.setting_id=id;
                        setting.setting_type=0;
                        setting.setting_location=0;
                        setting.current=DrsValue{dword:value};
                        let status=(self.set_setting)(session,profile,&setting);
                        if status!=0 { return Err(format!("DRS_SetSetting failed for 0x{id:08X}: {status}. Safety backup: {}",backup.display())); }
                        println!("Updated {label} [0x{id:08X}] to 0x{value:08X}.");
                        settings_changed = true;
                    } else {
                        println!("{label} [0x{id:08X}] already equals 0x{value:08X}; no write needed.");
                    }
                }
                if settings_changed {
                    let status=(self.save)(session);
                    if status!=0 { return Err(format!("DRS_SaveSettings failed: {status}. Safety backup: {}",backup.display())); }
                    println!("NVIDIA DRS profile changes saved.");
                } else {
                    println!("All requested DRS values already match. Skipped DRS_SaveSettings to avoid an unnecessary driver-profile change.");
                }
                Ok(())
            })?;

            // Start a completely new DRS session. DRS_LoadSettings must reload the
            // saved profile from the driver database; this is stronger than reading
            // values back from the same in-memory session that performed the writes.
            self.with_session(|session| unsafe {
                let app_name=wide_array("VALORANT-Win64-Shipping.exe");
                let mut profile:Handle=ptr::null_mut();
                let mut app:DrsApplication=std::mem::zeroed();
                app.version=(std::mem::size_of::<DrsApplication>() as u32)|(4<<16);
                let found=(self.find_application)(session,app_name.as_ptr(),&mut profile,&mut app);
                if found!=0 {
                    return Err(format!("Persistence verification failed: VALORANT application profile lookup returned {found}. Safety backup: {}",backup.display()));
                }
                let mut info:DrsProfile=std::mem::zeroed();
                info.version=(std::mem::size_of::<DrsProfile>() as u32)|(1<<16);
                let info_status=(self.get_profile_info)(session,profile,&mut info);
                if info_status!=0 {
                    return Err(format!("Persistence verification could not identify the executable's owning profile: {info_status}. Safety backup: {}",backup.display()));
                }
                let raw_name=std::ptr::addr_of!(info.name).read_unaligned();
                let name_len=raw_name.iter().position(|c|*c==0).unwrap_or(raw_name.len());
                let verified_profile_name=String::from_utf16_lossy(&raw_name[..name_len]);
                println!("Verified VALORANT executable profile after fresh DRS reload: {verified_profile_name}");
                let mut global_profile:Handle=ptr::null_mut();
                let global_status=(self.get_base_profile)(session,&mut global_profile);
                if global_status!=0 {
                    return Err(format!("DRS_GetBaseProfile failed during persistence verification: {global_status}. Safety backup: {}",backup.display()));
                }
                if profile == global_profile {
                    return Err(format!("Profile verification failed: VALORANT still resolves to the Global profile; refusing to report success. Safety backup: {}",backup.display()));
                }
                if !verified_profile_name.eq_ignore_ascii_case(&target_profile_name) {
                    return Err(format!("Profile verification mismatch: settings were written to '{target_profile_name}' but executable resolves to '{verified_profile_name}'. Safety backup: {}",backup.display()));
                }

                let labels=[
                    (0x00738E8Fu32,lod_value,"Texture filtering - LOD Bias (DX)"),
                ];
                println!("\nNVIDIA DRS fresh-session persistence verification:");
                for (id,expected,label) in labels {
                    let mut actual:DrsSetting=std::mem::zeroed();
                    actual.version=(std::mem::size_of::<DrsSetting>() as u32)|(1<<16);
                    let read_status=(self.get_setting)(session,profile,id,&mut actual);
                    if read_status!=0 {
                        return Err(format!("DRS_GetSetting failed during fresh-session verification for 0x{id:08X}: {read_status}. Safety backup: {}",backup.display()));
                    }
                    let actual_value=std::ptr::addr_of!(actual.current).read_unaligned().dword;
                    println!("  {label} [0x{id:08X}]: 0x{actual_value:08X} (expected 0x{expected:08X})");
                    if actual_value!=expected {
                        return Err(format!("Fresh-session persistence mismatch for 0x{id:08X}: got 0x{actual_value:08X}, expected 0x{expected:08X}. Safety backup: {}",backup.display()));
                    }
                }
                println!("The requested DX texture LOD setting survived a fresh DRS session reload.");
                Ok(())
            })?;
            Ok(backup)
        }

        pub fn inspect_valorant_profile(&self) -> Result<(), String> {
            self.with_session(|session| unsafe {
                let app_name = wide_array("VALORANT-Win64-Shipping.exe");
                let mut profile: Handle = ptr::null_mut();
                let mut app: DrsApplication = std::mem::zeroed();
                app.version = (std::mem::size_of::<DrsApplication>() as u32) | (4 << 16);
                let found = (self.find_application)(session, app_name.as_ptr(), &mut profile, &mut app);
                if super::is_executable_not_found(found) {
                    println!("VALORANT application profile: NOT FOUND (NVAPI_EXECUTABLE_NOT_FOUND)");
                    println!("VALORANT-Win64-Shipping.exe is not registered in the loaded DRS database.");
                    println!("This inspection is read-only; no profile or setting was created.");
                    return Ok(());
                }
                if found != 0 {
                    return Err(format!("DRS_FindApplicationByName failed during read-only inspection (NVAPI {found}). No settings were changed."));
                }

                println!("VALORANT application profile: FOUND");
                let mut profile_info: DrsProfile = std::mem::zeroed();
                profile_info.version = (std::mem::size_of::<DrsProfile>() as u32) | (1 << 16);
                let profile_status = (self.get_profile_info)(session, profile, &mut profile_info);
                if profile_status == 0 {
                    let profile_name = decode_wide_field(std::ptr::addr_of!(profile_info.name));
                    println!("Owning NVIDIA profile: {profile_name}");
                } else {
                    println!("Owning NVIDIA profile: unavailable (NVAPI status {profile_status})");
                }

                let mut global_profile: Handle = ptr::null_mut();
                let global_status = (self.get_base_profile)(session, &mut global_profile);
                if global_status == 0 {
                    if profile == global_profile {
                        println!("Profile resolution: GLOBAL DRIVER PROFILE");
                        println!("WARNING: VALORANT currently resolves to Global, not a dedicated game profile.");
                    } else {
                        println!("Profile resolution: application-specific profile");
                    }
                } else {
                    println!("Profile resolution: could not compare with Global (NVAPI status {global_status})");
                }

                println!("Executable: {}", decode_wide_field(std::ptr::addr_of!(app.app_name)));
                println!("Application record:");
                println!("  Friendly name: {}", decode_wide_field(std::ptr::addr_of!(app.friendly_name)));
                println!("  Launcher: {}", decode_wide_field(std::ptr::addr_of!(app.launcher)));
                println!("  File in folder: {}", decode_wide_field(std::ptr::addr_of!(app.file_in_folder)));
                println!("  Flags: 0x{:08X}", std::ptr::addr_of!(app.flags).read_unaligned());
                println!("  Command line: {}", decode_wide_field(std::ptr::addr_of!(app.command_line)));
                println!("\nCurrent NVIDIA DRS values (raw DWORD):");
                let settings = [
                    (0x10D48A85u32, "Antialiasing - Transparency Supersampling Replay Mode"),
                    (0x00638E8Fu32, "Driver Controlled LOD Bias"),
                    (0x00738E8Fu32, "Texture Filtering - LOD Bias"),
                ];
                for (id, label) in settings {
                    let mut setting: DrsSetting = std::mem::zeroed();
                    setting.version = (std::mem::size_of::<DrsSetting>() as u32) | (1 << 16);
                    let status = (self.get_setting)(session, profile, id, &mut setting);
                    if status != 0 {
                        println!("  {label} [0x{id:08X}]: unavailable (NVAPI status {status})");
                        continue;
                    }
                    let value = std::ptr::addr_of!(setting.current).read_unaligned().dword;
                    println!("  {label} [0x{id:08X}]: 0x{value:08X} ({value})");
                }
                println!("\nRead-only inspection complete. No NVIDIA settings were changed.");
                Ok(())
            })
        }

        pub fn restore(&self, path: &Path) -> Result<(), String> {
            if !path.is_file() { return Err(format!("Backup file not found: {}", path.display())); }
            let wide = Self::wide_path(path)?;
            let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_secs();
            let safety=super::default_backup().parent().unwrap_or(Path::new(".")).join(format!("pre-restore-{stamp}.nvdrs"));
            if let Some(parent)=safety.parent() { std::fs::create_dir_all(parent).map_err(|e|e.to_string())?; }
            let safety_wide=Self::wide_path(&safety)?;
            self.with_session(|s| unsafe {
                // Preserve the currently active driver profile database before importing an older backup.
                let backup_status=(self.save_file)(s,safety_wide.as_ptr());
                if backup_status!=0 { return Err(format!("Automatic pre-restore backup failed: {backup_status}. Restore cancelled; no settings were changed.")); }
                let backup_size=std::fs::metadata(&safety).map_err(|e|format!("Safety backup verification failed: {e}"))?.len();
                if backup_size==0 { return Err("Automatic pre-restore backup is empty. Restore cancelled; no settings were changed.".into()); }

                let status = (self.load_file)(s, wide.as_ptr());
                if status != 0 { return Err(format!("DRS_LoadSettingsFromFile failed: {status}. Safety backup: {}",safety.display())); }
                let saved = (self.save)(s);
                if saved == 0 {
                    println!("Pre-restore safety backup: {}",safety.display());
                    Ok(())
                } else {
                    Err(format!("DRS_SaveSettings failed: {saved}. Safety backup: {}",safety.display()))
                }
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
    pub fn inspect_valorant() -> Result<(), String> { unsafe { Api::open()?.inspect_valorant_profile() } }
    pub fn restore(path: &Path) -> Result<(), String> {
        let active = crate::launcher::active_blocking_processes()?;
        if !active.is_empty() {
            return Err(format!(
                "Restore blocked: close Riot Client and VALORANT first. Detected: {}",
                active.join(", ")
            ));
        }
        unsafe { Api::open()?.restore(path) }
    }
    pub fn apply_preset(value:u32) -> Result<PathBuf,String> {
        let active = crate::launcher::active_blocking_processes()?;
        if !active.is_empty() {
            return Err(format!(
                "Preset blocked: close Riot Client and VALORANT first. Detected: {}",
                active.join(", ")
            ));
        }
        unsafe { Api::open()?.apply_valorant_preset(value) }
    }
}

#[cfg(not(windows))]
mod nvapi {
    use std::path::{Path, PathBuf};
    pub fn status() -> Result<(), String> { Err("NVAPI DRS is supported only on Windows.".into()) }
    pub fn backup(_: &Path) -> Result<(), String> { status() }
    pub fn inspect_valorant() -> Result<(), String> { status() }
    pub fn restore(_: &Path) -> Result<(), String> { status() }
    pub fn apply_preset(_:u32) -> Result<PathBuf,String> { status()?; unreachable!() }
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
fn result_exit_code<T, E>(result: &Result<T, E>) -> u8 {
    if result.is_ok() { 0 } else { 1 }
}

fn show_result(result: Result<(), String>) -> bool {
    match result {
        Ok(()) => {
            println!("\nOperation completed successfully.");
            true
        }
        Err(error) => {
            println!("\nERROR: {error}");
            false
        }
    }
}

fn cli_result(result: Result<(), String>) -> std::process::ExitCode {
    let success = result_exit_code(&result) == 0;
    let _ = show_result(result);
    if success { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

fn read_line_or_eof<R: io::BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut line = String::new();
    match reader.read_line(&mut line)? {
        0 => Ok(None),
        _ => Ok(Some(line)),
    }
}
fn confirm(prompt: &str) -> bool {
    print!("{prompt} [y/N]: ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    let accepted = io::stdin().read_line(&mut answer).is_ok() && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes");
    logging::event(&format!("Confirmation '{}': {}", prompt, if accepted { "YES" } else { "NO" }));
    accepted
}
fn menu() {
    loop {
        println!("\n================================");
        println!("       POTATO GRAPHICS v{VERSION}");
        println!("================================");
        println!("[1] NVIDIA / DRS status");
        println!("[2] Backup NVIDIA driver profiles");
        println!("[3] Restore NVIDIA driver profiles");
        println!("[4] VALORANT NVIDIA preset");
        println!("[5] Inspect VALORANT NVIDIA profile (read-only)");
        println!("[6] Launch Riot Client (wait for VALORANT, then exit)");
        println!("[7] Apply preset + wait for VALORANT (auto-exit)");
        println!("[8] About");
        println!("[0] Exit");
        print!("Select: ");
        let _ = io::stdout().flush();
        let input = {
            let stdin = io::stdin();
            let mut reader = stdin.lock();
            read_line_or_eof(&mut reader)
        };
        let choice = match input {
            Ok(Some(line)) => line,
            Ok(None) => {
                println!("\nInput closed; exiting menu.");
                break;
            }
            Err(error) => {
                eprintln!("Could not read menu input: {error}");
                break;
            }
        };
        logging::event(&format!("Menu selection: {}", choice.trim()));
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

            "4" => {
                println!("\nVALORANT NVIDIA profile preset");
                println!("[1] Low       (LOD +1)");
                println!("[2] Medium    (LOD +2)");
                println!("[3] High      (LOD +3)");
                print!("Choose preset: ");
                let _ = io::stdout().flush();
                let mut selected=String::new();
                let _ = io::stdin().read_line(&mut selected);
                logging::event(&format!("Preset menu selection: {}", selected.trim()));
                let (label,value)=match selected.trim() {
                    "1"=>("Low",0x08),"2"=>("Medium",0x10),"3"=>("High",0x18),
                    _=>{println!("Cancelled; no settings changed.");pause();continue;}
                };
                println!("Selected: {label}");
                println!("A full NVIDIA DRS backup is created before applying.");
                if confirm("Apply this VALORANT NVIDIA preset?") {
                    match nvapi::apply_preset(value) {
                        Ok(path)=>println!("Preset applied. Safety backup: {}",path.display()),
                        Err(e)=>println!("ERROR: {e}"),
                    }
                } else { println!("Cancelled; no changes made."); }
                pause();
            }
            "5" => { show_result(nvapi::inspect_valorant()); pause(); }
            "6" => {
                match launcher::launch_client_and_wait_for_game() {
                    Ok(()) => { println!("Potato Graphics is closing."); return; }
                    Err(e) => { println!("ERROR: {e}"); pause(); }
                }
            }
            "7" => {
                println!("\nSelect NVIDIA preset before opening Riot Client");
                println!("[1] Low  [2] Medium  [3] High");
                print!("Choose preset: ");
                let _ = io::stdout().flush();
                let mut selected = String::new();
                let _ = io::stdin().read_line(&mut selected);
                logging::event(&format!("Auto-launch preset selection: {}", selected.trim()));
                let (label, value) = match selected.trim() {
                    "1" => ("Low", 0x08), "2" => ("Medium", 0x10),
                    "3" => ("High", 0x18),
                    _ => { println!("Cancelled; no settings changed."); pause(); continue; }
                };
                if confirm(&format!("Apply {label} preset, then launch Riot Client?")) {
                    match nvapi::apply_preset(value) {
                        Ok(path) => {
                            println!("Preset applied. Safety backup: {}", path.display());
                            match launcher::launch_client_and_wait_for_game() {
                                Ok(()) => { println!("Potato Graphics is closing."); return; }
                                Err(e) => println!("ERROR: {e}"),
                            }
                        }
                        Err(e) => println!("ERROR: {e}"),
                    }
                } else { println!("Cancelled; no changes made."); }
                pause();
            }
            "8" => {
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
fn main() -> std::process::ExitCode {
    let _logger_guard = match logging::init() {
        Ok((path, guard)) => {
            logging::event(&format!("Potato Graphics v{VERSION} started"));
            println!("Log file: {}", path.display());
            Some(guard)
        }
        Err(error) => {
            eprintln!("WARNING: Could not create log file: {error}");
            None
        }
    };
    let mut args = std::env::args().skip(1);
    let command = args.next();
    logging::event(&format!("Execution mode: {}", command.as_deref().unwrap_or("interactive menu")));
    match command.as_deref() {
        None => {
            menu();
            std::process::ExitCode::SUCCESS
        }
        Some("help" | "--help" | "-h") => {
            println!("Potato Graphics {VERSION}\nUsage: potato-graphics.exe [help|version|status|inspect|launch|backup|restore|preset low|medium|high]");
            std::process::ExitCode::SUCCESS
        }
        Some("version" | "--version") => {
            println!("{VERSION}");
            std::process::ExitCode::SUCCESS
        }
        Some("status") => cli_result(nvapi::status()),
        Some("inspect") => cli_result(nvapi::inspect_valorant()),
        Some("launch") => cli_result(launcher::launch_client_and_wait_for_game()),
        Some("backup") => {
            let path = args.next().map(PathBuf::from).unwrap_or_else(default_backup);
            let result = nvapi::backup(&path);
            if result.is_ok() {
                println!("Backup path: {}", path.display());
            }
            cli_result(result)
        }
        Some("preset") => {
            let preset = args.next().unwrap_or_default().to_ascii_lowercase();
            match preset_lod_value(&preset) {
                Some(value) if confirm("Apply VALORANT NVIDIA preset? A safety backup will be created first.") => {
                    match nvapi::apply_preset(value) {
                        Ok(path) => {
                            println!("Preset applied. Safety backup: {}", path.display());
                            cli_result(Ok(()))
                        }
                        Err(error) => cli_result(Err(error)),
                    }
                }
                Some(_) => {
                    println!("Cancelled; no changes made.");
                    std::process::ExitCode::SUCCESS
                }
                None => {
                    eprintln!("Preset must be low, medium, or high.");
                    std::process::ExitCode::from(2)
                }
            }
        }
        Some("restore") => {
            let path = args.next().map(PathBuf::from).unwrap_or_else(default_backup);
            if confirm("This will import the backup into NVIDIA driver profiles. Continue?") {
                cli_result(nvapi::restore(&path))
            } else {
                println!("Cancelled.");
                std::process::ExitCode::SUCCESS
            }
        }
        Some(other) => {
            eprintln!("Unknown command: {other}");
            std::process::ExitCode::from(2)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{is_executable_not_found, is_profile_not_found, preset_lod_value, read_line_or_eof, result_exit_code, NVAPI_EXECUTABLE_NOT_FOUND, NVAPI_PROFILE_NOT_FOUND};
    use std::io;

    #[test]
    fn only_the_three_supported_lod_presets_are_exposed() {
        assert_eq!(preset_lod_value("low"), Some(0x08));
        assert_eq!(preset_lod_value("medium"), Some(0x10));
        assert_eq!(preset_lod_value("high"), Some(0x18));
        assert_eq!(preset_lod_value("unsupported"), None);
    }

    #[test]
    fn only_documented_executable_not_found_status_allows_fallback() {
        assert_eq!(NVAPI_EXECUTABLE_NOT_FOUND, -166);
        assert!(is_executable_not_found(-166));
        assert!(!is_executable_not_found(-167));
        assert!(!is_executable_not_found(-1));
    }

    #[test]
    fn profile_not_found_status_is_distinct_from_other_errors() {
        assert_eq!(NVAPI_PROFILE_NOT_FOUND, -163);
        assert!(is_profile_not_found(-163));
        assert!(!is_profile_not_found(-1));
    }

    #[test]
    fn successful_and_failed_operations_have_distinct_exit_codes() {
        let success: Result<(), &str> = Ok(());
        let failure: Result<(), &str> = Err("expected test failure");
        assert_eq!(result_exit_code(&success), 0);
        assert_eq!(result_exit_code(&failure), 1);
    }

    #[test]
    fn closed_stdin_is_reported_as_eof() {
        let mut input = io::Cursor::new(Vec::<u8>::new());
        assert_eq!(read_line_or_eof(&mut input).unwrap(), None);
    }

    #[test]
    fn menu_input_is_preserved() {
        let mut input = io::Cursor::new(b"5\n".to_vec());
        assert_eq!(read_line_or_eof(&mut input).unwrap().as_deref(), Some("5\n"));
    }
}
