---
name: perf-benchmark
description: Use when measuring or optimizing startup, decode, scrolling, editing, export or memory.
---
# Procedure
Release build; record CPU, GPU, RAM, disk; fixed corpus (JPEG 12/24/50 MP, PNG, HEIC, RAW, 100k-thumb folder); criterion for units, ETW/Windows Performance Analyzer and Tracy for app; cold and warm runs, 20 repetitions; report p50/p95; keep before/after in docs/perf/.
