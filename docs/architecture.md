# BOOTLEG source layout

BOOTLEG separates executable entry points, desktop integration, runtime components, and build resources. The Rust package names remain stable so moving source files does not change the public crate interfaces.

```text
desktop/             Desktop launcher UI and native Tauri integration
engine/              Runtime libraries, grouped by responsibility
runtime/             bootleg.exe entry point, commands, and title patches
resources/shaders/   Shader replacements and shared shader headers
vendor/              Third-party source, with original license notices
linux/               Linux and Proton launch helpers
scripts/             Checks, packaging, dependency setup, and icon exports
docs/                Runtime, architecture, and branding documentation
```

| Engine component | Responsibility | Rust package |
| --- | --- | --- |
| `foundation` | Configuration, input definitions, and storage policy | `bootleg-core` |
| `executable`, `loader` | Executable formats, loading, and host execution | `bootleg-pe`, `bootleg-loader` |
| `services` | Console service implementations | `bootleg-hle` |
| `renderer`, `pipelines` | Graphics translation, memory, and pipeline caching | `bootleg-gpu`, `bootleg-pipeline` |
| `translation` | Shader decoding and translation | `bootleg-shader` |
| `assets`, `compression`, `audio` | Asset formats and media decoding | `bootleg-formats`, `bootleg-deflate`, `bootleg-opus` |
| `title`, `viewport` | Title integration, controls, and display patches | `bootleg-game`, `bootleg-ultrawide` |
| `telemetry` | Profiling integration | `bootleg-tracy` |

The executable keeps inspection commands in `runtime/src/commands/` and title patches in `runtime/src/patches/`. Renderer diagnostics live in `engine/renderer/src/diagnostics/`; desktop hardware detection lives in `desktop/src-tauri/src/system/`.

Rust module paths preserve existing interfaces across those file moves. Executable names, launcher commands, and the portable release layout remain unchanged. `scripts/check.ps1` runs runtime and desktop checks; `scripts/tests/build-release.ps1` verifies packaging without a compiler or game files.

Upstream authorship, source references, and license notices remain in [CREDITS.md](../CREDITS.md) and the vendor sources.
