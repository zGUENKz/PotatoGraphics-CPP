//! Stand-alone runner for testing the detector before it is wired into the CLI.
//!
//!     cargo run --release --example detect -- [image.exe] [timeout-seconds]
//!
//! Run from an administrator terminal.

#[cfg(windows)]
fn main() {
    use potato_graphics::detector::{self, DetectorConfig, Record};
    use std::time::Duration;

    let mut args = std::env::args().skip(1);
    let mut config = DetectorConfig::default();
    if let Some(image) = args.next() {
        config.target_image = image;
    }
    if let Some(seconds) = args.next() {
        match seconds.parse() {
            Ok(s) => config.timeout = Some(Duration::from_secs(s)),
            Err(_) => {
                eprintln!("timeout must be a whole number of seconds");
                std::process::exit(2);
            }
        }
    }

    let result = detector::console_cancel_flag().and_then(|cancel| {
        detector::run(&config, cancel, |record| match record {
            Record::Ready => println!("Monitoring {}. Ctrl+C stops.", config.target_image),
            Record::ProcessDetected {
                pid,
                timestamp,
                already_running,
            } => println!(
                "{timestamp} pid {pid}: Process detected{}",
                if *already_running {
                    " (was already running; earlier events are not seen)"
                } else {
                    ""
                }
            ),
            Record::Graphics {
                pid,
                kind,
                timestamp,
            } => {
                println!("{timestamp} pid {pid}: {}", kind.label())
            }
            Record::ProcessExited { pid, timestamp } => println!("{timestamp} pid {pid}: exited"),
            Record::Stopped(reason) => println!("Stopped: {reason:?}"),
        })
    });
    match result {
        Ok(summary) => println!("{summary:?}"),
        Err(error) => {
            eprintln!("ERROR: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The detector runs only on Windows.");
    std::process::exit(1);
}
