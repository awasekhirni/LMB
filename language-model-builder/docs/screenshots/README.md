# Native interface screenshots

These are direct captures of the native Rust/egui application, not mockups. Captures 01–09 are historical v0.4.0 views; captures 11–12 are v0.5.0. Captures 13–24 document v0.6.0 pages and synthetic workflows. Captures 25–26 show v0.7.0 Workbench views. Capture 27 is the v0.8.0 Data page. Capture 28 is a fresh v0.9.0 Training page captured from the release binary under an isolated Xvfb session with a temporary empty data directory. No private user data was used.

## Historical captures

- Dashboard, learning guide, data catalog, training, model registry, evaluation/chat, governance, access/audit and operations: `01-dashboard.png` through `09-operations.png` (v0.4.0).
- Cache service and operations log viewer: `11-cache-v0.5.0.png`, `12-operations-v0.5.0.png`.
- v0.6.0 dashboard, preferences, data, cache, operations, synthetic training, selector, completed run, review, model registry and live cache: `13-dashboard-v0.6.0.png`, `14-preferences-v0.6.0.png`, `15-data-v0.6.0.png`, `16-cache-v0.6.0.png`, `17-operations-v0.6.0.png`, and `19-synthetic-training-v0.6.0.png` through `24-cache-live-v0.6.0.png`.
- v0.7.0 Skills & KPI Workbench form and KPI views: `25-workbench-v0.7.0.png`, `26-workbench-kpis-v0.7.0.png`.
- v0.8.0 Data page with synthetic JSONL fixture and split export controls: `27-data-splits-v0.8.0.png`.

## v0.9.0 capture

- Training page showing optional deterministic split consumption and explanatory held-out-data boundary: `28-training-split-v0.9.0.png`.

Captures show rendered pages and control placement. They do not demonstrate automated navigation, a completed split-training action, accessibility conformance, or user acceptance. See `TEST_REPORT.md` for verification and limitations.
