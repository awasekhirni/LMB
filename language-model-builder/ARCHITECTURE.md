# Architecture — Language Model Builder v0.9.0

The current release is a local-first educational desktop prototype. It combines an egui/eframe UI, SQLite workspace metadata, a character-bigram training demonstration, and an opt-in loopback RESP2 cache subset. The architecture separates implemented decisions from proposed extensions.

## System boundaries

```text
Native UI (egui/eframe)
  ├── services: import, validation, training, evaluation, backup
  ├── SQLite: datasets, runs, models, lineage, audit
  ├── local files: source paths, generated artifacts, rotating app log
  └── opt-in cache module: loopback TCP, bounded RESP2 subset
```

The application does not upload data or enable telemetry. Imported source files remain at their original paths. SQLite backups cover the metadata database, not source corpora or model artifacts. The cache is experimental and ephemeral. It is not a general Redis replacement. See the ADRs below for module details and [FEATURES.md](FEATURES.md) for candidates.

## ADR-001 — Rust native desktop with egui/eframe

**Context:** The product is a local educational workbench and should run without a hosted service. **Decision:** Use stable Rust, edition 2024, and egui/eframe in one native executable. **Consequences:** UI and service code share process boundaries and deployment is a Cargo build; GUI tests require a graphical session. **Alternatives considered:** Browser-only UI, Electron, and a separate local web server.

## ADR-002 — SQLite for workspace metadata

**Context:** The app needs durable local records for datasets, runs, models, lineage, and audit events. **Decision:** Use bundled SQLite through rusqlite with WAL and foreign-key enforcement. **Consequences:** Metadata queries and online database backups work offline, but backup does not include referenced files. **Alternatives considered:** JSON files, a remote database, or a server process.

## ADR-003 — Local-first storage and no telemetry

**Context:** Users may work with private corpora. **Decision:** Store application data beneath `$XDG_DATA_HOME/language-model-builder` or `~/.local/share/language-model-builder`, and make no telemetry or upload calls. **Consequences:** Data stays on the device, but local files are not encrypted and single-user role labels do not enforce multi-user access. **Alternatives considered:** Cloud workspace synchronization and account-bound identity.

## ADR-004 — Keep the trainer educational and truthful

**Context:** A full Transformer training stack is outside the current code. **Decision:** Retain a character-bigram demonstration and identify it as such throughout the UI and docs. **Consequences:** The current import → train → registry → generation path works as a small local demonstration but does not produce an LLM. **Alternatives considered:** Claiming production fine-tuning or integrating an external backend before its adapter contract is designed.

## ADR-005 — Cache is opt-in and loopback-only

**Context:** A local cache can support development workflows but the current server has no authentication or TLS. **Decision:** Start it only by explicit UI action and bind only to IPv4 loopback. **Consequences:** It cannot be safely exposed through port forwarding or a proxy; values are lost on stop. **Alternatives considered:** Binding on all interfaces; rejected because the server has no transport security.

## ADR-006 — Bounded RESP2 subset and client model

**Context:** The supplied Redis curriculum covers framing, command dispatch, TTL, sorted sets, and event-driven I/O. **Decision:** Implement bounded RESP2 arrays/bulk strings and a small command subset with a 64-client cap and one thread per accepted client. **Consequences:** Binary-safe requests and pipelining work for supported commands, while full Redis compatibility, async event loops, Pub/Sub, sorted sets, and eviction remain absent. **Alternatives considered:** Full Redis protocol parity or an async runtime; deferred until benchmarks and conformance tests exist.

## ADR-007 — Reject over-cap cache writes

**Context:** Silent eviction would lose data without a documented policy. **Decision:** Reject writes that exceed the configured key/value payload-byte cap. **Consequences:** The configured cap is not a full resident-memory bound because map and allocator overhead are excluded. **Alternatives considered:** LRU/LFU eviction; deferred until memory accounting and eviction semantics are tested.

## ADR-008 — Generation-token expiry heap and opt-in snapshots

**Context:** Expired keys should release capacity without client reads while overwrites and TTL changes make old queue entries stale. **Decision:** Maintain a min-heap of expiry tokens containing deadline, key, and per-entry generation; active cleanup pops due tokens and removes a key only when generation and deadline still match. Queue compaction rebuilds from live entries after stale growth. A background task checks the heap about every 100 ms. Opt-in version-1 JSON snapshots retain SHA-256 validation, same-directory atomic rename, empty-cache restore, and wall-clock expiry serialization. **Consequences:** Cleanup is O(log n) per expiry token rather than an O(keys) scan, with bounded stale-token accumulation; a wall-clock change can still affect expiry after restore. The heap is protected by the cache-state mutex, and this is not a durable Redis persistence format. **Alternatives considered:** Full-map sweeps (replaced), Redis-compatible RDB/AOF, and automatic snapshots.

## ADR-009 — Local rotating structured application log

**Context:** Operators need error context without logging private prompts or dataset rows. **Decision:** Write local JSON Lines with UTC time, severity, per-event UUID and single-line message; retain one 5 MiB rotation backup, provide a bounded severity-filtered UI viewer, and fall back to stderr on write failure. **Consequences:** Events are machine-readable and locally reviewable, but the UUID is not a cross-event trace ID and logs are not remotely exported. **Alternatives considered:** Remote telemetry and log aggregation; rejected for default local-only mode.

## ADR-010 — Low-cardinality cache snapshots in the UI

**Context:** Cache INFO counters existed, but operators could not see them in the desktop panel. **Decision:** Expose a read-only metrics snapshot and refresh the UI periodically while the cache is running. **Consequences:** Users see commands, hits, misses, errors, key count, payload bytes, clients, since-start hit rate, fixed latency buckets and average latency; there is no history, percentile reporting, CPU/RAM sampler, or metrics endpoint. **Alternatives considered:** External monitoring service and per-key labels; avoided to keep the cache local and metrics bounded.

## ADR-011 — Verify each release with executable checks

**Context:** Documentation claims must track actual behavior. **Decision:** Require Rust formatting, unit tests, strict Clippy, release build, installer syntax validation, JSON parsing, roadmap validation, and ZIP integrity checks. **Consequences:** These checks verify code and package properties but do not replace manual usability review, UI automation, or coverage measurement. **Alternatives considered:** Treating a successful compile as complete validation; rejected.

## ADR-012 — Bounded local import and CSV safety ceiling

**Context:** Large text-like sources should not be read wholly into memory, but the selected CSV parser materializes a complete record before validation. **Decision:** Stream line-oriented formats with an 8 MiB retained-line cap and 512 MiB source-file cap; reject CSV files above 8 MiB before constructing the parser. Required-field diagnostics and previews are bounded samples/metadata, not data transformation. **Consequences:** Large text/Markdown/JSONL input has bounded line memory, but progress, cancellation, resume, full validation result retention, and large CSV ingestion are not supported. Imported source files remain referenced, not copied; training verifies the source digest to detect post-import edits. **Alternatives considered:** Unbounded CSV record buffering, copying all corpora into SQLite, and implementing a custom RFC 4180 streaming parser.

## ADR-013 — Versioned, corpus-free workspace profiles

**Context:** Users need portable preferences without accidentally moving sensitive local corpora or prompts. **Decision:** Workspace profiles are versioned JSON containing UI appearance, default labels, required JSONL keys, and cache port only; validate ranges and enum values before save/load. **Consequences:** Profiles do not include data, credentials, chats, or model artifacts. **Alternatives considered:** Full-workspace archives; deferred due to sensitivity and conflict handling.

## Known extension boundaries

Runtime adapters, importer progress/cancellation/resume, large CSV streaming, persisted rich validation rules, training-consumed split manifests, PII review, cross-event trace correlation, typed error hierarchy, CPU/memory sampling, crash recovery, eviction, ACL/auth/TLS, and Redis compatibility remain unimplemented or partial in v0.8.0. Prompt editing/deletion and full revision lineage remain absent. The [implementation tracker](IMPLEMENTATION_PROGRESS.md) is the release status source.


## ADR-014 — Versioned local JSON Workbench repositories and explicit cost assumptions

**Context:** Users requested deterministic skills, editable JSON knowledge, reusable prompt templates, and operation/cost metrics without changing the application's offline-first boundary. **Decision:** Keep the existing SQLite `settings` key/value table as the small-workspace persistence host, storing bounded version-1 JSON collection documents for skills, knowledge entries, and prompts. Validate format/version and entry fields before writes/imports; audit collection mutations without copying content into logs. Skill matching requires all configured case-insensitive substring terms; matches order by descending priority and stable ascending ID. Skill steps are declarative display text, never executable code. Prompt placeholders use a constrained identifier grammar and require supplied preview values; inserted values are not recursively expanded. KPIs are derived from observed SQLite rows and recorded training operation metadata. Cost is an estimate using a user-entered hourly rate multiplied by observed elapsed training time, with exclusions stated in the UI. **Consequences:** No database schema migration is needed and repositories are included in normal SQLite backups; JSON collections are bounded to 2 MiB, not independently searchable, and do not have conflict-aware cross-device synchronization. Prompt records are appended as version 1; editing/deletion and full revision lineage are not implemented. Cost is not an invoice, energy measure, or complete TCO. **Alternatives considered:** Separate normalized tables and a plugin execution engine (deferred; higher migration/security scope), automatic model/endpoint prompt execution (not available in the current model boundary), and inference of cost from unsupported hardware telemetry (rejected).

## v0.8.0 implementation boundary

The Workbench is implemented in `src/workbench.rs` and exposed in a dedicated UI page. The bundled starter `workbench_knowledge.json` is additive; the two pre-existing knowledge bases remain unchanged. JSON import adapts the existing curriculum `cards` array to local entries as well as accepting the native collection format. The full F-001–F-050 backlog is still incomplete; use the release tracker and report as the status source.

## ADR-015 — Deterministic split manifests are explicit exports

**Context:** A deterministic seed alone does not give users an auditable, complete train/validation/test membership record, and the current trainer has no split-aware data contract. **Decision:** Generate a version-1 JSON manifest on demand for nonblank line records in `.txt`, `.md`, and `.jsonl`. A SHA-256 bucket is derived from the seed, physical line number, and line bytes; the configured validation and test intervals are disjoint, with remaining buckets assigned to train. Each membership records line number and a content hash; the envelope includes source digest and split parameters. Source data remains untouched. Stream input with the existing 512 MiB source/8 MiB line limits and cap manifest membership at 100,000 records. **Consequences:** Repeated generation for the same bytes and parameters is deterministic. In v0.9.0 the optional training path requires exact dataset source digest, complete unique membership for nonblank physical lines, allowed assignment labels, and per-line SHA-256 agreement before training; only train-assigned lines form the educational model corpus. Run provenance pins split parameters, full source digest, membership digest and partition counts. Validation/test records are not scored or used for model selection. CSV records with quoted newlines and arbitrary JSON structures remain unsupported. **Alternatives considered:** Implicitly split without a persisted membership contract, materialize dataset rows in SQLite, or silently interpret CSV/JSON as lines (rejected because record boundaries can differ).

## ADR-016 — Training consumes only validated train membership

**Context:** An exported split that the trainer ignores can mislead users about evaluation leakage protection. **Decision:** Keep full-corpus educational training as the default, but provide an explicit checkbox path that regenerates the manifest from the selected catalogued source parameters, revalidates it against the imported immutable digest, and constructs a corpus only from train-assigned nonblank lines. Invalid, incomplete, duplicate, out-of-source, wrong-hash or empty-train membership aborts before model/run creation. Record provenance includes split seed/percentages, source SHA-256, canonical membership-document SHA-256 and train/validation/test counts. **Consequences:** This reduces accidental validation/test training for the supported line formats, but the trainer still has no validation metric and does not evaluate held-out partitions. The record content is loaded within the existing 20 MiB educational-trainer limit, and no split option is available for CSV/general JSON. **Alternatives considered:** Automatically enable splitting for all existing training (rejected as a breaking change), or claim held-out evaluation without an evaluator (rejected).
