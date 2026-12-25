# Implementation progress — F-001 to F-050

This tracker describes the v0.9.0 repository state as of 2026-12-23. Status applies only to the implementation described in the note. **Not Started** is the default for proposed features. Test coverage is `N/M` because no coverage tool was run; this is not a 0% measurement.

| Feature ID | Status | Owner | Test Coverage % | Date | Notes |
|---|---|---|---:|---|---|
| F-001 | Partial | Product/engineering | N/M | 2026-12-22 | Dashboard storage probe and recent-data summaries are present; there is no guided first-run wizard. |
| F-002 | Integrated | Product/engineering | N/M | 2026-12-22 | Ctrl/⌘+K opens a searchable page palette; behavior is covered by code review, not automated GUI tests. |
| F-003 | Integrated | Product/engineering | N/M | 2026-12-22 | Preferences exposes the global navigation shortcut map; no automated GUI test. |
| F-004 | Partial | Product/engineering | N/M | 2026-12-22 | Accessibility caveat is documented in preferences; no complete names/focus/screen-reader audit. |
| F-005 | Partial | Product/engineering | N/M | 2026-12-22 | Persisted theme and text-scale choices, including high contrast; no system theme synchronization or GUI test. |
| F-006 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-007 | Integrated | Product/engineering | N/M | 2026-12-22 | Version-1 workspace profile save/load is validated and tested; it excludes corpus, prompts, and credentials. |
| F-008 | Partial | Product/engineering | N/M | 2026-12-22 | Dashboard shows recent datasets/runs; missing-source recovery links are not implemented. |
| F-009 | Integrated | Product/engineering | N/M | 2026-12-22 | Local synthetic onboarding sample is created/reused and its test verifies it is labeled as synthetic. |
| F-010 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-011 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-012 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-013 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-014 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-015 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-016 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-017 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-018 | Partial | Product/engineering | N/M | 2026-12-23 | Workbench stores local prompt templates with version-1 format, placeholder validation and exact local preview; no edit/delete UI, serving integration, or revision lineage. |
| F-019 | Partial | Product/engineering | N/M | 2026-12-22 | Evaluation records can be exported/deleted with a sensitive-text warning; a full conversation history workflow is absent. |
| F-020 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-021 | Partial | Product/engineering | N/M | 2026-12-22 | Incremental bounded-line scan up to 512 MiB with an 8 MiB line cap; CSV files are capped at 8 MiB because records are materialized. No progress, cancellation, or resume. |
| F-022 | Partial | Product/engineering | N/M | 2026-12-22 | A 256-byte preview, record counts, byte size, and bounded split sample are recorded; configurable schema sampling is absent. |
| F-023 | Partial | Product/engineering | N/M | 2026-12-22 | Required JSONL keys are configurable and failures counted, but invalid rows are retained and types/ranges/null thresholds are absent. |
| F-024 | Partial | Product/engineering | N/M | 2026-12-23 | v0.9.0 adds optional train-time consumption for .txt/.md/.jsonl. It checks source digest, complete unique membership for nonblank lines, allowed assignments and per-record hashes; only train-assigned lines train the educational model. Run provenance records source/manifest digests, parameters and partition counts. Tests cover success/provenance and tamper rejection. CSV/general JSON, held-out evaluation and validation metrics remain absent. |
| F-025 | Partial | Product/engineering | N/M | 2026-12-22 | Exact duplicate candidates are reported for small text/Markdown sources; no normalization, near-duplicates, or review/removal UI. |
| F-026 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-027 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-028 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-029 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-030 | Integrated | Product/engineering | N/M | 2026-12-22 | Dataset cards are stored in metadata and exported as JSON via a tested user action/API. |
| F-031 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-032 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-033 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-034 | Partial | Product/engineering | N/M | 2026-12-22 | Model artifact SHA-256 can be verified and tampering is tested; full run artifact manifest (size/time/path set) is absent. |
| F-035 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-036 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-037 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-038 | Integrated | Product/engineering | N/M | 2026-12-22 | Run notes and allowlisted review statuses are bounded, persisted, audited, and tested. |
| F-039 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-040 | Partial | Product/engineering | N/M | 2026-12-22 | Training records seed, app/backend version, source digest/path, OS/architecture, duration, and throughput; hardware metadata is absent. |
| F-041 | Partial | Product/engineering | N/M | 2026-12-22 | Import/training operation fields remain available; Workbench summarizes observed recorded training duration/throughput. Evaluation timing coverage and historical migration are absent. |
| F-042 | Not Started | Product/engineering | N/M | 2026-12-21 | Candidate only; not implemented in this release. |
| F-043 | Partial | Product/engineering | N/M | 2026-12-23 | Workbench computes an explicitly labeled hourly-rate × observed training-time estimate with exclusions; no CPU/RAM sampler, energy measurement, persistent price profile, or full cost accounting. |
| F-044 | Partial | Product/engineering | N/M | 2026-12-22 | Local JSON Lines events include timestamp, severity, event UUID, and message; operation/run correlation and redaction are absent. |
| F-045 | Partial | Product/engineering | N/M | 2026-12-22 | Operations page filters bounded current/rotated logs; redacted copy/export and automated GUI verification are absent. |
| F-046 | Integrated | Product/engineering | N/M | 2026-12-19 | Implemented as the v0.4.0 cache snapshot panel. Real RESP socket tests cover the counters; UI refresh behavior has no automated UI test. |
| F-047 | Partial | Product/engineering | N/M | 2026-12-21 | Fixed latency buckets and average are visible; no percentiles, per-command-class breakdown or overhead benchmark. |
| F-048 | Integrated | Product/engineering | N/M | 2026-12-21 | Version-1 checksummed atomic snapshots validate and restore only into an empty running cache; expired entries are counted; expiry uses wall-clock time. |
| F-049 | Integrated | Product/engineering | N/M | 2026-12-22 | Background expiry uses a min-heap with per-entry generations; stale tokens are ignored and queue compaction bounds stale buildup. |
| F-050 | Partial | Product/engineering | N/M | 2026-12-22 | Socket tests now include malformed RESP requests and 8 concurrent clients issuing 320 commands, in addition to supported commands, binary values, TTL, expiry, snapshots, limits and pipelining. Fuzzing, exhaustive malformed-frame corpus, client-cap/shutdown stress and Redis differential testing remain. |

## v0.9.0 status summary

Updated 2 feature implementation notes in this release; both statuses remain Partial. Overall register: **9 Integrated**, **19 Partial**, and **22 Not Started**. Test coverage remains N/M; the 80% target is not demonstrated.

## Status-change history

| Date | Feature ID | Previous status | New status | Evidence |
|---|---|---|---|---|
| 2026-12-19 | F-046 | Not Started | Integrated | v0.4.0 code includes live cache counters and UI panel; 10-test suite includes a real TCP metrics accounting test. |
| 2026-12-21 | F-001–F-050 except F-046 | — | Not Started | Initial tracker created from the feature register. |
| 2026-12-21 | F-021–F-025, F-030 | Not Started | Partial | Bounded data quality helpers and import metadata diagnostics added; see feature-specific scope notes. |
| 2026-12-21 | F-044–F-045 | Not Started | Partial | JSONL local logging and bounded severity-filtered operations viewer added; no true cross-event trace correlation. |
| 2026-12-21 | F-047, F-049 | Not Started | Partial | Fixed latency buckets exposed; periodic active expiry scan added, but no percentile reporting or generation-token queue. |
| 2026-12-21 | F-048 | Not Started | Integrated | Versioned checksummed atomic snapshot API and UI save/restore controls; empty-cache restore enforced, expired entries counted. |
| 2026-12-21 | F-050 | Not Started | Partial | Snapshot and active-expiry test cases added; broad concurrency, fuzz and differential suites remain outstanding. |

| 2026-12-22 | F-001 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-002 | Not Started | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-003 | Not Started | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-004 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-005 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-007 | Not Started | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-008 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-009 | Not Started | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-019 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-030 | Partial | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-034 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-038 | Not Started | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-040 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-041 | Not Started | Partial | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |
| 2026-12-22 | F-049 | Partial | Integrated | v0.6.0 implementation; direct behavior tests where applicable; see TEST_REPORT.md. |

The brief requests implementation of every pending candidate. That requirement is not met: 22 features remain Not Started and 19 are Partial. P0/P1 completion and the 80% coverage target are not demonstrated; statuses above deliberately distinguish partial workflows from fully delivered features.

| 2026-12-23 | F-018 | Not Started | Partial | v0.7.0 local prompt repository with bounded placeholder validation and preview; serving integration and version history remain absent. |
| 2026-12-23 | F-043 | Not Started | Partial | v0.7.0 assumption-labeled hourly rate × observed training duration estimate; no CPU/RAM or energy measurements. |
| 2026-12-23 | F-024 | Partial | Partial | v0.8.0 adds deterministic complete three-way membership manifest export for bounded line-oriented datasets. CSV/general JSON, actual split application during training, and manifest pinning to run provenance remain unimplemented. See service tests and `TEST_REPORT.md`. |

| 2026-12-23 | F-024 | Partial | Partial | v0.9.0 adds opt-in train-only membership application with source/record validation and pinned provenance; service test verifies run data and rejects tampered membership. Held-out evaluation and other formats remain absent. |
| 2026-12-23 | F-050 | Partial | Partial | v0.9.0 adds malformed-frame socket cases and an 8-client/320-command integration test. Fuzzing and Redis differential testing remain absent. |
