use potato_graphics::detector::{
    DetectorEvent as E, GraphicsKind as K, Record, State, StopReason, Tracker, VALORANT_IMAGE,
};

fn start(pid: u32, timestamp: u64) -> E {
    E::ProcessStart {
        pid,
        image: format!(r"\Device\HarddiskVolume3\Game\{VALORANT_IMAGE}"),
        timestamp,
    }
}
fn gfx(pid: u32, kind: K, object: u64, timestamp: u64) -> E {
    E::Graphics {
        pid,
        kind,
        object,
        timestamp,
    }
}

#[test]
fn process_launch_alone_is_not_a_graphics_event() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    assert_eq!(t.state(), State::Idle);
    t.handle(start(10, 100));
    assert_eq!(t.state(), State::MonitoringGraphicsEvents);
    t.handle(gfx(10, K::D3d11DeviceCreated, 1, 101));
    assert_eq!(t.state(), State::GraphicsDeviceEventDetected);
    assert_eq!(
        t.stop(StopReason::Cancelled),
        vec![Record::Stopped(StopReason::Cancelled)]
    );
    assert_eq!(t.state(), State::MonitoringStopped);
}

#[test]
fn duplicates_are_filtered_until_the_object_is_destroyed() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    t.handle(start(10, 100));
    assert_eq!(t.handle(gfx(10, K::D3d11DeviceCreated, 1, 101)).len(), 1);
    assert_eq!(t.handle(gfx(10, K::D3d11DeviceCreated, 1, 102)).len(), 0);
    assert_eq!(t.handle(gfx(10, K::D3d11DeviceCreated, 2, 103)).len(), 1);
    assert_eq!(t.handle(gfx(10, K::D3d11DeviceDestroyed, 1, 104)).len(), 1);
    assert_eq!(t.handle(gfx(10, K::D3d11DeviceCreated, 1, 105)).len(), 1);
    assert_eq!(t.handle(gfx(10, K::D3d11DeviceDestroyed, 1, 106)).len(), 1);
    assert!(t.handle(start(10, 100)).is_empty());
}

#[test]
fn termination_returns_to_idle() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    assert!(!t.all_targets_exited());
    t.handle(start(10, 100));
    assert_eq!(
        t.handle(E::ProcessStop {
            pid: 10,
            timestamp: 200
        }),
        vec![Record::ProcessExited {
            pid: 10,
            timestamp: 200
        }]
    );
    assert_eq!(t.state(), State::Idle);
    assert!(t.all_targets_exited());
    assert!(t.handle(gfx(10, K::D3d11DeviceCreated, 1, 201)).is_empty());
}

#[test]
fn nothing_is_reported_after_stop() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    t.stop(StopReason::SessionError);
    assert!(t.handle(start(10, 100)).is_empty());
    assert!(t.add_running(11, 1).is_empty());
    assert!(t.stop(StopReason::Cancelled).is_empty());
}

#[test]
fn already_running_process_is_flagged_once() {
    let mut t = Tracker::new(VALORANT_IMAGE);
    assert_eq!(
        t.add_running(10, 50),
        vec![Record::ProcessDetected {
            pid: 10,
            timestamp: 50,
            already_running: true
        }]
    );
    assert!(t.handle(start(10, 40)).is_empty());
}
