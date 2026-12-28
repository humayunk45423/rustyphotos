---
name: edit-graph
description: Use when adding an edit operation, undo/redo, sidecar format or batch recipe.
---
# Procedure
Node = id, type, version, params, mask, blend, opacity. Pure and deterministic; AI results cached as assets with model hash. Versioned JSON with migrations. History survives restart. A recipe is a graph minus the source.
