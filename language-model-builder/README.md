# Language Model Builder (Rust desktop prototype)

Version 0.9.0 is a native egui desktop learning workspace with local SQLite metadata and files under `$XDG_DATA_HOME/language-model-builder` or `~/.local/share/language-model-builder`. It retains the **Skills & KPI Workbench** and adds optional training-time consumption of deterministic split membership, pinned in run provenance. The 50-feature backlog is not complete; see [implementation progress](IMPLEMENTATION_PROGRESS.md) and [test report](TEST_REPORT.md). This is not a production LLM training suite or a Redis replacement.

## Included features

- Local UTF-8 dataset import for `.txt`, `.md`, `.csv`, `.jsonl` and `.json`, with size guards, validation, hashes, rights/purpose labels and provenance. Line-streamed inputs are capped at 512 MiB/8 MiB per line; CSV is capped at 8 MiB because the parser materializes records.
- SQLite dataset catalog, lineage, run history, model registry, evaluations, audit events, preferences, and versioned JSON-backed local workbench repositories.
- Educational character-bigram training, local artifacts/model cards and deterministic next-character generation.
- **Deterministic skills:** all configured comma-separated terms must occur (case-insensitive); results sort by priority descending then ID ascending. Skills display ordered steps only—no arbitrary scripts, shell commands, or tool execution.
- **JSON knowledge base:** create entries in-app or import/export `lmb-knowledge` version-1 collections. The importer also adapts cards from the bundled curriculum `cards` array. JSON is size-bounded and entries are validated before storage.
- **Prompt repository:** local templates with named `{{variables}}`, missing/malformed-variable checks, rendered preview, and append-only saved template records. Preview is local and does not call a model. Editing/deletion UI and multi-version lineage are not yet provided.
- **KPI and cost statistics:** observed workspace counts, observed recorded training duration and throughput, plus an explicitly estimated cost from a user-entered price/hour. The estimate excludes idle time, energy and hardware/other costs; unavailable observations are not shown as zero.
- **Three-way split manifest:** generate deterministic train/validation/test assignment for `.txt`, `.md`, and `.jsonl` sources, with a seed and validation/test percentages. Each entry includes source line number and content hash; the manifest includes the full source digest. Source data is not modified. Manifests are capped at 100,000 nonblank records; CSV and general JSON documents are not supported by this operation. Training can opt into this split and then uses only train-assigned lines, validating complete source membership and hashes and pinning the manifest digest/counts/parameters into run provenance. Validation/test partitions are recorded but not evaluated by the educational trainer.
- Evaluation records can be exported/deleted; exports warn that prompts/responses are verbatim. Local JSON-lines logs, bounded severity viewer, SQLite backup, run reviews, and safe catalog record deletion.
- Opt-in embedded Rust cache: loopback TCP/RESP2 limited subset, size caps, counters, latency buckets, live diagnostics, and checksummed snapshots.

## Capability limits

The trainer is a character-bigram demonstration. It does not implement a Transformer, tokenizer, CUDA/MPS/MLX training, SFT, DPO, RBAC enforcement, PII scanning, GDPR request automation, safety filters, multi-user identity, cloud integrations, or automated backup restore. Split training is limited to line-oriented `.txt`, `.md`, and `.jsonl` and does not calculate validation metrics or perform model selection. Deterministic skills are phrase matching and declarative steps, not an agent/runtime capability. Prompt templates are stored and previewed but not automatically injected into evaluation or a serving endpoint.

KPI values are drawn from local database records; imported historic runs may not contain operation durations. Cost is only an assumption-based estimate from recorded wall time and a user-entered rate, not an invoice or energy measurement.

The cache is an educational subset, not Redis-compatible in full. It binds only to `127.0.0.1`; do not expose it through a proxy, tunnel, port-forward, or non-loopback bind. See [feature progress](IMPLEMENTATION_PROGRESS.md), [architecture decisions](ARCHITECTURE.md), and [competitor research](docs/RESEARCH_NOTES_v0.4.0.md).

Imported source files are referenced, not copied. Removing a dataset record does not delete its source or unlearn models. Local files and backups are not automatically encrypted. Review rights, licenses and consent before import.

## Documentation

- [Feature register](FEATURES.md) — F-001–F-050 proposals and priorities.
- [Implementation progress](IMPLEMENTATION_PROGRESS.md) — release status/history; test coverage remains unmeasured.
- [Test report](TEST_REPORT.md) — evidence, validation boundary and gaps.
- [Architecture ADRs](ARCHITECTURE.md), [installation](INSTALLATION.md), [changelog](CHANGELOG.md), and [version](VERSION).
- [Screenshots](docs/screenshots/README.md), including prior release captures; release-specific screenshot status is stated in the index and test report.

## Requirements and install

Rust stable with Cargo (edition 2024; Rust 1.85+), Linux X11/Wayland build libraries or macOS Xcode Command Line Tools. First build needs internet to fetch Cargo dependencies; app workflows are local.

```bash
cd language-model-builder
./install.sh
# Ubuntu/Debian prerequisites, if needed:
./install.sh --install-deps
# Or run without installation:
cargo run --release
```

The installer places the executable in `~/.local/bin`, bundled knowledge JSON in local share data, and a desktop entry under the user applications directory. `./install.sh --uninstall` removes the executable and desktop entry but preserves user data.

## Workbench usage

1. In **Data catalog**, select an imported `.txt`, `.md`, or `.jsonl` dataset and configure seed and validation/test percentages. Export the deterministic complete membership manifest if needed. In **Training**, enable the split checkbox to train on only the train-assigned lines; the app verifies dataset digest and every membership and stores manifest provenance. It does not evaluate validation/test data.
2. Open **Skills & KPI Workbench** in the sidebar.
3. Add a skill name, all-match terms (comma-separated), and ordered steps (`|` separated); test against input text. Matching is deterministic.
4. Add knowledge cards or import a JSON file. Native collection shape: `{"format":"lmb-knowledge","format_version":1,"entries":[{"id":"...","title":"...","tags":["..."],"content":"..."}]}`. Export from the same page.
5. Save prompt templates with placeholders such as `{{topic}}`, enter preview values as `topic=...`, then preview. Saving stores templates locally; it does not submit them to a model.
6. Enter your assumed compute price per hour to view an estimated cost alongside observed run counts/time.

The **workbench_knowledge.json** starter file is installed beside the other bundled knowledge bases. Existing `knowledge_base.json` and `redis_cache_knowledge_base.json` are preserved.

## Verification

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
bash -n install.sh
python3 -m json.tool share/language-model-builder/workbench_knowledge.json >/dev/null
```

The unit/service suite covers deterministic split assignment and manifest export/bounds, training-time train-only split validation/provenance, malformed RESP socket cases, a bounded 8-client/320-command cache test, deterministic selection, JSON version/size validation, bundled-card import conversion, prompt validation/rendering, and observed-versus-estimated KPI math. Full GUI automation, coverage measurement, fuzzing, client-cap/shutdown stress and Redis differential testing are not performed by the current test suite. Do not interpret passing tests as production-readiness evidence.

## Project map

```text
src/main.rs       Desktop bootstrap and local data paths
src/app.rs        Native UI and user workflows
src/cache.rs      Bounded loopback RESP2 cache
src/db.rs         SQLite persistence and audit
src/services.rs   Import, training, evaluation and backup services
src/workbench.rs  Deterministic JSON repositories, prompts and KPI/cost calculations
share/...         Preserved curricula plus Workbench JSON starter knowledge
install.sh        User-level build/install/uninstall script
```

## License

MIT for this prototype. Third-party crates retain their own licenses. Dataset, model and attached knowledge-base content have separate rights and should be reviewed before redistribution or use.
