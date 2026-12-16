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


## External Windows graphics telemetry research

Additional public references reviewed:
- Microsoft Learn, "About GPUView": GPUView captures ETW streams including DirectX Graphics Kernel (DxgKrnl) events and documents resource creation/destruction, lock/bind, command submission, and GPU scheduling telemetry.
- PresentMon's public DxgKrnl event definitions identify `Device::Start`, `Device::Stop`, and `Device::DCStart` events for the `Microsoft-Windows-DxgKrnl` provider (provider GUID `{802EC45A-1E99-4B83-9920-87C98277BA9D}`; event IDs in that checked header: Start `0x001B`, Stop `0x001C`, DCStart `0x001D`).
- Microsoft Learn documents `D3D11CreateDevice` as the API that creates an `ID3D11Device`. This is an application API call, not the same thing as merely observing a process or a kernel graphics-device lifecycle event.
- Public provider inventories list `Microsoft-Windows-Direct3D11` (GUID `{DB6F6DDB-AC77-4E88-8253-819DF9BBF140}`) and `Microsoft-Windows-Direct3D12` (GUID `{5D8087DD-3A9B-4F56-90DF-49196CDC4F11}`), but the provider names/GUIDs alone do not establish which event reliably means successful D3D device creation on the user's Windows build.

Engineering conclusion:
- ETW is the best non-hooking, read-only direction to investigate for a graphics initialization milestone.
- A DxgKrnl `Device::Start` event can be used as a graphics-kernel device lifecycle signal only after validating its payload, PID correlation, and semantics on the target Windows/NVIDIA driver. It must not automatically be labelled "D3D11CreateDevice succeeded".
- Direct confirmation of a specific user-mode API call such as `D3D11CreateDevice` generally requires application-level instrumentation or API interception. Potato Graphics will not inject/hook into VALORANT to obtain this signal.
- Before adding an ETW consumer, validate the installed provider manifest/event metadata and event payload on the target OS. Do not hard-code event IDs based only on a third-party header or assume event schemas are stable across Windows/driver versions.
- Microsoft's GPUView documentation notes ETL traces can be large; keep any future capture narrowly scoped and short, and stop the trace on all exit/error paths.

References:
- https://learn.microsoft.com/en-us/windows-hardware/drivers/display/using-gpuview
- https://learn.microsoft.com/en-us/windows/win32/api/D3D11/nf-d3d11-d3d11createdevice
- https://github.com/GameTechDev/PresentMon/blob/main/PresentData/ETW/Microsoft_Windows_DxgKrnl.h
- https://winevt-kb.readthedocs.io/en/latest/sources/eventlog-providers/Provider-Microsoft-Windows-Direct3D11.html

## Validation status

This is a source/log investigation note only. No Direct3D device detector or DLL-lock behavior has been implemented. No claim is made that the investigation was tested on the user's PC.
