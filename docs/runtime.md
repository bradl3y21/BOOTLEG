# Runtime reference

Settings, controls, and command-line options.

## Requirements

- **NVIDIA GeForce RTX** is the tested Windows configuration. **AMD Radeon RDNA 2 and newer** support is experimental. Start with FSR and leave NVIDIA features off. GPUs without mesh shaders may show missing objects. Intel graphics remain unverified.
- On supported Radeon RX 6000 and 7000 cards, the launcher and game enable the car glass shader by default. If the driver crashes while preparing this shader, set `BOOTLEG_AMD_GLASS_PREPASS=0` before starting the launcher. The shader stays off by default on RX 9000 and unrecognized Radeon devices.
- Windows 10 or 11 x64 and an x86-64-v3 CPU with AVX2. For experimental Linux support, see the [Linux guide](../linux/README.md).
- A Direct3D 12 GPU and driver with enhanced barriers, Shader Model 6.6, Resource Binding Tier 3 for direct descriptor indexing, and support for 32-lane waves. Hardware ray tracing requires DXR. [Direct3D 12 descriptor indexing requirements](https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_DynamicResources.html#device-capability).
- On Windows, Microsoft Direct3D 12 Agility SDK 1.620.2 beside the executable. The downloader also offers DLSS, FidelityFX, Streamline, and SDL3 for the features you use.

## Quick start

For a per-user Windows installation, download `BOOTLEG-Setup.exe` and `SHA256SUMS.txt` from the same release. Compare the installer hash using `Get-FileHash -Algorithm SHA256 .\BOOTLEG-Setup.exe` before running it. Choose a dedicated BOOTLEG folder.

For a portable installation, download `bootleg-win64.zip` and `SHA256SUMS.txt` from the same release. Compare the listed hash with the output of `Get-FileHash -Algorithm SHA256 .\bootleg-win64.zip`, then extract the ZIP to a writable folder outside your game directory.

To keep launcher settings beside the executable, create an empty file named `bootleg-portable.txt` next to `bootleg-launcher.exe` before first launch. Existing saves and settings stay where they are.

New installations follow the Windows display language. Choose **Settings → Game & Paths → Launcher Language** to switch languages or return to **System Default**. This setting only changes the launcher. The game has its own text and subtitle setting.

With multiple controllers connected, Auto checks for duplicate input from remapping software. This can delay PlayStation buttons and triggers by about 16 ms. Two simultaneous button presses on different controllers can look like a duplicate.

If a PlayStation controller does not respond, install **SDL3** under **Runtimes** and choose **SDL** under **Settings → Controls → DualSense Controller → PlayStation input**. Restart the game. **Native** gives the controller priority and pauses other controllers while it reports input. **Auto** respects your existing environment overrides. Switching input modes keeps your saved trigger and vibration preferences.

The pointer hides automatically after controller input when **Auto-hide mouse cursor** (`hide_pad_cursor`) is on (the default); mouse or keyboard input brings it back, and F10 keeps it visible. Set `BOOTLEG_HIDE_PAD_CURSOR=0` or turn the setting off to disable it. You can also edit `bindings.ini` during play; the game reloads saved changes automatically.

### GUI launcher

Keep `bootleg-launcher.exe` beside `bootleg.exe`. Start on **Play**, choose your game folder and install the recommended files under **Runtimes**. Use **Repair** for files that fail verification. Set graphics options on **Play** and remap keys in **Settings → Controls**. Changes save automatically. If the launcher reports a missing Microsoft Edge WebView2 Runtime, install or repair the Evergreen Runtime and reopen the launcher. The `bootleg.exe` command line works without WebView2.

To watch the opening videos, turn off **Settings → Game & Paths → Skip Intro Movies** before starting the game.

The in-app updater is paused until BOOTLEG has its own release source. Install new builds manually as a paired launcher and runtime. Keep a copy of custom settings and shaders when changing versions.

### First-person camera

First-person FOV requires the supported 1.0.2.1 game executable. Open **Settings → Graphics → First-person FOV** or use **F10 → Picture** in the game. Select **Default** to keep the original camera, or choose 70° to 120°. The number is the base horizontal angle on a 16:9 screen. Zoom and camera effects can change the visible angle. **F7** switches camera mode on supported builds.

### Linux preview

Use a portable ZIP that includes the `linux` directory. Follow the [Linux guide](../linux/README.md) to set up Proton with umu or a configured Wine prefix with vkd3d-proton. If you need the verified compiler, run `bash linux/setup.sh --install-compiler`. Then run `bash linux/setup.sh --check` and `bash linux/run.sh --config`. This launches the command-line runtime. Full gameplay testing is still needed.

### Command line

Open PowerShell in the extracted folder. This example downloads the Direct3D runtime, DLSS, Streamline, MFG-Unlocker (for RTX 20/30/40 DLSS Frame Generation), FidelityFX, and SDL3. Use `-Components D3D12` for the Direct3D runtime alone. The downloader verifies pinned SHA-256 digests and saves upstream license terms beside them.

```powershell
.\scripts\get-runtimes.ps1 -Components D3D12,DLSS,Streamline,MFG,FSR,SDL3
$env:BOOTLEG_DLSS_PATH = Join-Path $PWD.Path 'dlss'
$env:BOOTLEG_STREAMLINE_DIR = Join-Path $PWD.Path 'streamline'
$env:BOOTLEG_MFG_UNLOCKER = Join-Path $PWD.Path 'mfg\MFGUnlocker.dll'
$env:BOOTLEG_FSR_PATH = Join-Path $PWD.Path 'fsr'
$env:BOOTLEG_RESOLUTION = '1920x1080'
$env:BOOTLEG_FRAME_RATE = '60'
.\bootleg.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-s
```

Run `.\bootleg.exe config` to see the active data and cache paths. On Windows they default to `%LOCALAPPDATA%\bootleg\data` and `%LOCALAPPDATA%\bootleg\cache`. If a `data` or `cache` folder already exists beside `bootleg.exe`, as in a portable installation, that folder is used instead, and the launcher picks it up on first run too. Set `BOOTLEG_DATA_DIR` and `BOOTLEG_CACHE_DIR` to use other locations outside the source checkout.

### Native DLSS Frame Generation on RTX 20/30/40/50 (Built-in MFG-Unlocker)

On NVIDIA RTX GPUs (including RTX 20/30/40 series), the launcher integrates [Universal MFG-Unlocker v1.7.3](https://github.com/dashdogy/MFG-Unlocker) directly alongside NVIDIA Streamline so you get **native DLSS Frame Generation (2×–4×) + NVIDIA Reflex** with much higher visual quality than FSR Frame Generation:

```ini
upscaler = dlss
upscaler_mode = quality
frame_generator = dlss
frame_generation = 2x
reflex = on
```

Game Default (TAAU) uses the game’s own upscaler. At 1920×1080 it renders at 1280×720. Existing `upscaler = off` settings keep this behavior.

`upscaler_mode` takes `native` (DLAA with DLSS), `ultra quality`, `quality`, `balanced`, `performance` or `ultra performance`.

For Series S DLAA, select an output resolution up to 2560×1440, then choose DLSS and Native / DLAA. Auto works if it selects DLSS. Native mode is experimental on Series S and falls back to Quality if the memory checks fail.

On either profile, DLSS at 1920×1080 uses 1920×1080 for DLAA, 1280×720 for Quality and 960×544 for Performance. Scaled modes round to whole 16-pixel tiles to keep reflection buffers aligned. The launcher shows the expected input size beside each mode. Press F9 to see the game’s actual render and output sizes. The separate DLSS model preset changes how DLSS processes the image.

Choose **Performance overlay size** in **Graphics** or **F10 -> Picture** to resize the F9 panel from 75% to 200%. The panel shrinks to fit smaller windows. The default is 100%. **Performance overlay corner** (`panel_corner` / `BOOTLEG_PANEL_CORNER`) moves it between `top-left` (default), `top-right`, `bottom-left` and `bottom-right`. An explicit `BOOTLEG_PANEL_SCALE` value such as `125%` overrides the saved size. The full panel also shows a `jitter` row: the mean and p95 of the absolute change between consecutive frame times over the recent frames the graph holds.

**XeSS frame generation** — Install **Intel XeSS** under **Runtimes**, set **Frame generation** to **2x**, then select **XeSS** as the **Frame generator** on NVIDIA or AMD. Restart the game. You can keep DLSS as your upscaler. This selects Intel’s swap chain and skips MFG Unlocker. It does not load a separate XeSS engine from an external SM86 pack.

FSR is also available for both upscaler and frame generator (`frame_generator = fsr`, `frame_generation = 2x`). The benchmark figures below count native rendered frames with frame generation disabled.

**Frame generation guard** (`frame_generation_guard = on` / `BOOTLEG_FRAME_GENERATION_GUARD=1`, also on the launcher's Upscaling & Frame Gen tab and in F10): while the title's own frame rate stays below 30 FPS for three one-second windows, DLSS/FSR frame generation pauses (the title's frames are presented as they are) and resumes once the base rate stays above 40 FPS for two windows. A gap of 250 ms or more (loading, menus, alt-tab) starts the measurement window over. Off by default; XeSS frame generation's own swap chain is not affected.

**DLSS 5 Neural Rendering runtimes** - Under **Runtimes**, the launcher recommends the matching experimental package when `neural_rendering = on`: `dlss-nr` (NVIDIA-signed 310.9.16 in the `dlss` folder) for RTX 50, or `dlss-nr-compat` (unsigned openNR 310.9.16 in `dlss-nr-compat`) for RTX 20/30/40. The renderer accepts the launcher's pinned openNR build or the pinned community sm_86 PTX rebuild of the same model in `dlss-nr-compat` (import it there in **Runtimes**). Neural Rendering still needs a Windows NVIDIA driver 610.88 or newer, and on 8 GB cards use a lower Neural Rendering resolution scale.

**Tight VRAM on 8 GB cards** - On cards of 8 GiB budget or less, when the card runs past its budget without pool refusals, texture pressure rises to level 4, so the nearest band thins too (the old behaviour): a capped card would otherwise let use sit over budget and page to PC memory. Larger cards cap card-only pressure at level 2 so distant and middle bands thin while faces, clothes and text keep their detail; pool refusals still raise pressure to level 4 on any card. `BOOTLEG_NEAR_THIN_OVER_BUDGET=1` forces level 4 on any card; `=0`/`off` keeps the level-2 cap even on small cards.

### PC Setup

The launcher's **PC Setup** page checks the usual causes of crashes and low frame rates: pagefile, NVIDIA shader cache profile, which GPU runs `bootleg.exe` on PCs with two GPUs, hardware-accelerated GPU scheduling, driver version, game files, controller remappers, overlays, RAM and disk space, plus settings for your card's VRAM. **Apply all recommended** fixes them in one go (pagefile and GPU scheduling ask for administrator approval and a restart). Use Import saves to bring in existing saves; BOOTLEG backs up your current saves first. **Save Vault** keeps timestamped snapshots in `<data>\7952987A\vault`, takes an automatic pre-play backup when saves changed, and lets you restore or delete snapshots. The **Play** page's **Session Report** summarizes the latest `play.log` and copies an AI tuning prompt; **Tuning profiles** exports/imports `bootleg-profile.json` with one-step undo.

### Mods

Open **Mods** in the launcher and select **Open folder**. Copy trusted `.dll` or `.asi` files directly into the `mods` folder beside `bootleg.exe`. Return to the launcher to refresh the list. Mods can access your files and run code on your PC.

Close the game before switching mods on or off. The next launch uses the enabled files. Check **Console** for load errors. The optional extra folder is searched first. Duplicate names can be skipped, and ViceHook manages nearby ASI files.

**Native mods** and **VISE** are separate. Disabling native mods leaves VISE active. If VISE is installed, manage its loader, plugins and scripts in its own section. Luau scripts need `vise-luau.asi`. The launcher leaves conflicting files alone.

For command-line use, `BOOTLEG_MODS_DIR` adds a search folder and `BOOTLEG_NO_MODS=1` disables native mods.

#### Safe Mode

**Play in Safe Mode** starts the game once with native mods and VISE disabled for that launch only. It does not rename, delete, or rewrite mod files or settings. The Play page also offers Safe Mode after a launch exits with an error, and the Mods page shows the last launch state. With **Advanced mod conveniences** enabled, two consecutive failed Play launches automatically use Safe Mode for the next launch when mods are active; if that Safe Mode launch also fails, the next launch runs normally.

#### Advanced mod conveniences (opt-in)

Turn on **Mods → Advanced mod conveniences** to reveal the optional helpers below. The switch is off by default and the backend refuses these operations while it is off. Nothing is downloaded, imported, or changed unless you click and confirm; no third-party mods are bundled or recommended.

- **VISE manager** - **Install VISE**, **Update VISE**, **Repair VISE**, and **Uninstall VISE** fetch the latest Windows runner bundle from the official `letilav0/VISE` GitHub release. BOOTLEG verifies the release `SHA256SUMS.txt`, the downloaded bundle SHA-256, every extracted file's checksum, and `vise-bundle.json` before copying files beside `bootleg.exe`. User configs (`vise.ini`, menu/MnK settings), custom plugins, scripts, and `mods/` content are preserved. Replaced files are copied to `mod-backups\vise-install-*`, a managed manifest is written to `.vise-install-manifest.json`, and a non-VISE `xinput1_4.dll` is saved as `xinput1_4.dll.pre-vise.bak` and restored on uninstall. If VISE is currently disabled (`xinput1_4.dll.off`), updates keep it disabled. Uninstall removes only unchanged files listed in the manifest and keeps modified or user files. VISE is a separate MIT project and is not included in BOOTLEG.
- **Install mods from a ZIP or folder** - pick a `.zip` or folder and review the destination preview before installing. Root `.dll`/`.asi` files go to `mods\`; `mods\` and `stream\` trees go to `mods\` / `mods\stream\`; `plugins\` and `scripts\` trees go to VISE's effective plugin/script folders (respecting `vise.ini`). Docs and unrecognized files are skipped, loader/runtime files are blocked, and path traversal, symbolic links/reparse points, duplicate destinations, oversized files, and VISE release bundles are rejected. Existing files are backed up in `mod-backups\mod-install-*` before replacement; identical files are left unchanged; nothing is executed automatically.
- **Mod sets** - save a named setup of enabled native mods, VISE plugins/scripts, the native-mods switch, and VISE enable state, then **Apply** or **Delete** it later. Sets are stored in `mod-sets.json` beside the launcher.
- **Mod health & diagnostics** - read-only checks for duplicate files, shadowed load order entries, multiple `ViceHook.dll` copies, enabled Luau scripts without `vise-luau.asi`, disabled VISE and duplicate plugin/script copies, plus recent log tails from `vise.log`, `ViceHook.log`, `shvi.log`, `vicerpf_mods.log`, `play.log` mod lines, and `play.log.err`. **Copy mod diagnostics** copies a text report for bug reports.

### Ultrawide (built-in VI-Ultrawide)

Turn on **Ultrawide** in the launcher's Graphics page (or set `BOOTLEG_ULTRAWIDE=1`) to play at your monitor's own resolution: 21:9, 32:9 or any other shape, with the HUD and menus laid out for it and the loading art fitted. It is [VI-Ultrawide](https://github.com/outcome/VI-Ultrawide) by **outcome**, built into `bootleg.exe` (no `dxgi.dll` needed). Its options (a fixed `res_x`/`res_y` instead of the monitor's, `fov_scale`, `hud_scale`, `disable_upscaling`, ...) are in `ultrawide\uw-options.ini` beside `bootleg.exe`, created on the first start with it on. Off by default; 16:9 players need nothing.

**Ultrawide and 16:10 monitors** — Choose **3440×1440** or a 16:10 size under **Resolution**, or set `BOOTLEG_RESOLUTION` to a preset such as `3440x1440`. These presets use VI-Ultrawide’s resolution, aspect ratio and UI fixes automatically, even with the Ultrawide toggle off. They ignore `uw-options.ini`. To return to a standard mode, turn off Ultrawide and choose Default or a 16:9 resolution.

### Native PC Keyboard & Mouse Controls

BOOTLEG ships with native 1:1 raw mouse aiming, context-aware per-seat driving/boat/aircraft controls, surgical native RAGE actions (`H` headlights, `G` quick throw/detonate, `X` swap camera shoulder, `Ctrl` underwater dive, `RMB` drive-by aim without braking, scroll-wheel weapon switching, 0 ms minigame right-stick detection), PC keyboard key-cap / PlayStation button prompts, and a live in-game **`F10 → Controls`** editor (see [source credits](../CREDITS.md)).

Keep your current controller scheme. With the default keyboard bindings, hold **Shift** while moving to sprint, **Space** to jump or use the handbrake, **Ctrl** to crouch or lean, **N** for the horn, and **Enter** to confirm menus. Older `bindings.ini` files keep **Auto-Sprint** unbound; assign **Shift** to it and choose **Tap A** under **Sprint Mode** to sprint the same way. Mission cameras that ignore 1:1 mouse look, such as turrets and gunner seats, receive the mouse as the right stick. To mute controller feedback, set **Vibration & Haptics Strength** to **0** in the game's controller settings.

**Loadout shortcuts** - In **F10 -> Controls**, **Loadout Select** defaults to Space. Set **Loadout Heal** to R to use Zombix with Tab + R. Keep Space on Xbox X for jump and R on Xbox B for reload. **Loadout Adrenaline** can override the regular Xbox Y binding in the wheel, and **Menu Back** adds a back key in the loadout and detected game menus. These overrides are optional.

**Scope precision** - Enable **Scope precision** (`scope_precision = on`) in **Settings → Controls → Input Lab** or set `BOOTLEG_SCOPE_PRECISION=1` before launch to scale mouse look by the scoped camera field of view, making fine aiming through optical scopes easier without double-scaling when the title already reduces its look scale. It is opt-in and takes effect at the next start.

**Partial trigger pressure** — For a minigame that needs a steady trigger, hold **U** for LT or **O** for RT. Each starts at 50%. For a single-trigger prompt, a vehicle interaction, or a minigame that doesn't detect these keys, hold **Alt** as well (the default **RightStickMouse** modifier).

| Hold | Decrease | Increase |
| --- | --- | --- |
| **U** for LT | **7** | **8** |
| **O** for RT | **9** | **0** |

Use the top row of number keys. Release the number to keep that pressure, then release **U** or **O** to let go of the trigger. You can hold both triggers at different levels. For example, to steady engine RPM, hold **Alt + O**, tap **9** or **0** until the gauge is in range, then keep holding **Alt + O**. Existing key assignments take priority. In detected two-trigger minigames, the mouse buttons also raise pressure gradually while held and lower it on release.

**Aircraft** — With keyboard driving enabled, pilots use **W/S** for throttle, **Shift/Ctrl** for pitch, **Q/E** for yaw and **G** for landing gear. Throttle follows the forward and back bindings. Choose two non-conflicting pitch keys under **Vehicles & Aircraft** to keep those keys on throttle. If either direction has no usable key, forward and back control pitch instead.

- **Live hotkeys:** `F5` Force On-Foot toggle · `F6` cursor lock/unlock · `F7` First-Person View · `F8` cycle vehicle camera auto-center (`auto` 1.5 s / `off` / `on`) · `[` / `]` live AimSensitivity · `F9` performance HUD · `F10` settings & live Controls · `Alt+Enter` borderless fullscreen toggle.

### Post-Processing & Screen Effects

In **Settings → Graphics → Post-Processing & Screen Effects** (also in `settings.ini` and the in-game `F10` menu), you can toggle:

- **Motion Blur** (`motion_blur`) — camera and object motion blur.
- **Depth of Field** (`depth_of_field` / `BOOTLEG_DEPTH_OF_FIELD=0`) — *experimental*; disables depth-of-field blur so everything stays in focus.
- **Vignette** (`vignette` / `BOOTLEG_VIGNETTE=0`) — *experimental*; disables final-pass corner darkening (re-translates only the ~13 composite shaders on next launch).
- **Aim & Speed Vignette** (`aim_vignette` / `BOOTLEG_AIM_VIGNETTE=0`) — *experimental, build 1.0.2.1*; disables the extra dark vignette and exposure shift while aiming or driving fast.
- **Dark Screen Edges** (`dark_edges` / `BOOTLEG_DARK_EDGES=0`) — *experimental, partial*; disables the dark top/bottom/side screen gradients in both the composite and local-exposure grid.
- **Heat Haze** (`heat_haze` / `BOOTLEG_HEAT_HAZE=0`) — *experimental*; takes the built-in zero-heat-haze skip path in `PS_EarlyComposite_HeatHaze_*` and `CS_*ApplyDiffusionInScattering_HeatHaze`, removing heat shimmer distortion while keeping sky and atmospheric scattering intact.

All five shader/hook toggles default to **On** (leaving the title's look and full shader cache untouched until toggled off).

### Visual correctness fixes

Three build-specific fixes ported from PengVIn are installed automatically when the target bytes match the supported build (1.0.2.1); each can be turned off with an environment variable for A/B testing:

- **Underwater glass** (`BOOTLEG_GLASS_SCENE_FIX=0` disables): keeps the quarter-size scene copy bound in the underwater glass pass's set-up instead of binding the black default over it, fixing black glass where its alpha is 1.
- **Phone exposure** (`BOOTLEG_PHONE_EXPOSURE_FIX=0` disables): puts the auto-exposure reset counter back after the phone's timecycle modifier is set or cleared, so the scene no longer steps brighter or darker as the phone comes up or goes.
- **Saved HDR calibration** (`BOOTLEG_HDR_CALIBRATION_FIX=0` disables; HDR runs only): holds a pending settings block until the renderer's init stage 2 has registered its settings listeners, so a saved HDR calibration profile is applied at launch instead of staying at the renderer's defaults until changed in the menu.

### Offline shader prewarming

To pre-translate shaders into the active `BOOTLEG_CACHE_DIR\shaders` cache before launching (also integrated into the GUI launcher):

```powershell
.\bootleg.exe prepare-shaders 'F:\Games\Xbox Series Title' --pipelines
```

Choose **Settings → Advanced → Shader preparation**. **Full** is the launcher default. **Balanced** prepares compute shaders and graphics shaders used in previous draws. **Fast** translates shaders without preparing pipelines. On the command line, use `--prepare-mode full`, `--prepare-mode balanced` or `--prepare-mode fast`. The CLI defaults to Fast. The existing `--pipelines` flag selects Full and cannot be combined with `--prepare-mode`.

## Diagnosing long frames

For a repeatable GPU crash, enable **Settings → Advanced → GPU crash details** before launching again. This adds diagnostic overhead. Turn it off after collecting the log. Command-line users can set `BOOTLEG_D3D12_DRED=hw` for hardware breadcrumbs on supported devices.

Keep the shader cache when updating. The first launch can take longer while BOOTLEG refreshes the pipeline manifest. It loads previously used pipelines and shadow casters while there is enough free RAM and Windows commit space.

The log reports frame intervals of 65 ms or more after startup. Search for `hitch: frame interval` and `DLSS frame generation: paused`. Times are in milliseconds. The preparation, wait and presentation counters can overlap, so adding them can overstate the delay.

Each hitch report shows the time and volume of data copied from the game's memory during preparation (`copies_ms`, `copies_mb`). `copyback_ms` measures time spent comparing and copying results back, and `copyback_mb` counts the data that changed. Both pairs measure activity between consecutive presents. Worker activity can cross frame boundaries, so compare several reports from the same view before attributing a slowdown to copying or streaming.

Optional environment variables for troubleshooting are listed below. Restart the game after changing one.

| Variable | Effect |
| --- | --- |
| `BOOTLEG_HITCH_MS=100` | Log frames of 100 ms or longer. Set to `0` to disable these reports. |
| `BOOTLEG_HOST_RAM_FLOOR_MB=768` | Skip new optional GPU copies when free system memory drops below 768 MiB. Off by default. Host copies may take more memory and run slower. |
| `BOOTLEG_THIN_PRIORITY=normal` | Restore the previous translator thread priority and Windows power policy. |
| `BOOTLEG_BG_ECORES=0` | Disable background efficiency-core placement on hybrid CPUs. |
| `BOOTLEG_IN_WORLD_PIPELINE_WORKERS=2` | Limit pipeline workers after startup to two, capped by the startup worker count. |
| `BOOTLEG_LAZY_PIPELINES=1` | Skip replay of the full pipeline list. Compute, bake, cull and previously used graphics pipelines still load at startup. Leave Lazy Pipeline Compilation off for the smoothest first visit to a scene. |
| `BOOTLEG_PIPELINE_BANNER=startup` | Show compilation progress only during startup. The launcher's hide option still takes precedence. |
| `BOOTLEG_KEEP_GRAPHICS_PIPELINES=base` | Keep extra base pipelines in RAM. `all` adds quad variants. Both can increase startup time and memory use. Extra retention stops below 4 GiB of physical or commit headroom. Leave unset for selective preloading. |
| `BOOTLEG_RR_PREWARM_SR=0` | Skip early creation of the fallback upscaler on high-memory GPUs. |
| `BOOTLEG_DLSS_KEEP_SR=0` | Release Super Resolution while Ray Reconstruction is active to conserve VRAM. A transition can take longer. |

Scheduling, pipeline retention and long-frame diagnostics incorporate work from [recompdev/Tequila v0.1.0](https://github.com/recompdev/tequila/tree/b1bafc74a939a183e36f98b175cb277c15a50b1f) under the GNU GPL.
