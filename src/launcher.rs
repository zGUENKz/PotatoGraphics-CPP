use std::{env, path::PathBuf, process::Command, sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}, Arc}, thread::{self, JoinHandle}, time::{Duration, Instant}};

use potato_graphics::detector::{self, DetectorConfig, GraphicsKind, Record, Summary};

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

enum GraphicsMonitorMessage {
    Ready,
    ProcessDetected { pid: u32, already_running: bool },
    ProcessExited { pid: u32 },
    GraphicsObserved { pid: u32, kind: GraphicsKind },
    SwapChain { pid: u32 },
    Finished(Result<Summary, String>),
}

fn report_etw_summary(summary: &Summary) {
    for (provider, error) in &summary.unavailable {
        println!("ETW provider unavailable: {provider} ({error})");
    }
    println!(
        "ETW counters: events_lost={}, events_dropped={}, decode_errors={}",
        summary.events_lost, summary.events_dropped, summary.decode_errors
    );
}

fn handle_graphics_message(
    message: GraphicsMonitorMessage,
    swap_chain_pid: &mut Option<u32>,
    monitor_ended: &mut bool,
) {
    match message {
        GraphicsMonitorMessage::Ready => {}
        GraphicsMonitorMessage::ProcessDetected { pid, already_running } => {
            println!(
                "ETW process start observed for VALORANT PID {pid}{}.",
                if already_running { " (already running at monitor startup)" } else { "" }
            );
        }
        GraphicsMonitorMessage::ProcessExited { pid } => {
            println!("ETW observed VALORANT PID {pid} exit.");
        }
        GraphicsMonitorMessage::GraphicsObserved { pid, kind } => {
            println!("ETW graphics event for PID {pid}: {}.", kind.label());
            if kind == GraphicsKind::D3d11DeviceCreated {
                println!("D3D11 device creation is diagnostic evidence only; waiting for DXGI swap chain.");
            }
        }
        GraphicsMonitorMessage::SwapChain { pid } => {
            println!("DXGI swap-chain event observed for VALORANT PID {pid}.");
            *swap_chain_pid = Some(pid);
        }
        GraphicsMonitorMessage::Finished(Ok(summary)) => {
            report_etw_summary(&summary);
            *monitor_ended = true;
        }
        GraphicsMonitorMessage::Finished(Err(error)) => {
            println!("Graphics ETW stopped ({error}).");
            *monitor_ended = true;
        }
    }
}

/// Start a read-only ETW consumer before Riot Client is launched. It observes
/// Windows graphics events only; it never opens a game handle, injects, hooks,
/// or changes driver/game files.
#[cfg(windows)]
fn start_graphics_monitor() -> Option<(Receiver<GraphicsMonitorMessage>, Arc<AtomicBool>, JoinHandle<()>)> {
    let (sender, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    let worker = thread::spawn(move || {
        let config = DetectorConfig {
            timeout: Some(LAUNCH_TIMEOUT + Duration::from_secs(60)),
            // Keep listening across short-lived/restarted game processes. A
            // bootstrap process can exit before the actual render process starts.
            stop_when_target_exits: false,
            ..DetectorConfig::default()
        };
        let result = detector::run(&config, worker_cancel.clone(), |record| match record {
            Record::Ready => { let _ = sender.send(GraphicsMonitorMessage::Ready); }
            Record::ProcessDetected { pid, already_running, .. } => {
                let _ = sender.send(GraphicsMonitorMessage::ProcessDetected {
                    pid: *pid,
                    already_running: *already_running,
                });
            }
            Record::ProcessExited { pid, .. } => {
                let _ = sender.send(GraphicsMonitorMessage::ProcessExited { pid: *pid });
            }
            Record::Graphics { pid, kind, .. } => {
                let _ = sender.send(GraphicsMonitorMessage::GraphicsObserved {
                    pid: *pid,
                    kind: *kind,
                });
                if *kind == GraphicsKind::DxgiSwapChainCreated {
                    let _ = sender.send(GraphicsMonitorMessage::SwapChain { pid: *pid });
                    worker_cancel.store(true, Ordering::SeqCst);
                }
            }
            _ => {}
        }).map_err(|error| error.to_string());
        let _ = sender.send(GraphicsMonitorMessage::Finished(result));
    });

    match receiver.recv_timeout(Duration::from_secs(8)) {
        Ok(GraphicsMonitorMessage::Ready) => {
            println!("Read-only Direct3D/DXGI ETW monitor is ready.");
            Some((receiver, cancel, worker))
        }
        Ok(GraphicsMonitorMessage::Finished(Err(error))) => {
            println!("Graphics ETW unavailable ({error}); using process-only launch confirmation.");
            let _ = worker.join();
            None
        }
        Ok(GraphicsMonitorMessage::Finished(Ok(summary))) => {
            report_etw_summary(&summary);
            println!("Graphics ETW ended during startup; using process-only launch confirmation.");
            let _ = worker.join();
            None
        }
        Ok(GraphicsMonitorMessage::SwapChain { .. }) => {
            println!("Graphics event arrived before launch; ignoring ETW monitor.");
            cancel.store(true, Ordering::SeqCst);
            let _ = worker.join();
            None
        }
        Ok(message) => {
            let mut swap_chain_pid = None;
            let mut monitor_ended = false;
            handle_graphics_message(message, &mut swap_chain_pid, &mut monitor_ended);
            println!("Unexpected ETW event during monitor startup; ignoring this monitor.");
            cancel.store(true, Ordering::SeqCst);
            let _ = worker.join();
            None
        }
        Err(error) => {
            println!("Graphics ETW did not become ready ({error}); using process-only launch confirmation.");
            cancel.store(true, Ordering::SeqCst);
            let _ = worker.join();
            None
        }
    }
}

/// Start Riot Client normally. Prefer a real DXGI swap-chain event correlated
/// to VALORANT; if ETW is unavailable or silent, fall back to stable process
/// detection rather than guessing that a fixed delay means the game is ready.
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
    let monitor = start_graphics_monitor();
    println!("Riot Client: {}", client.display());
    println!("Starting the official Riot Client...");
    if let Err(error) = Command::new(&client)
        .args(["--launch-product=valorant", "--launch-patchline=live"])
        .spawn()
    {
        if let Some((_, cancel, worker)) = monitor {
            cancel.store(true, Ordering::SeqCst);
            let _ = worker.join();
        }
        return Err(format!("Could not start Riot Client: {error}"));
    }

    println!("Riot Client started. Sign in and press Play in the official client.");
    println!("Waiting up to 10 minutes for {GAME_PROCESS}...");
    let started = Instant::now();
    let mut stable_checks = 0u8;

    while started.elapsed() < LAUNCH_TIMEOUT {
        match process_is_running(GAME_PROCESS) {
            Ok(true) => {
                stable_checks = stable_checks.saturating_add(1);
                if stable_checks >= REQUIRED_STABLE_CHECKS {
                    println!("Detected {GAME_PROCESS} for {REQUIRED_STABLE_CHECKS} consecutive checks.");
                    break;
                }
            }
            Ok(false) => stable_checks = 0,
            Err(error) => {
                if let Some((_, cancel, worker)) = monitor {
                    cancel.store(true, Ordering::SeqCst);
                    let _ = worker.join();
                }
                return Err(error);
            }
        }
        thread::sleep(POLL_INTERVAL);
    }

    if stable_checks < REQUIRED_STABLE_CHECKS {
        if let Some((_, cancel, worker)) = monitor {
            cancel.store(true, Ordering::SeqCst);
            let _ = worker.join();
        }
        return Err(format!(
            "Timed out after {} seconds waiting for {GAME_PROCESS}. Riot Client was left running; Potato Graphics will stay open. Check the Riot Client and press Play, then try again.",
            LAUNCH_TIMEOUT.as_secs()
        ));
    }

    if let Some((receiver, cancel, worker)) = monitor {
        println!("Waiting for a VALORANT DXGI swap-chain event (up to 30 seconds)...");
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut swap_chain_pid = None;
        let mut monitor_ended = false;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match receiver.recv_timeout(remaining.min(Duration::from_millis(250))) {
                Ok(message) => {
                    handle_graphics_message(message, &mut swap_chain_pid, &mut monitor_ended);
                    if swap_chain_pid.is_some() || monitor_ended {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    monitor_ended = true;
                    break;
                }
            }
        }
        cancel.store(true, Ordering::SeqCst);
        let _ = worker.join();
        // The worker sends its final counters after stopping. Drain messages
        // that raced with cancellation so a late DXGI event is not discarded.
        while let Ok(message) = receiver.try_recv() {
            handle_graphics_message(message, &mut swap_chain_pid, &mut monitor_ended);
        }

        if swap_chain_pid.is_some() {
            println!("Graphics initialization milestone confirmed. Potato Graphics can now exit.");
            return Ok(());
        }

        if !process_is_running(GAME_PROCESS)? {
            return Err("VALORANT process exited before a DXGI swap-chain event was observed. ETW diagnostics are logged above; check Riot/Vanguard or the game crash reason. Potato Graphics will remain open.".into());
        }
        println!(
            "{}; falling back to stable process detection.",
            if monitor_ended { "ETW monitoring ended without a DXGI event" } else { "No DXGI event was observed within 30 seconds" }
        );
    }

    println!("VALORANT launch confirmed by process detection. Potato Graphics can now exit.");
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_client_and_wait_for_game() -> Result<(), String> {
    Err("The Riot Client launcher is supported only on Windows.".into())
}
