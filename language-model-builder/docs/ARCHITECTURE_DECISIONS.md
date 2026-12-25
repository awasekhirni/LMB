# Architecture decisions — v0.4.0

This document records the choices that shape the current Rust desktop prototype. It separates choices that are implemented from target architecture work that remains incomplete. The main design goal is a local desktop learning tool with explicit limits, visible operations, and no automatic cloud dependency.

## System outline

The executable is a Rust 2024 native desktop app built with egui/eframe. SQLite stores workspace metadata and audit/lineage records. Imported datasets remain at their original local paths. A character-bigram service demonstrates the import → train → registry → generation lifecycle. The new cache service runs only when a user starts it, uses a loopback TCP socket, and speaks a bounded RESP2 subset. The supplied Redis study knowledge base is preserved as `share/language-model-builder/redis_cache_knowledge_base.json`; the separate model-builder knowledge base remains bundled as `knowledge_base.json`.

## Decisions and status

### ADR-001 — Rust and native desktop UI (implemented)

Use Rust stable with edition 2024 and egui/eframe. The GUI and local processing share one executable, so the learning prototype avoids a browser/server dependency. Native packaging uses Cargo. GUI regression tests require a graphical session and are not replaced by unit tests.

### ADR-002 — SQLite for local workspace metadata (implemented)

Use bundled SQLite through rusqlite. Enable foreign keys and WAL mode. Keep model artifacts and source datasets as files; store their identifiers, digests, lineage and status in the database. Use SQLite online backup for the database. A database backup does not back up source corpora or model files, and the UI must state that limitation.

### ADR-003 — Local-first, account-free default (implemented)

Store data under `$XDG_DATA_HOME/language-model-builder` or `~/.local/share/language-model-builder`. Do not make network calls or telemetry. The installer is user-level. This simplifies privacy posture but does not encrypt local files or implement multi-user access isolation.

### ADR-004 — Keep the training baseline truthful (implemented)

Retain the character-bigram demonstration until an actual inference/training backend is integrated. Do not label it Transformer fine-tuning. Future backends should sit behind an adapter boundary and publish runtime, model format, accelerator, license and resource requirements independently from the GUI.

### ADR-005 — Separate requested feature backlog from delivered behavior (implemented as documentation)

Track 100 candidates in `docs/FEATURE_ROADMAP.md` with category, user value, priority and release status. “Planned” and “Partial” are not presented as shipped capabilities. Re-evaluate priorities after adding acceptance criteria and a release gate per feature.

### ADR-006 — Embed a cache service, but keep it opt-in and loopback-only (implemented)

The cache starts only from the desktop Cache server page and binds to IPv4 loopback. Port 6380 is the UI default; port zero is supported by the module for tests. The OS-local boundary is the current security control. There is no password, ACL or TLS, so non-loopback binding, reverse proxies and port forwarding are unsupported and unsafe.

### ADR-007 — Implement a bounded RESP2 subset (implemented)

The parser accepts array requests composed of bulk strings, caps arguments at 1,024, bulk and total payloads at 8 MiB, bounds protocol-line length, validates CRLF, and uses length-prefixed binary-safe values. It processes sequential request/reply commands, which allows pipelined request bytes to be handled in order. Current commands: PING, GET, SET with EX/PX, DEL, EXPIRE, PEXPIRE, TTL, PTTL, INCR, KEYS * and INFO. Unsupported syntax returns errors. This is not a claim of general Redis compatibility.

### ADR-008 — Use bounded thread-per-client rather than implement a production event loop now (implemented, limited)

The service uses a nonblocking listener, a short accept polling interval, one thread per accepted client, read/write timeouts and a maximum of 64 client threads. This keeps the first implementation small and avoids blocking the UI thread. It does not implement the attachment's poll/epoll state machine or a worker pool. A production service should measure throughput and tail latency, then select an event-loop or async runtime with explicit backpressure.

### ADR-009 — Bound cache payload bytes; reject rather than silently evict (implemented, limited)

The configured cache limit counts key and value payload bytes. Writes exceeding it return an error. This is predictable for an educational cache and avoids data loss from an unimplemented eviction policy. It is not a full resident-memory bound: hash-map capacity, allocator overhead, thread stacks and protocol buffers add overhead. A future policy must expose effective memory and document eviction semantics.

### ADR-010 — Use lazy TTL expiration in v0.4.0 (implemented, limited)

Expired values are purged on access. This avoids a background timer or heap in the initial release. Expired keys not accessed again can remain allocated until another operation touches that key or application shutdown. The next cache milestone is an expiry heap with monotonic deadlines and stale-entry protection, based on the attached knowledge base.

### ADR-011 — Keep cache state ephemeral (implemented)

Cache values live in memory and disappear on Stop or application exit. No RDB snapshot, AOF, restore, replication, clustering or crash recovery exists. The UI labels this explicitly. Persistence will require a versioned format, atomic writes, corruption handling and restore tests before it is enabled.

### ADR-012 — Log operator-facing cache lifecycle events (partially implemented)

Cache start, stop and start errors use the existing local application log. Cache command contents are not logged. The app rotates a log larger than 5 MiB to one `.log.1` backup and falls back to stderr if a write or flush fails. `INFO` returns basic commands/hits/misses/errors/key count/bytes/client count, and v0.4.0 adds a live GUI metrics view; JSON log schema, correlation IDs and latency histograms remain unimplemented. Do not log corpus text, prompts or cache values by default.

### ADR-013 — Test the service on real sockets (implemented, more testing needed)

Unit tests bind ephemeral loopback ports and exercise the TCP protocol. Tests cover binary-safe values, PING, SET/GET, expiry, INCR, DEL, INFO, memory-cap rejection, unknown commands, port conflicts, pipelining and v0.4 metrics accounting. Remaining release gates are parser fuzz/property tests, malformed-frame matrices, concurrent load, graceful shutdown under active clients and a graphical UI smoke test.

### ADR-014 — Treat installer as source build, not a universal binary (implemented)

`install.sh` builds release mode on the target system and installs to `~/.local/bin`, knowledge bases to the user data directory, and a desktop entry when available. Ubuntu/Debian can request common development packages with `--install-deps`. First setup needs Rust/Cargo and network access to download crates. The GUI requires OS display libraries; test the installer on each supported distribution before broad release.

### ADR-015 — Expose low-cardinality cache snapshots in the native UI (implemented in v0.4.0)

Keep cache state in the shared in-process service and expose a read-only point-in-time snapshot to the UI. The panel shows command, hit, miss and error totals, current key count, payload bytes versus configured cap, connected clients, and hit rate since listener start. Counters reset when the listener restarts. No metric history, latency histogram, Prometheus endpoint, process resource sampling or persistence is implied. The shared state mutex makes snapshots consistent, but reads briefly contend with command execution; benchmark before higher-load use.

## Cache command reference

Use `redis-cli -h 127.0.0.1 -p 6380` if redis-cli is installed. The service returns RESP2. Try `PING`, `SET demo value`, `GET demo`, `SET timed value PX 5000`, `PTTL timed`, `INCR counter`, `KEYS *`, `INFO`, and `QUIT` (QUIT is not implemented; close the client to disconnect). RESP2 clients may pipeline commands. `KEYS` supports only the exact `*` wildcard to avoid unbounded pattern-engine behavior.

## Operational requirements before wider use

Do not store irreplaceable or sensitive information in this cache. The service is experimental, ephemeral, and lacks auth and encryption. Do not expose port 6380. Run the test suite and strict lint checks after code changes. Verify backup restore on a copy before relying on the SQLite backup feature. Measure performance with representative workloads before making capacity or latency claims.
