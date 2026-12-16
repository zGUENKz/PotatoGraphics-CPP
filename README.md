# Potato Graphics

**v0.6.3 — VALORANT profile resolution, fresh-session DRS verification, and read-only launch audit.**

Lightweight standalone Rust CLI for Windows x64. No Rust installation or third-party Rust crates are required to run the release executable.

## Features

- Detect and initialize the NVIDIA NVAPI runtime.
- Inspect the VALORANT application profile without changing it.
- Export and restore NVIDIA driver profile backups.
- Apply VALORANT Low / Medium / High / ValoCraft LOD presets through NVIDIA DRS.
- Set Antialiasing - Transparency Supersampling to `0x08` (Replay Mode All) and Driver Controlled LOD Bias to `0x00`.
- Automatically export a timestamped full DRS backup before applying a preset.
- Verify all three requested DRS values again in a **new DRS session** after saving, rather than relying only on same-session readback.
- Launch the official Riot Client and wait for `VALORANT-Win64-Shipping.exe` to appear for three consecutive checks before Potato Graphics exits.
- Keep Potato Graphics open and show a timeout error if the game process does not appear within 10 minutes.
- Optional post-launch audit: after VALORANT is detected, wait 25 seconds and read the VALORANT DRS profile again in a fresh session (read-only), approximating the timing observed in the supplied HiddenDisplay logs.
- Block DRS preset application and backup restoration while Riot Client helper processes or VALORANT are running.
- No private Riot API automation, input automation, injection, process hiding, or Vanguard interaction.
- Does not edit NVDRSDB0.BIN / NVDRSDB1.BIN directly.

## Menu

1. NVIDIA / DRS status
2. Backup NVIDIA driver profiles
3. Restore NVIDIA driver profiles
4. VALORANT NVIDIA preset
5. Inspect VALORANT NVIDIA profile (read-only)
6. Launch Riot Client (wait for VALORANT, then exit)
7. Apply preset + wait for VALORANT (auto-exit)
8. About
9. Launch VALORANT + delayed DRS audit (read-only)
0. Exit

## Commands

```text
potato-graphics.exe status
potato-graphics.exe inspect
potato-graphics.exe backup
potato-graphics.exe backup "D:\\Backups\\nvidia.nvdrs"
potato-graphics.exe preset low
potato-graphics.exe preset medium
potato-graphics.exe preset high
potato-graphics.exe preset valocraft
potato-graphics.exe launch
potato-graphics.exe launch-audit
potato-graphics.exe restore
potato-graphics.exe restore "D:\\Backups\\nvidia.nvdrs"
```

Default backup: `%USERPROFILE%\\Documents\\PotatoGraphics\\nvidia-driver-backup.nvdrs`.

Restore first creates and verifies a timestamped safety backup before importing the selected database. If that backup cannot be created or verified, restore is cancelled.

## DRS persistence verification

After writing the VALORANT profile, Potato Graphics closes the write session and opens a fresh DRS session. It reloads the driver settings and checks these raw DWORD values:

| Setting | ID | Expected value |
|---|---:|---:|
| Antialiasing - Transparency Supersampling (Replay Mode All) | `0x10D48A85` | `0x08` |
| Driver Controlled LOD Bias | `0x00638E8F` | `0x00` |
| Texture Filtering - LOD Bias | `0x00738E8F` | Selected preset |

This verifies that the values survived a fresh DRS session reload. It cannot guarantee that a future driver update, NVIDIA App action, profile import, or other external change will never overwrite them. Use the read-only Inspect option after a driver update or Windows restart to check the current stored values. DRS readback also does not prove that VALORANT uses those values in-game; driver behavior and available settings can vary by NVIDIA driver version.

## Riot Client launcher

The launcher starts `RiotClientServices.exe` from standard Windows installation locations using `--launch-product=valorant --launch-patchline=live`. Potato Graphics then remains in the foreground while you sign in and press Play in the official Riot Client interface. It exits only after `VALORANT-Win64-Shipping.exe` is detected for three consecutive one-second checks. If the game does not start within 10 minutes, it reports a timeout and stays open; Riot Client is left running. The launcher does not automate sign-in or Play, and does not interact with Vanguard.

Fully exit Riot Client (including its background UI processes) and VALORANT before applying or restoring NVIDIA profiles.

## Post-launch DRS audit

Use `launch-audit` (or menu option 9) to start Riot Client normally, wait until the real VALORANT game process is detected, then inspect the owning NVIDIA profile plus the three stored setting values in fresh DRS sessions at 0, 20, 25, and 30 seconds. The 20/25/30-second checkpoints are based on the intervals in the user's HiddenDisplay logs between process detection, the Direct3D-device message, and DLL-access-restored message. Potato Graphics does **not** claim to detect Direct3D device creation; these are time-based checkpoints only.

This audit is read-only: it does not write settings, lock or replace NVIDIA DLLs, modify Vanguard, or prevent another component from changing the profile. It records the values visible through NVAPI DRS at the audit time. A mismatch indicates that the stored profile values differ after launch and warrants further diagnosis; a match does not prove that the game consumed the settings or that they cannot change later.

## Build

```text
cargo build --release --target x86_64-pc-windows-msvc
```

GitHub Actions builds and publishes the standalone Windows x64 executable to Releases.
