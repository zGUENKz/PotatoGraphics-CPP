# "Driver configuration has changed. Please restart VALORANT." — investigation

Date: 2026-12-17. Potato Graphics base: `68da0ca` (v0.6.7). HiddenDisplay `main`: `d9d8247`.

**Status: root cause not established. Nothing here has been tested on an NVIDIA GPU or in VALORANT.**

## HiddenDisplay: confirmed by static inspection

| Question | Finding | Evidence |
|---|---|---|
| Mechanism | Bundled, patched NVIDIA Profile Inspector run as `-applyExe` | `src/nvidia_profile.py`; IL of `Program.ApplyExeSettings` |
| Profile lookup | `DRS_FindApplicationByName` on the bare executable name | IL of `GetProfileNameByExeName` |
| No owner found | Creates a `Valorant` profile and adds the executable; exceptions are swallowed | IL of `ApplyExeSettings` |
| Skips unchanged values | **No.** Each of the three settings is stored and then saved (`DRS_SaveSettings`) | IL of `SetDwordValueToProfile` |
| Timing | Public source: applied from the Apply button, or before Riot Client starts when "Other" is linked to Play | `src/main_window.py` |
| Public `public/HiddenDisplay.exe` | Older build: no `nvidia_profile` module and no DLL-lock strings | PyInstaller module list |

The source comment says a Global-owned executable gets a new profile. The inspected IL shows no removal of
the record from Global, so how (or whether) that case works is unverified.

The public repository also copies and deletes game `.pak` files in a timing window to get past the
client's integrity check (`src/game_launcher.py`, `docs/ENGINE.md`). It is not a model of anti-cheat-safe behavior.

## "NVIDIA DLL temporarily locked"

Known only from a runtime log supplied by the owner (see `HIDDEN_DISPLAY_D3D_DLL_INVESTIGATION.md`): DRS values
are saved, an NVIDIA DLL is "locked", the game creates its Direct3D device, access is "restored".

- Not present in any public source inspected. Release notes for v1.8.0–v2.6.1 (the page read) do not describe it.
- Later release binaries were **not** downloaded or analyzed. Which DLL and which API are unknown.
- **Inference:** restricting a driver DLL exactly during device creation changes what the game or driver can do at
  initialization. It cannot be explained by profile management.
- **Decision:** not implemented. It is interference with driver loading to keep a change from being acted on.
  No documented NVAPI equivalent was found.

## Hypotheses

No test below has been run on hardware; every "actual result" for the warning itself is **not tested**.

| | Hypothesis | For | Against | Test | Expected if true |
|---|---|---|---|---|---|
| A | Rewriting identical values | A save rewrites the database | HiddenDisplay saves every time; v0.6.7 already skips | Apply twice, `diagnose` between, launch | Warning only after a run that saved |
| B | Moving the exe from Global | Changes what the game resolves | Happens once at most | `diagnose` before/after first apply | Warning only on the first launch after the move |
| C | Ownership changes | Same as B | Same as B | Same | Same |
| D | Writing the wrong profile | Path-qualified records can outrank the bare name | Fresh-session check passes on the bare name | `diagnose`, look for `CONFLICT` | More than one owning profile |
| E | Inherited or duplicate settings | Values can be inherited | None yet | `diagnose`, read the location column | Target values come from Global/Base |
| F | Something changes the database between Riot Client start and game init | NVIDIA App or another tool could | No observation | `diagnose` with Riot Client open, then with the game open; compare DRS file times | File metadata or values differ |
| G | NPI and NVAPI produce different states | Different call sequences | Both use DRS | Apply with each from the same restored backup; compare reports | Reports differ |
| H | Driver version behavior | Varies by driver | None | Record driver version with each run | Correlates with version |
| I | The game reacts to the override itself, not to a write | Warning persists with no writes (if reproduced) | No Riot statement found | Apply, **reboot**, launch without applying again | Warning appears although nothing was saved that session |

Test **I** matters most. If it shows the warning, no amount of write avoidance will remove it, and the only
legitimate ways forward are restoring the default values or accepting the warning.

## DRS behavior (from NVIDIA headers)

- `DRS_LoadSettings` / `SetSetting` work on a session copy; `DRS_SaveSettings` persists it.
- `DRS_FindApplicationByName` returns the profile the driver will apply when given a **full path**; both programs pass a bare name.
- `GetSetting` reports `settingLocation` (this profile, Global, Base, default).
- No documented configuration-change counter or notification was found. `diagnose` therefore records database file
  size and modification time, which shows that a write happened, not that a game noticed it.

## Risk to the account

A LOD Bias / transparency-supersampling override is used to strip visual detail. No Riot statement allowing or
forbidding it was found. At least one other game (WARDOGS) now treats such overrides as bannable. Use is at the
owner's risk.

## How to collect evidence

Run `potato-graphics.exe diagnose <label>` with these labels, restarting between scenarios:
`clean`, `after-apply`, `game-running`, `after-hiddendisplay`. Compare with `fc` or any diff tool.
Reports contain profile names and local paths; review before sharing.

## First hardware observation (owner's PC, 2026-12-17, driver 566.36)

Two `diagnose` reports from v0.6.8. VALORANT had a single owning profile (`Valorant`) both times.

| | 04:20:04, game closed | 04:24:00, game running |
|---|---|---|
| AA Transparency SS | `0x08` | `0x00` |
| Driver Controlled LOD Bias | `0x00`, set in profile | `0x00`, inherited from Global |
| LOD Bias | `0x10` | `0x00` |
| Last DRS database write | 02:53:43 | 04:21:36 |

The preset was removed between the two reports and the database was rewritten. This supports hypothesis F and
argues against D and E. It does **not** show which process wrote, whether the warning appeared, or whether
a manual restore happened in between. One observation only.
