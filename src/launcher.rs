use std::{env, path::PathBuf, process::Command, thread, time::{Duration, Instant}};

const GAME_PROCESS: &str = "VALORANT-Win64-Shipping.exe";
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(600);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const REQUIRED_STABLE_CHECKS: u8 = 3;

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
    // Resolve tasklist.exe from the OS-reported System32 path. Do not let the
    // executable directory, current directory, or PATH select a different binary.
    let tasklist = crate::win_paths::system32_file("tasklist.exe")?;
    let output = Command::new(tasklist)
        .args(["/FI", filter.as_str(), "/FO", "CSV", "/NH"])
        .output()
        .map_err(|e| format!("Could not query Windows process list: {e}"))?;
    if !output.status.success() {
        return Err(format!("tasklist returned exit status {}.", output.status));
    }

    // Parse the first CSV field instead of searching the entire output, avoiding
    // accidental matches in command output or other columns.
    let listing = String::from_utf8_lossy(&output.stdout);
    let expected = image_name.trim_matches('"');
    Ok(listing.lines().any(|line| {
        line.split(',').next()
            .map(|field| field.trim().trim_matches('"').eq_ignore_ascii_case(expected))
            .unwrap_or(false)
    }))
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
        GAME_PROCESS,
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
    process_is_running(GAME_PROCESS)
}

/// Start Riot Client normally, then wait for the real VALORANT game process.
/// Potato exits only after the game process is observed consistently.
#[cfg(windows)]
pub fn launch_client_and_wait_for_game() -> Result<(), String> {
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

    println!("Riot Client started. Sign in and press Play in the official client.");
    println!("Waiting up to 10 minutes for {GAME_PROCESS}...");
    let started = Instant::now();
    let mut stable_checks = 0u8;

    while started.elapsed() < LAUNCH_TIMEOUT {
        if process_is_running(GAME_PROCESS)? {
            stable_checks = stable_checks.saturating_add(1);
            if stable_checks >= REQUIRED_STABLE_CHECKS {
                println!("Detected {GAME_PROCESS} for {REQUIRED_STABLE_CHECKS} consecutive checks.");
                println!("VALORANT launch confirmed. Potato Graphics can now exit.");
                return Ok(());
            }
        } else {
            stable_checks = 0;
        }
        thread::sleep(POLL_INTERVAL);
    }

    Err(format!(
        "Timed out after {} seconds waiting for {GAME_PROCESS}. Riot Client was left running; Potato Graphics will stay open. Check the Riot Client and press Play, then try again.",
        LAUNCH_TIMEOUT.as_secs()
    ))
}

#[cfg(not(windows))]
pub fn launch_client_and_wait_for_game() -> Result<(), String> {
    Err("The Riot Client launcher is supported only on Windows.".into())
}
