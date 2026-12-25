# Test report — v0.9.0

## Release result

Release verification was run on 2026-12-23 for the v0.9.0 source. The automated suite passes **33 tests**. Formatting, strict Clippy, release compilation, installer syntax, bundled JSON parsing, and feature-register consistency pass. A fresh isolated-Xvfb native smoke capture shows the v0.9.0 UI; the capture is visual evidence of rendering, not proof that the split-training interaction was automated. Line/branch coverage was not measured, so the requested 80% threshold is not demonstrated.

| Check | Result | Evidence |
|---|---|---|
| Unit/service suite | PASS — 33 passed, 0 failed | `cargo test`; includes split-only training, source/record/partition validation, run provenance, malformed RESP socket inputs and concurrent clients |
| Rust formatting | PASS | `cargo fmt --check` |
| Strict lint | PASS | `cargo clippy --all-targets -- -D warnings` |
| Release build | PASS | `cargo build --release` |
| Installer syntax | PASS | `bash -n install.sh` |
| Bundled JSON parsing | PASS | Python JSON parser over `share/language-model-builder/*.json` |
| Feature ID register | PASS | F-001–F-050 contiguous; status counts 9 Integrated, 19 Partial, 22 Not Started |
| Native UI smoke capture | PASS, limited | `docs/screenshots/28-training-split-v0.9.0.png`, captured from release binary with a fresh temporary data directory under Xvfb; no private data used |
| GUI action automation / export workflow | NOT RUN | The training checkbox was rendered, but no end-to-end GUI action asserted checkbox state or persisted a run |
| Line/branch coverage | NOT MEASURED | 80% target is not demonstrated |
| Fuzzing / exhaustive malformed-frame testing | NOT RUN | A small malformed RESP corpus is covered by socket tests; fuzzing remains open |
| Redis differential compatibility | NOT RUN | Cache remains an educational subset, not a compatibility claim |
| Release ZIP and checksums | See release artifacts | New archive, internal file manifest, detached archive checksum and detached member manifest are generated and independently checked during packaging |

## v0.9.0 implementation evidence

### F-024 — deterministic split use (still Partial)

The Training page offers an explicit opt-in split checkbox for `.txt`, `.md`, and `.jsonl`. When enabled, the app regenerates the deterministic manifest from the selected source and the configured seed/percentages. The service validates source digest against the imported dataset, supported format/version, valid proportions, complete and unique nonblank line membership, allowed labels, per-line hashes, and recomputed deterministic assignments. It trains only on train-assigned lines. Run configuration pins the source digest, a SHA-256 over the serialized full manifest, seed, validation/test percentages and partition counts. A regression test verifies provenance and rejects changed record hashes and forged assignments.

The model remains an educational character-bigram; validation/test partitions are not scored or used for checkpoint selection. The operation retains the existing 20 MiB trainer input ceiling, and CSV/general JSON are unsupported. Consequently F-024 is Partial, not Integrated.

### F-050 — cache protocol resilience (still Partial)

Socket-level malformed inputs cover a non-array request, zero arguments, invalid bulk terminator and negative bulk length, and assert both an error response and incremented error metrics. An 8-client test issues 320 concurrent SET/GET operations and verifies command, hit, key and client counts. This supplements existing TTL, snapshots, binary value, limit and pipelining tests.

The suite is not a fuzzer, does not exhaust protocol edge cases, does not exercise the full client cap or shutdown-under-load, and does not compare behavior against Redis. F-050 remains Partial.

## Verification versus validation

**Verification** is established for the Rust tests and static/build commands above. The concurrent-client test checks protocol outcomes through real loopback sockets; it is bounded test load, not a capacity benchmark.

**Validation** consists of launching the release binary with a clean temporary data directory under Xvfb and capturing the native UI. The screenshot documents UI rendering and version footer. It does not test with users, establish accessibility conformance, or execute the split-training UI workflow. No private corpus was used.

## Backlog and known gaps

The request to finish every pending candidate is **not met**. The current F-001–F-050 register has **9 Integrated, 19 Partial and 22 Not Started**. Only the F-024 and F-050 partial implementations were advanced in this release; their status levels remain Partial. The P0/P1 backlog is not complete. Coverage remains `N/M`, not 0%; no 80% claim is justified.

The trainer is not a Transformer or production LLM. External runtime adapters, endpoint profiles, streaming generation, model download/lifecycle, SFT/DPO, hardware acceleration, and model comparison are absent. Import progress/cancel/resume, broad schema validation, immutable dataset snapshots, transformation pipelines, licensing policy enforcement and PII scans remain absent or partial. Experiment histories/charts, run diffs, artifact bundles, checkpoint resume and divergence alerts remain absent. CPU/RAM/energy sampling and comprehensive cost accounting remain absent.

RBAC labels do not enforce multi-user authorization. GDPR-related automation is absent. Prompt editing/deletion/history and model/serving integration are absent. Cache remains a loopback unauthenticated RESP2 subset without sorted sets, Pub/Sub, eviction, TLS, ACL, replication, clustering, fuzzing or Redis parity. GUI automation, broad accessibility audit, user acceptance, performance benchmarking, sanitizer testing and quantified coverage remain open.

## Reproduction commands

From the project root:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
bash -n install.sh
for f in share/language-model-builder/*.json; do python3 -m json.tool "$f" >/dev/null; done
```
