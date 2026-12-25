//! Persistence layer for local projects and metadata. No remote database is required.
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

/// Display tuple for an audit entry: timestamp, actor, action, target and outcome.
pub type AuditRow = (String, String, String, String, String);
/// Dataset list tuple: id, name, source path, format, line count and status.
pub type DatasetRow = (String, String, String, String, i64, String);
/// Run list tuple: id, name, stage, status, progress and status message.
pub type RunRow = (String, String, String, String, f64, String);
/// Model registry tuple: id, name, stage, artifact path and model card JSON.
pub type ModelRow = (String, String, String, String, String);
/// Evaluation row: ID, creation time, model ID, prompt, response, and score.
pub type EvaluationRow = (String, String, String, String, String, f64);

pub struct Database {
    pub conn: Connection,
}
impl Database {
    /// Opens or creates the local database, applies idempotent schema, and configures safe defaults.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("opening database {}", path.display()))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(SCHEMA)
            .context("initializing local database schema")?;
        Ok(Self { conn })
    }
    /// Writes an audit event with timestamp, actor, operation, target and outcome.
    pub fn audit(
        &self,
        actor: &str,
        action: &str,
        target: &str,
        outcome: &str,
        detail: &str,
    ) -> Result<()> {
        self.conn.execute("INSERT INTO audit_events(created_at,actor,action,target,outcome,detail) VALUES(datetime('now'),?1,?2,?3,?4,?5)", params![actor,action,target,outcome,detail])?;
        Ok(())
    }
    /// Returns newest audit records as display-ready tuples.
    pub fn audit_rows(&self, limit: i64) -> Result<Vec<AuditRow>> {
        let mut s=self.conn.prepare("SELECT created_at,actor,action,target,outcome FROM audit_events ORDER BY id DESC LIMIT ?1")?;
        let rows = s.query_map([limit], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    /// Returns compact dataset catalog rows, including status and source digest.
    pub fn datasets(&self) -> Result<Vec<DatasetRow>> {
        let mut s = self.conn.prepare(
            "SELECT id,name,source,format,records,status FROM datasets ORDER BY created_at DESC",
        )?;
        let rows = s.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    /// Returns training runs with stage, status, progress and last message.
    pub fn runs(&self) -> Result<Vec<RunRow>> {
        let mut s = self.conn.prepare(
            "SELECT id,name,stage,status,progress,message FROM runs ORDER BY created_at DESC",
        )?;
        let rows = s.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    /// Returns model registry rows.
    pub fn models(&self) -> Result<Vec<ModelRow>> {
        let mut s = self
            .conn
            .prepare("SELECT id,name,stage,path,card FROM models ORDER BY created_at DESC")?;
        let rows = s.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    /// Returns newest evaluation transcripts for the local history view.
    pub fn evaluations(&self, limit: i64) -> Result<Vec<EvaluationRow>> {
        let mut statement = self.conn.prepare(
            "SELECT id,created_at,COALESCE(model_id,''),prompt,response,score FROM evaluations ORDER BY created_at DESC,id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit.clamp(1, 500)], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    /// Deletes one saved evaluation transcript and records an audit event.
    pub fn delete_evaluation(&self, id: &str) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM evaluations WHERE id=?1", [id])?
            == 0
        {
            anyhow::bail!("evaluation record not found")
        }
        self.audit(
            "local-user",
            "evaluation.delete",
            id,
            "success",
            "evaluation record deleted; prompt omitted",
        )
    }
    /// Reads a locally stored preference or workspace setting.
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    /// Stores a local preference with an upsert; values remain inside this SQLite workspace.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
    /// Loads local review notes and status for a run, if a review record exists.
    pub fn run_review(&self, run_id: &str) -> Result<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT notes,review_status FROM run_reviews WHERE run_id=?1",
                [run_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }
    /// Saves review state; notes are bounded and status is constrained to known values.
    pub fn save_run_review(&self, run_id: &str, notes: &str, status: &str) -> Result<()> {
        if notes.len() > 16 * 1024 {
            anyhow::bail!("run review notes exceed 16 KiB")
        }
        if !["pending", "approved", "changes-requested"].contains(&status) {
            anyhow::bail!("unsupported run review status")
        }
        self.conn.execute(
            "INSERT INTO run_reviews(run_id,notes,review_status,updated_at) VALUES(?1,?2,?3,datetime('now')) ON CONFLICT(run_id) DO UPDATE SET notes=excluded.notes,review_status=excluded.review_status,updated_at=excluded.updated_at",
            params![run_id, notes, status],
        )?;
        self.audit(
            "local-user",
            "run.review",
            run_id,
            status,
            "run review state updated",
        )?;
        Ok(())
    }
    /// Counts rows in a fixed allow-list of tables for the dashboard.
    pub fn count(&self, table: &str) -> Result<i64> {
        let sql = match table {
            "datasets" => "SELECT count(*) FROM datasets",
            "runs" => "SELECT count(*) FROM runs",
            "models" => "SELECT count(*) FROM models",
            "audit_events" => "SELECT count(*) FROM audit_events",
            _ => anyhow::bail!("unsupported count table"),
        };
        Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
    }
}
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS datasets(id TEXT PRIMARY KEY,name TEXT NOT NULL,source TEXT NOT NULL,path TEXT NOT NULL,format TEXT NOT NULL,records INTEGER NOT NULL DEFAULT 0,bytes INTEGER NOT NULL DEFAULT 0,sha256 TEXT NOT NULL,license TEXT NOT NULL DEFAULT 'unknown',purpose TEXT NOT NULL DEFAULT 'education',retention TEXT NOT NULL DEFAULT 'review',sensitivity TEXT NOT NULL DEFAULT 'unclassified',status TEXT NOT NULL DEFAULT 'ready',created_at TEXT NOT NULL,metadata TEXT NOT NULL DEFAULT '{}');
CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY,name TEXT NOT NULL,stage TEXT NOT NULL,status TEXT NOT NULL,progress REAL NOT NULL DEFAULT 0,message TEXT NOT NULL DEFAULT '',dataset_id TEXT,config TEXT NOT NULL DEFAULT '{}',created_at TEXT NOT NULL,FOREIGN KEY(dataset_id) REFERENCES datasets(id) ON DELETE SET NULL);
CREATE TABLE IF NOT EXISTS models(id TEXT PRIMARY KEY,name TEXT NOT NULL,stage TEXT NOT NULL,path TEXT NOT NULL,card TEXT NOT NULL,run_id TEXT,dataset_id TEXT,created_at TEXT NOT NULL,sha256 TEXT NOT NULL DEFAULT '',FOREIGN KEY(run_id) REFERENCES runs(id) ON DELETE SET NULL,FOREIGN KEY(dataset_id) REFERENCES datasets(id) ON DELETE SET NULL);
CREATE TABLE IF NOT EXISTS evaluations(id TEXT PRIMARY KEY,model_id TEXT,prompt TEXT NOT NULL,response TEXT NOT NULL,score REAL NOT NULL DEFAULT 0,created_at TEXT NOT NULL,FOREIGN KEY(model_id) REFERENCES models(id) ON DELETE SET NULL);
CREATE TABLE IF NOT EXISTS audit_events(id INTEGER PRIMARY KEY AUTOINCREMENT,created_at TEXT NOT NULL,actor TEXT NOT NULL,action TEXT NOT NULL,target TEXT NOT NULL,outcome TEXT NOT NULL,detail TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS roles(user_name TEXT PRIMARY KEY,role TEXT NOT NULL,scope TEXT NOT NULL DEFAULT 'local');
CREATE TABLE IF NOT EXISTS run_reviews(run_id TEXT PRIMARY KEY,notes TEXT NOT NULL DEFAULT '',review_status TEXT NOT NULL CHECK(review_status IN ('pending','approved','changes-requested')),updated_at TEXT NOT NULL,FOREIGN KEY(run_id) REFERENCES runs(id) ON DELETE CASCADE);
CREATE TABLE IF NOT EXISTS lineage(id INTEGER PRIMARY KEY AUTOINCREMENT,entity_type TEXT NOT NULL,entity_id TEXT NOT NULL,activity TEXT NOT NULL,parent_type TEXT,parent_id TEXT,created_at TEXT NOT NULL);
CREATE VIEW IF NOT EXISTS v_dataset_catalog AS SELECT id,name,source,format,records,bytes,license,purpose,retention,sensitivity,status,sha256,created_at FROM datasets;
CREATE VIEW IF NOT EXISTS v_run_summary AS SELECT stage,status,count(*) AS run_count,avg(progress) AS avg_progress FROM runs GROUP BY stage,status;
INSERT OR IGNORE INTO settings(key,value) VALUES('mode','single_user_local'),('network_opt_in','false'),('telemetry','false'),('retention_days','0');
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn local_preferences_round_trip_and_persist() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("prefs.sqlite3");
        {
            let db = Database::open(&path).unwrap();
            assert_eq!(db.setting("ui.theme").unwrap(), None);
            db.set_setting("ui.theme", "high-contrast").unwrap();
            db.set_setting("ui.scale", "1.1").unwrap();
            db.set_setting("ui.theme", "light").unwrap();
            assert_eq!(db.setting("ui.theme").unwrap().as_deref(), Some("light"));
        }
        let reopened = Database::open(&path).unwrap();
        assert_eq!(
            reopened.setting("ui.theme").unwrap().as_deref(),
            Some("light")
        );
        assert_eq!(
            reopened.setting("ui.scale").unwrap().as_deref(),
            Some("1.1")
        );
    }
    #[test]
    fn run_review_is_bounded_validated_and_audited() {
        let dir = tempdir().unwrap();
        let db = Database::open(&dir.path().join("review.sqlite3")).unwrap();
        db.conn.execute(
            "INSERT INTO runs(id,name,stage,status,progress,created_at) VALUES('r1','demo','test','completed',1.0,datetime('now'))",
            [],
        ).unwrap();
        assert_eq!(db.run_review("r1").unwrap(), None);
        db.save_run_review("r1", "Reviewed locally", "approved")
            .unwrap();
        assert_eq!(
            db.run_review("r1").unwrap(),
            Some(("Reviewed locally".into(), "approved".into()))
        );
        assert!(db.save_run_review("r1", "x", "unknown").is_err());
        assert!(
            db.save_run_review("r1", &"x".repeat(16 * 1024 + 1), "pending")
                .is_err()
        );
        assert_eq!(db.audit_rows(10).unwrap().len(), 1);
    }
}
