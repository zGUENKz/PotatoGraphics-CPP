# HiddenDisplay D3D Device / NVIDIA DLL Lock Investigation

Date: 2026-12-16

## Scope

This note records what can be verified from the public HiddenDisplay `main` branch and the runtime log supplied by the Potato Graphics user. It deliberately separates source evidence from runtime-log inference. It does not claim that the public source contains the implementation shown in the log.

## Public-source inspection

Repository: https://github.com/chemg0d/HiddenDisplay

Inspected files:
- `main.py`
- `src/main_window.py`
- `src/game_launcher.py`
- `src/fps_optimizer.py`
- `src/graphics_preset.py`
- `src/nvidia_profile.py`
- `src/stretch.py`
- `docs/ENGINE.md`
- `docs/PROJECT_FLOW_EN.txt`
- PyInstaller build manifests: `build/build/Analysis-00.toc`, `build/build/EXE-00.toc`, and `build/build/PKG-00.toc`

Findings:
1. The public Python source does not contain the log messages `Reduce graphics: ...`, `NVIDIA DLL temporarily locked`, `this launch created its Direct3D device`, or `NVIDIA DLL access restored`.
2. The inspected source does not contain recognizable Direct3D device creation probes or APIs such as `D3D11CreateDevice`, `D3D12CreateDevice`, `CreateDXGIFactory`, or a DXGI/D3D hook.
3. `src/nvidia_profile.py` applies three NVIDIA DRS settings by invoking the bundled patched `nvidiaProfileInspector.exe` with `-applyExe`. It documents profile resolution by `VALORANT-Win64-Shipping.exe`, and fallback creation of a `Valorant` profile when the executable is only in the Global profile.
4. `src/stretch.py` has ordinary read-only handling for VALORANT configuration files. Its comments explicitly say the game settings files should not remain read-only because the game must save other preferences. This is unrelated to NVIDIA DLL access.
5. The PyInstaller manifests show that the executable packages the Python application modules and the bundled NPI executable. They do not reveal the missing runtime implementation.

## Runtime-log evidence supplied by the user

The log contains this sequence:
- 00:43:33 — DRS values saved and reloaded: AUTO_LOD=0, LOD=0x10, AA=0x08.
- 00:43:33 — `Reduce graphics: Medium armed; NVIDIA DLL temporarily locked`.
- 00:43:40 — VALORANT process detected.
- 00:44:05 — `this launch created its Direct3D device`.
- 00:44:08 — `NVIDIA DLL access restored`.

A second launch repeats the sequence:
- 02:05:11 — DRS values saved and reloaded; DLL temporarily locked.
- 02:05:35 — VALORANT process detected.
- 02:05:58 — Direct3D device message.
- 02:06:02 — DLL access restored.

This establishes that the running build had a feature that logs a DLL access restriction and a later Direct3D-device milestone. It does not identify the implementation, target DLL, Windows API, access-control method, or whether Vanguard caused any DRS reset.

## What remains unavailable

The implementation is not present in the public source files inspected on `main`. It may be in a local/uncommitted revision, a different branch/commit, a separately packaged component, or code embedded in the distributed executable. The public repository's PyInstaller binary/package artifacts are not source-level evidence of the missing implementation.

To identify the exact implementation, the next useful evidence is the exact HiddenDisplay EXE/build or the local source revision that produced the supplied log, plus its matching build timestamp/version. Without that, claiming a particular file-lock, ACL, image-load, or API-hook mechanism would be speculation.

## Safe engineering direction for Potato Graphics

- Keep the NVAPI DRS path supported and transparent.
- Use read-only DRS snapshots at 0, 20, 25, and 30 seconds after VALORANT process detection and record the resolved profile plus all target setting values. These checkpoints are time-based approximations of the supplied log, not a D3D-device detector.
- Do not lock, rename, replace, deny access to, or interfere with NVIDIA DLLs or Vanguard. Such behavior can interfere with driver/game security and is not a safe persistence mechanism to reproduce.
- Do not describe process detection or a fixed delay as Direct3D device detection.
- A genuine Direct3D-device milestone requires a documented, read-only telemetry source (for example, a validated Windows graphics ETW provider/event schema) or an explicitly supported application signal. Validate the provider and event schema before implementing it; do not guess event IDs.
- If a later DRS snapshot differs, report the exact profile and setting values observed. A match is evidence only of the stored DRS state at that time, not proof that VALORANT consumed the settings.

## Validation status

This is a source/log investigation note only. No Direct3D device detector or DLL-lock behavior has been implemented. No claim is made that the investigation was tested on the user's PC.
