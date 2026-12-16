# Direct3D device detector

A read-only ETW consumer in `src/detector/`. It opens no handle to the game,
injects and hooks nothing, and writes no NVIDIA setting.

## What each result means

| Source event | Reported as |
|---|---|
| Kernel-Process 1 / 2 | Process detected / exited |
| Direct3D11 3 (`DeviceStart`) | **Confirmed Direct3D 11 device creation** |
| Direct3D11 4 | Direct3D-related event (device destroyed) |
| DXGI 10 (swap chain) | Direct3D-related event |
| DxgKrnl 27 / 28 | Graphics device lifecycle event only |

Direct3D11 event 3 is logged by `d3d11.dll` in the creating process and carries
the `ID3D11Device` pointer. A confirmation does **not** say that this is the
game's main render device (programs may create short-lived probe devices), that
rendering has started, or that any NVIDIA setting was applied.

Direct3D 12 is not monitored: no D3D12 device event schema was verified. A game
running on D3D12 would show only DXGI and DxgKrnl events. In the first VALORANT
run below, the game created D3D11 devices, some of which stayed alive.

State flow: `Idle` -> `MonitoringGraphicsEvents` -> `GraphicsDeviceEventDetected`
-> `MonitoringStopped`. Detection and the start of monitoring happen together, so
`ValorantProcessDetected` is never held as a separate state. When all game
processes exit, the tracker returns to `Idle`.

Event IDs and field names were checked against the Windows 10 18990 manifests
(github.com/repnz/etw-providers-docs). Fields are read by name with TDH.

## Requirements and limits

- Run elevated. Otherwise `DetectorError::AccessDenied` is returned (this path
  has not been exercised on a non-admin Windows account).
- Start before pressing Play. Events from before the session are not replayed.
- One instance per logon session. A session left by a killed process is stopped
  and recreated on the next run.
- A missing or refused graphics provider is listed in `Summary::unavailable`.
  Kernel-Process is mandatory.
- No events is not proof that no device was created: check `events_lost`,
  `events_dropped` and `decode_errors`.
- CPU and RAM use have not been measured.

## Testing

CI (`.github/workflows/detector.yml`, `windows-latest`) runs the unit tests and a
live test: a probe process creates a D3D11 device on the WARP software adapter,
and the detector must report its start, the confirmed device and its exit.

### First VALORANT run (2026-12-16, project owner's PC)

One run of the CI build of `cac5e68`, as administrator. Times are seconds after
"Process detected".

| Time | Events |
|---|---|
| 15.2, 15.3 | Two D3D11 devices, each destroyed within 1 ms |
| 17.6 | D3D11 device that was not destroyed straight away |
| 21.5 | DXGI swap chain |
| 34.2 | D3D11 device destroyed within 2 ms |
| 53.6 | Another D3D11 device that was not destroyed straight away |
| 105.1 | One D3D11 device destroyed |
| 105.7 | Process exited; detector stopped by itself |

`unavailable` was empty; `events_lost`, `events_dropped` and `decode_errors`
were all 0. Creations and destructions are paired by order and timing, because
object addresses are not printed. It was not reported whether the game behaved
normally or showed a Vanguard message.

### Still to test

1. More VALORANT runs, including a full match.
2. Whether the game behaves normally and Vanguard or Riot shows no objection
   with an ETW session active.
3. NVIDIA DRS values before and after a game launch (menu item 5).
4. Behaviour without administrator rights.
5. CPU and memory use during a match.
6. Ctrl+C and closing the window: `logman query -ets` should not list
   `PotatoGraphicsDetector` afterwards.

## Integration (v0.6.6)

`launcher.rs` starts this read-only ETW consumer before launching Riot Client. It waits for the target process and then prefers a DXGI swap-chain event correlated to VALORANT. The monitor no longer stops automatically when one target process exits: it keeps listening through the 30-second observation window so a short-lived bootstrap process can exit and a replacement game process can still be observed. Process start/exit records, D3D11 device events, DXGI events, provider availability, and ETW loss/decode counters are written to the persistent log.

If ETW cannot start (for example, permissions/provider availability) or no swap-chain event is observed within 30 seconds, it falls back to the existing stable process check only if the game process is still running. If the process has exited, it reports that separately and keeps Potato Graphics open; this does not diagnose the cause of the game exit. The monitor is cancelled and joined before Potato Graphics exits or returns an error. No NVIDIA DLL access, ACL, file, or Vanguard state is changed.

The library target is `potato_graphics`.

```rust
use potato_graphics::detector::{self, DetectorConfig, Record};
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc};
use std::time::Duration;

// After the DRS preset is applied and verified, before starting Riot Client:
let cancel = Arc::new(AtomicBool::new(false));
let (ready_tx, ready_rx) = mpsc::channel();
let flag = cancel.clone();
let worker = std::thread::spawn(move || {
    let config = DetectorConfig {
        timeout: Some(Duration::from_secs(900)),
        ..Default::default()
    };
    detector::run(&config, flag, move |record| {
        println!("{record:?}");
        if *record == Record::Ready {
            let _ = ready_tx.send(());
        }
    })
});
// An error means the detector failed to start. Launch anyway.
let _ = ready_rx.recv();

if let Err(error) = launcher::launch_client_and_wait_for_game() {
    cancel.store(true, Ordering::SeqCst);
    println!("ERROR: {error}");
}
match worker.join() {
    Ok(Ok(summary)) => println!("{summary:?}"),
    Ok(Err(error)) => println!("Detector unavailable: {error}"),
    Err(_) => println!("Detector thread panicked"),
}
// Then run the read-only audit (nvapi::inspect_valorant). Write nothing.
```

The standalone detector example below runs until the game exits or the timeout passes. The integrated v0.6.5 launcher instead stops the ETW session as soon as it observes a correlated DXGI swap-chain event, with a 30-second observation window and a process-only fallback.

Do not treat the first `D3d11DeviceCreated` as "the game is ready": the first two
devices in the VALORANT run were destroyed at once. The DXGI swap-chain record is
a better candidate (21.5 s in that run). This rests on one run, so keep a timeout.

## HiddenDisplay investigation

Checked at commit `d9d8247`. This adds to the source review in PR #7
(`docs/HIDDEN_DISPLAY_D3D_DLL_INVESTIGATION.md`).

**Verified**

- None of the four log messages appears in the source, in any zlib-compressed
  entry of `public/HiddenDisplay.exe`, `build/build/HiddenDisplay.pkg` or
  `PYZ-00.pyz`, or as ASCII/UTF-16 text in the bundled
  `nvidiaProfileInspector.exe`. Nothing was executed or decompiled.
- The public EXE does not contain `src.nvidia_profile` or `src.gpu_detect`, so it
  has a different module set from the current source. The `.pkg` in `build/`
  does contain them, and it lacks the four messages too.
- Game launch: Riot Client's local API (port and password from its lockfile) is
  used to press Play. Process monitoring is `psutil` polling, every 50 ms while
  waiting and every 2 s while the game runs.
- NVIDIA profile changes: the bundled, patched NPI with `-applyExe`.
- Other behaviour: copies and deletes game `.pak` files after the process starts,
  writes registry tweaks and changes display settings. Potato Graphics should
  copy none of this.

**Possible, with no evidence either way**

- "DLL temporarily locked" could be an exclusive file handle or a temporary ACL
  change on an NVIDIA DLL, meant to stop it loading while the game creates its
  device.

**Unknown**

- Which DLL, which mechanism, its purpose, and how that build detects the
  Direct3D device.

**Safe alternative:** apply and verify the DRS profile before launch, then audit
it read-only after launch. DLL locking or ACL changes are not implemented and
should not be: they alter driver components that the game and Vanguard load.
