# Potato Graphics

**v0.2.0 — Rust interactive CLI foundation.**

Double-click potato-graphics.exe to open the interactive menu. It stays open until Exit is selected. CLI commands remain available.

## Menu
- System status
- Graphics presets (planned only)
- About
- Exit

## Commands
- potato-graphics.exe
- potato-graphics.exe help
- potato-graphics.exe version
- potato-graphics.exe status
- potato-graphics.exe presets

## Build
Install stable Rust and the Windows MSVC target, then run:
cargo build --release --target x86_64-pc-windows-msvc

Output: target\x86_64-pc-windows-msvc\release\potato-graphics.exe

GitHub Actions builds the standalone EXE and uploads the PotatoGraphics-v0.2.0-Windows-x64 artifact.

## Notes
- No third-party crate dependencies.
- Release build uses size optimization, LTO, one codegen unit, abort-on-panic, and symbol stripping.
- NVAPI/DRS is not integrated yet. No NVIDIA settings are changed; presets are placeholders.
- Future driver-profile support will use official NVAPI DRS interfaces, never direct edits to NVDRSDB files.
