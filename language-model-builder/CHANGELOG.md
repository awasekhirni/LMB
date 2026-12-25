# Changelog

## 0.9.0 — 2026-12-23

- Added an opt-in Training-page split control for `.txt`, `.md`, and `.jsonl`; only train-assigned lines enter the educational trainer. Exact imported source digest, complete unique record membership, assignment labels, and record hashes are validated before model/run creation.
- Pinned source and membership SHA-256 values, seed, percentages, and train/validation/test record counts in run reproducibility provenance. Validation/test sets are not scored by this trainer.
- Added service regression coverage for split-only training/provenance and tampered membership rejection; added socket-level malformed RESP request tests and concurrent 8-client/320-command coverage.
- Verification is documented in `TEST_REPORT.md`. Feature F-024 and F-050 remain Partial; backlog completion and the 80% coverage goal remain unproven.

## 0.8.0 — 2026-12-23

- Added deterministic train/validation/test membership manifest generation and JSON export for line-oriented `.txt`, `.md`, and `.jsonl` datasets, configurable seed/proportions, source digest and per-record content hashes, and Data-page controls.
- Bounded source scanning to 512 MiB, retained lines to 8 MiB, and manifests to 100,000 records; unsupported CSV/general JSON inputs and integration with training remain explicit limitations.
- Added tests for repeatability, complete assignment shape, JSON round-trip export, and invalid/unsupported/empty inputs; updated release notes, tracker and architecture.
- Verification results and screenshot smoke evidence are recorded in `TEST_REPORT.md`. Backlog completion and the 80% coverage goal remain unmet; coverage is not measured.

## 0.7.0 — 2026-12-23

- Added the Skills & KPI Workbench with deterministic declarative skill selection, bounded versioned JSON knowledge collections and import/export, prompt templates with placeholder validation/preview, and observed workspace KPIs with explicitly assumed hourly-rate cost estimates.
- Added compatible import conversion for the existing model-builder knowledge curriculum `cards` schema and a separate starter `workbench_knowledge.json`; the two existing knowledge bases remain preserved.
- Added four Workbench service tests for deterministic matching, JSON format/size/import validation, prompt rendering, and observed-versus-estimated KPI math; refreshed installer, architecture ADR, feature status evidence, docs, and isolated-display native screenshots.
- Verification: 28 tests passed; format, strict Clippy, release build, installer syntax, bundled JSON parsing, and screenshot smoke review passed. The request to finish every roadmap item and the 80% coverage goal remain unmet; coverage was not measured.

## 0.6.0 — 2026-12-22

- Added persisted appearance preferences, validated version-1 workspace profile import/export, searchable page palette, global shortcuts, dashboard health/recent-work summaries, and a synthetic onboarding sample.
- Reworked primary text/Markdown/JSONL import into bounded line streaming (512 MiB file, 8 MiB retained line); limited CSV to 8 MiB because the parser materializes records. Added required-field diagnostics, sample splits, operation timing, reproducibility metadata, and training-time source digest enforcement.
- Added atomic dataset-card and evaluation-history exports, auditable bounded run reviews, evaluation deletion, and model-artifact SHA-256 verification.
- Replaced the cache's O(keys) periodic full-map scan with a generation-token min-heap, stale-token checks, queue compaction, and regression coverage for refreshed TTL and INCR.
- Added workspace-profile and CSV-bound tests. Final verification evidence and known gaps are in `TEST_REPORT.md`; full backlog and 80% coverage target remain unmet.

## 0.5.0 — 2026-12-21

- Added fixed-size cache command-latency buckets, average latency reporting, and a 100 ms active expiry sweep.
- Added versioned, checksummed cache snapshots with atomic writes, validation, expired-entry reporting, and restore refusal for nonempty cache state; surfaced save/restore in the UI.
- Added bounded JSONL validation diagnostics, preview, seeded split assignment, exact duplicate candidates for small text inputs, and dataset-card JSON in import metadata.
- Switched local app events to JSON Lines with per-event IDs and added a bounded severity-filtered viewer for current and rotated logs.
- Expanded the suite to 15 tests. P0/P1 and full 50-feature backlog remain incomplete; see `IMPLEMENTATION_PROGRESS.md`.

## 0.4.1 — 2026-12-21

- Added `FEATURES.md` with 50 researched feature candidates, IDs F-001–F-050, user benefits, competitor references, priorities, engineering complexity, and compute-cost impact.
- Added `IMPLEMENTATION_PROGRESS.md` with per-feature status, owner, coverage-measurement state, dates, notes, and status-change history.
- Added `ARCHITECTURE.md` with ADR context, decision, consequences, and alternatives.
- Added `INSTALLATION.md` with Linux/macOS setup, configuration locations, first-run workflow, and troubleshooting.
- Added `TEST_REPORT.md` distinguishing verification from validation and recording measured pass/fail counts and coverage limitations.
- Added screenshot index, ten native UI captures, and contact sheet under `docs/screenshots/`.
- Added `VERSION` and archive SHA-256 manifest.
- Updated README links and version metadata.
- Verification: 10 tests passed; formatting, strict Clippy, release build, installer syntax, JSON parsing, feature-ID checks, screenshots, and ZIP integrity checked. Coverage was not measured.

## 0.4.0 — 2026-12-19

- Extended the competitor-informed roadmap with candidates 51–100.
- Added source-backed research notes covering MLflow, DVC, TensorBoard, Hugging Face Datasets, Great Expectations, vLLM, Prometheus, Redis persistence, and Tokio.
- Added live cache diagnostics to the desktop page for command, hit, miss, error, key, payload-byte, client, and since-start hit-rate snapshots.
- Added a socket-level cache metrics accounting test and periodic UI refresh while cache is active.
- Verification: 10 tests passed; formatting, strict Clippy, release build, installer syntax, JSON validation, roadmap ID checks, and archive integrity passed.

## 0.3.0 — 2026-12-19

- Added an opt-in loopback-only Rust RESP2 cache service and native Cache server controls.
- Implemented bounded framing, binary-safe GET/SET, PING, DEL, EX/PX expiry, TTL/PTTL, INCR, KEYS * and INFO.
- Added payload byte caps, 64-client limit, read/write timeouts, cache start/stop diagnostics, and TTL overflow rejection.
- Added single-generation 5 MiB application log rotation and stderr fallback for log write/flush failures.
- Bundled the user-supplied Redis-like server learning knowledge base alongside the model-builder knowledge base.
- Added the first 50-feature competitor-informed roadmap and architecture decision records.

## Current product limits

The model trainer is an educational character-bigram demonstration. Cache snapshots and generation-token heap expiry are implemented, but sorted sets, Pub/Sub, eviction, ACL/auth/TLS, replication, clustering, and full Redis compatibility are not implemented. Most candidates in the feature register remain planned or partial. See `IMPLEMENTATION_PROGRESS.md` and `TEST_REPORT.md` for exact release status.
