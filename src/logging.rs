use std::{
    env,
    fs::{create_dir_all, OpenOptions},
    io::{self, Write},
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

static LOG_FILE: OnceLock<Mutex<std::fs::File>> = OnceLock::new();

pub struct LoggerGuard;

impl Drop for LoggerGuard {
    fn drop(&mut self) {
        record("LIFECYCLE", "application shutting down");
    }
}

#[cfg(windows)]
#[repr(C)]
struct WinSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(system_time: *mut WinSystemTime);
}

pub(crate) fn timestamp() -> String {
    #[cfg(windows)]
    unsafe {
        let mut value = WinSystemTime {
            year: 0, month: 0, day_of_week: 0, day: 0,
            hour: 0, minute: 0, second: 0, milliseconds: 0,
        };
        GetLocalTime(&mut value);
        return format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            value.year, value.month, value.day, value.hour,
            value.minute, value.second, value.milliseconds
        );
    }

    #[cfg(not(windows))]
    {
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        format!("unix.{}.{:03}", elapsed.as_secs(), elapsed.subsec_millis())
    }
}

fn record(level: &str, message: &str) {
    let Some(file) = LOG_FILE.get() else { return; };
    if let Ok(mut file) = file.lock() {
        let stamp = timestamp();
        for line in message.lines() {
            let _ = writeln!(file, "[{stamp}] [{level}] {line}");
        }
        if message.is_empty() {
            let _ = writeln!(file, "[{stamp}] [{level}]");
        }
        let _ = file.flush();
    }
}

pub fn event(message: &str) {
    record("EVENT", message);
}

pub fn console_line(message: &str) {
    {
        let mut stdout = io::stdout().lock();
        let _ = writeln!(stdout, "{message}");
        let _ = stdout.flush();
    }
    record("OUT", message);
}

pub fn console_print(message: &str) {
    {
        let mut stdout = io::stdout().lock();
        let _ = write!(stdout, "{message}");
        let _ = stdout.flush();
    }
    record("PROMPT", message);
}

pub fn console_error_line(message: &str) {
    {
        let mut stderr = io::stderr().lock();
        let _ = writeln!(stderr, "{message}");
        let _ = stderr.flush();
    }
    record("ERROR", message);
}

pub fn init() -> Result<(PathBuf, LoggerGuard), String> {
    let root = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local")))
        .unwrap_or_else(env::temp_dir);
    let directory = root.join("PotatoGraphics").join("Logs");
    create_dir_all(&directory).map_err(|e| format!("{} ({e})", directory.display()))?;

    let safe_stamp = timestamp()
        .replace(':', "-")
        .replace(' ', "_")
        .replace('.', "_");
    let path = directory.join(format!(
        "PotatoGraphics_{safe_stamp}_{}.log",
        std::process::id()
    ));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("{} ({e})", path.display()))?;
    LOG_FILE.set(Mutex::new(file))
        .map_err(|_| "Logger was already initialized.".to_string())?;

    record("SYSTEM", "Persistent file logging initialized.");
    record("SYSTEM", &format!("Log path: {}", path.display()));
    record("SYSTEM", &format!("Executable: {}", env::current_exe().unwrap_or_default().display()));
    record("SYSTEM", &format!("Working directory: {}", env::current_dir().unwrap_or_default().display()));
    Ok((path, LoggerGuard))
}
