use std::io::{self, Write};
use std::process;
const VERSION: &str = "0.2.0";

fn pause() {
    print!("\nPress Enter to return...");
    let _ = io::stdout().flush();
    let mut s = String::new();
    let _ = io::stdin().read_line(&mut s);
}
fn menu() {
    loop {
        println!("\n================================");
        println!("       POTATO GRAPHICS v{VERSION}");
        println!("================================");
        println!("[1] System status");
        println!("[2] Graphics presets");
        println!("[3] About");
        println!("[0] Exit");
        print!("Select: ");
        let _ = io::stdout().flush();
        let mut choice = String::new();
        if io::stdin().read_line(&mut choice).is_err() { break; }
        match choice.trim() {
            "1" => {
                println!("Platform: {} / {}", std::env::consts::OS, std::env::consts::ARCH);
                println!("NVAPI: not integrated yet");
                println!("Driver changes: disabled (safe mode)");
                pause();
            }
            "2" => {
                println!("Low, Medium, High, ValoCraft (planned only)");
                println!("Preset application is not available yet.");
                pause();
            }
            "3" => {
                println!("Potato Graphics {VERSION}");
                println!("Standalone Rust CLI with no third-party crate dependencies.");
                pause();
            }
            "0" | "q" | "Q" => { println!("Goodbye!"); break; }
            _ => { println!("Invalid option."); pause(); }
        }
    }
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        None => menu(),
        Some("help" | "--help" | "-h") => println!("Potato Graphics {VERSION}\nUsage: potato-graphics.exe [help|version|status|presets]"),
        Some("version" | "--version") => println!("{VERSION}"),
        Some("status") => { println!("Platform: {} / {}", std::env::consts::OS, std::env::consts::ARCH); println!("NVAPI: not integrated; no changes are made."); }
        Some("presets") => println!("Planned presets: low, medium, high, valocraft"),
        Some(other) => { eprintln!("Unknown command: {other}"); process::exit(2); }
    }
}