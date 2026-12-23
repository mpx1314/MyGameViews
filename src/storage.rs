//! On-disk layout. Configuration, play records and cover cache live in
//! separate folders so they can be backed up or cleared independently.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// `%LOCALAPPDATA%\MyGameViews` by default. Override with
    /// `MYGAMEVIEWS_DATA` (useful for tests and portable setups).
    pub fn resolve() -> Self {
        if let Some(dir) = std::env::var_os("MYGAMEVIEWS_DATA") {
            if !dir.is_empty() {
                return Self {
                    root: PathBuf::from(dir),
                };
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            if !local.is_empty() {
                return Self {
                    root: PathBuf::from(local).join("MyGameViews"),
                };
            }
        }
        let base = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            root: base.join("MyGameViewsData"),
        }
    }

    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn config_dir(&self) -> PathBuf {
        self.root.join("config")
    }

    pub fn records_dir(&self) -> PathBuf {
        self.root.join("records")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn cover_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("covers")
    }

    pub fn library_file(&self) -> PathBuf {
        self.config_dir().join("library.json")
    }

    pub fn records_file(&self) -> PathBuf {
        self.records_dir().join("records.json")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.config_dir())?;
        fs::create_dir_all(self.records_dir())?;
        fs::create_dir_all(self.cover_cache_dir())?;
        Ok(())
    }
}

/// Load JSON. Missing files are normal (defaults, no warning). Unreadable or
/// corrupt files are moved aside and reported to the caller instead of
/// crashing the app.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<String>) {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<T>(&bytes) {
            Ok(value) => (value, None),
            Err(err) => {
                let backup = corrupt_backup_path(path);
                let _ = fs::rename(path, &backup);
                (
                    T::default(),
                    Some(format!(
                        "{} 内容损坏，已备份为 {}（{err}）",
                        path.display(),
                        backup.display()
                    )),
                )
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (T::default(), None),
        Err(err) => (
            T::default(),
            Some(format!("无法读取 {}：{err}", path.display())),
        ),
    }
}

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let stamp = crate::model::unix_now();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "data.json".to_string());
    path.with_file_name(format!("{name}.corrupt-{stamp}"))
}

/// Write JSON atomically: temp file, fsync, then rename over the target.
/// A crash mid-write can never leave a half-written records file.
pub fn save_json_atomic<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&json)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Some Windows configurations refuse to replace on rename.
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path).map_err(|_| first)
        }
    }
}

/// Cache file name for a source image, keyed by path + size + mtime.
pub fn cover_cache_key(source: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.to_string_lossy().to_lowercase().hash(&mut hasher);
    if let Ok(meta) = fs::metadata(source) {
        meta.len().hash(&mut hasher);
        if let Ok(modified) = meta.modified() {
            if let Ok(d) = modified.duration_since(std::time::UNIX_EPOCH) {
                d.as_nanos().hash(&mut hasher);
            }
        }
    }
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Game, Library};

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mygameviews-test-{tag}-{}-{}",
            std::process::id(),
            crate::model::unix_now()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn library_round_trip_keeps_ids_and_selection() {
        let root = temp_root("lib");
        let paths = Paths::with_root(&root);
        paths.ensure_dirs().unwrap();
        let mut lib = Library::default();
        let mut game = Game::default();
        game.name = "中文游戏".into();
        game.cover = r"C:\covers\封面 1.png".into();
        game.args = vec!["--lang".into(), "zh-CN".into()];
        lib.add(game.clone());
        lib.select(&game.id);
        save_json_atomic(&paths.library_file(), &lib).unwrap();
        let (loaded, warning): (Library, _) = load_json(&paths.library_file());
        assert!(warning.is_none());
        assert_eq!(loaded.games.len(), 1);
        assert_eq!(loaded.games[0].id, game.id);
        assert_eq!(loaded.games[0].cover, game.cover);
        assert_eq!(loaded.selected_id, Some(game.id.clone()));
        assert_eq!(loaded.games[0].args, game.args);
        assert!(paths.records_dir().is_dir());
        assert!(paths.cover_cache_dir().is_dir());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_file_is_silent_default() {
        let root = temp_root("missing");
        let paths = Paths::with_root(&root);
        let (lib, warning): (Library, _) = load_json(&paths.library_file());
        assert!(warning.is_none());
        assert!(lib.games.is_empty());
    }

    #[test]
    fn corrupt_file_is_backed_up_not_fatal() {
        let root = temp_root("corrupt");
        let paths = Paths::with_root(&root);
        paths.ensure_dirs().unwrap();
        fs::write(paths.library_file(), b"{ not json").unwrap();
        let (lib, warning): (Library, _) = load_json(&paths.library_file());
        assert!(lib.games.is_empty());
        assert!(warning.unwrap().contains("损坏"));
        assert!(!paths.library_file().exists());
        let backups: Vec<_> = fs::read_dir(paths.config_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert_eq!(backups.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn atomic_write_leaves_no_temp_file() {
        let root = temp_root("atomic");
        let paths = Paths::with_root(&root);
        let lib = Library::default();
        save_json_atomic(&paths.library_file(), &lib).unwrap();
        let entries: Vec<String> = fs::read_dir(paths.config_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["library.json".to_string()]);
        let _ = fs::remove_dir_all(&root);
    }
}