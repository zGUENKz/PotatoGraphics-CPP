# Potato Graphics

**v0.3.0 — NVIDIA NVAPI DRS backup and restore.**

Lightweight standalone Rust CLI for Windows x64. No Rust installation or third-party Rust crates are required to run the release executable.

## Features

- Detect and initialize the NVIDIA NVAPI runtime.
- Open an NVIDIA Driver Settings (DRS) session and load the current profile database.
- Export the current NVIDIA driver profile database to a backup file.
- Import a previously exported backup and save it to the NVIDIA driver.
- Require explicit confirmation before backup or restore operations.
- Does not edit NVDRSDB0.BIN / NVDRSDB1.BIN directly.

## Menu

1. NVIDIA / DRS status
2. Backup NVIDIA driver profiles
3. Restore NVIDIA driver profiles
4. VALORANT preset (not implemented yet)
5. About
0. Exit

## Backup location

Default: `%USERPROFILE%\Documents\PotatoGraphics\nvidia-driver-backup.nvdrs`

You can also use commands:

```text
potato-graphics.exe status
potato-graphics.exe backup
potato-graphics.exe backup "D:\Backups\nvidia.nvdrs"
potato-graphics.exe restore
potato-graphics.exe restore "D:\Backups\nvidia.nvdrs"
```

Restore imports the saved NVIDIA DRS profile database and commits it to the driver. Keep a backup before making changes. NVAPI DRS support depends on a compatible NVIDIA driver and Windows 10 or later.

## Build

```text
cargo build --release --target x86_64-pc-windows-msvc
```

Output: `target\x86_64-pc-windows-msvc\release\potato-graphics.exe`

GitHub Actions builds and publishes the standalone EXE to the repository's Releases page.

## Current limitations

- The VALORANT graphics preset is not implemented in this version; no preset settings are applied.
- This version backs up and restores the driver profile database as a whole; it does not yet edit individual per-game settings.
- If NVAPI is unavailable, the program reports the error and makes no driver changes.
