use std::{env, path::PathBuf, process::Command, thread, time::{Duration, Instant}};

const GAME_EXE: &str = "VALORANT-Win64-Shipping.exe";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);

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
        "Riot Client was not found in its standard Windows install locations. Install Riot Client or check its installation path.".into()
    })
}

pub fn game_is_running() -> Result<bool, String> {
    let filter = format!("IMAGENAME eq {GAME_EXE}");
    let output = Command::new("tasklist")
        .args(["/FI", filter.as_str(), "/NH"])
        .output()
        .map_err(|e| format!("Could not query Windows process list: {e}"))?;
    if !output.status.success() {
        return Err(format!("tasklist returned exit status {}.", output.status));
    }
    let listing = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    Ok(listing.contains(&GAME_EXE.to_ascii_lowercase()))
}

#[cfg(windows)]
pub fn launch_and_watch() -> Result<(), String> {
    let client = riot_client_path()?;
    println!("Riot Client: {}", client.display());
    println!("Starting the official Riot Client. Sign in if needed, then click Play in its normal interface.");
    println!("Potato Graphics will only watch for the game process; it will not automate login or interact with Vanguard.");

    Command::new(&client)
        .args(["--launch-product=valorant", "--launch-patchline=live"])
        .spawn()
        .map_err(|e| format!("Could not start Riot Client: {e}"))?;

    println!("Waiting up to 10 minutes for {GAME_EXE} to start...");
    let deadline = Instant::now() + LOGIN_TIMEOUT;
    loop {
        if game_is_running()? { break; }
        if Instant::now() >= deadline {
            return Err("Timed out waiting for VALORANT. Complete sign-in and press Play in Riot Client, then run Launch again.".into());
        }
        thread::sleep(Duration::from_secs(2));
    }

    println!("VALORANT detected. NVIDIA DRS settings will not be modified while the game is running.");
    println!("Waiting for VALORANT to close...");
    while game_is_running()? {
        thread::sleep(Duration::from_secs(3));
    }
    println!("VALORANT has exited.");
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_and_watch() -> Result<(), String> {
    Err("The Riot Client launcher is supported only on Windows.".into())
}
