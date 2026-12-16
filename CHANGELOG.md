# Changelog

## 0.9.1

- Mods → **Advanced mod conveniences** is an opt-in master toggle (off by default). With it off, BOOTLEG keeps the existing basic native/VISE toggles and Safe Mode; nothing is downloaded, installed, or managed automatically.
- Safe Mode / Play without mods once: starts a launch with native mods (`BOOTLEG_NO_MODS=1`) and VISE (`VISE_XINPUT_NO_BOOTSTRAP=1`, `VISE_DISABLE_BOOTSTRAP=1`) disabled for that launch only, leaving files and settings untouched. A crashed or non-clean Play launch is recorded in `mod-launch-state.json`; with conveniences enabled, two consecutive failed launches (and an active mod setup) automatically use Safe Mode for the next launch. If Safe Mode also fails, the following launch returns to normal. Play shows a recovery notice with a Safe Mode button after a non-clean exit.
- VISE manager: **Install / Update / Repair / Uninstall VISE** from the latest official `letilav0/VISE` Windows runner bundle. Downloads the GitHub release metadata, `SHA256SUMS.txt`, and bundle; verifies both the archive hash and every extracted file checksum before writing; validates `vise-bundle.json`; preserves `vise.ini`, plugin settings, custom plugins/scripts, and `mods/` content; backs up replaced files under `mod-backups/`; records `.vise-install-manifest.json`; updates a disabled proxy in place; and backs up a non-VISE `xinput1_4.dll` to `xinput1_4.dll.pre-vise.bak` for restore on uninstall. Uninstall removes only unchanged files owned by the manifest and keeps modified/user files.
- Local mod import: choose a `.zip` archive or folder, preview every destination before writing, then install `.dll`/`.asi` mods, VISE `plugins/`, Luau `scripts/`, and `mods/` / `stream/` VFS files. Rejects path traversal, symlinks/reparse points, oversized or duplicate paths, loader binaries, and VISE release bundles; existing files are backed up under `mod-backups/`; identical files are skipped; nothing is auto-run.
- Mod sets: save named snapshots of native mods, VISE plugins/scripts, the native mods switch and VISE enable state, then apply or delete them later from Mods.
- Mod health & diagnostics: read-only conflict and dependency checks (duplicate copies, shadowed files, multiple `ViceHook.dll`, missing/enabled `vise-luau.asi` with scripts, missing or disabled VISE) plus tail snippets of `vise.log`, `ViceHook.log`, `shvi.log`, `vicerpf_mods.log`, `play.log` mod lines and `play.log.err`, with **Copy mod diagnostics**.
- Launcher-side fixes and tests for the new paths: unit coverage for guard streaks, archive/folder import safety/backups, mod-set round trips, VISE checksum verification, install/update/preserve/uninstall, real-bundle fixture (ignored unless provided), and UI escaping/preview tests.

## 0.9.0

- Ported correctness fixes reviewed in VIctory Bogdy V2.4.0 and their upstream GPL sources: thick 3D texture mip chains per depth slab (upstream #4123/#3845), zero-fill for pooled textures discarded into readable layouts (upstream #6026/#6271), second-chance retention of ownerless descriptor views (upstream #3237/#3438), legacy barrier holding for depth twins and owned textures (larp f93a07e9), and FSR host-resource resolution before input transitions (vodka-rdna 1.4.1-pre.2). These reduce shared-heap and stale-view artifacts; they are not a confirmed fix for the remaining moving-car shadow flicker.
- Session Report on the Play page: parses the latest `play.log` FPS/prep/draw samples, card-memory summary, config fit, frame generation status, hitches and warnings, gives a short diagnosis, and adds **Copy AI tuning prompt** with hardware, current settings, paths and the log summary for an AI assistant.
- Shareable tuning profiles: export the current `settings.ini` as a versioned `bootleg-profile.json`, import and apply a profile with validation and changed-count feedback, and undo the last import from a timestamped backup.
- DLSS 5 Neural Rendering runtimes in Get Runtimes: NVIDIA-signed `dlss-nr` for RTX 50 (`dlss\`) and unsigned openNR `dlss-nr-compat` for RTX 20/30/40 (`dlss-nr-compat\`), with automatic recommendation and install callouts; the renderer and launcher also accept the pinned community sm_86 PTX rebuild (`749DAAD…`) in `dlss-nr-compat`.
- 8 GB tight-VRAM protection: card pressure past the target or budget is capped at level 2 by default so the nearest texture band keeps detail, while pool refusals still escalate to level 4; `BOOTLEG_NEAR_THIN_OVER_BUDGET=1` restores the old level-4 behaviour.
- Input Lab: **Scope precision** (`scope_precision`) is now a settings toggle under Settings → Controls, still overridable with `BOOTLEG_SCOPE_PRECISION=1`.
- Save Vault: timestamped save snapshots under `<data>\7952987A\vault`, manual create/restore/delete, and an automatic pre-play backup when saves changed (keeps the newest 5 auto snapshots); restoring also keeps the current saves as a backup.
- Low-risk QoL wave: opt-in scope precision (`BOOTLEG_SCOPE_PRECISION=1`), loadout wheel keyboard shortcuts (`LoadoutSelect`, `LoadoutHeal`, `LoadoutAdrenaline`, `MenuBack`), hold-Shift sprint and mouse control on mission cameras, Ctrl+C Focus chord, F9 performance overlay corner selector (`panel_corner`), Auto-hide mouse cursor setting (`hide_pad_cursor`, default on), and launcher.log rotation at 8 MiB.
- Full BOOTLEG rebrand: runtime/launcher binaries, Rust crates, environment variables, launcher identifier and window branding, brand assets, scripts, workflows, docs and tests now use BOOTLEG names exclusively.
- New BOOTLEG wordmark and charcoal/lime square mark replace the previous branding, with matching Windows icon.
- Breaking for existing test builds: new binaries are `bootleg.exe` / `bootleg-launcher.exe`, environment variables use `BOOTLEG_*`, and the launcher uses a new app identifier/config folder. Existing old-name data folders are not migrated automatically.

## 0.8.0

- BOOTLEG first public release: isolated saves/settings/shader cache and a performance-tuned Ultra profile for high-end cards.
- Fresh installs default to the title's own graphics: Neural Rendering (DLSS 5) off, Frame Generation off, Ray Reconstruction off, first-person off, tree fix off, and Auto upscaling at Performance scale.
- RTX 20/30/40 Frame Generation: Apply RTX preset / Install & Unlock now installs the built-in verified MFG-Unlocker + Streamline runtimes first, so 30-series cards without native DLSS FG support get working DLSS Frame Generation instead of a silent no-op.
- Native first-person view-state with the title's smooth 1P/3P transitions, native controller prompt, and first-person FOV.
- Pause-menu Exit Game, expandable FPS caps (including 20–144 via settings), and live Colour filter.
- Photo Mode PNG saving (8/10-bit and HDR10) to `Pictures\BOOTLEG`.
- HDR picture controls (peak brightness, black level, brightness, HUD/paper white) and Auto Perf Alerts / limiter advisor (F11).
- DLSS Neural Rendering timing selector, including experimental render-resolution pre-upscale mode with safe present-hook fallback.
- Launcher Approx. VRAM fit bar, Trim to fit, HDR controls, Perf Alerts and Neural Rendering options.
- Upstream VODKA v0.7.6 runtime ports: async logger, heapfeed bulk staging, thin/stream-pressure fairness, DStorage recovery, and cache reclaim.
- Organized source into engine components, desktop integration, runtime commands and patches, shader resources, and vendor dependencies.
- Unified runtime crates, modules, environment variables, settings keys, and diagnostics under the BOOTLEG name.
- Rebuilt the portable Windows package with matching, commit-stamped runtime and launcher binaries.
- Applied the silver K and lime orbit branding to the launcher, Windows icon, favicon, and repository header.
- Matched the default BOOTLEG palette to the logo's lime accent and charcoal background.
- Renamed the launcher, runtime, installer, and portable package to BOOTLEG.
- Simplified navigation and quick settings, with machine details available on demand.
- Grouped frontend code into views, components, configuration, runtime helpers, and styles.
- Preserved saved settings and migration support for existing installations.
- Disabled in-app updates until a release source is configured.
- Fixed BOOTLEG build-stamp validation and Windows test fixtures.
- Replaced old project labels in save import and removed the previous release shortcut.

## 0.7.0

Initial BOOTLEG source tree.
