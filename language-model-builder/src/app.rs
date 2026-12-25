//! Native desktop user interface. All workflows operate on local files and SQLite by default.
use crate::{
    cache,
    db::Database,
    services,
    workbench::{self, Collection, KnowledgeEntry, PromptTemplate, Skill},
};
use egui::{CentralPanel, Context, RichText, SidePanel, TopBottomPanel};
use std::{
    cell::RefCell,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::PathBuf,
    time::Duration,
};

#[derive(serde::Serialize, serde::Deserialize)]
struct LogEvent {
    timestamp: String,
    severity: String,
    event_id: String,
    message: String,
}

const LOG_VIEW_MAX_LINES: usize = 500;
const LOG_VIEW_MAX_BYTES: u64 = 2 * 1024 * 1024;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Dashboard,
    Learn,
    Data,
    Training,
    Models,
    Evaluation,
    Governance,
    Access,
    Operations,
    Cache,
    Settings,
    Workbench,
}
pub struct BuilderApp {
    db: Database,
    log: RefCell<Option<File>>,
    page: Page,
    status: String,
    selected_dataset: String,
    selected_model: String,
    license: String,
    purpose: String,
    model_name: String,
    prompt: String,
    generated: String,
    role: String,
    retention: String,
    cache_server: Option<cache::ServerHandle>,
    cache_port: String,
    log_path: PathBuf,
    log_view: Vec<LogEvent>,
    log_view_error: Option<String>,
    log_severity: String,
    palette_open: bool,
    palette_query: String,
    theme: String,
    text_scale: f32,
    review_run_id: String,
    review_notes: String,
    review_status: String,
    required_fields: String,
    skill_name: String,
    skill_terms: String,
    skill_steps: String,
    skill_test: String,
    kb_title: String,
    kb_tags: String,
    kb_content: String,
    prompt_name: String,
    prompt_body: String,
    prompt_vars: String,
    cost_rate: String,
    split_seed: String,
    split_validation_percent: String,
    split_test_percent: String,
    training_uses_split: bool,
}
impl BuilderApp {
    /// Constructs the UI state and ensures the local account-free owner role exists.
    pub fn new(db: Database, log: Option<File>) -> Self {
        let _ = services::ensure_local_role(&db);
        let theme = db
            .setting("ui.theme")
            .ok()
            .flatten()
            .unwrap_or_else(|| "system".into());
        let text_scale = db
            .setting("ui.text_scale")
            .ok()
            .flatten()
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| (0.8..=1.5).contains(value))
            .unwrap_or(1.0);
        let required_fields = db
            .setting("data.required_fields")
            .ok()
            .flatten()
            .unwrap_or_default();
        Self {
            db,
            log: RefCell::new(log),
            page: Page::Dashboard,
            status: "Ready — local-only mode; no telemetry or network upload.".into(),
            selected_dataset: String::new(),
            selected_model: String::new(),
            license: "unknown".into(),
            purpose: "education".into(),
            model_name: "Learning demo".into(),
            prompt: "Once upon a time".into(),
            generated: String::new(),
            role: "learner".into(),
            retention: "review".into(),
            cache_server: None,
            cache_port: "6380".into(),
            log_path: app_data_dir().join("builder.log"),
            log_view: Vec::new(),
            log_view_error: None,
            log_severity: "All".into(),
            palette_open: false,
            palette_query: String::new(),
            theme,
            text_scale,
            review_run_id: String::new(),
            review_notes: String::new(),
            review_status: "pending".into(),
            required_fields,
            skill_name: String::new(),
            skill_terms: String::new(),
            skill_steps: String::new(),
            skill_test: String::new(),
            kb_title: String::new(),
            kb_tags: String::new(),
            kb_content: String::new(),
            prompt_name: String::new(),
            prompt_body: String::new(),
            prompt_vars: String::new(),
            cost_rate: "0".into(),
            split_seed: "42".into(),
            split_validation_percent: "10".into(),
            split_test_percent: "10".into(),
            training_uses_split: false,
        }
    }
    fn log(&self, level: &str, msg: &str) {
        let event = LogEvent {
            timestamp: chrono::Utc::now().to_rfc3339(),
            severity: level.to_ascii_uppercase(),
            event_id: uuid::Uuid::new_v4().to_string(),
            // Keep messages single-line and avoid recording prompt/corpus inputs.
            message: msg
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect(),
        };
        let line = match serde_json::to_vec(&event) {
            Ok(mut bytes) => {
                bytes.push(b'\n');
                bytes
            }
            Err(_) => b"{}\n".to_vec(),
        };
        if let Some(f) = self.log.borrow_mut().as_mut() {
            if let Err(e) = f.write_all(&line).and_then(|()| f.flush()) {
                eprintln!(
                    "{{\"timestamp\":\"{}\",\"severity\":\"ERROR\",\"event_id\":\"{}\",\"message\":\"log write failed: {}\"}}",
                    chrono::Utc::now().to_rfc3339(),
                    uuid::Uuid::new_v4(),
                    e.to_string().replace('"', "'").replace('\n', " ")
                );
            }
        } else {
            eprintln!("{}", String::from_utf8_lossy(&line).trim_end());
        }
    }
    fn refresh_log_view(&mut self) {
        self.log_view.clear();
        self.log_view_error = None;
        let mut events = Vec::new();
        for path in [self.log_path.clone(), self.log_path.with_extension("log.1")] {
            let mut file = match File::open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    self.log_view_error = Some(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            let len = match file.metadata() {
                Ok(meta) => meta.len(),
                Err(e) => {
                    self.log_view_error = Some(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            let start = len.saturating_sub(LOG_VIEW_MAX_BYTES);
            if let Err(e) = file.seek(SeekFrom::Start(start)) {
                self.log_view_error = Some(format!("{}: {e}", path.display()));
                continue;
            }
            let mut bytes = Vec::new();
            if let Err(e) = file.take(LOG_VIEW_MAX_BYTES).read_to_end(&mut bytes) {
                self.log_view_error = Some(format!("{}: {e}", path.display()));
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines().skip(usize::from(start > 0)) {
                if let Ok(event) = serde_json::from_str::<LogEvent>(line) {
                    events.push(event);
                }
            }
        }
        events.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
        self.log_view = events.into_iter().rev().take(LOG_VIEW_MAX_LINES).collect();
        self.log_view.reverse();
    }
    fn result(&mut self, what: &str, res: anyhow::Result<String>) {
        match res {
            Ok(id) => {
                self.status = format!("{what} completed: {}", short(&id));
                self.log("INFO", &self.status)
            }
            Err(e) => {
                self.status = format!("{what} failed: {e:#}");
                self.log("ERROR", &self.status)
            }
        }
    }
    fn nav_button(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
        ui.selectable_label(selected, label).clicked()
    }
    fn header(&self, ui: &mut egui::Ui, title: &str, desc: &str) {
        ui.heading(title);
        ui.label(desc);
        ui.add_space(8.0);
        ui.separator();
    }
    fn dashboard(&mut self, ui: &mut egui::Ui) {
        self.header(ui,"Language Model Builder","A local-first learning workspace for building and inspecting small language-model pipelines.");
        ui.horizontal_wrapped(|ui| {
            for (label, table) in [
                ("Datasets", "datasets"),
                ("Runs", "runs"),
                ("Models", "models"),
                ("Audit events", "audit_events"),
            ] {
                let n = self.db.count(table).unwrap_or(0);
                ui.group(|ui| {
                    ui.label(RichText::new(n.to_string()).size(25.0).strong());
                    ui.label(label);
                });
            }
        });
        ui.add_space(12.0);
        ui.group(|ui|{ui.heading("Capability boundary");ui.label("This Rust prototype imports and catalogs data, tracks provenance, and trains a real character-bigram demonstration model. It is not a Transformer, full PyTorch/MLX training stack, or deployment-grade LLM.");ui.label("Single-user mode stores metadata, models, logs and backups on this device. No automatic telemetry or upload is enabled.");});
        ui.add_space(8.0);
        ui.heading("First-run setup");
        let data_dir = app_data_dir();
        let probe = data_dir.join(format!(".write-check-{}", uuid::Uuid::new_v4()));
        let writable = std::fs::write(&probe, b"ok")
            .and_then(|()| std::fs::remove_file(&probe))
            .is_ok();
        ui.label(format!(
            "Local data directory: {} · {}",
            data_dir.display(),
            if writable { "writable" } else { "not writable" }
        ));
        ui.label("Display readiness: native window is running. Network is not required for local demo workflows.");
        if self.db.count("datasets").unwrap_or(0) == 0 {
            ui.group(|ui| {
                ui.strong("Try the workflow with a synthetic sample (no user data)");
                if ui.button("Import built-in onboarding sample").clicked() {
                    match services::ensure_onboarding_sample(&data_dir) {
                        Ok(path) => {
                            self.license = "synthetic-demo".into();
                            self.purpose = "first-run-demo".into();
                            self.import(path);
                            self.page = Page::Training;
                        }
                        Err(e) => self.fail_ui("Onboarding sample", e),
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.heading("Recent work");
        let recent_datasets = self.db.datasets().unwrap_or_default();
        if recent_datasets.is_empty() {
            ui.small("No imported datasets yet.");
        }
        for (id, name, source, _, _, _) in recent_datasets.into_iter().take(5) {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Dataset · {name}"));
                if !std::path::Path::new(&source).exists() {
                    ui.colored_label(egui::Color32::YELLOW, "source missing");
                }
                if ui.small_button("Open").clicked() {
                    self.selected_dataset = id;
                    self.page = Page::Data;
                }
            });
        }
        for (id, name, stage, status, _, message) in
            self.db.runs().unwrap_or_default().into_iter().take(3)
        {
            ui.small(format!(
                "Run · {name} · {stage} · {status} · {}",
                if message.is_empty() {
                    short(&id)
                } else {
                    message
                }
            ));
        }
        ui.add_space(8.0);
        ui.heading("Workspace shortcuts");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Import data").clicked() {
                self.page = Page::Data
            }
            if ui.button("Start demo training").clicked() {
                self.page = Page::Training
            }
            if ui.button("Inspect models").clicked() {
                self.page = Page::Models
            }
            if ui.button("Backup / audit").clicked() {
                self.page = Page::Operations
            }
        });
    }
    fn learn(&mut self, ui: &mut egui::Ui) {
        self.header(ui, "Learn", "Knowledge base and staged roadmap.");
        ui.label("Foundations → data and pre-training → generation and adaptation → evaluation, governance and operations.");
        ui.separator();
        ui.label("This prototype implements dataset import and validation, SHA-256 catalog records, lineage entries, educational bigram training, local generation, model cards, evaluation records, audit logs and SQLite backup.");
        ui.label("Planned/extension areas include Transformer backends, multi-user identity integration, richer red-teaming and enterprise connector plugins. See bundled knowledge_base.json for complete learning cards, requirements and source references.");
        if ui.button("Open bundled knowledge base location").clicked() {
            self.status="The knowledge base is included in the installation package at share/language-model-builder/knowledge_base.json.".into();
        }
    }
    fn data(&mut self, ui: &mut egui::Ui) {
        self.header(ui,"Data ingestion & catalog","Import local text, Markdown, CSV, JSON or JSONL. Imports are validated, hashed and recorded locally.");
        ui.horizontal(|ui| {
            ui.label("License/rights:");
            ui.text_edit_singleline(&mut self.license);
            ui.label("Purpose:");
            ui.text_edit_singleline(&mut self.purpose);
        });
        ui.horizontal(|ui| {
            ui.label("Required JSONL fields (comma-separated):");
            if ui.text_edit_singleline(&mut self.required_fields).changed()
                && let Err(error) = self
                    .db
                    .set_setting("data.required_fields", &self.required_fields)
            {
                self.fail_ui("Saving validation profile", error);
            }
        });
        ui.small("Profile checks are recorded as diagnostics; rows missing fields are not removed and may still be cataloged. Leave blank to disable.");
        if ui.button("Choose local dataset file…").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("Text / dataset", &["txt", "md", "csv", "jsonl", "json"])
                .pick_file()
        {
            self.import(p)
        }
        ui.label("Limits: UTF-8; 512 MiB maximum for line-streamed inputs; retained line data is capped at 8 MiB. CSV is limited to 8 MiB because its parser materializes records. The source file is not copied or modified.");
        ui.add_space(6.0);
        ui.heading("Dataset catalog");
        match self.db.datasets() {
            Ok(rows) => {
                egui::ScrollArea::vertical()
                    .max_height(370.0)
                    .show(ui, |ui| {
                        for (id, name, source, format, records, status) in rows {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.strong(name);
                                    ui.label(format!("{format} · {records} lines · {status}"));
                                    if ui.small_button("Select for training").clicked() {
                                        self.selected_dataset = id.clone();
                                    }
                                    if ui.small_button("Remove record").clicked() {
                                        self.selected_dataset = id.clone();
                                    }
                                    if ui.small_button("Export card…").clicked()
                                        && let Some(destination) = rfd::FileDialog::new()
                                            .set_file_name(format!(
                                                "dataset-card-{}.json",
                                                short(&id)
                                            ))
                                            .save_file()
                                    {
                                        let result = services::export_dataset_card_file(
                                            &self.db,
                                            &id,
                                            &destination,
                                        )
                                        .map(|()| destination.display().to_string());
                                        self.result("Dataset card export", result);
                                    }
                                });
                                ui.small(format!("ID {} · {}", short(&id), source));
                            });
                        }
                    });
            }
            Err(e) => self.fail_ui("Dataset query", e),
        }
        if !self.selected_dataset.is_empty() {
            ui.label(format!("Selected: {}", short(&self.selected_dataset)));
            ui.separator();
            ui.heading("Deterministic train / validation / test split");
            ui.label("Exports one assignment per nonblank source line for .txt, .md, or .jsonl. Source is unchanged; assignments are based on seed, line number, and line content.");
            ui.horizontal(|ui| {
                ui.label("Seed");
                ui.text_edit_singleline(&mut self.split_seed);
                ui.label("Validation %");
                ui.text_edit_singleline(&mut self.split_validation_percent);
                ui.label("Test %");
                ui.text_edit_singleline(&mut self.split_test_percent);
            });
            if ui.button("Export split manifest…").clicked()
                && let Some(destination) = rfd::FileDialog::new()
                    .set_file_name("dataset-split-manifest.json")
                    .save_file()
            {
                let manifest = (|| -> anyhow::Result<_> {
                    let (source, format): (String, String) = self.db.conn.query_row(
                        "SELECT source,format FROM datasets WHERE id=?1",
                        [&self.selected_dataset],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )?;
                    if !["txt", "md", "jsonl"].contains(&format.as_str()) {
                        anyhow::bail!("split manifest export supports .txt, .md, and .jsonl only")
                    }
                    let seed = self
                        .split_seed
                        .parse::<u64>()
                        .map_err(|_| anyhow::anyhow!("seed must be an unsigned integer"))?;
                    let validation = self
                        .split_validation_percent
                        .parse::<u8>()
                        .map_err(|_| anyhow::anyhow!("validation percentage must be 0–100"))?;
                    let test = self
                        .split_test_percent
                        .parse::<u8>()
                        .map_err(|_| anyhow::anyhow!("test percentage must be 0–100"))?;
                    let manifest = services::build_split_manifest(
                        std::path::Path::new(&source),
                        seed,
                        validation,
                        test,
                    )?;
                    let count = manifest.memberships.len();
                    services::export_split_manifest(&manifest, &destination)?;
                    Ok(format!(
                        "{count} records exported to {}",
                        destination.display()
                    ))
                })();
                self.result("Split manifest export", manifest);
            }
            if ui
                .button("Remove selected catalog record (source file is retained)")
                .clicked()
            {
                match services::remove_dataset_record(&self.db, &self.selected_dataset) {
                    Ok(()) => {
                        self.status =
                            "Dataset catalog record removed; source file retained.".into();
                        self.log("INFO", &self.status);
                        self.selected_dataset.clear();
                    }
                    Err(e) => self.fail_ui("Dataset record removal", e),
                }
            }
        }
        ui.label("Privacy: license and purpose are recorded; retention defaults to review. Removing a catalog row does not delete the source file or claim to erase data learned by a model.");
    }
    fn training(&mut self, ui: &mut egui::Ui) {
        self.header(ui,"Training orchestration","Build a small local character-bigram model to verify the import → train → registry pipeline.");
        ui.label("Training engine status: runnable educational baseline only. Transformer pretraining, SFT and DPO are not implemented in this prototype.");
        let rows = self.db.datasets().unwrap_or_default();
        egui::ComboBox::from_label("Training dataset")
            .selected_text(if self.selected_dataset.is_empty() {
                "Select dataset".to_string()
            } else {
                short(&self.selected_dataset)
            })
            .show_ui(ui, |ui| {
                for (id, name, _, _, _, _) in &rows {
                    if ui
                        .selectable_label(self.selected_dataset == *id, name)
                        .clicked()
                    {
                        self.selected_dataset = id.clone();
                    }
                }
            });
        ui.horizontal(|ui| {
            ui.label("Model name:");
            ui.text_edit_singleline(&mut self.model_name);
        });
        ui.checkbox(
            &mut self.training_uses_split,
            "Apply deterministic train/validation/test membership to this training run",
        );
        ui.small("When enabled, only train-assigned nonblank lines are used. The exact source digest, split parameters, and manifest membership digest are pinned in run provenance. Validation/test records are not evaluated by this educational trainer.");
        if ui.button("Train educational bigram model").clicked() {
            if self.selected_dataset.is_empty() {
                self.status = "Training blocked: select a dataset first.".into();
                self.log("WARN", &self.status);
            } else {
                let out = app_data_dir().join("models");
                let r = if self.training_uses_split {
                    (|| -> anyhow::Result<String> {
                        let (source, format): (String, String) = self.db.conn.query_row(
                            "SELECT source,format FROM datasets WHERE id=?1 AND status='ready'",
                            [&self.selected_dataset],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )?;
                        if !["txt", "md", "jsonl"].contains(&format.as_str()) {
                            anyhow::bail!("training-time split supports .txt, .md, and .jsonl only")
                        }
                        let seed = self
                            .split_seed
                            .parse::<u64>()
                            .map_err(|_| anyhow::anyhow!("seed must be an unsigned integer"))?;
                        let validation = self
                            .split_validation_percent
                            .parse::<u8>()
                            .map_err(|_| anyhow::anyhow!("validation percentage must be 0–100"))?;
                        let test = self
                            .split_test_percent
                            .parse::<u8>()
                            .map_err(|_| anyhow::anyhow!("test percentage must be 0–100"))?;
                        let manifest = services::build_split_manifest(
                            std::path::Path::new(&source),
                            seed,
                            validation,
                            test,
                        )?;
                        services::train_bigram_with_split(
                            &self.db,
                            &self.selected_dataset,
                            &out,
                            &self.model_name,
                            &manifest,
                        )
                    })()
                } else {
                    services::train_bigram(&self.db, &self.selected_dataset, &out, &self.model_name)
                };
                self.result("Training", r);
            }
        }
        ui.separator();
        ui.heading("Runs");
        match self.db.runs() {
            Ok(runs) => {
                for (id, name, stage, status, p, msg) in runs {
                    let review = self.db.run_review(&id).ok().flatten();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!(
                            "{} · {} · {} · {:.0}% · {} — {}",
                            short(&id),
                            name,
                            stage,
                            p * 100.0,
                            status,
                            msg
                        ));
                        if let Some((_, review_status)) = &review {
                            ui.small(format!("review: {review_status}"));
                        }
                        if ui.small_button("Review").clicked() {
                            self.review_run_id = id.clone();
                            if let Some((notes, review_status)) = review {
                                self.review_notes = notes;
                                self.review_status = review_status;
                            } else {
                                self.review_notes.clear();
                                self.review_status = "pending".into();
                            }
                        }
                    });
                }
            }
            Err(e) => self.fail_ui("Run query", e),
        }
        if !self.review_run_id.is_empty() {
            ui.separator();
            ui.heading(format!("Run review · {}", short(&self.review_run_id)));
            egui::ComboBox::from_label("Review status")
                .selected_text(&self.review_status)
                .show_ui(ui, |ui| {
                    for state in ["pending", "approved", "changes-requested"] {
                        ui.selectable_value(&mut self.review_status, state.to_owned(), state);
                    }
                });
            ui.add(
                egui::TextEdit::multiline(&mut self.review_notes)
                    .hint_text("Local reviewer notes; do not paste secrets")
                    .desired_rows(3),
            );
            if ui.button("Save run review").clicked() {
                let result = self.db.save_run_review(
                    &self.review_run_id,
                    &self.review_notes,
                    &self.review_status,
                );
                self.result("Run review", result.map(|()| self.review_run_id.clone()));
            }
            ui.small(
                "Notes are stored locally (maximum 16 KiB) and excluded from application logs.",
            );
        }
        ui.label("Run metadata includes the linked dataset ID and configuration. Outputs are written beneath the application data directory.");
    }
    fn models(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "Model registry",
            "Inspect local artifacts, model cards and lineage.",
        );
        match self.db.models() {
            Ok(rows) => {
                for (id, name, stage, path, card) in rows {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&name);
                            ui.label(&stage);
                            if ui.button("Use for evaluation").clicked() {
                                self.selected_model = id.clone();
                            }
                        });
                        ui.small(format!("{} · {}", short(&id), path));
                        if ui.small_button("Verify artifact integrity").clicked() {
                            match services::verify_model_artifact(&self.db, &id) {
                                Ok(true) => {
                                    self.status = format!(
                                        "Artifact {} matches its registered SHA-256.",
                                        short(&id)
                                    );
                                    self.log("INFO", &self.status);
                                }
                                Ok(false) => {
                                    self.status = format!(
                                        "Artifact {} failed SHA-256 verification.",
                                        short(&id)
                                    );
                                    self.log("ERROR", &self.status);
                                }
                                Err(error) => self.fail_ui("Artifact verification", error),
                            }
                        }
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&card) {
                            ui.label(format!(
                                "{} · limitations: {}",
                                v.get("model_type")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("model"),
                                v.get("limitations")
                                    .map(|x| x.to_string())
                                    .unwrap_or_default()
                            ));
                        }
                    });
                }
            }
            Err(e) => self.fail_ui("Model registry", e),
        }
        if !self.selected_model.is_empty() {
            ui.label(format!("Selected model: {}", short(&self.selected_model)));
        }
        ui.label("Artifacts carry a SHA-256 digest and a compact model card. Export is currently a local JSON educational artifact.");
    }
    fn evaluation(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "Evaluation & local inference",
            "Generate deterministic next-character demonstrations and save evaluation records.",
        );
        ui.horizontal(|ui| {
            ui.label("Prompt:");
            ui.text_edit_singleline(&mut self.prompt);
        });
        if ui.button("Generate & record evaluation").clicked() {
            if self.selected_model.is_empty() {
                self.status = "Evaluation blocked: select a model in the registry first.".into();
                self.log("WARN", &self.status);
            } else {
                match services::evaluate(&self.db, &self.selected_model, &self.prompt) {
                    Ok(x) => {
                        self.generated = x;
                        self.status = "Evaluation sample saved locally.".into();
                        self.log("INFO", &self.status)
                    }
                    Err(e) => {
                        self.status = format!("Evaluation failed: {e:#}");
                        self.log("ERROR", &self.status)
                    }
                }
            }
        }
        if !self.generated.is_empty() {
            ui.group(|ui| {
                ui.label("Generated sample (not verified factual output):");
                ui.label(&self.generated);
            });
        }
        ui.separator();
        ui.heading("Saved evaluation transcripts");
        ui.label("Each record contains the prompt and response verbatim. Review sensitive text before export; deletion removes only that local evaluation record.");
        if ui.button("Export up to 500 recent transcripts…").clicked()
            && let Some(destination) = rfd::FileDialog::new()
                .set_file_name("evaluation-export.json")
                .save_file()
        {
            let result = services::export_evaluation_history(&self.db, &destination).map(|count| {
                format!(
                    "{count} transcript records exported to {}",
                    destination.display()
                )
            });
            self.result("Evaluation export", result);
        }
        match self.db.evaluations(20) {
            Ok(entries) => {
                for (id, created_at, model_id, prompt, response, score) in entries {
                    let prompt_preview: String = prompt.chars().take(160).collect();
                    let response_preview: String = response.chars().take(240).collect();
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.small(format!(
                                "{created_at} · model {} · score {score:.2}",
                                short(&model_id)
                            ));
                            if ui.small_button("Delete record").clicked() {
                                let result = self.db.delete_evaluation(&id).map(|()| id.clone());
                                self.result("Evaluation deletion", result);
                            }
                        });
                        ui.small(format!("Prompt: {prompt_preview}"));
                        ui.small(format!("Response: {response_preview}"));
                    });
                }
            }
            Err(error) => self.fail_ui("Evaluation history", error),
        }
        ui.label("This baseline does not implement safety filters or imply model quality. Use held-out data and human review for real models.");
    }
    fn governance(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "Governance & data lifecycle",
            "Local-first privacy controls and transparent records.",
        );
        ui.label("Defaults: no telemetry; no account; no network upload by this app. Dataset imports reference original local files.");
        ui.label("GDPR and other privacy obligations depend on your role, location, processing purpose and context; this app is not a compliance certification.");
        ui.horizontal(|ui| {
            ui.label("Retention policy label:");
            ui.text_edit_singleline(&mut self.retention);
        });
        ui.label("Current workflow: metadata captures license, purpose, sensitivity, retention label and source hash. PII scanning, subject-rights automation and deletion propagation are not yet implemented.");
        if ui.button("Record privacy review in audit log").clicked() {
            let r = self.db.audit(
                "local-user",
                "privacy.review",
                "workspace",
                "recorded",
                &format!("retention label {}", self.retention),
            );
            self.result("Privacy review", r.map(|_| "review-recorded".into()));
        }
        ui.separator();
        ui.heading("Design guardrails");
        for s in [
            "Do not import personal conversations without consent and minimization.",
            "Keep source data access restricted; backups can contain metadata and should be protected.",
            "Removing catalog entries does not delete original files or unlearn model weights.",
            "Treat downloaded data and weights as untrusted; inspect provenance and licenses.",
        ] {
            ui.label(format!("• {s}"));
        }
    }
    fn access(&mut self, ui: &mut egui::Ui) {
        self.header(ui,"Access & audit","Account-free local owner mode; team RBAC is documented as a future managed-mode extension.");
        ui.label("Active local principal: local-user · role: owner · scope: local");
        ui.horizontal(|ui| {
            ui.label("Role request label:");
            egui::ComboBox::from_id_salt("role")
                .selected_text(&self.role)
                .show_ui(ui, |ui| {
                    for r in [
                        "learner",
                        "trainer",
                        "evaluator",
                        "data steward",
                        "reviewer",
                    ] {
                        ui.selectable_value(&mut self.role, r.to_string(), r);
                    }
                });
        });
        ui.label("Role labels in this prototype are informational only and do not enforce multi-user authorization. Do not use this build to protect shared sensitive data.");
        ui.separator();
        ui.heading("Recent audit events");
        match self.db.audit_rows(30) {
            Ok(rows) => {
                for (time, actor, action, target, outcome) in rows {
                    ui.small(format!(
                        "{time} · {actor} · {action} · {} · {outcome}",
                        short(&target)
                    ));
                }
            }
            Err(e) => self.fail_ui("Audit query", e),
        }
    }
    fn operations(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "Operations, resilience & diagnostics",
            "Create SQLite backups, inspect health counts, and review local structured logs.",
        );
        ui.horizontal(|ui| {
            for t in ["datasets", "runs", "models", "audit_events"] {
                ui.label(format!("{t}: {}", self.db.count(t).unwrap_or(-1)));
            }
        });
        if ui.button("Create database backup…").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .set_file_name("builder-backup.sqlite3")
                .save_file()
        {
            match services::backup(&self.db, &p) {
                Ok(()) => {
                    self.status = format!("Backup created at {}", p.display());
                    self.log("INFO", &self.status)
                }
                Err(e) => {
                    self.status = format!("Backup failed: {e:#}");
                    self.log("ERROR", &self.status)
                }
            }
        }
        ui.label("Database uses SQLite WAL and foreign-key enforcement. A successful backup is not a substitute for a restore test.");
        ui.separator();
        ui.heading("Local application log");
        ui.label(format!(
            "{} · current file plus builder.log.1 (rotated file)",
            self.log_path.display()
        ));
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Severity")
                .selected_text(&self.log_severity)
                .show_ui(ui, |ui| {
                    for severity in ["All", "INFO", "WARN", "ERROR"] {
                        ui.selectable_value(&mut self.log_severity, severity.to_owned(), severity);
                    }
                });
            if ui.button("Refresh log viewer").clicked() {
                self.refresh_log_view();
            }
            ui.small("Refresh reads at most 2 MiB per file and displays the newest 500 events.");
        });
        if let Some(error) = &self.log_view_error {
            ui.colored_label(egui::Color32::RED, format!("Log file error: {error}"));
        }
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            let filtered: Vec<_> = self.log_view.iter().filter(|event|
                self.log_severity == "All" || event.severity == self.log_severity
            ).collect();
            if filtered.is_empty() {
                ui.small("No matching structured events loaded. Use Refresh log viewer to read files.");
            }
            for event in filtered {
                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!("{} · {}", event.timestamp, event.severity));
                        ui.small(format!("event_id {}", event.event_id));
                    });
                    ui.label(&event.message);
                });
            }
        });
        ui.separator();
        ui.heading("Resilience checks to run before real use");
        for s in [
            "Verify backup restoration on a separate copy.",
            "Check free disk space before importing or training.",
            "Confirm dataset SHA-256 after transfer.",
            "Keep private corpora and backups access-controlled.",
            "Review local JSONL events; raw prompts and corpus content are not logged by the viewer.",
        ] {
            ui.label(format!("• {s}"));
        }
    }
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "Preferences & shortcuts",
            "Local appearance options and keyboard help.",
        );
        let mut changed = false;
        egui::ComboBox::from_label("Color theme")
            .selected_text(&self.theme)
            .show_ui(ui, |ui| {
                for (value, label) in [
                    ("system", "System (dark fallback)"),
                    ("light", "Light"),
                    ("dark", "Dark"),
                    ("high-contrast", "High contrast"),
                ] {
                    changed |= ui
                        .selectable_value(&mut self.theme, value.to_owned(), label)
                        .changed();
                }
            });
        changed |= ui
            .add(egui::Slider::new(&mut self.text_scale, 0.8..=1.5).text("Text scale"))
            .changed();
        if changed {
            let result = self.db.set_setting("ui.theme", &self.theme).and_then(|()| {
                self.db
                    .set_setting("ui.text_scale", &self.text_scale.to_string())
            });
            if let Err(error) = result {
                self.fail_ui("Saving preferences", error);
            }
        }
        ui.label("Preferences are stored in the local SQLite settings table; they do not contain corpus data or secrets.");
        ui.separator();
        ui.heading("Keyboard shortcuts");
        for (keys, action) in [
            ("Ctrl/⌘ + K", "Open command palette"),
            ("Ctrl/⌘ + 1", "Dashboard"),
            ("Ctrl/⌘ + 2", "Data catalog"),
            ("Ctrl/⌘ + 3", "Training"),
            ("Ctrl/⌘ + 4", "Model registry"),
            ("Ctrl/⌘ + 5", "Evaluation & chat"),
            ("Ctrl/⌘ + 6", "Operations"),
            ("Ctrl/⌘ + 7", "Preferences & shortcuts"),
            ("Esc", "Close command palette"),
        ] {
            ui.horizontal(|ui| {
                ui.monospace(keys);
                ui.label(action);
            });
        }
        ui.separator();
        ui.heading("Workspace profiles");
        ui.label("Versioned profile includes appearance, required JSONL fields, default rights/purpose labels, and cache port only. It excludes corpora, run history, prompts, and credentials.");
        ui.horizontal(|ui| {
            if ui.button("Export profile…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name("workspace-profile.json")
                    .save_file()
            {
                let profile = services::WorkspaceProfile {
                    format_version: 1,
                    theme: self.theme.clone(),
                    text_scale: self.text_scale,
                    default_license: self.license.clone(),
                    default_purpose: self.purpose.clone(),
                    required_jsonl_fields: self
                        .required_fields
                        .split(',')
                        .map(str::trim)
                        .filter(|field| !field.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    cache_port: self.cache_port.parse().unwrap_or(6380),
                };
                let result = services::save_workspace_profile(&profile, &path)
                    .map(|()| path.display().to_string());
                self.result("Workspace profile export", result);
            }
            if ui.button("Import profile…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Workspace profile", &["json"])
                    .pick_file()
            {
                match services::load_workspace_profile(&path) {
                    Ok(profile) => {
                        self.theme = profile.theme;
                        self.text_scale = profile.text_scale;
                        self.license = profile.default_license;
                        self.purpose = profile.default_purpose;
                        self.required_fields = profile.required_jsonl_fields.join(", ");
                        self.cache_port = profile.cache_port.to_string();
                        let result = self
                            .db
                            .set_setting("ui.theme", &self.theme)
                            .and_then(|()| {
                                self.db
                                    .set_setting("ui.text_scale", &self.text_scale.to_string())
                            })
                            .and_then(|()| {
                                self.db
                                    .set_setting("data.required_fields", &self.required_fields)
                            });
                        self.result(
                            "Workspace profile import",
                            result.map(|()| "validated profile loaded".into()),
                        );
                    }
                    Err(error) => self.fail_ui("Workspace profile import", error),
                }
            }
        });
        ui.separator();
        ui.heading("Accessibility review");
        ui.label("Navigation uses selectable controls, forms use visible labels, and palette navigation is keyboard-operated. Screen-reader names, full tab-order consistency, and OS-level assistive-technology behavior have not been audited; report issues before treating this as an accessibility conformance claim.");
    }
    fn cache_page(&mut self, ui: &mut egui::Ui) {
        self.header(ui, "Embedded cache server", "Small Rust RESP2 cache for local development. The listener is restricted to 127.0.0.1.");
        ui.label("This is an educational Redis-like service, not a drop-in Redis replacement. It has a 64 MiB default payload cap; optional versioned local snapshots are available, but there is no TLS, authentication, replication or clustering.");
        ui.horizontal(|ui| {
            ui.label("Local TCP port:");
            ui.text_edit_singleline(&mut self.cache_port);
            if self.cache_server.is_none() && ui.button("Start local cache").clicked() {
                match self.cache_port.parse::<u16>() {
                    Ok(port) => match cache::start(port, 64 * 1024 * 1024) {
                        Ok(server) => {
                            self.status = format!("Local cache listening at {}", server.addr());
                            self.log("INFO", &self.status);
                            self.cache_server = Some(server);
                        }
                        Err(e) => {
                            self.status = format!("Cache start failed: {e:#}");
                            self.log("ERROR", &self.status);
                        }
                    },
                    Err(e) => {
                        self.status = format!("Invalid cache port: {e}");
                        self.log("ERROR", &self.status);
                    }
                }
            }
            if self.cache_server.is_some() && ui.button("Stop cache").clicked() {
                if let Some(mut server) = self.cache_server.take() {
                    server.stop();
                }
                self.status = "Local cache stopped.".into();
                self.log("INFO", &self.status);
            }
        });
        if let Some(server) = &self.cache_server {
            ui.colored_label(
                egui::Color32::DARK_GREEN,
                format!("Running on {} (loopback only)", server.addr()),
            );
            let m = server.metrics();
            ui.group(|ui| {
                ui.heading("Live cache diagnostics");
                ui.label(format!(
                    "Commands: {} · hits: {} · misses: {} · errors: {}",
                    m.commands, m.hits, m.misses, m.errors
                ));
                ui.label(format!(
                    "Keys: {} · payload bytes: {} / {} · connected clients: {}",
                    m.keys, m.used_bytes, m.max_bytes, m.clients
                ));
                let hit_total = m.hits + m.misses;
                let hit_rate = if hit_total == 0 {
                    0.0
                } else {
                    m.hits as f64 * 100.0 / hit_total as f64
                };
                ui.label(format!(
                    "Observed hit rate: {hit_rate:.1}% (since server start)"
                ));
                ui.label(format!(
                    "Command latency: {} samples · average {:.1} µs",
                    m.latency_count,
                    if m.latency_count == 0 {
                        0.0
                    } else {
                        m.latency_sum_ns as f64 / m.latency_count as f64 / 1_000.0
                    }
                ));
                ui.horizontal_wrapped(|ui| {
                    for (label, count) in [
                        ("≤1µs", m.latency_buckets[0]),
                        ("≤10µs", m.latency_buckets[1]),
                        ("≤100µs", m.latency_buckets[2]),
                        ("≤1ms", m.latency_buckets[3]),
                        ("≤10ms", m.latency_buckets[4]),
                        ("≤100ms", m.latency_buckets[5]),
                        ("≤1s", m.latency_buckets[6]),
                        (">1s", m.latency_buckets[7]),
                    ] {
                        ui.small(format!("{label}: {count}"));
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button("Save cache snapshot…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("cache-snapshot.json")
                        .save_file()
                {
                    let result = self
                        .cache_server
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("cache is stopped"))
                        .and_then(|server| {
                            server
                                .export_snapshot(&path)
                                .map(|_| "snapshot-saved".to_owned())
                        });
                    self.result("Cache snapshot", result);
                }
                if ui.button("Restore snapshot into empty cache…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Cache snapshot", &["json"])
                        .pick_file()
                {
                    let result = self
                        .cache_server
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("start an empty cache before restoring"))
                        .and_then(|server| {
                            server.import_snapshot(&path).map(|r| {
                                format!(
                                    "{} entries restored; {} expired entries skipped",
                                    r.restored, r.expired
                                )
                            })
                        });
                    self.result("Cache restore", result);
                }
            });
            ui.label("Supported subset: PING, GET, SET [EX|PX], DEL, EXPIRE, PEXPIRE, TTL, PTTL, INCR, KEYS * and INFO. RESP2 bulk strings are binary-safe; pipelined requests are processed in order.");
        } else {
            ui.label("Stopped. Start it only when a local application needs the cache.");
        }
        ui.separator();
        ui.heading("Safety and operational limits");
        ui.label("The service binds only to 127.0.0.1, caps clients and request sizes, and rejects writes over its configured value-byte limit. It has no password or TLS because its socket is loopback-only; do not expose it through a proxy or port-forward.");
        ui.label("A background generation-token min-heap reclaims expired keys about every 100 ms; stale tokens are ignored. Command latency is recorded in fixed bounded buckets. Versioned snapshots use checksummed atomic files; restore requires a running empty cache and skips expired values. Sorted sets, eviction, ACL and Redis parity remain out of scope.");
        ui.label("The service stops when you press Stop or close the application. Use redis-cli or a RESP2 client against the displayed port.");
    }
    fn workbench_page(&mut self, ui: &mut egui::Ui) {
        self.header(ui,"Skills, knowledge & prompts","Local JSON repositories, deterministic skill selection, prompt preview, and observed workspace KPIs.");
        ui.columns(2, |cols| {
            let ui=&mut cols[0];
            ui.heading("Deterministic skills");
            ui.label("All comma-separated terms must match (case-insensitive). Matches sort by priority descending, then ID. Steps are displayed only; no code/tools execute.");
            ui.text_edit_singleline(&mut self.skill_name); ui.label("Match terms (comma separated)"); ui.text_edit_singleline(&mut self.skill_terms); ui.label("Ordered steps (| separated)"); ui.text_edit_singleline(&mut self.skill_steps);
            if ui.button("Add skill").clicked(){
                let mut c=self.collection::<Skill>("workbench.skills","skills");
                let item=Skill{id:uuid::Uuid::new_v4().to_string(),name:self.skill_name.trim().into(),match_terms:self.skill_terms.split(',').map(str::trim).filter(|s|!s.is_empty()).map(str::to_lowercase).collect(),steps:self.skill_steps.split('|').map(str::trim).filter(|s|!s.is_empty()).map(str::to_owned).collect(),enabled:true,priority:0};
                let result=workbench::validate_skill(&item).and_then(|()|{c.entries.push(item);self.save_collection("workbench.skills",&c)});self.result("Skill repository",result.map(|()|"skill-added".into()));
            }
            ui.separator();ui.label("Try deterministic selection");ui.text_edit_singleline(&mut self.skill_test);
            let skills=self.collection::<Skill>("workbench.skills","skills");
            for skill in workbench::select_skills(&skills.entries,&self.skill_test){ui.group(|ui|{ui.strong(&skill.name);for step in &skill.steps{ui.small(format!("• {step}"));}});}
            ui.collapsing(format!("{} stored skill(s)",skills.entries.len()),|ui|{for x in &skills.entries{ui.small(format!("{} · enabled={} · terms={}",x.name,x.enabled,x.match_terms.join(" + ")));}});
            ui.separator();ui.heading("JSON knowledge base");ui.label("Entries are schema-versioned JSON in local SQLite settings; content is not sent anywhere.");
            ui.text_edit_singleline(&mut self.kb_title);ui.label("Tags (comma separated)");ui.text_edit_singleline(&mut self.kb_tags);ui.add(egui::TextEdit::multiline(&mut self.kb_content).hint_text("Knowledge content").desired_rows(4));
            if ui.button("Add knowledge entry").clicked(){let mut c=self.collection::<KnowledgeEntry>("workbench.knowledge","knowledge");let e=KnowledgeEntry{id:uuid::Uuid::new_v4().to_string(),title:self.kb_title.trim().into(),tags:self.kb_tags.split(',').map(str::trim).filter(|s|!s.is_empty()).map(str::to_owned).collect(),content:self.kb_content.trim().into()};let r=workbench::validate_knowledge(&e).and_then(|()|{c.entries.push(e);self.save_collection("workbench.knowledge",&c)});self.result("Knowledge base",r.map(|()|"entry-added".into()));}
            for e in self.collection::<KnowledgeEntry>("workbench.knowledge","knowledge").entries{ui.collapsing(format!("{} · {}",e.title,e.tags.join(", ")),|ui|{ui.label(e.content);});}
            if ui.button("Import JSON knowledge base…").clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file()
            {
                    let result = std::fs::read_to_string(&path)
                        .map_err(anyhow::Error::from)
                        .and_then(|json| workbench::import_knowledge(&json))
                        .and_then(|imported| {
                            let mut current = self.collection::<KnowledgeEntry>("workbench.knowledge", "knowledge");
                            let count = imported.entries.len();
                            current.entries.extend(imported.entries);
                            self.save_collection("workbench.knowledge", &current)?;
                            Ok(format!("{count} validated entries imported from {}", path.display()))
                        });
                    self.result("Knowledge JSON import", result);
            }
            if ui.button("Export knowledge JSON…").clicked()
                && let Some(path) = rfd::FileDialog::new().set_file_name("lmb-knowledge.json").save_file()
            {
                    let collection = self.collection::<KnowledgeEntry>("workbench.knowledge", "knowledge");
                    let result = workbench::encode(&collection).and_then(|json| std::fs::write(&path, json).map_err(anyhow::Error::from)).map(|()| path.display().to_string());
                    self.result("Knowledge JSON export", result);
            }
        });
        ui.separator();
        ui.heading("Prompt repository");
        ui.label("Use {{variable}} placeholders; missing or malformed variables are rejected before preview.");
        ui.horizontal(|ui| {
            ui.label("Template name");
            ui.text_edit_singleline(&mut self.prompt_name);
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.prompt_body)
                .hint_text("Explain {{topic}} for {{audience}}.")
                .desired_rows(3),
        );
        ui.horizontal(|ui| {
            ui.label("Preview values key=value, comma-separated");
            ui.text_edit_singleline(&mut self.prompt_vars);
        });
        if ui.button("Save prompt version").clicked() {
            let mut c = self.collection::<PromptTemplate>("workbench.prompts", "prompts");
            let t = PromptTemplate {
                id: uuid::Uuid::new_v4().to_string(),
                name: self.prompt_name.trim().into(),
                body: self.prompt_body.clone(),
                version: 1,
            };
            let valid =
                workbench::render_prompt(&t, &std::collections::BTreeMap::new()).or_else(|e| {
                    if e.to_string().contains("missing prompt variable") {
                        Ok(String::new())
                    } else {
                        Err(e)
                    }
                });
            let r = valid.and_then(|_| {
                c.entries.push(t);
                self.save_collection("workbench.prompts", &c)
            });
            self.result("Prompt repository", r.map(|()| "prompt-saved".into()));
        }
        let vars: std::collections::BTreeMap<String, String> = self
            .prompt_vars
            .split(',')
            .filter_map(|x| x.split_once('='))
            .map(|(k, v)| (k.trim().into(), v.trim().into()))
            .collect();
        for t in self
            .collection::<PromptTemplate>("workbench.prompts", "prompts")
            .entries
            .iter()
            .rev()
            .take(10)
        {
            ui.group(|ui| {
                ui.label(format!("{} · version {}", t.name, t.version));
                ui.monospace(&t.body);
                if ui.button("Preview").clicked() {
                    match workbench::render_prompt(t, &vars) {
                        Ok(rendered) => {
                            self.generated = rendered;
                            self.status = "Local prompt preview ready; no model called.".into();
                        }
                        Err(e) => self.fail_ui("Prompt preview", e),
                    }
                }
            });
        }
        if !self.generated.is_empty() {
            ui.label(format!("Rendered preview: {}", self.generated));
        }
        ui.separator();
        ui.heading("KPIs & cost estimate");
        ui.label("Counts and durations are observed from local records. Cost is an estimate from the entered price/hour and observed training time; it excludes idle, energy, hardware and other costs.");
        ui.horizontal(|ui| {
            ui.label("User price per compute hour");
            ui.text_edit_singleline(&mut self.cost_rate);
        });
        match workbench::kpis(&self.db, self.cost_rate.parse::<f64>().ok()) {
            Ok(k) => {
                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (name, value) in [
                            ("Datasets", k.dataset_count),
                            ("Completed runs", k.completed_runs),
                            ("Failed runs", k.failed_runs),
                            ("Models", k.model_count),
                            ("Evaluations", k.evaluation_count),
                        ] {
                            ui.group(|ui| {
                                ui.heading(value.to_string());
                                ui.small(name);
                            });
                        }
                    });
                    ui.label(format!(
                        "Observed training wall time: {:.3}s",
                        k.observed_training_ms as f64 / 1000.0
                    ));
                    ui.label(format!(
                        "Observed throughput: {}",
                        k.observed_chars_per_second
                            .map(|n| format!("{n:.1} chars/s"))
                            .unwrap_or_else(|| "not available".into())
                    ));
                    ui.label(format!(
                        "Estimated cost: {}",
                        k.estimated_cost
                            .map(|n| format!("{n:.6} currency units"))
                            .unwrap_or_else(|| "not available; enter valid hourly rate".into())
                    ));
                    if let Some(a) = k.cost_assumption {
                        ui.small(a);
                    }
                });
            }
            Err(e) => self.fail_ui("KPI calculation", e),
        };
    }
    fn collection<T: for<'de> serde::Deserialize<'de>>(
        &self,
        key: &str,
        kind: &str,
    ) -> Collection<T> {
        self.db
            .setting(key)
            .ok()
            .flatten()
            .and_then(|json| workbench::decode(&json, kind).ok())
            .unwrap_or_else(|| workbench::empty(kind))
    }
    fn save_collection<T: serde::Serialize>(
        &self,
        key: &str,
        value: &Collection<T>,
    ) -> anyhow::Result<()> {
        self.db.set_setting(key, &workbench::encode(value)?)?;
        self.db.audit(
            "local-user",
            "workbench.update",
            key,
            "success",
            "repository changed; payload omitted",
        )?;
        Ok(())
    }
    fn import(&mut self, path: PathBuf) {
        let license = self.license.clone();
        let purpose = self.purpose.clone();
        let profile = services::RequiredFieldProfile {
            required_fields: self
                .required_fields
                .split(',')
                .map(str::trim)
                .filter(|field| !field.is_empty())
                .map(str::to_owned)
                .collect(),
        };
        let res = services::import_file_with_profile(&self.db, &path, &license, &purpose, &profile);
        self.result("Dataset import", res);
    }
    fn fail_ui(&mut self, where_: &str, e: anyhow::Error) {
        self.status = format!("{where_} error: {e:#}");
        self.log("ERROR", &self.status);
    }
}
impl eframe::App for BuilderApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let visuals = match self.theme.as_str() {
            "light" => egui::Visuals::light(),
            "high-contrast" => {
                let mut v = egui::Visuals::dark();
                v.override_text_color = Some(egui::Color32::WHITE);
                v.widgets.noninteractive.bg_fill = egui::Color32::BLACK;
                v.widgets.noninteractive.fg_stroke =
                    egui::Stroke::new(2.0_f32, egui::Color32::WHITE);
                v.selection.bg_fill = egui::Color32::from_rgb(0, 90, 180);
                v.selection.stroke = egui::Stroke::new(2.0_f32, egui::Color32::YELLOW);
                v
            }
            _ => egui::Visuals::dark(),
        };
        ctx.set_visuals(visuals);
        ctx.set_zoom_factor(self.text_scale.clamp(0.8, 1.5));
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.palette_open = true;
            self.palette_query.clear();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.palette_open = false;
        }
        for (key, page) in [
            (egui::Key::Num1, Page::Dashboard),
            (egui::Key::Num2, Page::Data),
            (egui::Key::Num3, Page::Training),
            (egui::Key::Num4, Page::Models),
            (egui::Key::Num5, Page::Evaluation),
            (egui::Key::Num6, Page::Operations),
            (egui::Key::Num7, Page::Settings),
        ] {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(key)) {
                self.page = page;
            }
        }
        if self.cache_server.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("LMB");
                ui.label(RichText::new("Rust desktop · local-first").weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("No telemetry · local data");
                });
            });
        });
        SidePanel::left("nav")
            .resizable(false)
            .default_width(190.0)
            .show(ctx, |ui| {
                ui.heading("Workspace");
                ui.separator();
                for (p, n) in [
                    (Page::Dashboard, "Dashboard"),
                    (Page::Learn, "Learn"),
                    (Page::Data, "Data catalog"),
                    (Page::Training, "Training"),
                    (Page::Models, "Model registry"),
                    (Page::Evaluation, "Evaluation & chat"),
                    (Page::Governance, "Governance"),
                    (Page::Access, "Access & audit"),
                    (Page::Operations, "Operations"),
                    (Page::Cache, "Cache server"),
                    (Page::Settings, "Preferences & shortcuts"),
                    (Page::Workbench, "Skills & KPI Workbench"),
                ] {
                    if Self::nav_button(ui, n, self.page == p) {
                        self.page = p;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.separator();
                    ui.small(format!("v{} · Rust / egui", env!("CARGO_PKG_VERSION")));
                });
            });
        CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                Page::Dashboard => self.dashboard(ui),
                Page::Learn => self.learn(ui),
                Page::Data => self.data(ui),
                Page::Training => self.training(ui),
                Page::Models => self.models(ui),
                Page::Evaluation => self.evaluation(ui),
                Page::Governance => self.governance(ui),
                Page::Access => self.access(ui),
                Page::Operations => self.operations(ui),
                Page::Cache => self.cache_page(ui),
                Page::Settings => self.settings_page(ui),
                Page::Workbench => self.workbench_page(ui),
            });
        });
        TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status);
        });
        if self.palette_open {
            let options = [
                (Page::Dashboard, "Dashboard"),
                (Page::Learn, "Learn"),
                (Page::Data, "Data catalog"),
                (Page::Training, "Training"),
                (Page::Models, "Model registry"),
                (Page::Evaluation, "Evaluation & chat"),
                (Page::Governance, "Governance"),
                (Page::Access, "Access & audit"),
                (Page::Operations, "Operations"),
                (Page::Cache, "Cache server"),
                (Page::Settings, "Preferences & shortcuts"),
                (Page::Workbench, "Skills & KPI Workbench"),
            ];
            let mut open = self.palette_open;
            let mut chosen = None;
            egui::Window::new("Command palette")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Search pages · Esc to close");
                    ui.text_edit_singleline(&mut self.palette_query);
                    let query = self.palette_query.to_lowercase();
                    for (page, label) in options {
                        if (query.is_empty() || label.to_lowercase().contains(&query))
                            && ui.button(format!("Go to {label}")).clicked()
                        {
                            chosen = Some(page);
                        }
                    }
                    ui.small("Shortcut: Ctrl/⌘+K");
                });
            self.palette_open = open && chosen.is_none();
            if let Some(page) = chosen {
                self.page = page;
                self.palette_open = false;
            }
        }
    }
}
fn short(s: &str) -> String {
    s.chars().take(12).collect()
}
fn app_data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("language-model-builder")
}
