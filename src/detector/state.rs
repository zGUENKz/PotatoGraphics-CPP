//! Correlates events with target PIDs and tracks the detector state.

use std::collections::{HashMap, HashSet, VecDeque};

use super::events::{DetectorEvent, GraphicsKind};
use super::process::image_matches;

/// Graphics events held while their process start has not been delivered yet
/// (ETW does not guarantee ordering between per-CPU buffers).
const PENDING_LIMIT: usize = 64;
/// Upper bound on remembered objects per process.
const SEEN_LIMIT: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    ValorantProcessDetected,
    MonitoringGraphicsEvents,
    GraphicsDeviceEventDetected,
    MonitoringStopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Cancelled,
    TargetExited,
    TimedOut,
    SessionError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// The trace is running and events are being consumed.
    Ready,
    ProcessDetected {
        pid: u32,
        timestamp: u64,
        already_running: bool,
    },
    Graphics {
        pid: u32,
        kind: GraphicsKind,
        timestamp: u64,
    },
    ProcessExited {
        pid: u32,
        timestamp: u64,
    },
    Stopped(StopReason),
}

#[derive(Default)]
struct Process {
    started: u64,
    saw_graphics: bool,
    seen: HashSet<(GraphicsKind, u64)>,
}

pub struct Tracker {
    target: String,
    processes: HashMap<u32, Process>,
    pending: VecDeque<(u32, GraphicsKind, u64, u64)>,
    stopped: bool,
    any_detected: bool,
}

impl Tracker {
    pub fn new(target: &str) -> Self {
        Tracker {
            target: target.to_owned(),
            processes: HashMap::new(),
            pending: VecDeque::new(),
            stopped: false,
            any_detected: false,
        }
    }

    pub fn state(&self) -> State {
        if self.stopped {
            State::MonitoringStopped
        } else if self.processes.values().any(|p| p.saw_graphics) {
            State::GraphicsDeviceEventDetected
        } else if !self.processes.is_empty() {
            State::MonitoringGraphicsEvents
        } else {
            State::Idle
        }
    }

    /// State of one process. `ValorantProcessDetected` is momentary: a tracked
    /// process is monitored from the instant it is detected.
    pub fn process_state(&self, pid: u32) -> State {
        match self.processes.get(&pid) {
            _ if self.stopped => State::MonitoringStopped,
            Some(p) if p.saw_graphics => State::GraphicsDeviceEventDetected,
            Some(_) => State::MonitoringGraphicsEvents,
            None => State::Idle,
        }
    }

    /// True once at least one target was seen and all of them have exited.
    pub fn all_targets_exited(&self) -> bool {
        self.any_detected && self.processes.is_empty()
    }

    /// Register a target found by snapshot (start time unknown).
    pub fn add_running(&mut self, pid: u32, timestamp: u64) -> Vec<Record> {
        self.add(pid, 0, timestamp, true)
    }

    fn add(
        &mut self,
        pid: u32,
        started: u64,
        timestamp: u64,
        already_running: bool,
    ) -> Vec<Record> {
        if self.stopped || self.processes.contains_key(&pid) {
            return Vec::new();
        }
        self.processes.insert(
            pid,
            Process {
                started,
                ..Process::default()
            },
        );
        self.any_detected = true;
        let mut out = vec![Record::ProcessDetected {
            pid,
            timestamp,
            already_running,
        }];
        let pending = std::mem::take(&mut self.pending);
        for (event_pid, kind, object, at) in pending {
            if event_pid != pid {
                self.pending.push_back((event_pid, kind, object, at));
            } else if at >= started {
                // An older timestamp belongs to a previous owner of this PID.
                out.extend(self.graphics(pid, kind, object, at));
            }
        }
        out
    }

    fn graphics(&mut self, pid: u32, kind: GraphicsKind, object: u64, at: u64) -> Option<Record> {
        let process = self.processes.get_mut(&pid)?;
        if at < process.started {
            return None;
        }
        // A destroy ends the object's lifetime, so its address may be reused.
        let ends = match kind {
            GraphicsKind::D3d11DeviceDestroyed => Some(GraphicsKind::D3d11DeviceCreated),
            GraphicsKind::KernelDeviceStop => Some(GraphicsKind::KernelDeviceStart),
            _ => None,
        };
        if let Some(start) = ends {
            process.seen.remove(&(start, object));
        } else {
            let opposite = match kind {
                GraphicsKind::D3d11DeviceCreated => Some(GraphicsKind::D3d11DeviceDestroyed),
                GraphicsKind::KernelDeviceStart => Some(GraphicsKind::KernelDeviceStop),
                _ => None,
            };
            if let Some(stop) = opposite {
                process.seen.remove(&(stop, object));
            }
        }
        if process.seen.len() >= SEEN_LIMIT {
            process.seen.clear();
        }
        if !process.seen.insert((kind, object)) {
            return None;
        }
        process.saw_graphics = true;
        Some(Record::Graphics {
            pid,
            kind,
            timestamp: at,
        })
    }

    pub fn handle(&mut self, event: DetectorEvent) -> Vec<Record> {
        if self.stopped {
            return Vec::new();
        }
        match event {
            DetectorEvent::ProcessStart {
                pid,
                image,
                timestamp,
            } => {
                if image_matches(&image, &self.target) {
                    // A new start for a tracked PID means its stop event was lost.
                    let mut out = Vec::new();
                    if self
                        .processes
                        .get(&pid)
                        .is_some_and(|p| p.started != 0 && p.started != timestamp)
                    {
                        self.processes.remove(&pid);
                        out.push(Record::ProcessExited { pid, timestamp });
                    }
                    out.extend(self.add(pid, timestamp, timestamp, false));
                    out
                } else {
                    self.pending.retain(|p| p.0 != pid);
                    Vec::new()
                }
            }
            DetectorEvent::ProcessStop { pid, timestamp } => {
                self.pending.retain(|p| p.0 != pid);
                match self.processes.remove(&pid) {
                    Some(_) => vec![Record::ProcessExited { pid, timestamp }],
                    None => Vec::new(),
                }
            }
            DetectorEvent::Graphics {
                pid,
                kind,
                object,
                timestamp,
            } => {
                if self.processes.contains_key(&pid) {
                    self.graphics(pid, kind, object, timestamp)
                        .into_iter()
                        .collect()
                } else {
                    if self.pending.len() == PENDING_LIMIT {
                        self.pending.pop_front();
                    }
                    self.pending.push_back((pid, kind, object, timestamp));
                    Vec::new()
                }
            }
        }
    }

    /// Stop monitoring. Later events are ignored; repeated calls return nothing.
    pub fn stop(&mut self, reason: StopReason) -> Vec<Record> {
        if self.stopped {
            return Vec::new();
        }
        self.stopped = true;
        self.processes.clear();
        self.pending.clear();
        vec![Record::Stopped(reason)]
    }
}
