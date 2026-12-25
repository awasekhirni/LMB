//! Versioned local repositories for deterministic skills, knowledge cards, prompts, and KPIs.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_COLLECTION_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub match_terms: Vec<String>,
    pub steps: Vec<String>,
    pub enabled: bool,
    pub priority: i32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KnowledgeEntry {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub content: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PromptTemplate {
    pub id: String,
    pub name: String,
    pub body: String,
    pub version: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Collection<T> {
    pub format: String,
    pub format_version: u32,
    pub entries: Vec<T>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KpiSummary {
    pub dataset_count: i64,
    pub completed_runs: i64,
    pub failed_runs: i64,
    pub model_count: i64,
    pub evaluation_count: i64,
    pub observed_training_ms: u128,
    pub observed_chars_per_second: Option<f64>,
    pub estimated_cost: Option<f64>,
    pub cost_assumption: Option<String>,
}

pub fn empty<T>(kind: &str) -> Collection<T> {
    Collection {
        format: format!("lmb-{kind}"),
        format_version: 1,
        entries: vec![],
    }
}
pub fn decode<T: for<'de> Deserialize<'de>>(json: &str, kind: &str) -> Result<Collection<T>> {
    if json.len() > MAX_COLLECTION_BYTES {
        bail!("JSON collection exceeds 2 MiB")
    }
    let value: Collection<T> = serde_json::from_str(json).context("parsing JSON collection")?;
    if value.format != format!("lmb-{kind}") || value.format_version != 1 {
        bail!("unsupported {kind} collection format or version")
    }
    Ok(value)
}
pub fn encode<T: Serialize>(collection: &Collection<T>) -> Result<String> {
    let json = serde_json::to_string_pretty(collection)?;
    if json.len() > MAX_COLLECTION_BYTES {
        bail!("JSON collection exceeds 2 MiB")
    }
    Ok(json)
}
pub fn validate_skill(s: &Skill) -> Result<()> {
    if s.id.trim().is_empty() || s.name.trim().is_empty() {
        bail!("skill id and name are required")
    }
    if s.id.len() > 128
        || s.name.len() > 256
        || s.match_terms.is_empty()
        || s.match_terms.len() > 32
        || s.steps.is_empty()
        || s.steps.len() > 32
    {
        bail!("skill fields exceed supported bounds")
    }
    if s.match_terms
        .iter()
        .any(|x| x.trim().is_empty() || x.len() > 128)
        || s.steps
            .iter()
            .any(|x| x.trim().is_empty() || x.len() > 1024)
    {
        bail!("skill terms and steps must be non-empty and bounded")
    }
    Ok(())
}
pub fn select_skills<'a>(skills: &'a [Skill], input: &str) -> Vec<&'a Skill> {
    let normalized = input.to_lowercase();
    let mut found: Vec<_> = skills
        .iter()
        .filter(|s| {
            s.enabled
                && !s.match_terms.is_empty()
                && s.match_terms
                    .iter()
                    .all(|term| normalized.contains(&term.to_lowercase()))
        })
        .collect();
    found.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
    found
}
pub fn validate_knowledge(e: &KnowledgeEntry) -> Result<()> {
    if e.id.trim().is_empty() || e.title.trim().is_empty() || e.content.trim().is_empty() {
        bail!("knowledge id, title, and content are required")
    }
    if e.id.len() > 128 || e.title.len() > 256 || e.content.len() > 32_768 || e.tags.len() > 32 {
        bail!("knowledge entry exceeds supported bounds")
    }
    Ok(())
}
/// Supports native `lmb-knowledge` collections and the bundled curriculum JSON (`cards` array).
pub fn import_knowledge(json: &str) -> Result<Collection<KnowledgeEntry>> {
    if json.len() > MAX_COLLECTION_BYTES {
        bail!("knowledge JSON exceeds 2 MiB")
    }
    if let Ok(c) = decode::<KnowledgeEntry>(json, "knowledge") {
        for e in &c.entries {
            validate_knowledge(e)?;
        }
        return Ok(c);
    }
    let root: serde_json::Value =
        serde_json::from_str(json).context("parsing knowledge-base JSON")?;
    let cards = root
        .get("cards")
        .and_then(|v| v.as_array())
        .context("expected native lmb-knowledge collection or bundled JSON cards array")?;
    let mut out = empty("knowledge");
    for (i, card) in cards.iter().enumerate() {
        let title = card
            .get("title")
            .and_then(|v| v.as_str())
            .context("knowledge card has no title")?;
        let content = card
            .get("content")
            .and_then(|v| v.as_str())
            .or_else(|| card.get("summary").and_then(|v| v.as_str()))
            .context("knowledge card has no content or summary")?;
        let id = card
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("imported-{}", i + 1));
        let mut tags = Vec::new();
        if let Some(category) = card.get("category").and_then(|v| v.as_str()) {
            tags.push(category.to_owned());
        }
        let entry = KnowledgeEntry {
            id,
            title: title.to_owned(),
            tags,
            content: content.to_owned(),
        };
        validate_knowledge(&entry)?;
        out.entries.push(entry);
    }
    Ok(out)
}
pub fn render_prompt(t: &PromptTemplate, values: &BTreeMap<String, String>) -> Result<String> {
    if t.id.trim().is_empty() || t.name.trim().is_empty() || t.version == 0 || t.body.len() > 32_768
    {
        bail!("invalid or oversized prompt template")
    }
    let mut out = String::new();
    let mut rest = t.body.as_str();
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find("}}").context("unclosed prompt variable")?;
        let key = after[..end].trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("invalid prompt variable name")
        }
        out.push_str(
            values
                .get(key)
                .with_context(|| format!("missing prompt variable: {key}"))?,
        );
        rest = &after[end + 2..];
    }
    if rest.contains("}}") {
        bail!("closing prompt variable delimiter without opener")
    }
    out.push_str(rest);
    Ok(out)
}
pub fn kpis(db: &crate::db::Database, rate: Option<f64>) -> Result<KpiSummary> {
    if rate.is_some_and(|x| !x.is_finite() || x < 0.0) {
        bail!("cost rate must be finite and non-negative")
    }
    let dataset_count = db.count("datasets")?;
    let model_count = db.count("models")?;
    let evaluation_count: i64 = db
        .conn
        .query_row("SELECT count(*) FROM evaluations", [], |r| r.get(0))?;
    let completed_runs: i64 = db.conn.query_row(
        "SELECT count(*) FROM runs WHERE status='completed'",
        [],
        |r| r.get(0),
    )?;
    let failed_runs: i64 =
        db.conn
            .query_row("SELECT count(*) FROM runs WHERE status='failed'", [], |r| {
                r.get(0)
            })?;
    let mut stmt = db
        .conn
        .prepare("SELECT config FROM runs WHERE status='completed'")?;
    let configs = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let (mut ms, mut chars) = (0u128, 0u64);
    for config in configs.flatten() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&config) {
            ms += v
                .pointer("/operation/elapsed_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(0) as u128;
            chars += v
                .pointer("/operation/processed_characters")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
        }
    }
    let seconds = ms as f64 / 1000.0;
    Ok(KpiSummary{dataset_count,completed_runs,failed_runs,model_count,evaluation_count,observed_training_ms:ms,observed_chars_per_second:if seconds>0.0&&chars>0{Some(chars as f64/seconds)}else{None},estimated_cost:rate.map(|r|seconds/3600.0*r),cost_assumption:rate.map(|r|format!("user-entered local compute price {r:.4} currency units/hour × observed training wall time; excludes idle, hardware, energy, and other costs"))})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deterministic_selection() {
        let s = vec![
            Skill {
                id: "z".into(),
                name: "z".into(),
                match_terms: vec!["summarize".into()],
                steps: vec!["step".into()],
                enabled: true,
                priority: 2,
            },
            Skill {
                id: "a".into(),
                name: "a".into(),
                match_terms: vec!["summarize".into()],
                steps: vec!["step".into()],
                enabled: true,
                priority: 2,
            },
            Skill {
                id: "all".into(),
                name: "all".into(),
                match_terms: vec!["summarize".into(), "short".into()],
                steps: vec!["step".into()],
                enabled: true,
                priority: 3,
            },
        ];
        let ids: Vec<_> = select_skills(&s, "SUMMARIZE this short")
            .iter()
            .map(|x| x.id.as_str())
            .collect();
        assert_eq!(ids, vec!["all", "a", "z"]);
        assert_eq!(select_skills(&s, "summarize only").len(), 2)
    }
    #[test]
    fn collection_json_is_versioned_bounded() {
        let mut c = empty::<Skill>("skills");
        c.entries.push(Skill {
            id: "s".into(),
            name: "S".into(),
            match_terms: vec!["go".into()],
            steps: vec!["show".into()],
            enabled: true,
            priority: 0,
        });
        let j = encode(&c).unwrap();
        assert_eq!(decode::<Skill>(&j, "skills").unwrap(), c);
        assert!(
            decode::<Skill>(
                r#"{"format":"lmb-skills","format_version":2,"entries":[]}"#,
                "skills"
            )
            .is_err()
        );
        assert!(decode::<Skill>(&" ".repeat(MAX_COLLECTION_BYTES + 1), "skills").is_err())
    }
    #[test]
    fn imports_legacy_bundled_cards() {
        let j = r#"{"cards":[{"id":"c1","title":"One","summary":"Summary","category":"basics"}]}"#;
        let c = import_knowledge(j).unwrap();
        assert_eq!(c.entries[0].content, "Summary");
        assert_eq!(c.entries[0].tags, vec!["basics"]);
        assert!(import_knowledge("[]").is_err())
    }
    #[test]
    fn prompt_render_validation() {
        let t = PromptTemplate {
            id: "p".into(),
            name: "G".into(),
            body: "Hello {{name}}".into(),
            version: 1,
        };
        let mut v = BTreeMap::new();
        v.insert("name".into(), "Ada {{x}}".into());
        assert_eq!(render_prompt(&t, &v).unwrap(), "Hello Ada {{x}}");
        assert!(render_prompt(&t, &BTreeMap::new()).is_err())
    }
    #[test]
    fn kpi_cost_assumptions() {
        let d = tempfile::tempdir().unwrap();
        let db = crate::db::Database::open(&d.path().join("k.sqlite")).unwrap();
        db.conn.execute("INSERT INTO runs(id,name,stage,status,progress,config,created_at) VALUES('r','demo','train','completed',1.0,'{\"operation\":{\"elapsed_ms\":3600000,\"processed_characters\":7200}}',datetime('now'))",[]).unwrap();
        let k = kpis(&db, Some(2.0)).unwrap();
        assert_eq!(k.completed_runs, 1);
        assert_eq!(k.observed_chars_per_second, Some(2.0));
        assert_eq!(k.estimated_cost, Some(2.0));
        assert!(kpis(&db, Some(f64::NAN)).is_err())
    }
}
