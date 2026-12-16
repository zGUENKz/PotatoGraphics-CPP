use potato_graphics::detector::process::image_matches;
use potato_graphics::detector::{
    DetectorEvent as E, GraphicsKind as K, Record, State, Tracker, VALORANT_IMAGE,
};

fn start(pid: u32, image: &str, timestamp: u64) -> E {
    E::ProcessStart {
        pid,
        image: image.into(),
        timestamp,
    }
}
fn gfx(pid: u32, timestamp: u64) -> E {
    E::Graphics {
        pid,
        kind: K::D3d11DeviceCreated,
        object: 1,
        timestamp,
    }
}

#[test]
fn image_names_match_exactly_ignoring_case() {
    assert!(image_matches(
        r"\Device\V1\x\valorant-win64-shipping.EXE",
        VALORANT_IMAGE
    ));
    assert!(image_matches(VALORANT_IMAGE, VALORANT_IMAGE));
    assert!(!image_matches(r"C:\x\VALORANT.exe", VALORANT_IMAGE));
    assert!(!image_matches(
        r"C:\x\fake-VALORANT-Win64-Shipping.exe",
        VALORANT_IMAGE
    ));
    assert!(!image_matches(r"C:\x\", ""));
}

#[test]
fn unrelated_processes_are_ignored() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    assert!(t.handle(start(5, r"C:\other.exe", 1)).is_empty());
    assert!(t.handle(gfx(5, 2)).is_empty());
    assert!(t
        .handle(E::ProcessStop {
            pid: 5,
            timestamp: 3
        })
        .is_empty());
    assert_eq!(t.state(), State::Idle);
}

#[test]
fn multiple_game_processes_are_tracked_separately() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    t.handle(start(1, VALORANT_IMAGE, 10));
    t.handle(start(2, VALORANT_IMAGE, 11));
    assert_eq!(
        t.handle(gfx(2, 12)),
        vec![Record::Graphics {
            pid: 2,
            kind: K::D3d11DeviceCreated,
            timestamp: 12
        }]
    );
    assert_eq!(t.process_state(1), State::MonitoringGraphicsEvents);
    assert_eq!(t.process_state(2), State::GraphicsDeviceEventDetected);
    t.handle(E::ProcessStop {
        pid: 2,
        timestamp: 13,
    });
    assert_eq!(t.state(), State::MonitoringGraphicsEvents);
    assert!(!t.all_targets_exited());
}

#[test]
fn graphics_event_delivered_before_process_start_is_kept() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    assert!(t.handle(gfx(7, 101)).is_empty());
    let records = t.handle(start(7, VALORANT_IMAGE, 100));
    assert_eq!(records.len(), 2);
    assert!(matches!(
        records[1],
        Record::Graphics {
            pid: 7,
            timestamp: 101,
            ..
        }
    ));
}

#[test]
fn reused_pid_does_not_inherit_older_events() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    t.handle(gfx(7, 50));
    assert_eq!(t.handle(start(7, VALORANT_IMAGE, 100)).len(), 1);
    assert!(t.handle(gfx(7, 99)).is_empty());
}

#[test]
fn lost_stop_event_is_recovered_on_pid_reuse() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    t.handle(start(7, VALORANT_IMAGE, 100));
    t.handle(gfx(7, 101));
    let records = t.handle(start(7, VALORANT_IMAGE, 500));
    assert!(matches!(records[0], Record::ProcessExited { pid: 7, .. }));
    assert_eq!(t.handle(gfx(7, 501)).len(), 1);
}

#[test]
fn pending_buffer_is_bounded() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    t.handle(gfx(7, 101));
    for pid in 100..200 {
        t.handle(gfx(pid, 102));
    }
    assert_eq!(t.handle(start(7, VALORANT_IMAGE, 100)).len(), 1);
}
