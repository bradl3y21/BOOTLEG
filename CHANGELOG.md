# Changelog

## Unreleased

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
- Unified runtime crates, modules, environment variables, settings keys, and diagnostics under the Kovak name.
- Rebuilt the portable Windows package with matching, commit-stamped runtime and launcher binaries.
- Applied the silver K and lime orbit branding to the launcher, Windows icon, favicon, and repository header.
- Matched the default Kovak palette to the logo's lime accent and charcoal background.
- Renamed the launcher, runtime, installer, and portable package to Project Kovak.
- Simplified navigation and quick settings, with machine details available on demand.
- Grouped frontend code into views, components, configuration, runtime helpers, and styles.
- Preserved saved settings and migration support for existing installations.
- Disabled in-app updates until a release source is configured.
- Fixed Kovak build-stamp validation and Windows test fixtures.
- Replaced old project labels in save import and removed the previous release shortcut.

## 0.7.0

Initial Project Kovak source tree.
