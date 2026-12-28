# Roadmap and gates
Advance only when the gate passes with evidence.

| Phase | Scope | Owners | Gate |
|---|---|---|---|
| 0 | research, spikes, ADRs, contracts, CI, benchmarks of installed Photos | researcher, architect, perf | stack chosen on measured data |
| 1 | Viewer V01-V06 | imaging-core, ui-fluent, platform | budgets met; 1000 corrupt files no crash |
| 2 | Library L01-L04, X01 | library-search, ui | 100k library smooth |
| 3 | Simple editor, edit graph, export | render, editor-tools | golden tests; originals untouched; ship v0.1 |
| 4 | AI: cutout, erase, upscale, search, faces | ai-ml | license registry complete; CPU works |
| 5 | Memories M01-M06 | memories-video | 1000-photo trip to video under 2 min on reference PC |
| 6 | Pro editor E01-E08, E11, E13, E14 | editor-tools, render | workflow tests: retouch, composite, batch |
| 7 | Vector, PSD, filters, merge | vector, editor-tools | round-trip tests |
| 8 | Plugins, CLI/MCP, localization, v1.0 | all | security review, installer, docs |

## Parallel lanes (after contracts freeze)
A codec+cache, B render+graph, C UI, D AI research. Separate worktrees, merge through orchestrator, qa-security reviews each merge.

## Task template
ID, owner, inputs, files, out of scope, acceptance test, budget, evidence.

## Risks
Scope (ship v0.1 before Pro); Slint/wgpu integration; model size and GPU variety; HEVC patents; face data privacy; brand confusion.
