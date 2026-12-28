# Feature catalog: viewer, library, memories
Priority P1 (first releases), P2, P3. Every ID needs a test.

## Viewer
| ID | P | Feature and acceptance |
|---|---|---|
| V01 | 1 | Formats: JPEG, PNG, GIF, BMP, TIFF, WebP, AVIF, HEIC, JXL, SVG, ICO, DDS, PSD preview, common RAW |
| V02 | 1 | Zoom, pan, fit, actual pixels, rotate, flip, pixel grid at high zoom |
| V03 | 1 | Folder navigation, filmstrip, order follows Explorer sort |
| V04 | 1 | Info pane, editable date/caption/rating/tags/location |
| V05 | 1 | Copy, rename, delete, print, share, set wallpaper, open with, reveal in Explorer |
| V06 | 1 | HDR display and wide gamut with color management |
| V07 | 2 | Video playback with trim, frame grab, mute, speed, rotate |
| V08 | 2 | Slideshow with music and transitions |
| V09 | 2 | Compare 2-4 images with synced zoom |
| V10 | 2 | OCR: select and copy text in photo |
| V11 | 2 | Animated GIF/WebP/APNG, motion photos |

## Library
| ID | P | Feature |
|---|---|---|
| L01 | 1 | Index local, external, network and cloud-synced folders without copying |
| L02 | 1 | Timeline by day/month/year |
| L03 | 1 | Albums, smart albums (rules), favorites, ratings, tags |
| L04 | 1 | Trash view through Recycle Bin |
| L05 | 2 | People and pets groups: merge, split, name, hide (pets need a separate model) |
| L06 | 2 | Places map with offline vector tiles and offline reverse geocoding (check data licenses) |
| L07 | 2 | Natural search: "red car at beach 2024" using embeddings + metadata + OCR |
| L08 | 2 | Duplicate and similar finder, burst stacks, best-shot suggestion |
| L09 | 2 | Cleanup: blurry, screenshots, receipts, large videos |
| L10 | 2 | Google Takeout import restoring dates, albums, locations from JSON |
| L11 | 2 | Locked folder: encrypted, Windows Hello, excluded from search and memories |
| L12 | 3 | LAN sharing to phone by QR, explicit and temporary |
| L13 | 3 | Ask-your-library answers from the local index, showing source photos |

Cloud: no Google Photos or iCloud API dependency. Verify current API limits before any connector; synced folders and Takeout are the supported path.

## Memories and creations (Google Photos behaviour, fully local)
| ID | P | Feature |
|---|---|---|
| M01 | 2 | Memories carousel: On this day, trips, people, pets, seasons, themes |
| M02 | 2 | Full-screen story player: tap forward/back, hold to pause, music, hide person/date/photo |
| M03 | 2 | One click "make video": auto selection, titles, Ken Burns, beat-matched cuts |
| M04 | 2 | Video maker: type a description, get candidate clips, reorder, trim, duration, text, filter per item, fit/fill, change song and re-sync |
| M05 | 2 | Collage with layouts and free canvas |
| M06 | 2 | Animation (GIF/MP4) from bursts |
| M07 | 3 | Cinematic photo: depth parallax |
| M08 | 3 | Year recap with stats (moments, people, places) |
| M09 | 3 | Style remix (local style transfer); diffusion photo-to-video only as optional experimental pack after license and hardware review |

## Beyond Photos (differentiators)
| ID | P | Feature |
|---|---|---|
| X01 | 1 | Command palette |
| X02 | 2 | Edit recipes: copy a look, batch apply, share as a small file |
| X03 | 2 | Privacy scrubber: GPS/EXIF, blur faces, plates, IDs before sharing |
| X04 | 2 | Match look of a reference photo |
| X05 | 2 | Time machine: scrub through edit history, side by side |
| X06 | 2 | Then-and-now pairs from the same place |
| X07 | 3 | Growing-up timelapse aligned on a chosen face |
| X08 | 3 | Group photo fix: swap closed eyes from burst frames |
| X09 | 3 | Date/location repair assistant for scanned photos |
| X10 | 3 | rustyphotos-cli and local MCP server (off by default) so agents can automate |
| X11 | 3 | WASM plugin marketplace with permissions |
| X12 | 3 | Offline alt-text and caption writer |
