---
name: sqlite-library
description: Use when designing SQLite schemas, FTS5 search, migrations, folder indexing, or local vector indexes in rustyphotos-library.
---
# Procedure
1. Use WAL mode, `synchronous = NORMAL`, foreign keys ON, busy timeout, and prepared statements only (never string-interpolated SQL).
2. Run all DB access on a dedicated worker thread behind bounded channels; UI reads use immutable snapshots or paginated view models.
3. Version every schema change with transactional forward migrations and a rollback/backup test on a real copy.
4. Incremental indexing: compare `(path, size, mtime_ns)` first, hash lazily off the hot path, support cancellation and battery/idle throttling.
5. Handle long paths (`\\?\`), UNC paths, Unicode/Bangla filenames, offline external drives, and read-only directories gracefully without dropping indexed records.
6. Face embeddings, locations, and private indexes stay local, protected via Windows DPAPI, and erasable in one atomic action; Locked Folder rows are excluded from search and memories at the query layer.
7. Test query plans (`EXPLAIN QUERY PLAN`) and scrolling pagination at 100k–500k rows.
