use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectorError {
    Unsupported,
    /// ETW needs an elevated process (some providers also allow the
    /// "Performance Log Users" group).
    AccessDenied {
        call: &'static str,
    },
    /// Another detector instance in this logon session is running.
    AlreadyRunning,
    ProviderMissing(&'static str),
    Api {
        call: &'static str,
        status: u32,
    },
    /// The trace consumer ended without being asked to.
    SessionEnded {
        status: u32,
    },
}

impl DetectorError {
    pub fn from_status(call: &'static str, status: u32) -> Self {
        match status {
            5 => DetectorError::AccessDenied { call }, // ERROR_ACCESS_DENIED
            _ => DetectorError::Api { call, status },
        }
    }
}

impl fmt::Display for DetectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DetectorError::Unsupported => write!(f, "the detector runs only on Windows"),
            DetectorError::AccessDenied { call } => {
                write!(
                    f,
                    "{call}: access denied; run Potato Graphics as administrator"
                )
            }
            DetectorError::AlreadyRunning => write!(f, "another detector is already running"),
            DetectorError::ProviderMissing(name) => {
                write!(f, "ETW provider {name} is not registered on this system")
            }
            DetectorError::Api { call, status } => write!(f, "{call} failed with status {status}"),
            DetectorError::SessionEnded { status } => {
                write!(f, "the ETW session ended unexpectedly (status {status})")
            }
        }
    }
}

impl std::error::Error for DetectorError {}
