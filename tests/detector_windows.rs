//! Real ETW test. Needs an elevated Windows session:
//!     cargo test --test detector_windows -- --ignored --nocapture
//!
//! A copy of this test binary is launched as the "game". It creates a real
//! Direct3D 11 device on the WARP software adapter, so no GPU is required.
#![cfg(windows)]

use potato_graphics::detector::{self, DetectorConfig, GraphicsKind, Record, StopReason};
use std::process::Command;
use std::sync::{atomic::AtomicBool, Arc};
use std::time::Duration;

const PROBE: &str = "pg-detector-probe.exe";

#[link(name = "d3d11")]
extern "system" {
    fn D3D11CreateDevice(
        adapter: *mut core::ffi::c_void,
        driver_type: u32,
        software: *mut core::ffi::c_void,
        flags: u32,
        levels: *const u32,
        level_count: u32,
        sdk_version: u32,
        device: *mut *mut core::ffi::c_void,
        level: *mut u32,
        context: *mut *mut core::ffi::c_void,
    ) -> i32;
}

/// Runs only inside the probe process.
#[test]
#[ignore]
fn probe_creates_a_device() {
    if std::env::var_os("PG_PROBE").is_none() {
        return;
    }
    std::thread::sleep(Duration::from_secs(1));
    let mut device = std::ptr::null_mut();
    let mut context = std::ptr::null_mut();
    let mut level = 0u32;
    // D3D_DRIVER_TYPE_WARP = 5, D3D11_SDK_VERSION = 7
    let hr = unsafe {
        D3D11CreateDevice(
            std::ptr::null_mut(),
            5,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            0,
            7,
            &mut device,
            &mut level,
            &mut context,
        )
    };
    assert!(hr >= 0, "D3D11CreateDevice failed: {hr:#x}");
    std::thread::sleep(Duration::from_secs(2));
}

#[test]
#[ignore]
fn detects_a_real_process_and_d3d11_device() {
    let exe = std::env::current_exe().unwrap();
    let probe = std::env::temp_dir().join(PROBE);
    std::fs::copy(&exe, &probe).unwrap();

    let config = DetectorConfig {
        target_image: PROBE.into(),
        timeout: Some(Duration::from_secs(60)),
        stop_when_target_exits: true,
    };
    let mut records = Vec::new();
    let mut child = None;
    let summary = detector::run(&config, Arc::new(AtomicBool::new(false)), |record| {
        println!("{record:?}");
        if *record == Record::Ready {
            child = Some(
                Command::new(&probe)
                    .args(["probe_creates_a_device", "--exact", "--ignored"])
                    .env("PG_PROBE", "1")
                    .spawn()
                    .unwrap(),
            );
        }
        records.push(record.clone());
    })
    .expect("detector failed");
    println!("{summary:?}");
    let mut child = child.expect("probe not started");
    let pid = child.id();
    assert!(child.wait().unwrap().success());

    assert!(records.iter().any(|r| matches!(r,
        Record::ProcessDetected { pid: p, already_running: false, .. } if *p == pid)));
    assert!(records.iter().any(|r| matches!(r,
        Record::Graphics { pid: p, kind: GraphicsKind::D3d11DeviceCreated, .. } if *p == pid)));
    assert!(records
        .iter()
        .any(|r| matches!(r, Record::ProcessExited { pid: p, .. } if *p == pid)));
    assert_eq!(
        records.last(),
        Some(&Record::Stopped(StopReason::TargetExited))
    );
    assert_eq!(summary.decode_errors, 0);

    // The session and mutex were released: a second run can start.
    let again = DetectorConfig {
        timeout: Some(Duration::from_secs(1)),
        ..config
    };
    detector::run(&again, Arc::new(AtomicBool::new(false)), |_| {}).expect("restart failed");
}
