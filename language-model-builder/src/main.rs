mod app;
mod cache;
mod db;
mod services;
mod workbench;
use std::{fs, fs::File, path::PathBuf};
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

fn open_log_with_limit(path: &std::path::Path, max_bytes: u64) -> std::io::Result<File> {
    if fs::metadata(path).is_ok_and(|m| m.len() > max_bytes) {
        let rotated = path.with_extension("log.1");
        if rotated.exists() {
            fs::remove_file(&rotated)?;
        }
        fs::rename(path, &rotated)?;
    }
    fs::OpenOptions::new().create(true).append(true).open(path)
}
fn app_dir() -> std::io::Result<PathBuf> {
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = root.join("language-model-builder");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
fn main() -> eframe::Result<()> {
    let base = app_dir().map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    let log_path = base.join("builder.log");
    let log_file = open_log_with_limit(&log_path, MAX_LOG_BYTES).ok();
    let db_path = base.join("builder.sqlite3");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 820.0])
            .with_min_inner_size([820.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Language Model Builder",
        options,
        Box::new(move |_cc| {
            let logger = log_file;
            let database = db::Database::open(&db_path).map_err(|e| {
                Box::new(std::io::Error::other(format!(
                    "database initialization failed: {e:#}"
                ))) as Box<dyn std::error::Error + Send + Sync>
            })?;
            Ok(Box::new(app::BuilderApp::new(database, logger)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn rotates_oversized_log_and_opens_fresh_append_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("builder.log");
        fs::write(&path, b"old log").unwrap();
        let mut file = open_log_with_limit(&path, 4).unwrap();
        file.write_all(b"new").unwrap();
        assert_eq!(fs::read(path.with_extension("log.1")).unwrap(), b"old log");
        assert_eq!(fs::read(path).unwrap(), b"new");
    }
}
