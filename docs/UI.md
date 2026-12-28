# UI specification

Familiar to Windows Photos users, original artwork (Fluent System Icons, MIT).

## Tokens
Segoe UI Variable (system font, not bundled); type 12/14/18/28; spacing 4/8/12/16/24; radius 4 controls, 8 surfaces; accent follows system; Mica window, acrylic flyouts; canvas neutral #1C1C1C dark / #F3F3F3 light.

## Screens
- **Gallery:** left rail (All, Favorites, Albums, People, Places, Memories, Folders, Videos, Trash); top search; date-grouped justified grid; timeline scrubber; zoom slider; multi-select bar.
- **Viewer:** photo only; top bar (menu, Edit, Favorite, Print, Share, Delete, Info); bottom filmstrip + zoom; arrows; F11 fullscreen; info pane with name, date, camera, map, histogram, tags, people.
- **Editor (Simple):** right pane with Crop, Enhance, Repair, Stylize tabs; Save copy, Save, Cancel.
- **Editor (Pro):** left tool strip, contextual options bar, Layers/History/Properties docks, saveable workspaces. Toggle keeps the same document.
- **Studio:** memory and video timeline.
- **Settings.**

## Settings (complete list)
General: theme, language, startup page, run in background, default save location, confirm delete, restore last session.
Viewer: mouse wheel (zoom or next), default zoom (fit/actual), loop, background, filmstrip, slideshow interval/transition/music, HDR, color management, animation autoplay.
Library: source folders (incl. OneDrive and iCloud for Windows folders), excludes, network drives, rescan.
Privacy: face grouping on/off, erase face data, location display, strip metadata on share, locked folder (Windows Hello).
AI: models (download, size, license, delete), device (auto/GPU/CPU), indexing on battery.
Editor: shortcuts, units, grid, history depth, autosave, default export format/quality.
Performance: cache size, VRAM limit, prefetch.
About: version, licenses, update check (manual by default).

## Extras
Command palette Ctrl+Shift+P (every action), shortcut editor, drag and drop, multi-window compare.
