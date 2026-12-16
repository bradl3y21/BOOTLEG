# BOOTLEG branding

BOOTLEG follows Portside's text-first look: the launcher title bar uses a monospace ASCII-art wordmark and the UI icon set is bracketed ASCII glyphs instead of SVG line art. The square charcoal/lime **B** badge remains for the taskbar, browser favicon and Windows installer.

The title-bar wordmark (`desktop/src/components/icons.ts`, `brandAscii`):

```text
####  ###   ###  ##### #     #####  ####
#   # #   # #   #   #   #     #     #   #
####  #   # #   #   #   #     ####  #   #
#   # #   # #   #   #   #     #     #   #
####   ###   ###    #   ##### #####  ####
```

## Assets

- [Square mark](../desktop/public/bootleg-mark.png): the charcoal badge and **B** mark. Used for the browser favicon and as the source for app icons.
- [Windows icon](../desktop/src-tauri/icons/icon.ico): the square mark exported at 16, 20, 24, 32, 48, 64, 128, and 256 pixels. The launcher and Windows installer both use this icon.

Keep each asset's proportions and transparency. The default palette uses lime `#8cff00`, charcoal `#0c0f0b`, and silver-white `#f4f6f0`. The stored default theme preset ID remains `ember`, preserving existing settings and custom palette support.

## Icon preparation

To export the Windows icon again after replacing the square PNG, run:

```powershell
.\scripts\export-brand-icons.ps1
```

The script performs size and file-format conversion only. Keep the source images as the source of truth for the brand.
