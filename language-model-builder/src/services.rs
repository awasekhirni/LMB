//! Business workflows: imports, educational model training, evaluation, lifecycle, and recovery.
use crate::db::Database;
use anyhow::{Context, Result, bail};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read},
    path::Path,
    time::Instant,
};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct BigramModel {
    pub kind: String,
    pub disclaimer: String,
    pub vocabulary: Vec<String>,
    pub transitions: HashMap<String, HashMap<String, u64>>,
    pub training_chars: u64,
    pub created_at: String,
}

/// One source record's deterministic assignment in an exported split manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SplitMembership {
    pub record_number: u64,
    pub record_sha256: String,
    pub split: String,
}

/// Versioned train/validation/test membership manifest for a line-oriented source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SplitManifest {
    pub format: String,
    pub format_version: u32,
    pub source_sha256: String,
    pub seed: u64,
    pub validation_percent: u8,
    pub test_percent: u8,
    pub memberships: Vec<SplitMembership>,
}

/// Builds deterministic complete membership for nonblank lines in text/Markdown/JSONL.
/// Source size and line size are bounded; at most 100,000 manifest entries are retained.
pub fn build_split_manifest(
    path: &Path,
    seed: u64,
    validation_percent: u8,
    test_percent: u8,
) -> Result<SplitManifest> {
    const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
    const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
    const MAX_RECORDS: usize = 100_000;
    if validation_percent.saturating_add(test_percent) > 100 {
        bail!("validation and test percentages must sum to at most 100")
    }
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["txt", "md", "jsonl"].contains(&ext.as_str()) {
        bail!("split manifests currently support .txt, .md, and .jsonl line-oriented files")
    }
    let meta =
        fs::metadata(path).with_context(|| format!("reading metadata for {}", path.display()))?;
    if meta.len() > MAX_FILE_BYTES {
        bail!("file exceeds 512 MiB split-manifest safety limit")
    }
    let mut reader = BufReader::new(fs::File::open(path)?);
    let mut memberships = Vec::new();
    let mut line_number = 0u64;
    loop {
        let mut line = Vec::new();
        let mut got = false;
        let mut ended = false;
        let mut overlong = false;
        while !ended {
            let chunk = reader.fill_buf().context("reading split source")?;
            if chunk.is_empty() {
                break;
            }
            got = true;
            let n = chunk
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(chunk.len(), |i| i + 1);
            if !overlong && line.len().saturating_add(n) <= MAX_LINE_BYTES {
                line.extend_from_slice(&chunk[..n]);
            } else {
                overlong = true;
            }
            ended = chunk[n - 1] == b'\n';
            reader.consume(n);
        }
        if !got {
            break;
        }
        line_number += 1;
        if overlong {
            bail!("line {line_number} exceeds 8 MiB split-manifest limit")
        }
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line.pop();
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if memberships.len() == MAX_RECORDS {
            bail!("split manifest exceeds 100,000 nonblank records")
        }
        let text = std::str::from_utf8(&line)
            .with_context(|| format!("invalid UTF-8 at line {line_number}"))?;
        let mut hash = Sha256::new();
        hash.update(seed.to_le_bytes());
        hash.update(line_number.to_le_bytes());
        hash.update(&line);
        let digest = hash.finalize();
        let bucket = u64::from_le_bytes(digest[..8].try_into().expect("digest prefix")) % 100;
        let validation_end = u64::from(validation_percent);
        let test_end = validation_end + u64::from(test_percent);
        let split = if bucket < validation_end {
            "validation"
        } else if bucket < test_end {
            "test"
        } else {
            "train"
        };
        memberships.push(SplitMembership {
            record_number: line_number,
            record_sha256: format!("{:x}", Sha256::digest(text.as_bytes())),
            split: split.to_owned(),
        });
    }
    if memberships.is_empty() {
        bail!("dataset contains no nonblank records")
    }
    Ok(SplitManifest {
        format: "language-model-builder-split-manifest".into(),
        format_version: 1,
        source_sha256: sha_file(path)?,
        seed,
        validation_percent,
        test_percent,
        memberships,
    })
}

/// Atomically writes a validated split manifest as JSON.
pub fn export_split_manifest(manifest: &SplitManifest, destination: &Path) -> Result<()> {
    if manifest.format != "language-model-builder-split-manifest" || manifest.format_version != 1 {
        bail!("unsupported split manifest format or version")
    }
    atomic_export(destination, &serde_json::to_vec_pretty(manifest)?)
}
fn sha_file(path: &Path) -> Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut b = [0u8; 65536];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
/// Imports a supported local dataset with an empty required-field profile.
#[cfg(test)]
pub fn import_file(db: &Database, path: &Path, license: &str, purpose: &str) -> Result<String> {
    import_file_with_profile(
        db,
        path,
        license,
        purpose,
        &RequiredFieldProfile {
            required_fields: vec![],
        },
    )
}

/// Stream-validates and catalogs a local dataset; only one bounded line and small samples are retained.
pub fn import_file_with_profile(
    db: &Database,
    path: &Path,
    license: &str,
    purpose: &str,
    profile: &RequiredFieldProfile,
) -> Result<String> {
    const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
    const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
    let started = Instant::now();
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !["txt", "md", "csv", "jsonl", "json"].contains(&ext.as_str()) {
        bail!("unsupported file type .{ext}; supported: txt, md, csv, jsonl, json")
    }
    let meta =
        fs::metadata(path).with_context(|| format!("reading metadata for {}", path.display()))?;
    if meta.len() > MAX_FILE_BYTES {
        bail!("file exceeds 512 MiB import safety limit")
    }
    if ext == "csv" {
        // The csv crate materializes a full record before it can be inspected. Restrict
        // CSV files to the bounded-record ceiling rather than risking a huge allocation.
        if meta.len() > MAX_LINE_BYTES as u64 {
            bail!("CSV file exceeds 8 MiB bounded-import safety limit")
        }
        let mut csv = csv::ReaderBuilder::new()
            .buffer_capacity(16 * 1024)
            .from_path(path)
            .context("parsing CSV headers and records")?;
        for row in csv.records() {
            let row = row.context("invalid CSV row")?;
            if row.iter().map(str::len).sum::<usize>() > MAX_LINE_BYTES {
                bail!("CSV record exceeds 8 MiB safety limit")
            }
        }
    }
    let mut reader = BufReader::new(
        fs::File::open(path).with_context(|| format!("opening {}", path.display()))?,
    );
    let mut buffer = Vec::with_capacity(16 * 1024);
    let mut records = 0u64;
    let mut line_number = 0u64;
    let mut preview = String::new();
    let mut split_sample = Vec::new();
    let mut valid_jsonl = 0u64;
    let mut invalid_fields = 0u64;
    loop {
        buffer.clear();
        let mut got = false;
        let mut overlong = false;
        let mut ended = false;
        while !ended {
            let chunk = reader.fill_buf().context("reading dataset stream")?;
            if chunk.is_empty() {
                break;
            }
            got = true;
            let size = chunk
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(chunk.len(), |i| i + 1);
            if !overlong && buffer.len().saturating_add(size) <= MAX_LINE_BYTES {
                buffer.extend_from_slice(&chunk[..size]);
            } else {
                overlong = true;
            }
            ended = chunk[size - 1] == b'\n';
            reader.consume(size);
        }
        if !got {
            break;
        }
        line_number += 1;
        if overlong {
            bail!("line {line_number} exceeds the 8 MiB import safety limit")
        }
        while matches!(buffer.last(), Some(b'\n' | b'\r')) {
            buffer.pop();
        }
        let line = std::str::from_utf8(&buffer)
            .with_context(|| format!("invalid UTF-8 at line {line_number}"))?;
        if line.trim().is_empty() {
            continue;
        }
        records += 1;
        if preview.len() < 256 {
            preview.push_str(&bounded_preview(line, 256 - preview.len()));
        }
        if split_sample.len() < 20 {
            split_sample.push(serde_json::json!({"record": records, "assignment": seeded_split_assignment(line, 0, 10)?}));
        }
        if ext == "jsonl" {
            let value: serde_json::Value = serde_json::from_str(line)
                .with_context(|| format!("invalid JSONL at line {line_number}"))?;
            valid_jsonl += 1;
            if validate_required_fields(&value, profile).is_err() {
                invalid_fields += 1;
            }
        }
    }
    if records == 0 {
        bail!("dataset is empty")
    }
    let digest = sha_file(path)?;
    let mut diagnostics = serde_json::json!({
        "content_preview": preview,
        "split": {"seed": 0, "validation_percent": 10, "sampled_records": split_sample},
        "required_field_profile": profile.required_fields,
        "operation": {"elapsed_ms": started.elapsed().as_millis(), "bytes_scanned": meta.len()},
    });
    if ext == "jsonl" {
        diagnostics["jsonl_validation"] = serde_json::json!({
            "status": "completed", "max_line_bytes": MAX_LINE_BYTES,
            "valid_lines": valid_jsonl, "invalid_or_overlong_lines": 0,
            "required_field_profile_failures": invalid_fields,
        });
    }
    if matches!(ext.as_str(), "txt" | "md") {
        if meta.len() <= 1024 * 1024 {
            match fs::File::open(path).and_then(|file| {
                exact_duplicate_candidates(file, 16 * 1024).map_err(std::io::Error::other)
            }) {
                Ok(candidates) => {
                    diagnostics["duplicate_candidates"] = serde_json::json!({"status":"completed","max_file_bytes":1048576,"max_line_bytes":16384,"pairs":candidates})
                }
                Err(_) => {
                    diagnostics["duplicate_candidates"] = serde_json::json!({"status":"skipped","reason":"line too long or bounded scan failed"})
                }
            }
        } else {
            diagnostics["duplicate_candidates"] = serde_json::json!({"status":"skipped","reason":"file exceeds 1 MiB duplicate scan limit"});
        }
    }
    let card = DatasetCard {
        name: path.file_name().and_then(|n| n.to_str()).unwrap_or("dataset").to_owned(),
        description: "Locally imported dataset; metadata is informational and does not certify rights or quality.".into(),
        format: ext.clone(),
        record_count: records,
        source: Some(path.display().to_string()),
        license: Some(license.to_owned()),
        intended_use: Some(purpose.to_owned()),
        limitations: vec!["Import validation does not establish data rights or suitability.".into()],
    };
    diagnostics["dataset_card"] = serde_json::to_value(&card)?;
    diagnostics["dataset_card_export"] = serde_json::Value::String(export_dataset_card(&card)?);
    let id = Uuid::new_v4().to_string();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("dataset");
    let mut metadata = serde_json::json!({"encoding":"UTF-8","line_count":records,"local_only":true,"import_memory_bound_bytes":MAX_LINE_BYTES});
    metadata["diagnostics"] = diagnostics;
    db.conn.execute("INSERT INTO datasets(id,name,source,path,format,records,bytes,sha256,license,purpose,retention,sensitivity,status,created_at,metadata) VALUES(?1,?2,?3,?3,?4,?5,?6,?7,?8,?9,'review','unclassified','ready',datetime('now'),?10)",params![id,name,path.display().to_string(),ext,records as i64,meta.len() as i64,digest,license,purpose,metadata.to_string()])?;
    db.conn.execute("INSERT INTO lineage(entity_type,entity_id,activity,parent_type,parent_id,created_at) VALUES('dataset',?1,'local_import',NULL,NULL,datetime('now'))",[&id])?;
    db.audit(
        "local-user",
        "dataset.import",
        &id,
        "success",
        &format!("{} records; sha256 {}", records, digest),
    )?;
    Ok(id)
}
/// Runs an intentionally small character-bigram training exercise and exports weights plus a model card.
/// It is a runnable educational baseline, not a Transformer or production-grade language model.
pub fn train_bigram(db: &Database, data_id: &str, out_dir: &Path, name: &str) -> Result<String> {
    train_bigram_inner(db, data_id, out_dir, name, None)
}

/// Trains only records assigned to `train` in a manifest generated for the exact imported source.
/// The manifest's complete membership, source digest, record hashes, and unique line numbers are checked.
pub fn train_bigram_with_split(
    db: &Database,
    data_id: &str,
    out_dir: &Path,
    name: &str,
    manifest: &SplitManifest,
) -> Result<String> {
    train_bigram_inner(db, data_id, out_dir, name, Some(manifest))
}

fn train_bigram_inner(
    db: &Database,
    data_id: &str,
    out_dir: &Path,
    name: &str,
    split_manifest: Option<&SplitManifest>,
) -> Result<String> {
    let started = Instant::now();
    let row: Result<(String, String, String), _> = db.conn.query_row(
        "SELECT path,name,sha256 FROM datasets WHERE id=?1 AND status='ready'",
        [data_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    );
    let (src, _dataset_name, dataset_digest) =
        row.context("selected dataset is missing or not ready")?;
    let current_digest = sha_file(Path::new(&src))
        .with_context(|| format!("verifying cataloged dataset snapshot {src}"))?;
    if current_digest != dataset_digest {
        bail!(
            "dataset source changed since import; re-import it to create a new immutable digest snapshot"
        )
    }
    if fs::metadata(&src)
        .with_context(|| format!("reading training corpus metadata {src}"))?
        .len()
        > 20 * 1024 * 1024
    {
        bail!("educational trainer limit is 20 MiB; use a smaller text sample")
    }
    let raw = if let Some(manifest) = split_manifest {
        validate_split_manifest(manifest, Path::new(&src), &dataset_digest)?
    } else {
        fs::read_to_string(&src).with_context(|| format!("reading training corpus {src}"))?
    };
    if raw.len() > 20 * 1024 * 1024 {
        bail!("educational trainer limit is 20 MiB; use a smaller text sample")
    }
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() < 2 {
        bail!("training corpus must contain at least two characters")
    }
    let mut trans: HashMap<String, HashMap<String, u64>> = HashMap::new();
    let mut vocab = HashMap::<String, bool>::new();
    for w in chars.windows(2) {
        let a = w[0].to_string();
        let b = w[1].to_string();
        vocab.insert(a.clone(), true);
        vocab.insert(b.clone(), true);
        *trans.entry(a).or_default().entry(b).or_default() += 1;
    }
    let mut vocab: Vec<String> = vocab.into_keys().collect();
    vocab.sort();
    let model=BigramModel{kind:"character_bigram".into(),disclaimer:"Educational demo only: this is not a Transformer, instruction model, or production LLM.".into(),vocabulary:vocab,transitions:trans,training_chars:chars.len() as u64,created_at:chrono::Utc::now().to_rfc3339()};
    fs::create_dir_all(out_dir).context("creating local model output directory")?;
    let id = Uuid::new_v4().to_string();
    let model_path = out_dir.join(format!("{id}.json"));
    let bytes = serde_json::to_vec_pretty(&model)?;
    fs::write(&model_path, &bytes).context("writing model artifact")?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let card=serde_json::json!({"name":name,"model_type":"character bigram","training_dataset_id":data_id,"training_characters":chars.len(),"vocabulary_size":model.vocabulary.len(),"intended_use":"education and pipeline testing","limitations":["not a Transformer","not an instruction-following model","may memorize small corpora","not suitable for deployment"],"artifact_sha256":digest,"format":"JSON educational weights"}).to_string();
    db.conn.execute("INSERT INTO models(id,name,stage,path,card,run_id,dataset_id,created_at,sha256) VALUES(?1,?2,'pretrain_demo',?3,?4,NULL,?5,datetime('now'),?6)",params![id,name,model_path.display().to_string(),card,data_id,digest])?;
    let run = Uuid::new_v4().to_string();
    let elapsed_ms = started.elapsed().as_millis();
    let throughput_chars_per_second =
        chars.len() as f64 / (started.elapsed().as_secs_f64().max(0.000_001));
    let reproducibility = serde_json::json!({
        "app_version": env!("CARGO_PKG_VERSION"),
        "backend": "character_bigram",
        "dataset_id": data_id,
        "dataset_sha256": dataset_digest,
        "source_path": src,
        "seed": 0,
        "os": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "created_at_utc": chrono::Utc::now().to_rfc3339(),
        "split_manifest": split_manifest.map(|manifest| serde_json::json!({
            "format": manifest.format,
            "format_version": manifest.format_version,
            "source_sha256": manifest.source_sha256,
            "seed": manifest.seed,
            "validation_percent": manifest.validation_percent,
            "test_percent": manifest.test_percent,
            "membership_sha256": format!("{:x}", Sha256::digest(serde_json::to_vec(manifest).unwrap_or_default())),
            "train_records": manifest.memberships.iter().filter(|m| m.split == "train").count(),
            "validation_records": manifest.memberships.iter().filter(|m| m.split == "validation").count(),
            "test_records": manifest.memberships.iter().filter(|m| m.split == "test").count(),
        })),
    });
    let run_config = serde_json::json!({
        "kind": "character_bigram",
        "characters": chars.len(),
        "operation": {"elapsed_ms": elapsed_ms, "processed_characters": chars.len(), "characters_per_second": throughput_chars_per_second},
        "reproducibility_manifest": reproducibility,
    });
    db.conn.execute("INSERT INTO runs(id,name,stage,status,progress,message,dataset_id,config,created_at) VALUES(?1,?2,'pretrain_demo','completed',1.0,'character bigram training completed',?3,?4,datetime('now'))",params![run,name,data_id,run_config.to_string()])?;
    db.conn
        .execute("UPDATE models SET run_id=?1 WHERE id=?2", params![run, id])?;
    db.conn.execute("INSERT INTO lineage(entity_type,entity_id,activity,parent_type,parent_id,created_at) VALUES('model',?1,'bigram_train','dataset',?2,datetime('now'))",params![id,data_id])?;
    db.audit(
        "local-user",
        "model.train_demo",
        &id,
        "success",
        &format!("artifact {}", model_path.display()),
    )?;
    Ok(id)
}

fn validate_split_manifest(
    manifest: &SplitManifest,
    source: &Path,
    expected_digest: &str,
) -> Result<String> {
    if manifest.format != "language-model-builder-split-manifest" || manifest.format_version != 1 {
        bail!("unsupported split manifest format or version")
    }
    if manifest
        .validation_percent
        .saturating_add(manifest.test_percent)
        > 100
    {
        bail!("split manifest percentages are invalid")
    }
    if manifest.source_sha256 != expected_digest || sha_file(source)? != expected_digest {
        bail!("split manifest source digest does not match the imported dataset")
    }
    let content = fs::read_to_string(source)
        .with_context(|| format!("reading training corpus {}", source.display()))?;
    let mut by_line = HashMap::new();
    for member in &manifest.memberships {
        if !matches!(member.split.as_str(), "train" | "validation" | "test")
            || member.record_number == 0
            || member.record_sha256.len() != 64
            || by_line.insert(member.record_number, member).is_some()
        {
            bail!("split manifest has invalid or duplicate membership")
        }
    }
    let mut training_records = Vec::new();
    let mut nonblank_count = 0usize;
    for (index, line) in content.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        nonblank_count += 1;
        let line_number = index as u64 + 1;
        let member = by_line
            .get(&line_number)
            .context("split manifest is missing a nonblank source line")?;
        if format!("{:x}", Sha256::digest(line.as_bytes())) != member.record_sha256 {
            bail!("split manifest record hash mismatch at line {line_number}")
        }
        let mut assignment_hash = Sha256::new();
        assignment_hash.update(manifest.seed.to_le_bytes());
        assignment_hash.update(line_number.to_le_bytes());
        assignment_hash.update(line.as_bytes());
        let digest = assignment_hash.finalize();
        let bucket = u64::from_le_bytes(digest[..8].try_into().expect("digest prefix")) % 100;
        let validation_end = u64::from(manifest.validation_percent);
        let test_end = validation_end + u64::from(manifest.test_percent);
        let expected_split = if bucket < validation_end {
            "validation"
        } else if bucket < test_end {
            "test"
        } else {
            "train"
        };
        if member.split != expected_split {
            bail!("split manifest assignment mismatch at line {line_number}")
        }
        if member.split == "train" {
            training_records.push(line);
        }
    }
    if nonblank_count != by_line.len() {
        bail!("split manifest includes records outside the nonblank source lines")
    }
    if training_records.is_empty() {
        bail!("split manifest assigns no records to training")
    }
    Ok(training_records.join("\n"))
}
/// Recomputes a model artifact digest and compares it with the immutable registry value.
pub fn verify_model_artifact(db: &Database, model_id: &str) -> Result<bool> {
    let (path, expected): (String, String) = db
        .conn
        .query_row(
            "SELECT path,sha256 FROM models WHERE id=?1",
            [model_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .context("model registry entry not found")?;
    let actual = sha_file(Path::new(&path)).with_context(|| format!("hashing artifact {path}"))?;
    Ok(!expected.is_empty() && actual.eq_ignore_ascii_case(&expected))
}
/// Generates a deterministic next-character sample from a saved bigram model.
pub fn generate(model_path: &Path, prompt: &str, max_tokens: usize) -> Result<String> {
    let m: BigramModel =
        serde_json::from_slice(&fs::read(model_path).context("reading model artifact")?)
            .context("parsing model artifact")?;
    let mut out = prompt.to_owned();
    let mut last = out
        .chars()
        .last()
        .map(|c| c.to_string())
        .unwrap_or_else(|| " ".into());
    for _ in 0..max_tokens.min(2000) {
        let next = m
            .transitions
            .get(&last)
            .and_then(|x| x.iter().max_by_key(|(_, n)| *n).map(|(c, _)| c.clone()));
        match next {
            Some(c) => {
                out.push_str(&c);
                last = c
            }
            None => break,
        }
    }
    Ok(out)
}
/// Stores a reproducible evaluation prompt and model output for a selected artifact.
pub fn evaluate(db: &Database, model_id: &str, prompt: &str) -> Result<String> {
    let path: String = db
        .conn
        .query_row("SELECT path FROM models WHERE id=?1", [model_id], |r| {
            r.get(0)
        })
        .context("model not found")?;
    let response = generate(Path::new(&path), prompt, 120)?;
    let id = Uuid::new_v4().to_string();
    db.conn.execute("INSERT INTO evaluations(id,model_id,prompt,response,score,created_at) VALUES(?1,?2,?3,?4,0.0,datetime('now'))",params![id,model_id,prompt,response])?;
    db.audit(
        "local-user",
        "model.evaluate",
        model_id,
        "success",
        "fixed local sample generated",
    )?;
    Ok(response)
}
/// Deletes a dataset's local catalog record and logs the action; original source file is never removed.
/// Models and runs remain with NULL dataset links so users can review downstream lineage before removal.
pub fn remove_dataset_record(db: &Database, id: &str) -> Result<()> {
    let n = db.conn.execute("DELETE FROM datasets WHERE id=?1", [id])?;
    if n == 0 {
        bail!("dataset record not found")
    };
    db.audit(
        "local-user",
        "dataset.delete_record",
        id,
        "success",
        "source file retained; dataset catalog record removed",
    )?;
    Ok(())
}
/// Creates a consistent SQLite backup using the online backup API.
pub fn backup(db: &Database, dest: &Path) -> Result<()> {
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p)?
    }
    let mut target = rusqlite::Connection::open(dest).context("opening backup destination")?;
    {
        let b = rusqlite::backup::Backup::new(&db.conn, &mut target)
            .context("starting database backup")?;
        b.run_to_completion(32, std::time::Duration::from_millis(10), None)
            .context("copying database pages")?;
    }
    Ok(())
}
/// Records an initial self-assigned role for the account-free local mode.
pub fn ensure_local_role(db: &Database) -> Result<()> {
    db.conn.execute(
        "INSERT OR IGNORE INTO roles(user_name,role,scope) VALUES('local-user','owner','local')",
        [],
    )?;
    Ok(())
}

/// Creates or reuses a clearly labeled synthetic corpus for a first-run demonstration.
/// It never reads, overwrites, or modifies user-selected source files.
pub fn ensure_onboarding_sample(data_dir: &Path) -> Result<std::path::PathBuf> {
    let dir = data_dir.join("samples");
    fs::create_dir_all(&dir).context("creating onboarding sample directory")?;
    let path = dir.join("synthetic-onboarding.txt");
    if !path.exists() {
        let tmp = dir.join("synthetic-onboarding.txt.tmp");
        fs::write(
            &tmp,
            "# Synthetic onboarding sample — not user data.\n\
             The small model builder is a local educational workspace.\n\
             This sample demonstrates import training and local evaluation.\n\
             No external model or network connection is used in this exercise.\n",
        )
        .context("writing synthetic onboarding sample")?;
        fs::rename(&tmp, &path).context("installing synthetic onboarding sample")?;
    }
    Ok(path)
}

/// Result for one nonblank input line in a streaming JSONL check.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(test)]
pub struct LineValidation {
    pub line_number: u64,
    pub valid: bool,
    pub error: Option<String>,
}

/// Checks JSONL incrementally, retaining results and at most `max_line_bytes` of line data.
/// Blank lines are ignored; overlong lines produce invalid results. Result count is O(lines).
#[cfg(test)]
pub fn validate_jsonl<R: Read>(reader: R, max_line_bytes: usize) -> Result<Vec<LineValidation>> {
    if max_line_bytes == 0 {
        bail!("max_line_bytes must be positive")
    }
    let mut r = BufReader::new(reader);
    let mut output = Vec::new();
    let mut number = 0u64;
    loop {
        let mut line = Vec::new();
        let mut over = false;
        let mut got = false;
        let mut ended = false;
        while !ended {
            let buf = r.fill_buf()?;
            if buf.is_empty() {
                break;
            }
            got = true;
            let n = buf
                .iter()
                .position(|b| *b == b'\n')
                .map_or(buf.len(), |i| i + 1);
            if line.len() + n > max_line_bytes {
                over = true;
            } else if !over {
                line.extend_from_slice(&buf[..n]);
            }
            ended = buf[n - 1] == b'\n';
            r.consume(n);
        }
        if !got {
            break;
        }
        number += 1;
        if !over && line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let parsed = if over {
            Err("line exceeds configured byte limit".to_owned())
        } else {
            serde_json::from_slice::<serde_json::Value>(&line)
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        output.push(LineValidation {
            line_number: number,
            valid: parsed.is_ok(),
            error: parsed.err(),
        });
    }
    Ok(output)
}

/// JSON object validation profile requiring the listed keys to be present.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RequiredFieldProfile {
    pub required_fields: Vec<String>,
}
/// Rejects non-object JSON and objects missing any configured key.
pub fn validate_required_fields(
    value: &serde_json::Value,
    profile: &RequiredFieldProfile,
) -> Result<()> {
    let obj = value.as_object().context("expected JSON object")?;
    for key in &profile.required_fields {
        if !obj.contains_key(key) {
            bail!("missing required field: {key}")
        }
    }
    Ok(())
}

/// Assigns a stable record key to a seeded train/validation split using SHA-256 bucketing.
pub fn seeded_split_assignment(
    key: &str,
    seed: u64,
    validation_percent: u8,
) -> Result<&'static str> {
    if validation_percent > 100 {
        bail!("validation_percent must be between 0 and 100")
    }
    let mut h = Sha256::new();
    h.update(seed.to_le_bytes());
    h.update(key.as_bytes());
    let d = h.finalize();
    let bucket = u64::from_le_bytes(d[..8].try_into().expect("digest prefix")) % 100;
    Ok(if bucket < u64::from(validation_percent) {
        "validation"
    } else {
        "train"
    })
}

/// Reports (first occurrence line, duplicate line) for exact nonblank line candidates.
/// Stores only digests, but memory grows with the number of unique lines; line length is bounded.
pub fn exact_duplicate_candidates<R: Read>(
    reader: R,
    max_line_bytes: usize,
) -> Result<Vec<(u64, u64)>> {
    if max_line_bytes == 0 {
        bail!("max_line_bytes must be positive")
    }
    let mut r = BufReader::new(reader);
    let mut seen = HashMap::<[u8; 32], u64>::new();
    let mut result = Vec::new();
    let mut n = 0u64;
    loop {
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        let mut got = false;
        let mut over = false;
        loop {
            match r.read(&mut byte)? {
                0 => break,
                _ => {
                    got = true;
                    if byte[0] == b'\n' {
                        break;
                    }
                    if line.len() < max_line_bytes {
                        line.push(byte[0])
                    } else {
                        over = true
                    }
                }
            }
        }
        if !got {
            break;
        }
        n += 1;
        if over {
            bail!("line {n} exceeds configured byte limit")
        }
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line.pop();
        }
        if line.is_empty() {
            continue;
        }
        let digest: [u8; 32] = Sha256::digest(&line).into();
        if let Some(first) = seen.get(&digest) {
            result.push((*first, n))
        } else {
            seen.insert(digest, n);
        }
    }
    Ok(result)
}

/// Returns a UTF-8-safe preview of at most `max_bytes` bytes.
pub fn bounded_preview(text: &str, max_bytes: usize) -> String {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1
    }
    text[..end].to_owned()
}

/// Exportable descriptive dataset metadata; license/intended-use fields are informational only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatasetCard {
    pub name: String,
    pub description: String,
    pub format: String,
    pub record_count: u64,
    pub source: Option<String>,
    pub license: Option<String>,
    pub intended_use: Option<String>,
    pub limitations: Vec<String>,
}
/// Portable non-corpus workspace preferences; never includes dataset rows, prompts, or credentials.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceProfile {
    pub format_version: u32,
    pub theme: String,
    pub text_scale: f32,
    pub default_license: String,
    pub default_purpose: String,
    pub required_jsonl_fields: Vec<String>,
    pub cache_port: u16,
}
/// Serializes a validated workspace profile as JSON.
pub fn encode_workspace_profile(profile: &WorkspaceProfile) -> Result<String> {
    validate_workspace_profile(profile)?;
    Ok(serde_json::to_string_pretty(profile)?)
}
/// Parses and validates versioned workspace-profile JSON before any settings are applied.
pub fn decode_workspace_profile(json: &str) -> Result<WorkspaceProfile> {
    let profile: WorkspaceProfile =
        serde_json::from_str(json).context("parsing workspace profile")?;
    validate_workspace_profile(&profile)?;
    Ok(profile)
}
/// Validates and atomically saves a local workspace-profile JSON file.
pub fn save_workspace_profile(profile: &WorkspaceProfile, destination: &Path) -> Result<()> {
    atomic_export(destination, encode_workspace_profile(profile)?.as_bytes())
}
/// Reads and validates a workspace-profile file without applying it.
pub fn load_workspace_profile(path: &Path) -> Result<WorkspaceProfile> {
    decode_workspace_profile(&fs::read_to_string(path).context("reading workspace profile")?)
}
fn validate_workspace_profile(profile: &WorkspaceProfile) -> Result<()> {
    if profile.format_version != 1 {
        bail!("unsupported workspace profile version")
    }
    if !["system", "light", "dark", "high-contrast"].contains(&profile.theme.as_str()) {
        bail!("unsupported workspace theme")
    }
    if !profile.text_scale.is_finite() || !(0.8..=1.5).contains(&profile.text_scale) {
        bail!("text scale must be between 0.8 and 1.5")
    }
    if profile.cache_port == 0 {
        bail!("cache port must be between 1 and 65535")
    }
    if profile.required_jsonl_fields.len() > 64
        || profile
            .required_jsonl_fields
            .iter()
            .any(|field| field.trim().is_empty() || field.len() > 128)
    {
        bail!("required-field profile has an invalid field count or name")
    }
    if profile.default_license.len() > 256 || profile.default_purpose.len() > 256 {
        bail!("default labels must be at most 256 bytes")
    }
    Ok(())
}
/// Serializes a dataset card as pretty JSON suitable for export.
pub fn export_dataset_card(card: &DatasetCard) -> Result<String> {
    Ok(serde_json::to_string_pretty(card)?)
}
/// Exports the stored dataset card as JSON through a same-directory temporary file and rename.
pub fn export_dataset_card_file(db: &Database, dataset_id: &str, destination: &Path) -> Result<()> {
    let metadata: String = db
        .conn
        .query_row(
            "SELECT metadata FROM datasets WHERE id=?1",
            [dataset_id],
            |row| row.get(0),
        )
        .context("dataset record not found")?;
    let metadata: serde_json::Value =
        serde_json::from_str(&metadata).context("parsing dataset metadata")?;
    let encoded = metadata
        .pointer("/diagnostics/dataset_card_export")
        .and_then(serde_json::Value::as_str)
        .context("dataset card export is missing")?;
    let card: DatasetCard = serde_json::from_str(encoded).context("validating dataset card")?;
    let bytes = export_dataset_card(&card)?;
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = destination
        .file_name()
        .context("destination has no filename")?
        .to_string_lossy();
    let temp = parent.join(format!(".{name}.{}.tmp", Uuid::new_v4()));
    fs::write(&temp, bytes.as_bytes()).context("writing temporary dataset card")?;
    if let Err(error) = fs::rename(&temp, destination) {
        let _ = fs::remove_file(&temp);
        return Err(error).context("atomically installing dataset card export");
    }
    Ok(())
}
/// Exports up to 500 recent evaluation records; prompts/responses are included and may be sensitive.
pub fn export_evaluation_history(db: &Database, destination: &Path) -> Result<usize> {
    let entries: Vec<serde_json::Value> = db
        .evaluations(500)?
        .into_iter()
        .map(|(id, created_at, model_id, prompt, response, score)| {
            serde_json::json!({"id":id,"created_at":created_at,"model_id":model_id,"prompt":prompt,"response":response,"score":score})
        })
        .collect();
    let count = entries.len();
    let bundle = serde_json::json!({
        "format": "language-model-builder-evaluation-export",
        "format_version": 1,
        "exported_at_utc": chrono::Utc::now().to_rfc3339(),
        "contains_sensitive_text_warning": "Prompts and responses are included verbatim. Review locally and redact before sharing.",
        "entries": entries,
    });
    atomic_export(destination, &serde_json::to_vec_pretty(&bundle)?)?;
    Ok(count)
}
fn atomic_export(destination: &Path, bytes: &[u8]) -> Result<()> {
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = destination
        .file_name()
        .context("destination has no filename")?
        .to_string_lossy();
    let temp = parent.join(format!(".{name}.{}.tmp", Uuid::new_v4()));
    fs::write(&temp, bytes).context("writing temporary export")?;
    if let Err(error) = fs::rename(&temp, destination) {
        let _ = fs::remove_file(&temp);
        return Err(error).context("atomically installing export");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use tempfile::tempdir;
    #[test]
    fn imports_hashes_trains_and_generates() {
        let t = tempdir().unwrap();
        let f = t.path().join("toy.txt");
        fs::write(&f, "abcabcabc\n").unwrap();
        let db = Database::open(&t.path().join("db.sqlite")).unwrap();
        let id = import_file(&db, &f, "public-domain", "education").unwrap();
        let card_file = t.path().join("exported-card.json");
        export_dataset_card_file(&db, &id, &card_file).unwrap();
        let card: DatasetCard = serde_json::from_slice(&fs::read(&card_file).unwrap()).unwrap();
        assert_eq!(card.name, "toy.txt");
        assert_eq!(card.record_count, 1);
        let mid = train_bigram(&db, &id, &t.path().join("models"), "toy").unwrap();
        assert!(verify_model_artifact(&db, &mid).unwrap());
        let path: String = db
            .conn
            .query_row("SELECT path FROM models WHERE id=?1", [&mid], |r| r.get(0))
            .unwrap();
        let config: String = db
            .conn
            .query_row("SELECT config FROM runs WHERE dataset_id=?1", [&id], |r| {
                r.get(0)
            })
            .unwrap();
        let config: serde_json::Value = serde_json::from_str(&config).unwrap();
        assert!(config["reproducibility_manifest"]["dataset_sha256"].is_string());
        assert!(config["operation"]["elapsed_ms"].is_number());
        assert!(config["operation"]["characters_per_second"].is_number());
        let sample = generate(Path::new(&path), "a", 10).unwrap();
        assert!(sample.starts_with("a"));
        fs::write(&path, b"tampered").unwrap();
        assert!(!verify_model_artifact(&db, &mid).unwrap());
        assert_eq!(db.count("datasets").unwrap(), 1);
        assert_eq!(db.count("models").unwrap(), 1);
    }

    #[test]
    fn split_manifest_is_deterministic_complete_and_exportable() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("records.jsonl");
        fs::write(&source, "{\"x\":1}\n\n{\"x\":2}\n{\"x\":3}\n").unwrap();
        let first = build_split_manifest(&source, 42, 20, 20).unwrap();
        let second = build_split_manifest(&source, 42, 20, 20).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.memberships.len(), 3);
        assert!(
            first
                .memberships
                .iter()
                .all(|m| ["train", "validation", "test"].contains(&m.split.as_str()))
        );
        assert!(
            first
                .memberships
                .iter()
                .all(|m| m.record_sha256.len() == 64)
        );
        let output = dir.path().join("split.json");
        export_split_manifest(&first, &output).unwrap();
        let decoded: SplitManifest = serde_json::from_slice(&fs::read(output).unwrap()).unwrap();
        assert_eq!(decoded, first);
    }

    #[test]
    fn split_manifest_rejects_invalid_percentages_empty_and_csv() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("rows.txt");
        fs::write(&source, "one\ntwo\n").unwrap();
        assert!(build_split_manifest(&source, 1, 60, 50).is_err());
        let empty = dir.path().join("empty.md");
        fs::write(&empty, " \n\n").unwrap();
        assert!(build_split_manifest(&empty, 1, 10, 10).is_err());
        let csv = dir.path().join("rows.csv");
        fs::write(&csv, "a,b\n1,2\n").unwrap();
        assert!(build_split_manifest(&csv, 1, 10, 10).is_err());
    }

    #[test]
    fn split_training_uses_train_members_only_and_pins_manifest_provenance() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("split-train.txt");
        fs::write(
            &source,
            (0..100)
                .map(|n| format!("record-{n}\n"))
                .collect::<String>(),
        )
        .unwrap();
        let db = Database::open(&dir.path().join("split-train.sqlite3")).unwrap();
        let dataset = import_file(&db, &source, "unknown", "test").unwrap();
        let manifest = build_split_manifest(&source, 31, 25, 25).unwrap();
        let expected = manifest
            .memberships
            .iter()
            .filter(|m| m.split == "train")
            .count();
        assert!(expected > 0);
        train_bigram_with_split(
            &db,
            &dataset,
            &dir.path().join("models"),
            "split",
            &manifest,
        )
        .unwrap();
        let config: String = db
            .conn
            .query_row(
                "SELECT config FROM runs WHERE dataset_id=?1",
                [&dataset],
                |r| r.get(0),
            )
            .unwrap();
        let config: serde_json::Value = serde_json::from_str(&config).unwrap();
        assert_eq!(
            config["reproducibility_manifest"]["split_manifest"]["seed"],
            31
        );
        assert_eq!(
            config["reproducibility_manifest"]["split_manifest"]["train_records"],
            expected
        );
        assert_eq!(
            config["reproducibility_manifest"]["split_manifest"]["source_sha256"],
            manifest.source_sha256
        );
        assert!(
            config["reproducibility_manifest"]["split_manifest"]["membership_sha256"]
                .as_str()
                .unwrap()
                .len()
                == 64
        );

        let mut altered = manifest.clone();
        altered.memberships[0].record_sha256 = "0".repeat(64);
        assert!(
            train_bigram_with_split(&db, &dataset, &dir.path().join("other"), "bad", &altered)
                .is_err()
        );
        let mut reassigned = manifest.clone();
        let held_out = reassigned
            .memberships
            .iter_mut()
            .find(|member| member.split != "train")
            .expect("fixture must yield a held-out record");
        held_out.split = "train".into();
        assert!(
            train_bigram_with_split(
                &db,
                &dataset,
                &dir.path().join("forged"),
                "forged",
                &reassigned,
            )
            .is_err()
        );
        assert_eq!(db.count("models").unwrap(), 1);
    }

    #[test]
    fn rejects_bad_jsonl() {
        let t = tempdir().unwrap();
        let f = t.path().join("bad.jsonl");
        fs::write(&f, "{bad json}\n").unwrap();
        let db = Database::open(&t.path().join("db.sqlite")).unwrap();
        assert!(import_file(&db, &f, "unknown", "test").is_err());
    }
    #[test]
    fn training_rejects_dataset_source_changed_after_import() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("versioned.txt");
        fs::write(&source, "original source text").unwrap();
        let db = Database::open(&dir.path().join("snapshot.sqlite3")).unwrap();
        let dataset = import_file(&db, &source, "unknown", "test").unwrap();
        fs::write(&source, "mutated source text").unwrap();
        let error = train_bigram(&db, &dataset, &dir.path().join("models"), "must not train")
            .unwrap_err()
            .to_string();
        assert!(error.contains("source changed since import"));
        assert_eq!(db.count("models").unwrap(), 0);
    }
    #[test]
    fn evaluation_history_exports_and_deletes_transcripts() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("eval.txt");
        fs::write(&source, "hello local model").unwrap();
        let db = Database::open(&dir.path().join("evaluation.sqlite3")).unwrap();
        let dataset = import_file(&db, &source, "unknown", "test").unwrap();
        let model = train_bigram(&db, &dataset, &dir.path().join("models"), "demo").unwrap();
        evaluate(&db, &model, "private prompt").unwrap();
        let export = dir.path().join("evaluations.json");
        assert_eq!(export_evaluation_history(&db, &export).unwrap(), 1);
        let bundle: serde_json::Value = serde_json::from_slice(&fs::read(export).unwrap()).unwrap();
        assert_eq!(bundle["format_version"], 1);
        assert!(bundle["contains_sensitive_text_warning"].is_string());
        assert_eq!(bundle["entries"][0]["prompt"], "private prompt");
        let id: String = db
            .conn
            .query_row("SELECT id FROM evaluations LIMIT 1", [], |row| row.get(0))
            .unwrap();
        db.delete_evaluation(&id).unwrap();
        assert_eq!(
            db.conn
                .query_row("SELECT count(*) FROM evaluations", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(db.delete_evaluation(&id).is_err());
    }

    #[test]
    fn backup_restores_catalog_and_delete_keeps_source_file() {
        let t = tempdir().unwrap();
        let f = t.path().join("sample.txt");
        fs::write(&f, "sample corpus\n").unwrap();
        let db_path = t.path().join("db.sqlite");
        let db = Database::open(&db_path).unwrap();
        let id = import_file(&db, &f, "test-license", "unit-test").unwrap();
        let backup_path = t.path().join("backup.sqlite");
        backup(&db, &backup_path).unwrap();
        let restored = Database::open(&backup_path).unwrap();
        assert_eq!(restored.count("datasets").unwrap(), 1);
        remove_dataset_record(&db, &id).unwrap();
        assert_eq!(db.count("datasets").unwrap(), 0);
        assert!(
            f.exists(),
            "catalog deletion must not remove user's source file"
        );
    }

    #[test]
    fn rejects_empty_and_unsupported_inputs() {
        let t = tempdir().unwrap();
        let db = Database::open(&t.path().join("db.sqlite")).unwrap();
        let empty = t.path().join("empty.txt");
        fs::write(&empty, " \n").unwrap();
        assert!(import_file(&db, &empty, "unknown", "test").is_err());
        let unsupported = t.path().join("binary.exe");
        fs::write(&unsupported, b"abc").unwrap();
        assert!(import_file(&db, &unsupported, "unknown", "test").is_err());
    }
    #[test]
    fn onboarding_sample_is_local_synthetic_and_reused() {
        let dir = tempdir().unwrap();
        let first = ensure_onboarding_sample(dir.path()).unwrap();
        let before = fs::read(&first).unwrap();
        let second = ensure_onboarding_sample(dir.path()).unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read(&second).unwrap(), before);
        let text = String::from_utf8(before).unwrap();
        assert!(text.contains("Synthetic onboarding sample"));
        assert!(text.contains("not user data"));
        assert!(first.starts_with(dir.path().join("samples")));
    }
    #[test]
    fn streaming_jsonl_import_records_profile_failures_and_caps_line_memory() {
        let dir = tempdir().unwrap();
        let db = Database::open(&dir.path().join("stream.sqlite3")).unwrap();
        let jsonl = dir.path().join("records.jsonl");
        fs::write(&jsonl, "{\"prompt\":\"hi\"}\n{\"answer\":\"there\"}\n").unwrap();
        let profile = RequiredFieldProfile {
            required_fields: vec!["prompt".into()],
        };
        let id = import_file_with_profile(&db, &jsonl, "unknown", "test", &profile).unwrap();
        let metadata: String = db
            .conn
            .query_row("SELECT metadata FROM datasets WHERE id=?1", [&id], |r| {
                r.get(0)
            })
            .unwrap();
        let metadata: serde_json::Value = serde_json::from_str(&metadata).unwrap();
        assert_eq!(metadata["line_count"], 2);
        assert_eq!(
            metadata["diagnostics"]["jsonl_validation"]["valid_lines"],
            2
        );
        assert_eq!(
            metadata["diagnostics"]["jsonl_validation"]["required_field_profile_failures"],
            1
        );
        assert!(metadata["diagnostics"]["operation"]["elapsed_ms"].is_number());

        let too_long = dir.path().join("too-long.txt");
        fs::write(&too_long, vec![b'x'; 8 * 1024 * 1024 + 1]).unwrap();
        let error = import_file(&db, &too_long, "unknown", "test")
            .unwrap_err()
            .to_string();
        assert!(error.contains("8 MiB import safety limit"));

        let large_csv = dir.path().join("large.csv");
        fs::write(&large_csv, vec![b'x'; 8 * 1024 * 1024 + 1]).unwrap();
        let error = import_file(&db, &large_csv, "unknown", "test")
            .unwrap_err()
            .to_string();
        assert!(error.contains("CSV file exceeds 8 MiB bounded-import safety limit"));
    }
    #[test]
    fn helper_jsonl_stream_bounds_and_malformed() {
        let rows = validate_jsonl(&b"{\"a\":1}\nnope\n123456789\n"[..], 8).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[0].valid);
        assert!(!rows[1].valid);
        assert!(rows[2].error.as_deref().unwrap().contains("limit"));
        assert!(validate_jsonl(&b""[..], 0).is_err());
    }
    #[test]
    fn helper_required_and_seeded_split() {
        let p = RequiredFieldProfile {
            required_fields: vec!["prompt".into(), "completion".into()],
        };
        assert!(
            validate_required_fields(&serde_json::json!({"prompt":1,"completion":2}), &p).is_ok()
        );
        assert!(validate_required_fields(&serde_json::json!({"prompt":1}), &p).is_err());
        assert!(validate_required_fields(&serde_json::json!([]), &p).is_err());
        assert_eq!(
            seeded_split_assignment("k", 7, 20).unwrap(),
            seeded_split_assignment("k", 7, 20).unwrap()
        );
        assert_eq!(seeded_split_assignment("k", 7, 0).unwrap(), "train");
        assert_eq!(seeded_split_assignment("k", 7, 100).unwrap(), "validation");
        assert!(seeded_split_assignment("k", 7, 101).is_err());
    }
    #[test]
    fn helper_dedup_preview_card() {
        assert_eq!(
            exact_duplicate_candidates(&b"same\nother\nsame\n"[..], 10).unwrap(),
            vec![(1, 3)]
        );
        assert!(exact_duplicate_candidates(&b"12345\n"[..], 4).is_err());
        assert_eq!(bounded_preview("éx", 1), "");
        assert_eq!(bounded_preview("éx", 2), "é");
        let c = DatasetCard {
            name: "toy".into(),
            description: "demo".into(),
            format: "jsonl".into(),
            record_count: 2,
            source: None,
            license: None,
            intended_use: None,
            limitations: vec![],
        };
        let encoded = export_dataset_card(&c).unwrap();
        assert_eq!(serde_json::from_str::<DatasetCard>(&encoded).unwrap(), c);
    }
    #[test]
    fn workspace_profiles_round_trip_persist_and_reject_invalid_values() {
        let profile = WorkspaceProfile {
            format_version: 1,
            theme: "high-contrast".into(),
            text_scale: 1.2,
            default_license: "CC0".into(),
            default_purpose: "education".into(),
            required_jsonl_fields: vec!["prompt".into(), "completion".into()],
            cache_port: 6381,
        };
        let encoded = encode_workspace_profile(&profile).unwrap();
        assert_eq!(decode_workspace_profile(&encoded).unwrap(), profile);
        let dir = tempdir().unwrap();
        let path = dir.path().join("workspace.json");
        save_workspace_profile(&profile, &path).unwrap();
        assert_eq!(load_workspace_profile(&path).unwrap(), profile);

        let mut invalid = profile.clone();
        invalid.text_scale = f32::NAN;
        assert!(encode_workspace_profile(&invalid).is_err());
        invalid = profile.clone();
        invalid.format_version = 2;
        assert!(encode_workspace_profile(&invalid).is_err());
        assert!(decode_workspace_profile("{}").is_err());
    }
}
