# Feature roadmap and implementation status (v0.4.0)

The platform's next product direction is a local-first workbench that makes model selection, data preparation, training, evaluation and runtime operation understandable without hiding resource cost. The first 50 candidate features below are organized by user journey and competitor patterns. Status is measured against the v0.4.0 source tree; **Shipped** means present in this build, **Partial** means only a limited form exists, and **Planned** means not implemented.

## Competitor and category review

The reviewed products solve different slices of the workflow. Ollama emphasizes local model discovery/runtime access and stable local API entry points [1]. LM Studio documents model download/load/unload, a local server, streaming, structured outputs, tool use, embeddings and CLI/SDK paths [2]. llama.cpp demonstrates CPU/GPU quantized inference, compatible endpoints, concurrent decoding, monitoring, schema-constrained output, multimodal requests and runtime tuning [3]. Jan positions desktop chat alongside local model management, connectors and a local API [4]. GPT4All's LocalDocs indexes local folders into embedding-backed snippets and exposes sources used in chat [5]. Open WebUI combines offline operation, provider connections, RAG, tools and agent workflows [6]. Hugging Face TRL and Axolotl represent the training side: conversational and prompt/completion datasets, masking and training metrics, memory optimization, and deliberate debug modes [7] [8].

The supplied Redis learning corpus provides the systems foundation for the cache roadmap: framing, nonblocking IO, pipelining, command dispatch, hash-table resizing, sorted sets and rank, timers/TTL, heap expiry and background cleanup. The Redis protocol is length-prefixed and binary-safe; the security guidance favors loopback/firewall restriction and warns against exposing a cache port to untrusted networks [9] [10]. The current service implements a small RESP2 slice only, with since-start operational counters visible in the v0.4.0 UI. It is not Redis-compatible in every command or operational behavior.

## First 50 candidate features

| # | Category | Feature and user value | Priority | v0.4.0 status |
|---:|---|---|:---:|---|
| 1 | First-run UX | Welcome wizard with beginner/advanced mode and one-click local health check | P0 | Planned |
| 2 | First-run UX | Hardware scan showing CPU, RAM, accelerator and OS support | P0 | Planned |
| 3 | First-run UX | Guided local-model path that explains size, format, license and runtime before download | P0 | Planned |
| 4 | First-run UX | Searchable command palette and global navigation | P1 | Planned |
| 5 | First-run UX | User-selectable light/dark/high-contrast themes and scalable typography | P1 | Planned |
| 6 | First-run UX | Accessible keyboard navigation, screen-reader labels and focus order | P1 | Planned |
| 7 | First-run UX | In-app help, glossary and contextual “why this setting?” explanations | P1 | Partial — learning page exists |
| 8 | First-run UX | Export/import workspace configuration without moving private corpora | P1 | Planned |
| 9 | Model runtime | Runtime adapters for llama.cpp, Ollama and compatible local servers | P0 | Planned — demo model only |
| 10 | Model runtime | Model/library browser with license, format, source, size and checksum metadata | P0 | Planned |
| 11 | Model runtime | Download queue with pause/resume, integrity verification and disk-space preflight | P0 | Planned |
| 12 | Model runtime | Load/unload lifecycle, context controls and idle auto-unload | P1 | Planned |
| 13 | Model runtime | Hardware-aware model recommendation with explicit uncertainty and memory estimate | P0 | Planned |
| 14 | Model runtime | Quantization/format comparison and quality-versus-memory guidance | P1 | Planned |
| 15 | Model runtime | OpenAI-compatible local endpoint with documented API keys and safe bind defaults | P1 | Planned |
| 16 | Model runtime | Streaming chat, conversation history and reusable prompt templates | P0 | Partial — non-streaming educational generation |
| 17 | Model runtime | Structured JSON outputs and schema validation | P1 | Planned |
| 18 | Model runtime | Tool calling/MCP connectors with per-tool approval and audit trail | P2 | Planned |
| 19 | Dataset lifecycle | Folder collections with incremental indexing and duplicate detection | P1 | Planned — single-file import |
| 20 | Dataset lifecycle | Preview, schema mapping and row-level validation for CSV/JSON/JSONL | P0 | Partial — validation only |
| 21 | Dataset lifecycle | Conversation dataset builder with role/template mapping | P1 | Planned |
| 22 | Dataset lifecycle | Dataset deduplication, quality report and train/validation/test splits | P0 | Planned |
| 23 | Dataset lifecycle | PII detection/redaction with reviewable samples and opt-in processing | P0 | Planned |
| 24 | Dataset lifecycle | License/consent provenance, source manifests and change detection | P0 | Partial — source hash and metadata |
| 25 | Dataset lifecycle | Embedding-based local document retrieval with cited source snippets | P1 | Planned |
| 26 | Dataset lifecycle | Data deletion workflow covering catalog, cache and derived artifacts | P1 | Partial — catalog record removal only |
| 27 | Training and compute | Actual Transformer fine-tuning through a supported external backend | P0 | Planned — bigram trainer only |
| 28 | Training and compute | SFT dataset templates and assistant/completion-only loss configuration | P1 | Planned |
| 29 | Training and compute | LoRA/QLoRA setup wizard with backend compatibility checks | P1 | Planned |
| 30 | Training and compute | Pre-run memory/disk estimate and conservative “will it fit?” warning | P0 | Planned |
| 31 | Training and compute | Live CPU/GPU/RAM/VRAM, throughput and power sampling | P0 | Planned |
| 32 | Training and compute | Training controls: pause, resume, cancel and checkpoint recovery | P1 | Planned |
| 33 | Training and compute | Run comparison, loss curves, evaluation metrics and artifact lineage | P0 | Partial — run history and basic records |
| 34 | Training and compute | Reproducible config, seed, software/hardware manifest and export | P1 | Partial — basic run config/provenance |
| 35 | Training and compute | Debug mode using tiny samples, single worker and temporary outputs | P1 | Planned |
| 36 | Training and compute | Compute-cost report with estimated/observed time, energy and optional monetary cost | P1 | Planned |
| 37 | Evaluation and safety | Benchmark suites with held-out sets and metric definitions | P1 | Planned |
| 38 | Evaluation and safety | Side-by-side model comparison and blinded human preference review | P1 | Planned |
| 39 | Evaluation and safety | Prompt/output test cases, regression tests and red-team set management | P1 | Planned |
| 40 | Evaluation and safety | Output filters and policy checks with transparent false-positive controls | P2 | Planned |
| 41 | Evaluation and safety | Evaluation trace linking prompt, model, config, dataset and score | P0 | Partial — sample record only |
| 42 | Logs and reliability | Structured, rotating logs with severity, correlation/run IDs and redaction | P0 | Partial — timestamped text, one 5 MiB rotation backup and stderr fallback; no JSON/correlation IDs |
| 43 | Logs and reliability | Error catalog with actionable remediation and copyable diagnostics bundle | P0 | Partial — contextual status/log messages |
| 44 | Logs and reliability | Crash recovery, interrupted-job detection and safe resume/cleanup | P1 | Planned |
| 45 | Logs and reliability | Backup restore wizard plus verified restore test and recovery point display | P0 | Partial — online SQLite backup creation |
| 46 | Logs and reliability | Storage quotas, free-space alerts, artifact cleanup and retention controls | P1 | Partial — import/trainer size guards |
| 47 | Logs and reliability | Cache hit/miss, bytes, clients, latency, expiration and error metrics dashboard | P0 | Partial — RESP INFO counters; no UI live metrics yet |
| 48 | Cache and integration | Inbuilt loopback RESP2 server with bounded requests, client cap and command subset | P0 | Partial — shipped experimental server; compatibility limited |
| 49 | Cache and integration | Redis-like sorted sets, rank queries, pub/sub and active expiry heap | P2 | Planned |
| 50 | Cache and integration | Cache snapshots/AOF, eviction policies, ACL/auth/TLS and recovery testing | P1 | Planned — not implemented; loopback-only server |

## Implementation progress

**Implemented in v0.3.0 and retained in v0.4.0:** a desktop Cache server page with Start/Stop; loopback-only TCP binding; bounded RESP2 array/bulk parsing; a client cap; request timeouts; binary-safe GET/SET; PING; DEL; EXPIRE/PEXPIRE; TTL/PTTL; INCR; KEYS *; INFO; write-cap rejection; and in-order pipelining. Tests exercise a real TCP listener, binary data, expiry, limits, unknown commands, port conflicts and pipelined requests. GUI controls log start/stop failures to the existing local application log.

**Partial / known gaps:** cache expiry is lazy, rather than driven by the book's heap/timer loop; the approximate byte limit counts key and value payload only, not allocator overhead; INFO has basic counters, and v0.4.0 adds live low-cardinality UI counters but no latency histogram/history; the service is thread-per-connection with a fixed client cap, not a single nonblocking event loop. It has no persistence, sorted set, pub/sub, eviction, auth, TLS, ACL, replication, clustering, or parity test against Redis. The server intentionally listens only on loopback and must not be port-forwarded or exposed through a proxy.

**Not implemented:** the remaining planned roadmap items, including production model runtimes and actual Transformer fine-tuning. The existing character-bigram model remains an educational demonstration. Roadmap entries do not mean code is delivered.

## Next release gates

1. Harden protocol parsing with fuzz/property tests, malformed-frame tests, pipeline stress and concurrent-client tests.
2. Add deterministic expiry scheduling, sorted-set ordering/rank, persistence format versioning and restore tests before calling the cache stable.
3. Add a cache diagnostics panel with limits, errors, hit rate and bytes, then exercise it in a graphical desktop session.
4. Define cache threat model and compatibility matrix; require explicit opt-in before non-loopback binding, and do not enable it until authentication and transport protections exist.
5. Prioritize adapter-based inference and compute estimation before training UX. Do not present the demo trainer as Transformer fine-tuning.

## References

[1]: https://docs.ollama.com/api/introduction "Ollama API introduction"
[2]: https://lmstudio.ai/docs/developer "LM Studio developer documentation"
[3]: https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md "llama.cpp HTTP server documentation"
[4]: https://docs.jan.ai/desktop "Jan Desktop documentation"
[5]: https://docs.gpt4all.io/gpt4all_desktop/localdocs.html "GPT4All LocalDocs"
[6]: https://docs.openwebui.com/ "Open WebUI documentation"
[7]: https://huggingface.co/docs/trl/en/sft_trainer "Hugging Face TRL SFT Trainer"
[8]: https://docs.axolotl.ai/docs/debugging.html "Axolotl debugging documentation"
[9]: https://redis.io/docs/latest/develop/reference/protocol-spec/ "Redis serialization protocol specification"
[10]: https://redis.io/docs/latest/operate/oss_and_stack/management/security/ "Redis security"
[11]: https://redis.io/docs/latest/develop/reference/eviction/ "Redis key eviction"


## Additional 50 feature candidates (51–100)

These candidates extend the first 50 rather than renumber or repeat them. The v0.4.0 column is an implementation snapshot. “Implemented” means only the exact described slice; “Planned” means absent.

| # | Category | Feature and user value | Priority | v0.4.0 status |
|---:|---|---|:---:|---|
| 51 | Experiment tracking | Searchable experiments with tags, owners and lifecycle state | P1 | Planned |
| 52 | Experiment tracking | Live step-wise training and validation metric history | P0 | Planned |
| 53 | Experiment tracking | Compare selected runs on aligned metric charts | P0 | Planned |
| 54 | Experiment tracking | Best-run selection by user-chosen metric and direction | P1 | Planned |
| 55 | Experiment tracking | Run diff for configuration, dataset digest and software manifest | P1 | Planned |
| 56 | Experiment tracking | Artifact manifest with digest, size and creation time | P1 | Planned |
| 57 | Experiment tracking | Resume interrupted runs from validated checkpoints | P1 | Planned |
| 58 | Experiment tracking | Export/import portable run bundles with checksums | P2 | Planned |
| 59 | Experiment tracking | Notes, labels and review comments attached to runs | P2 | Planned |
| 60 | Experiment tracking | Metric alerts for divergence, NaN and stalled progress | P1 | Planned |
| 61 | Dataset scale | Progressive CSV/JSONL streaming without full-file buffering | P0 | Planned |
| 62 | Dataset scale | Row-count and byte-count preview with bounded sampling | P1 | Planned |
| 63 | Dataset scale | Lazy transformation pipeline with inspectable stages | P1 | Planned |
| 64 | Dataset scale | Deterministic seeded shuffle and reproducible data splits | P0 | Planned |
| 65 | Dataset scale | Deduplication by normalized content hash | P1 | Planned |
| 66 | Dataset scale | Dataset snapshot IDs for immutable training inputs | P0 | Planned |
| 67 | Dataset scale | Incremental re-indexing based on file metadata and digest | P2 | Planned |
| 68 | Dataset scale | Shard manifests and per-shard validation results | P2 | Planned |
| 69 | Dataset scale | Resume interrupted dataset ingestion from a safe checkpoint | P2 | Planned |
| 70 | Dataset scale | Data quality rule profiles reusable across imports | P1 | Planned |
| 71 | Monitoring and cost | Per-stage elapsed-time samples and totals | P0 | Planned |
| 72 | Monitoring and cost | Examples/bytes processed throughput display | P0 | Planned |
| 73 | Monitoring and cost | Estimated versus observed compute-cost comparison | P1 | Planned |
| 74 | Monitoring and cost | CPU and memory sampling with platform capability disclosure | P1 | Planned |
| 75 | Monitoring and cost | Optional energy estimate with stated measurement method | P2 | Planned |
| 76 | Monitoring and cost | Cancellation-safe resource cleanup and temporary-file audit | P1 | Planned |
| 77 | Monitoring and cost | Low-cardinality metrics export in Prometheus text format | P2 | Planned |
| 78 | Monitoring and cost | Structured logs with severity, run ID and event fields | P0 | Planned |
| 79 | Monitoring and cost | Search/filter logs by operation, severity and time range | P1 | Planned |
| 80 | Monitoring and cost | Copyable redacted diagnostics bundle with explicit preview | P1 | Planned |
| 81 | Data governance | Reusable validation rules for schema, nulls and ranges | P1 | Planned |
| 82 | Data governance | Dataset lineage graph across sources, transforms and runs | P1 | Planned |
| 83 | Data governance | License allow/deny policy checks before training | P1 | Planned |
| 84 | Data governance | PII scan findings with review workflow and false-positive control | P0 | Planned |
| 85 | Data governance | Deletion impact preview across catalog, artifacts and backups | P1 | Planned |
| 86 | Data governance | Retention schedules with dry-run and audit trail | P2 | Planned |
| 87 | Data governance | Reproducible consent and source manifest export | P1 | Planned |
| 88 | Data governance | Local data catalog search by metadata and tags | P2 | Planned |
| 89 | Data governance | Import warnings for unsafe encodings and suspicious file types | P1 | Planned |
| 90 | Data governance | Dataset cards with schema, intended use and known limits | P2 | Planned |
| 91 | Cache operations | Current cache metrics panel for commands, hits, misses, errors, keys and payload bytes | P0 | Implemented — live snapshot; no history or latency chart |
| 92 | Cache operations | Latency histogram and percentile tracking by command class | P1 | Planned |
| 93 | Cache operations | Active expiry scheduler with monotonic deadlines and stale-entry protection | P1 | Planned |
| 94 | Cache operations | Versioned atomic snapshot save/load with corruption rejection | P1 | Planned |
| 95 | Cache operations | AOF-style append persistence with fsync policy controls | P2 | Planned |
| 96 | Cache operations | Explicit restore preview, expired-key filtering and recovery report | P1 | Planned |
| 97 | Cache operations | Memory accounting that includes key metadata and overhead estimate | P1 | Planned |
| 98 | Cache operations | Configurable eviction policy with eviction counters and tests | P2 | Planned |
| 99 | Cache operations | Async/event-driven connection handling benchmarked against baseline | P2 | Planned |
| 100 | Cache operations | RESP compatibility matrix and differential test suite against Redis | P1 | Planned |

### v0.4.0 implementation progress

The Cache server page now reads a point-in-time metrics snapshot from the running service. It shows command count, hits, misses, errors, key count, payload-byte use, configured payload cap, connected clients and derived hit rate. A real TCP test verifies command totals, hit count, key/byte accounting and the configured cap. These are lifetime counters since listener start. The UI does not retain metric history or report latency, CPU, energy, RSS, or cache persistence.

### Research basis for candidates 51–100

The new categories draw on experiment/run lineage and comparison in MLflow and DVC, scalar time-series comparison in TensorBoard, streaming versus in-memory dataset trade-offs in Hugging Face Datasets, reusable assertions in Great Expectations, serving health and metrics in vLLM, instrumentation guidance from Prometheus, persistence semantics from Redis, and I/O concurrency guidance from Tokio. Detailed source-backed findings and references are in [RESEARCH_NOTES_v0.4.0.md](RESEARCH_NOTES_v0.4.0.md).
