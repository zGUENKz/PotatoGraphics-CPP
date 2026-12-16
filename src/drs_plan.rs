//! Platform-independent DRS decisions, kept free of FFI so they can be tested
//! on any machine without an NVIDIA driver.

pub const VALORANT_EXE: &str = "VALORANT-Win64-Shipping.exe";

pub const AA_TRANSPARENCY_SS: u32 = 0x10D4_8A85;
pub const AUTO_LOD_BIAS: u32 = 0x0063_8E8F;
pub const LOD_BIAS: u32 = 0x0073_8E8F;

/// (setting id, requested value, label)
pub type Target = (u32, u32, &'static str);

pub fn targets(lod_value: u32) -> [Target; 3] {
    [
        (AA_TRANSPARENCY_SS, 0x08, "Antialiasing - Transparency Supersampling"),
        (AUTO_LOD_BIAS, 0x00, "Driver Controlled LOD Bias"),
        (LOD_BIAS, lod_value, "Texture filtering - LOD Bias"),
    ]
}

/// Where the preset has to be written, from the executable lookup.
#[derive(Debug, PartialEq, Eq)]
pub enum Resolution {
    /// The executable is not registered anywhere.
    Register,
    /// The executable is registered to the Global/Base profile.
    MoveFromGlobal,
    /// The executable already belongs to an application profile.
    UseOwner,
}

/// `Err` carries the NVAPI status of a lookup that must not lead to any write.
pub fn resolve(found: i32, not_found: i32, owner_is_global: bool) -> Result<Resolution, i32> {
    match found {
        0 if owner_is_global => Ok(Resolution::MoveFromGlobal),
        0 => Ok(Resolution::UseOwner),
        status if status == not_found => Ok(Resolution::Register),
        status => Err(status),
    }
}

pub trait SettingStore {
    /// `Ok(None)` means the setting does not exist in the profile.
    fn read(&mut self, id: u32) -> Result<Option<u32>, i32>;
    fn write(&mut self, id: u32, value: u32) -> Result<(), i32>;
    fn save(&mut self) -> Result<(), i32>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyError {
    Read { id: u32, status: i32 },
    Write { id: u32, status: i32 },
    Save { status: i32 },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub id: u32,
    pub label: &'static str,
    pub before: Option<u32>,
    pub after: u32,
}

impl Change {
    pub fn needed(&self) -> bool {
        self.before != Some(self.after)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ApplyReport {
    pub changes: Vec<Change>,
    pub saved: bool,
}

/// Read every target before the first write, write only what differs, and save
/// only when a setting or the profile structure actually changed.
pub fn apply<S: SettingStore>(
    store: &mut S,
    targets: &[Target],
    structure_changed: bool,
) -> Result<ApplyReport, ApplyError> {
    let mut changes = Vec::with_capacity(targets.len());
    for &(id, after, label) in targets {
        let before = store.read(id).map_err(|status| ApplyError::Read { id, status })?;
        changes.push(Change { id, label, before, after });
    }
    for change in changes.iter().filter(|c| c.needed()) {
        store
            .write(change.id, change.after)
            .map_err(|status| ApplyError::Write { id: change.id, status })?;
    }
    let saved = structure_changed || changes.iter().any(Change::needed);
    if saved {
        store.save().map_err(|status| ApplyError::Save { status })?;
    }
    Ok(ApplyReport { changes, saved })
}

/// One application record found while enumerating every profile.
#[derive(Debug, Clone)]
pub struct Association {
    pub profile: String,
    /// The name exactly as stored: bare file name or full path.
    pub app_name: String,
    pub launcher: String,
    pub file_in_folder: String,
    pub command_line: String,
}

/// True when the stored application name is this executable, with or without a path.
pub fn names_executable(stored: &str, exe: &str) -> bool {
    let file = stored.rsplit(|c| c == '\\' || c == '/').next().unwrap_or(stored);
    file.eq_ignore_ascii_case(exe)
}

/// Distinct profiles that register the executable. More than one is a conflict
/// candidate: a path-qualified record can win over the bare file name.
pub fn owning_profiles(associations: &[Association]) -> Vec<&str> {
    let mut owners: Vec<&str> = Vec::new();
    for item in associations {
        if names_executable(&item.app_name, VALORANT_EXE) && !owners.contains(&item.profile.as_str()) {
            owners.push(&item.profile);
        }
    }
    owners
}

pub fn location_name(location: u32) -> &'static str {
    match location {
        0 => "this profile",
        1 => "inherited from Global",
        2 => "inherited from Base",
        3 => "driver default",
        _ => "unknown",
    }
}

/// Keep diagnostic labels safe to embed in a file name.
pub fn sanitize_label(label: &str) -> String {
    let clean: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    if clean.is_empty() { "snapshot".into() } else { clean }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        values: HashMap<u32, u32>,
        fail_read: Option<u32>,
        fail_write: Option<u32>,
        writes: Vec<(u32, u32)>,
        saves: u32,
    }

    impl SettingStore for Fake {
        fn read(&mut self, id: u32) -> Result<Option<u32>, i32> {
            if self.fail_read == Some(id) { return Err(-1); }
            Ok(self.values.get(&id).copied())
        }
        fn write(&mut self, id: u32, value: u32) -> Result<(), i32> {
            if self.fail_write == Some(id) { return Err(-1); }
            self.writes.push((id, value));
            Ok(())
        }
        fn save(&mut self) -> Result<(), i32> {
            self.saves += 1;
            Ok(())
        }
    }

    fn matching(lod: u32) -> Fake {
        Fake { values: targets(lod).iter().map(|t| (t.0, t.1)).collect(), ..Fake::default() }
    }

    #[test]
    fn unchanged_settings_are_neither_written_nor_saved() {
        let mut store = matching(0x10);
        let report = apply(&mut store, &targets(0x10), false).unwrap();
        assert!(store.writes.is_empty());
        assert_eq!(store.saves, 0);
        assert!(!report.saved);
    }

    #[test]
    fn only_the_differing_setting_is_written_then_saved_once() {
        let mut store = matching(0x10);
        let report = apply(&mut store, &targets(0x18), false).unwrap();
        assert_eq!(store.writes, vec![(LOD_BIAS, 0x18)]);
        assert_eq!(store.saves, 1);
        assert_eq!(report.changes[2].before, Some(0x10));
    }

    #[test]
    fn missing_settings_are_written() {
        let mut store = Fake::default();
        apply(&mut store, &targets(0x08), false).unwrap();
        assert_eq!(store.writes.len(), 3);
        assert_eq!(store.saves, 1);
    }

    #[test]
    fn an_ownership_change_alone_is_saved() {
        let mut store = matching(0x10);
        assert!(apply(&mut store, &targets(0x10), true).unwrap().saved);
        assert!(store.writes.is_empty());
        assert_eq!(store.saves, 1);
    }

    #[test]
    fn a_late_read_error_prevents_every_write() {
        let mut store = Fake { fail_read: Some(LOD_BIAS), ..Fake::default() };
        let error = apply(&mut store, &targets(0x10), true).unwrap_err();
        assert_eq!(error, ApplyError::Read { id: LOD_BIAS, status: -1 });
        assert!(store.writes.is_empty());
        assert_eq!(store.saves, 0);
    }

    #[test]
    fn a_write_error_is_never_saved() {
        let mut store = Fake { fail_write: Some(AUTO_LOD_BIAS), ..Fake::default() };
        assert!(apply(&mut store, &targets(0x10), false).is_err());
        assert_eq!(store.saves, 0);
    }

    #[test]
    fn global_and_dedicated_owners_resolve_differently() {
        assert_eq!(resolve(0, -166, true), Ok(Resolution::MoveFromGlobal));
        assert_eq!(resolve(0, -166, false), Ok(Resolution::UseOwner));
        assert_eq!(resolve(-166, -166, false), Ok(Resolution::Register));
        assert_eq!(resolve(-182, -166, false), Err(-182));
    }

    fn record(profile: &str, app_name: &str) -> Association {
        Association {
            profile: profile.into(),
            app_name: app_name.into(),
            launcher: String::new(),
            file_in_folder: String::new(),
            command_line: String::new(),
        }
    }

    #[test]
    fn duplicate_associations_are_reported_once_per_profile() {
        let found = [
            record("Valorant", "valorant-win64-shipping.exe"),
            record("Valorant", VALORANT_EXE),
            record("Custom", "c:/riot games/valorant/VALORANT-Win64-Shipping.exe"),
            record("Other", "NotVALORANT-Win64-Shipping.exe"),
        ];
        assert_eq!(owning_profiles(&found), vec!["Valorant", "Custom"]);
    }

    #[test]
    fn labels_cannot_escape_the_diagnostics_folder() {
        assert_eq!(sanitize_label("..\\..\\x y"), "xy");
        assert_eq!(sanitize_label("///"), "snapshot");
        assert_eq!(sanitize_label("after-hd"), "after-hd");
    }
}
