# Potato Graphics

**v0.6.8 — Read-only DRS diagnostics.**

Lightweight standalone Rust CLI for Windows x64. No Rust installation or third-party Rust crates are required to run the release executable.

## Features

- Detect and initialize the NVIDIA NVAPI runtime.
- Inspect the VALORANT application profile without changing it.
- Export and restore NVIDIA driver profile backups.
- Apply VALORANT Low / Medium / High LOD presets through NVIDIA DRS.
- Set Antialiasing - Transparency Supersampling to `0x08` (Replay Mode All) and Driver Controlled LOD Bias to `0x00`.
- Automatically export and verify a non-empty timestamped full DRS backup before applying a preset.
- Verify all three requested DRS values again in a **new DRS session** after saving, rather than relying only on same-session readback.
- Launch the official Riot Client and wait for `VALORANT-Win64-Shipping.exe` to appear for three consecutive checks before Potato Graphics exits.
- Keep Potato Graphics open and show a timeout error if the game process does not appear within 10 minutes.
- Block DRS preset application and backup restoration while Riot Client helper processes or VALORANT are running.
- No private Riot API automation, input automation, injection, process hiding, or Vanguard interaction.
- Does not edit NVDRSDB0.BIN / NVDRSDB1.BIN directly.

## Logs

Every application run creates a separate diagnostic log and flushes each output/event to disk, so the log remains available even when the auto-exit flow closes Potato Graphics after VALORANT is detected. Logs are stored at `%LOCALAPPDATA%\\PotatoGraphics\\Logs\\` (or the Windows temporary directory if Local AppData is unavailable). The log includes menu selections, confirmation responses, console output, NVAPI/DRS status messages, backup paths, launcher milestones, and errors. Logs can contain Windows file paths and driver-profile details; review them before sharing.

## Menu

1. NVIDIA / DRS status
2. Backup NVIDIA driver profiles
3. Restore NVIDIA driver profiles
4. VALORANT NVIDIA preset
5. Inspect VALORANT NVIDIA profile (read-only)
6. Launch Riot Client (wait for VALORANT, then exit)
7. Apply preset + wait for VALORANT (auto-exit)
8. About
9. Save DRS diagnostic report (read-only)
0. Exit

## Commands

```text
potato-graphics.exe status
potato-graphics.exe inspect
potato-graphics.exe diagnose [label]
potato-graphics.exe backup
potato-graphics.exe backup "D:\\Backups\\nvidia.nvdrs"
potato-graphics.exe preset low
potato-graphics.exe preset medium
potato-graphics.exe preset high
potato-graphics.exe launch
potato-graphics.exe restore
potato-graphics.exe restore "D:\\Backups\\nvidia.nvdrs"
```

Default backup: `%USERPROFILE%\\Documents\\PotatoGraphics\\nvidia-driver-backup.nvdrs`.

Restore first creates and verifies a timestamped safety backup before importing the selected database. If that backup cannot be created or verified, restore is cancelled.

## VALORANT profile selection

Potato Graphics asks NVAPI DRS which profile owns `VALORANT-Win64-Shipping.exe`. It treats only the documented `NVAPI_EXECUTABLE_NOT_FOUND` result as an absent application; ambiguous executable matches and other NVAPI errors stop the operation without writing settings. When DRS resolves the executable to the Global profile, Potato Graphics identifies Global by comparing its profile handle with `NvAPI_DRS_GetBaseProfile`, moves the exact application record to the dedicated `Valorant` profile, and verifies the resulting owner and all three settings in a fresh DRS session. Existing named VALORANT profiles are edited in place.

The current lookup uses the executable name used by the HiddenDisplay reference. NVIDIA recommends a fully qualified executable path where available; if the driver reports an ambiguous match, Potato Graphics fails closed rather than guessing which profile to modify.

## Avoiding redundant profile writes

Before applying a preset, Potato Graphics reads each target setting from the selected DRS profile. If all requested values already match, it skips `DRS_SetSetting` and `DRS_SaveSettings` entirely (while still performing the fresh-session verification). This avoids needlessly marking the driver profile as changed on repeated runs. If any value or the application-profile ownership must change, the required DRS changes are saved normally.

## Read-only diagnostic report

`diagnose` enumerates every DRS profile and records which ones register `VALORANT-Win64-Shipping.exe`, the three target values and where each is inherited from, the driver version, database file times and running Riot processes. It writes to `Documents\\PotatoGraphics\\diagnostics\\` and changes no NVIDIA setting. The VALORANT "Driver configuration has changed" warning is **not** known to be fixed; see [the investigation](docs/DRIVER_CONFIG_WARNING_INVESTIGATION.md).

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

## Build

```text
cargo build --release --target x86_64-pc-windows-msvc
```

GitHub Actions builds and publishes the standalone Windows x64 executable to Releases.

## Optional Direct3D telemetry tool

The release also includes a separate `potato-graphics-detector-windows-x64.exe` utility, implemented as a read-only Windows ETW consumer. It reports VALORANT process lifecycle and observed Direct3D 11 / DXGI graphics events. It is independent of the main Potato Graphics menu and does not change NVIDIA profiles, inject into the game, or alter Vanguard.

- Run this separate tool from an elevated terminal (Administrator).
- Start it before launching VALORANT; it cannot replay events from before monitoring begins.
- It does not monitor Direct3D 12 and a detected D3D11 device does not prove that game rendering has started or that an NVIDIA setting was applied.
- If telemetry is unavailable or permissions are insufficient, the detector reports the error rather than changing system security settings.
- This tool is optional; the main `potato-graphics-windows-x64.exe` workflow and its auto-exit behavior remain unchanged.

See [docs/DIRECT3D_DETECTOR.md](docs/DIRECT3D_DETECTOR.md) for event meanings, validation evidence, limits, and remaining hardware tests.
