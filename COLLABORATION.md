# Potato Graphics — Collaboration Protocol

This repository is developed with the owner, ChatGPT, and Claude contributing through GitHub.

## Roles

- **Owner:** final product decisions, Windows/NVIDIA/VALORANT real-machine testing, and approval of changes that alter driver settings or release behavior.
- **ChatGPT:** technical lead; maintains project direction, breaks work into verifiable tasks, reviews architecture and safety, and checks CI/results.
- **Claude:** implementation and independent code-review partner; investigates assigned issues, proposes fixes, and submits changes as a focused branch/PR with evidence.

These are working roles, not an assumption that either assistant can directly message the other. GitHub Issues, Pull Requests, commits, and this document are the shared handoff record.

## Required workflow

1. Read this file and the current README before starting work.
2. Check the latest `main` commit and open PRs before editing.
3. For investigation-only tasks, do not modify files. Report findings, exact file/line references, risks, and recommended tests in the assigned Issue.
4. For implementation tasks, use a dedicated branch and focused PR. Do not push directly to `main`.
5. Do not overwrite another contributor's work. Rebase or refresh from the latest `main` and explain conflicts.
6. Every code change must include the reason, expected behavior, test/build evidence, and limitations.
7. Wait for review before merging. The owner has final approval for changes that apply/restore NVIDIA settings or alter VALORANT launch behavior.

## Product requirements

- Windows x64 standalone executable; Rust; keep runtime and binary footprint small.
- Manage NVIDIA driver profiles through supported NVAPI DRS interfaces.
- Prefer the VALORANT application profile associated with `VALORANT-Win64-Shipping.exe`; do not modify Global Profile unnecessarily.
- Preserve backup-before-change and safe restore behavior.
- Keep read-only inspection distinct from operations that modify driver settings.
- Verify persisted settings using a fresh DRS session and report exact status codes and values.
- Auto-exit only after the actual VALORANT game process is observed reliably; Riot Client alone is not proof that the game has started.
- No in-game graphics tweaking unless the owner explicitly requests it.

## Non-negotiable safety boundaries

- Never bypass, disable, evade, hide from, inject into, or interfere with Riot Vanguard.
- Never use private/undocumented Riot endpoints or input automation to operate the client/game.
- Never edit `NVDRSDB0.BIN` or `NVDRSDB1.BIN` directly.
- Never mark NVIDIA profile/database files read-only.
- Do not copy HiddenDisplay source/binaries. It is a behavioral reference only; independently implement supported, documented behavior.
- Do not claim a setting works in-game merely because compilation or DRS readback succeeded.

## Evidence labels

Report each separately; never conflate them:

- **Implemented:** code exists.
- **Build passed:** the exact commit compiled in CI.
- **Unit/integration tested:** name the tests and results.
- **DRS tested:** executed against a real NVIDIA driver and report observed values.
- **VALORANT tested:** owner confirmed behavior in a real game session.

## Handoff format

For each Issue/PR, include:

- Goal and scope
- Current commit SHA
- Files/functions inspected or changed
- Root cause (if applicable)
- Proposed change and alternatives
- Risks / rollback plan
- Commands and test results
- What still requires owner-side Windows/NVIDIA/VALORANT testing

## Current baseline

The baseline must always be taken from the latest `main` branch and CI, not from old chat summaries. As of the collaboration setup, the repository README identifies v0.6.2; verify the actual branch head before each task.
