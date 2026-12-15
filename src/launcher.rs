use std::{env, path::PathBuf, process::Command};

fn riot_client_path() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    candidates.push(PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe"));
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("Riot Games").join("Riot Client").join("RiotClientServices.exe"));
    }
    if let Some(program_files) = env::var_os("PROGRAMFILES") {
        candidates.push(PathBuf::from(program_files).join("Riot Games").join("Riot Client").join("RiotClientServices.exe"));
    }
    if let Some(program_files_x86) = env::var_os("PROGRAMFILES(X86)") {
        candidates.push(PathBuf::from(program_files_x86).join("Riot Games").join("Riot Client").join("RiotClientServices.exe"));
    }
    candidates.into_iter().find(|path| path.is_file()).ok_or_else(|| {
        "Riot Client was not found in standard Windows install locations. Install Riot Client or check its installation path.".into()
    })
}

fn process_is_running(image_name: &str) -> Result<bool, String> {
    let filter = format!("IMAGENAME eq {image_name}");
    let output = Command::new("tasklist")
        // The default table view cuts image names at 25 characters; CSV keeps them whole.
        .args(["/FI", filter.as_str(), "/FO", "CSV", "/NH"])
        .output()
        .map_err(|e| format!("Could not query Windows process list: {e}"))?;
    if !output.status.success() {
        return Err(format!("tasklist returned exit status {}.", output.status));
    }
    let listing = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    Ok(listing.contains(&image_name.to_ascii_lowercase()))
}

/// Processes that indicate Riot Client or VALORANT is still open.
/// DRS writes are blocked while any of these processes exist.
pub fn active_blocking_processes() -> Result<Vec<&'static str>, String> {
    const PROCESS_NAMES: [&str; 7] = [
        "RiotClientServices.exe",
        "Riot Client.exe",
        "RiotClientUx.exe",
        "RiotClientUxRender.exe",
        "RiotClientCrashHandler.exe",
        "VALORANT.exe",
        "VALORANT-Win64-Shipping.exe",
    ];

    let mut active = Vec::new();
    for name in PROCESS_NAMES {
        if process_is_running(name)? {
            active.push(name);
        }
    }
    Ok(active)
}

pub fn game_is_running() -> Result<bool, String> {
    Ok(
        process_is_running("VALORANT.exe")?
            || process_is_running("VALORANT-Win64-Shipping.exe")?
    )
}

pub fn riot_client_or_game_is_running() -> Result<bool, String> {
    Ok(!active_blocking_processes()?.is_empty())
}

#[cfg(windows)]
pub fn launch_client_and_exit() -> Result<(), String> {
    let active = active_blocking_processes()?;
    if !active.is_empty() {
        return Err(format!(
            "Riot Client or VALORANT is already running ({}). Fully exit both before launching from Potato Graphics.",
            active.join(", ")
        ));
    }
    let client = riot_client_path()?;
    println!("Riot Client: {}", client.display());
    println!("Starting the official Riot Client...");
    Command::new(&client)
        .args(["--launch-product=valorant", "--launch-patchline=live"])
        .spawn()
        .map_err(|e| format!("Could not start Riot Client: {e}"))?;
    println!("Riot Client launch request sent successfully.");
    println!("Potato Graphics will now exit. Sign in and press Play in the official Riot Client.");
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_client_and_exit() -> Result<(), String> {
    Err("The Riot Client launcher is supported only on Windows.".into())
}
