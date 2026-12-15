# Potato Graphics

**v0.5.4 — one-shot Riot Client launcher and DRS write protection.**

Lightweight standalone Rust CLI for Windows x64. No Rust installation or third-party Rust crates are required to run the release executable.

## Features

- Detect and initialize the NVIDIA NVAPI runtime.
- Inspect the VALORANT application profile without changing it.
- Export and restore NVIDIA driver profile backups.
- Apply VALORANT Low / Medium / High / ValoCraft LOD presets through NVIDIA DRS.
- Automatically export a timestamped full DRS backup before applying a preset.
- Launch the official Riot Client with VALORANT launch parameters, then exit immediately.
- Offer a combined preset-and-launch workflow.
- Block preset application and backup restoration while Riot Client helper processes or VALORANT are running.
- No background watcher, private Riot API automation, input automation, injection, process hiding, or Vanguard interaction.
- Does not edit NVDRSDB0.BIN / NVDRSDB1.BIN directly.

## Menu

1. NVIDIA / DRS status
2. Backup NVIDIA driver profiles
3. Restore NVIDIA driver profiles
4. VALORANT NVIDIA preset
5. Inspect VALORANT NVIDIA profile (read-only)
6. Launch Riot Client (Potato exits after launch)
7. Apply preset + launch Riot Client (auto-exit)
8. About
9. Apply low graphics preset (game settings)
10. Restore original game settings
0. Exit

## Commands

```text
potato-graphics.exe status
potato-graphics.exe inspect
potato-graphics.exe backup
potato-graphics.exe backup "D:\Backups\nvidia.nvdrs"
potato-graphics.exe preset low
potato-graphics.exe preset medium
potato-graphics.exe preset high
potato-graphics.exe preset valocraft
potato-graphics.exe graphics low
potato-graphics.exe graphics restore
potato-graphics.exe launch
potato-graphics.exe restore
potato-graphics.exe restore "D:\Backups\nvidia.nvdrs"
```

Default backup: `%USERPROFILE%\Documents\PotatoGraphics\nvidia-driver-backup.nvdrs`.

Restore first creates and verifies a timestamped safety backup before importing the selected database. If that backup cannot be created or verified, restore is cancelled.

## Low graphics preset

Sets quality keys in `GameUserSettings.ini` and `RiotUserSettings.ini` under `%LOCALAPPDATA%\VALORANT\Saved\Config` for every account. Resolution and keybinds are not changed. Originals are kept as `*.potato_backup` until restored. Restoring brings back the whole file, including any settings changed after the preset was applied. VALORANT may replace local values with cloud-synced settings; confirm the result in-game.

## Riot Client launcher

The launcher starts `RiotClientServices.exe` from standard Windows installation locations using `--launch-product=valorant --launch-patchline=live`, then Potato Graphics exits. Sign in and press Play in the official Riot Client interface. It does not stay resident or monitor the game. Fully exit Riot Client (including its background UI processes) and VALORANT before applying or restoring NVIDIA profiles.

DRS readback confirms stored profile values only; it does not prove that VALORANT uses those values in-game. Driver behavior and available settings can vary by NVIDIA driver version.

## Build

```text
cargo build --release --target x86_64-pc-windows-msvc
```

GitHub Actions builds and publishes the standalone Windows x64 executable to Releases.
