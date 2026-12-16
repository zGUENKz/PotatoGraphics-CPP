//! External, read-only graphics lifecycle monitor built on ETW.
//!
//! It only consumes events that Windows already emits. It opens no handle to the
//! game, injects nothing, hooks nothing and writes no NVIDIA setting.

pub mod errors;
pub mod events;
pub mod process;
pub mod providers;
pub mod state;

#[cfg(windows)]
mod etw;

use std::sync::{atomic::AtomicBool, Arc};
use std::time::Duration;

pub use errors::DetectorError;
pub use events::{DetectorEvent, Evidence, GraphicsKind};
pub use state::{Record, State, StopReason, Tracker};

pub const VALORANT_IMAGE: &str = "VALORANT-Win64-Shipping.exe";

#[derive(Clone, Debug)]
pub struct DetectorConfig {
    pub target_image: String,
    /// `None` waits until cancelled or the target exits.
    pub timeout: Option<Duration>,
    pub stop_when_target_exits: bool,
}

impl Default for DetectorConfig {
    fn default() -> Self {
        DetectorConfig {
            target_image: VALORANT_IMAGE.to_owned(),
            timeout: None,
            stop_when_target_exits: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Providers that could not be enabled, with the reason.
    pub unavailable: Vec<(&'static str, DetectorError)>,
    pub events_lost: u32,
    pub events_dropped: u32,
    pub decode_errors: u32,
}

/// Monitor until `cancel` is set, the timeout passes or the target exits.
/// Blocks the calling thread; `on_record` runs on that thread.
///
/// Start this before pressing Play: events emitted earlier are not replayed.
pub fn run(
    config: &DetectorConfig,
    cancel: Arc<AtomicBool>,
    on_record: impl FnMut(&Record),
) -> Result<Summary, DetectorError> {
    #[cfg(windows)]
    {
        etw::run(config, cancel, on_record)
    }
    #[cfg(not(windows))]
    {
        let _ = (config, cancel, on_record);
        Err(DetectorError::Unsupported)
    }
}

/// A flag set by Ctrl+C, Ctrl+Break or closing the console window.
#[cfg(windows)]
pub fn console_cancel_flag() -> Result<Arc<AtomicBool>, DetectorError> {
    etw::console_cancel_flag()
}
