# Potato Graphics

A lightweight, standalone Windows x64 command-line utility for managing NVIDIA driver graphics profiles.

## Current status

**v0.1.0 — CLI foundation.** This first commit establishes the native C++17 project and automated Windows build. It does not yet modify NVIDIA driver profiles. NVAPI/DRS integration is intentionally not reported as available until it is implemented and tested against the NVIDIA SDK.

## Build locally (Visual Studio 2022)

Requirements: CMake 3.20+ and the Visual Studio C++ x64 build tools.

```powershell
cmake -S . -B build -A x64
cmake --build build --config Release
.`build\bin\Release\potato-graphics.exe status
```

## Commands

```text
potato-graphics.exe help
potato-graphics.exe version
potato-graphics.exe status
potato-graphics.exe presets
```

## Automated EXE build

Every push affecting source/build files starts **Build Windows x64** on GitHub Actions. The generated `potato-graphics.exe` is uploaded as the `PotatoGraphics-Windows-x64` workflow artifact (kept for 14 days). Open the repository's **Actions** tab, select the latest successful run, and download the artifact.

## Design goals

- Native C++17; no runtime framework or third-party runtime dependency.
- Windows x64 standalone executable.
- Keep memory use and executable size low.
- Use NVIDIA NVAPI DRS for profile access; never edit NVDRSDB files directly.
- Read current values before applying changes and provide restore/logging.

## Planned work

1. Detect NVIDIA hardware and initialize NVAPI.
2. Find the VALORANT driver profile.
3. Implement Low, Medium, High, and ValoCraft presets.
4. Read/write Transparency Supersampling and Texture Filtering LOD Bias through supported DRS settings.
5. Handle Driver Controlled LOD Bias, Apply, Restore, and operation logs.
6. Add tests and verify changes on supported NVIDIA driver versions.

No profile changes are made by this initial scaffold.
