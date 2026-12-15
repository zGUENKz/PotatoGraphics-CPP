# Potato Graphics

**v0.5.3 — one-shot Riot Client launcher and DRS write protection.**

Lightweight standalone Rust CLI for Windows x64. No Rust installation or third-party Rust crates are required to run the release executable.

## Features

- Detect and initialize the NVIDIA NVAPI runtime.
- Open an NVIDIA Driver Settings (DRS) session and load the current profile database.
- Inspect the VALORANT application profile and read the three managed DRS DWORD values without changing them.
- Report whether the VALORANT executable is linked to an NVIDIA application profile.
- Export the current NVIDIA driver profile database to a backup file.
- Import a previously exported backup and save it to the NVIDIA driver.
- Apply VALORANT Low / Medium / High / ValoCraft LOD presets through NVIDIA DRS.
- Automatically export a timestamped full DRS backup before applying a preset.
- Find the VALORANT executable profile, or create a dedicated `Valorant` profile when needed.
- Require explicit confirmation before backup or restore operations.
- Launches the official Riot Client with VALORANT launch parameters and waits for the game process.\n- Watches for VALORANT exit; it does not automate login, click Play, inject code, hide processes, or interact with Vanguard.\n- Blocks NVIDIA preset application and backup restoration while VALORANT is running. Both Riot Client and the VALORANT process must be closed before either operation can write to DRS.\n- Does not edit NVDRSDB0.BIN / NVDRSDB1.BIN directly.

## Menu

1. NVIDIA / DRS status
2. Backup NVIDIA driver profiles
3. Restore NVIDIA driver profiles
4. VALORANT NVIDIA preset (Low / Medium / High / ValoCraft)
5. Inspect VALORANT NVIDIA profile (read-only)
6. Launch Riot Client + watch VALORANT\n7. About
0. Exit

## Backup location

Default: `%USERPROFILE%\Documents\PotatoGraphics\nvidia-driver-backup.nvdrs`

You can also use commands:

```text
potato-graphics.exe status
potato-graphics.exe inspect
potato-graphics.exe backup
potato-graphics.exe backup "D:\Backups\nvidia.nvdrs"
potato-graphics.exe preset low
potato-graphics.exe preset medium
potato-graphics.exe preset high
potato-graphics.exe preset valocraft

potato-graphics.exe restore
potato-graphics.exe restore "D:\Backups\nvidia.nvdrs"
```

Restore first exports the currently active NVIDIA DRS profile database to a timestamped `pre-restore-*.nvdrs` safety backup under `Documents\\PotatoGraphics`, verifies that the file is non-empty, and only then imports the selected backup. If the safety backup cannot be created or verified, restore is cancelled without changing driver settings. NVAPI DRS support depends on a compatible NVIDIA driver and Windows 10 or later.

## Build

```text
cargo build --release --target x86_64-pc-windows-msvc
```

Output: `target\x86_64-pc-windows-msvc\release\potato-graphics.exe`

GitHub Actions builds and publishes the standalone EXE to the repository's Releases page.

## Riot Client launcher\n\nThe launcher starts `RiotClientServices.exe` from standard installation locations using `--launch-product=valorant --launch-patchline=live`. Sign in and press Play in the official Riot Client window. Potato Graphics then waits for `VALORANT-Win64-Shipping.exe` and watches until it exits. The watcher is read-only and does not guarantee that NVIDIA driver settings are honored by the game; it only reports the profile data when you run `inspect`. Apply or restore NVIDIA profiles only while the game is closed.\n\n## Current limitations

- Presets write three NVIDIA DRS DWORD settings to the VALORANT application profile: Transparency Supersampling Replay Mode, Driver Controlled LOD Bias Off, and Texture Filtering LOD Bias. Values are based on the HiddenDisplay reference implementation.
- Preset application first exports a timestamped full DRS backup under `Documents\\PotatoGraphics`.
- Restore now creates and verifies a timestamped pre-restore backup before importing a saved database.
- DRS settings and available values can vary by driver version; verify the result in NVIDIA Profile Inspector / NVIDIA Control Panel after applying.
- Profile inspection is read-only; it never creates a profile or writes settings.
- NVAPI entry points are resolved before initialization; a missing function releases the loaded DLL without leaving a partially initialized API instance.
- If NVAPI is unavailable, the program reports the error and makes no driver changes.
