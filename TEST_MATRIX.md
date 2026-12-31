# RustyPhotos 1.9.3 — Verification Matrix

| Area | Feature / Fix | Automated Coverage | Manual Check |
|---|---|---|---|
| **Build & Lint** | `rustfmt --check` & `clippy -D warnings` (all crates) | `.\scripts\build-fast.ps1 -Mode check` (0 warnings) | — |
| **Core Contracts** | EditGraph schema, budgets, media dimensions, job cancel tokens | `rustyphotos-contracts` (7/7 tests) | — |
| **Codecs & Forensics** | PNG roundtrip, corrupt-byte resilience, ELA, noise map, bit-plane, C2PA/DQT, chained case log | `rustyphotos-codec` (`forensic::tests`, `forensic_ext::tests`) | Visual check on camera JPEG |
| **LayerStack & Undo** | `64×64` Tile Copy-on-Write undo (`98 MB` @ 24 MP / 24 strokes), Crop dimension sync, Lock guard, Flatten | `tile_cow_undo_restores_exact_pixels`, `rpx_rejects_path_traversal_and_locked_layer_blocks_edits` | — |
| **Brush Engine** | Per-stroke coverage (`Opacity` ceiling + `Flow` dab buildup), Eraser Hardness, `0–9` / `Shift+0–9`, `Alt+Right-Drag` HUD | `per_stroke_coverage_caps_at_opacity_and_builds_with_flow`, `bench_p0_after` (`1.67 / 5.54 / 29.52 ms` @ 24 MP) | Physical pen tablet tilt/pressure curve |
| **Type Engine** | Point & area box drag, `Ctrl+A` text select-all, caret edit, Bangla + English shaping, 16 Warps, Outline/Shadow, Vector vs Raster proxy, Type Mask, `.rpx` roundtrip | `box_wrapping_and_caret_hit_test_work`, `rendered_text_stays_inside_measured_bbox`, `renders_english_and_bangla_with_shaping_and_effects`, `rpx_preserves_editable_text_layer_roundtrip` | Visual glyph review |
| **Part B Tools & Transform** | Magic Wand (`Contiguous`, `Anti-alias`, `Sample All`), Free Transform (`Ctrl+T` scale/rot/flip), Pattern Stamp, Art History, Mixer Brush, Patch/Remove, History moved-layer coords | `batch2_wand_options_free_transform_and_subtools`, `step5_selection_ops_gradient_bg_eraser_healing_and_layer_ops`, `history_brush_tracks_moved_layer_offset` | Interactive `Alt+Right-Drag` feel |
| **Gallery / Explorer / Privacy / AI** | Sort/Group/Filter/Rename, Albums filter tabs, People DB wipe, Offline lock, Updater semver & SHA allowlist, Memories dHash & WAV beats | `rustyphotos-app` (28/28 tests) | Live GitHub release updater download |
| **Windows UI / Layout QA** | Sharper left-dock SVG icons, `Frame (K)` & `Rotate View (R)` tiles, right-dock `112px` splitter min-height (`Compare`/`Save Copy` unclipped), Rulers (`Ctrl+R`), Grid (`Ctrl+'`), Free Transform bar | Windows headless `PrintWindow` screenshot verification across Viewer, Edit, Gallery/Albums, Settings | Interactive mouse & resize inspection |
