//! Low graphics preset for VALORANT's per-user config files.
//! Only the listed quality keys are changed; resolution, keybinds and other settings stay as they are.

use std::{env, fs, path::{Path, PathBuf}};

const BACKUP_SUFFIX: &str = ".potato_backup";

type Keys = &'static [(&'static str, &'static str)];

const SCALABILITY: Keys = &[
    ("sg.ViewDistanceQuality", "0"), ("sg.AntiAliasingQuality", "0"), ("sg.ShadowQuality", "0"),
    ("sg.PostProcessQuality", "0"), ("sg.TextureQuality", "0"), ("sg.EffectsQuality", "0"),
    ("sg.FoliageQuality", "0"), ("sg.ShadingQuality", "0"),
];

const RIOT: Keys = &[
    ("EAresIntSettingName::MaterialQuality", "0"), ("EAresIntSettingName::TextureQuality", "0"),
    ("EAresIntSettingName::DetailQuality", "0"), ("EAresIntSettingName::UIQuality", "0"),
    ("EAresIntSettingName::BloomQuality", "0"), ("EAresIntSettingName::AnisotropicFiltering", "1"),
    ("EAresBoolSettingName::DisableDistortion", "True"),
];

fn config_root() -> Result<PathBuf, String> {
    let local = env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set.")?;
    Ok(PathBuf::from(local).join("VALORANT").join("Saved").join("Config"))
}

/// Config files that exist under `root`, each with the section and keys to set.
fn targets(root: &Path) -> Result<Vec<(PathBuf, &'static str, Keys)>, String> {
    let entries = fs::read_dir(root).map_err(|e| {
        format!("Cannot read {}: {e}. Launch VALORANT at least once first.", root.display())
    })?;
    let mut found = Vec::new();
    for entry in entries {
        let dir = entry.map_err(|e| e.to_string())?.path();
        // Account folders keep the files one level down; the global WindowsClient folder holds its own.
        for folder in [dir.clone(), dir.join("Windows"), dir.join("WindowsClient")] {
            let game = folder.join("GameUserSettings.ini");
            if game.is_file() { found.push((game, "[ScalabilityGroups]", SCALABILITY)); }
            let riot = folder.join("RiotUserSettings.ini");
            if riot.is_file() { found.push((riot, "[Settings]", RIOT)); }
        }
    }
    Ok(found)
}

/// Set `keys` inside `section`, adding the key or section when missing. Keeps the file's line endings.
fn set_keys(content: &str, section: &str, keys: Keys) -> String {
    let newline = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let header = match lines.iter().position(|l| l.trim().trim_start_matches('\u{feff}') == section) {
        Some(i) => i,
        None => { lines.push(section.to_string()); lines.len() - 1 }
    };
    for (key, value) in keys {
        let end = lines[header + 1..].iter().position(|l| l.trim().starts_with('['))
            .map_or(lines.len(), |i| header + 1 + i);
        let line = format!("{key}={value}");
        match lines[header + 1..end].iter().position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == *key)) {
            Some(i) => lines[header + 1 + i] = line,
            None => {
                // Insert before the blank lines that separate this section from the next.
                let mut at = end;
                while at > header + 1 && lines[at - 1].trim().is_empty() { at -= 1; }
                lines.insert(at, line);
            }
        }
    }
    lines.join(newline) + newline
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(BACKUP_SUFFIX);
    PathBuf::from(name)
}

fn apply_in(root: &Path) -> Result<usize, String> {
    let files = targets(root)?;
    if files.is_empty() { return Err("No VALORANT settings files found. Launch VALORANT at least once first.".into()); }
    // Prepare every change first, so an unreadable file stops the run before anything is written.
    let mut changes = Vec::new();
    for (path, section, keys) in files {
        let content = fs::read_to_string(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
        if meta.permissions().readonly() { return Err(format!("{} is read-only. Nothing was changed.", path.display())); }
        let updated = set_keys(&content, section, keys);
        changes.push((path, updated));
    }
    for (path, _) in &changes {
        // The first backup is the user's original; never overwrite it with a preset copy.
        let backup = backup_path(path);
        if !backup.exists() {
            fs::copy(path, &backup).map_err(|e| format!("Backup of {} failed: {e}", path.display()))?;
        }
    }
    for (path, updated) in &changes {
        fs::write(path, updated).map_err(|e| format!("Cannot write {}: {e}. Run 'graphics restore' to undo.", path.display()))?;
    }
    Ok(changes.len())
}

fn restore_in(root: &Path) -> Result<usize, String> {
    let mut restored = 0;
    for (path, _, _) in targets(root)? {
        let backup = backup_path(&path);
        if backup.is_file() {
            fs::copy(&backup, &path).map_err(|e| format!("Cannot restore {}: {e}", path.display()))?;
            fs::remove_file(&backup).map_err(|e| e.to_string())?;
            restored += 1;
        }
    }
    if restored == 0 { return Err("No graphics backups found.".into()); }
    Ok(restored)
}

fn require_closed() -> Result<(), String> {
    let active = crate::launcher::active_blocking_processes()?;
    if active.is_empty() { return Ok(()); }
    Err(format!("Blocked: close Riot Client and VALORANT first. Detected: {}", active.join(", ")))
}

pub fn apply_low() -> Result<(), String> {
    require_closed()?;
    let count = apply_in(&config_root()?)?;
    println!("Low graphics preset written to {count} file(s). Originals saved as *{BACKUP_SUFFIX}.");
    Ok(())
}

pub fn restore() -> Result<(), String> {
    require_closed()?;
    let count = restore_in(&config_root()?)?;
    println!("Restored {count} file(s).");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_keys_only_in_their_section_and_keeps_crlf() {
        let input = "[ScalabilityGroups]\r\nsg.ShadowQuality=3\r\n\r\n[Other]\r\nResolutionSizeX=1920\r\n";
        let out = set_keys(input, "[ScalabilityGroups]", &[("sg.ShadowQuality", "0"), ("sg.TextureQuality", "0")]);
        assert_eq!(out, "[ScalabilityGroups]\r\nsg.ShadowQuality=0\r\nsg.TextureQuality=0\r\n\r\n[Other]\r\nResolutionSizeX=1920\r\n");
    }

    #[test]
    fn adds_missing_section() {
        assert_eq!(set_keys("a=1\n", "[Settings]", &[("k", "0")]), "a=1\n[Settings]\nk=0\n");
    }

    #[test]
    fn apply_twice_then_restore_returns_original() {
        let root = env::temp_dir().join(format!("potato-test-{}", std::process::id()));
        let folder = root.join("account").join("Windows");
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("RiotUserSettings.ini");
        let original = "[Settings]\nEAresIntSettingName::TextureQuality=2\n";
        fs::write(&file, original).unwrap();
        assert_eq!(apply_in(&root), Ok(1));
        assert_eq!(apply_in(&root), Ok(1));
        assert!(fs::read_to_string(&file).unwrap().contains("TextureQuality=0"));
        assert_eq!(restore_in(&root), Ok(1));
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }
}
