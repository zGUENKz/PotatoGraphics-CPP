use std::{env, path::PathBuf, process::Command};

fn riot_client_path() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    candidates.push(PathBuf::from(r"C:\\Riot Games\\Riot Client\\RiotClientServices.exe"));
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
        .args(["/FI", filter.as_str(), "/NH"])
        .output()
        .map_err(|e| format!("Could not query Windows process list: {e}"))?;
    if !output.status.success() {
        return Err(format!("tasklist returned exit status {}.", output.status));
    }
    let listing = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    Ok(listing.contains(&image_name.to_ascii_lowercase()))
}

pub fn game_is_running() -> Result<bool, String> {
    process_is_running("VALORANT-Win64-Shipping.exe")
}

pub fn riot_client_or_game_is_running() -> Result<bool, String> {
    Ok(game_is_running()? || process_is_running("RiotClientServices.exe")?)
}

#[cfg(windows)]
pub fn launch_client_and_exit() -> Result<(), String> {
    if riot_client_or_game_is_running()? {
        return Err("Riot Client or VALORANT is already running. Fully exit both before launching from Potato Graphics.".into());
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
