//! Persistent data model: game library, play records, active sessions.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const LIBRARY_VERSION: u32 = 1;
pub const RECORDS_VERSION: u32 = 1;

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Stable, opaque id. Never derived from the array index.
pub fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let n = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("g{:012x}{:04x}", nanos & 0xffff_ffff_ffff, n & 0xffff)
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// One game entry. All paths are absolute paths chosen by the user.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub cover: String,
    pub banner: String,
    /// Game executable (the process that counts as "playing").
    pub exe: String,
    /// Arguments are stored as a real array, never a cmd string.
    pub args: Vec<String>,
    pub workdir: String,
    /// Optional separate launcher.
    pub launcher: String,
    pub launcher_args: Vec<String>,
    pub launcher_workdir: String,
    /// True when the launcher itself starts the game (only launch it once).
    pub launcher_runs_game: bool,
    /// Optional process rule: full exe path, or file name.
    pub match_rule: String,
    /// Optional external web page or local helper tool, opened only on demand.
    pub extra_tool: String,
    pub extra_tool_is_url: bool,
    pub added_unix: i64,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            cover: String::new(),
            banner: String::new(),
            exe: String::new(),
            args: Vec::new(),
            workdir: String::new(),
            launcher: String::new(),
            launcher_args: Vec::new(),
            launcher_workdir: String::new(),
            launcher_runs_game: false,
            match_rule: String::new(),
            extra_tool: String::new(),
            extra_tool_is_url: false,
            added_unix: unix_now(),
        }
    }
}

impl Game {
    pub fn display_name(&self) -> String {
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        for p in [&self.exe, &self.launcher] {
            if let Some(stem) = std::path::Path::new(p)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.trim().is_empty())
            {
                return stem.to_string();
            }
        }
        "未命名游戏".to_string()
    }

    pub fn has_launcher(&self) -> bool {
        !self.launcher.trim().is_empty()
    }

    pub fn has_extra_tool(&self) -> bool {
        !self.extra_tool.trim().is_empty()
    }

    /// Stable identity for session bookkeeping: the match rule when present,
    /// otherwise the configured game exe.
    pub fn track_hint(&self) -> String {
        let rule = self.match_rule.trim();
        if !rule.is_empty() {
            return rule.to_string();
        }
        self.exe.trim().to_string()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub version: u32,
    pub games: Vec<Game>,
    /// Last selected game id, restored on the next start.
    pub selected_id: Option<String>,
    /// Minimize the library while a game is running.
    pub minimize_on_play: bool,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            version: LIBRARY_VERSION,
            games: Vec::new(),
            selected_id: None,
            minimize_on_play: true,
        }
    }
}

impl Library {
    pub fn find(&self, id: &str) -> Option<&Game> {
        self.games.iter().find(|g| g.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Game> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.games.iter().position(|g| g.id == id)
    }

    /// Selection by id; falls back to the first entry when the id disappeared.
    pub fn selected(&self) -> Option<&Game> {
        self.selected_id
            .as_deref()
            .and_then(|id| self.find(id))
            .or_else(|| self.games.first())
    }

    pub fn selected_index(&self) -> usize {
        self.selected_id
            .as_deref()
            .and_then(|id| self.index_of(id))
            .unwrap_or(0)
    }

    pub fn select(&mut self, id: &str) {
        if self.find(id).is_some() {
            self.selected_id = Some(id.to_string());
        }
    }

    pub fn select_index(&mut self, index: usize) {
        if let Some(g) = self.games.get(index) {
            self.selected_id = Some(g.id.clone());
        }
    }

    pub fn add(&mut self, game: Game) {
        let mut game = game;
        if game.id.trim().is_empty() || self.find(&game.id).is_some() {
            game.id = new_id();
        }
        self.selected_id = Some(game.id.clone());
        self.games.push(game);
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let Some(idx) = self.index_of(id) else {
            return false;
        };
        self.games.remove(idx);
        if self.selected_id.as_deref() == Some(id) {
            self.selected_id = if self.games.is_empty() {
                None
            } else {
                Some(self.games[idx.min(self.games.len() - 1)].id.clone())
            };
        }
        true
    }

    /// Basic validation shared by save and launch. File existence is checked
    /// at launch time so entries can be saved before the disk is mounted.
    pub fn validate(&self, game: &Game) -> Vec<String> {
        let mut errors = Vec::new();
        if game.name.trim().is_empty() {
            errors.push("请填写游戏名称".to_string());
        }
        if game.exe.trim().is_empty() && game.launcher.trim().is_empty() {
            errors.push("请至少配置游戏程序或启动器".to_string());
        }
        if !game.workdir.trim().is_empty() && !std::path::Path::new(&game.workdir).is_dir() {
            errors.push(format!("工作目录不存在：{}", game.workdir));
        }
        if !game.launcher_workdir.trim().is_empty()
            && !std::path::Path::new(&game.launcher_workdir).is_dir()
        {
            errors.push(format!("启动器工作目录不存在：{}", game.launcher_workdir));
        }
        errors
    }
}

/// One confirmed play session for a game.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveSession {
    /// Local time when the real game process was confirmed running.
    pub started_unix: i64,
    /// Seconds already confirmed and persisted (checkpoint).
    pub confirmed_seconds: u64,
    /// Wall clock of the last checkpoint.
    pub checkpoint_unix: i64,
    /// When the launch action happened.
    pub launch_unix: i64,
    pub game_exe: String,
    pub mode: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameRecord {
    pub total_seconds: u64,
    pub last_played_unix: Option<i64>,
    /// At most one active session per game.
    pub active: Option<ActiveSession>,
}

impl GameRecord {
    pub fn display_total(&self) -> u64 {
        self.total_seconds + self.active.as_ref().map_or(0, |a| a.confirmed_seconds)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Records {
    pub version: u32,
    pub games: BTreeMap<String, GameRecord>,
}

impl Records {
    pub fn new() -> Self {
        Self {
            version: RECORDS_VERSION,
            games: BTreeMap::new(),
        }
    }

    pub fn get(&self, id: &str) -> GameRecord {
        self.games.get(id).cloned().unwrap_or_default()
    }

    pub fn total_seconds(&self, id: &str) -> u64 {
        self.games.get(id).map_or(0, |r| r.total_seconds)
    }

    pub fn last_played(&self, id: &str) -> Option<i64> {
        self.games.get(id).and_then(|r| r.last_played_unix)
    }

    pub fn active(&self, id: &str) -> Option<&ActiveSession> {
        self.games.get(id).and_then(|r| r.active.as_ref())
    }

    pub fn active_game(&self) -> Option<(String, ActiveSession)> {
        self.games
            .iter()
            .find_map(|(id, r)| r.active.as_ref().map(|a| (id.clone(), a.clone())))
    }

    /// Start a session, replacing (and committing) any stale one for the game.
    pub fn begin(&mut self, id: &str, session: ActiveSession) -> Option<ActiveSession> {
        let record = self.games.entry(id.to_string()).or_default();
        let previous = record.active.replace(session);
        if let Some(prev) = &previous {
            record.total_seconds += prev.confirmed_seconds;
            record.last_played_unix = Some(prev.started_unix);
        }
        previous
    }

    /// Persist confirmed seconds for an active session (crash checkpoint).
    pub fn checkpoint(&mut self, id: &str, confirmed: u64, now_unix: i64) -> bool {
        if let Some(record) = self.games.get_mut(id) {
            if let Some(active) = record.active.as_mut() {
                active.confirmed_seconds = active.confirmed_seconds.max(confirmed);
                active.checkpoint_unix = now_unix;
                return true;
            }
        }
        false
    }

    /// End the active session and roll its confirmed time into the total.
    /// Returns (session_seconds, new_total) when a session existed.
    pub fn end(&mut self, id: &str, confirmed: u64) -> Option<(u64, u64)> {
        let record = self.games.get_mut(id)?;
        let active = record.active.take()?;
        let session_seconds = active.confirmed_seconds.max(confirmed);
        record.total_seconds += session_seconds;
        record.last_played_unix = Some(active.started_unix);
        Some((session_seconds, record.total_seconds))
    }

    /// After a crash or forced exit, close any active session at its last
    /// checkpoint. Offline time is never added. Calling this twice is safe.
    pub fn recover_stale(&mut self) -> Vec<(String, u64)> {
        let mut recovered = Vec::new();
        for (id, record) in self.games.iter_mut() {
            if let Some(active) = record.active.take() {
                record.total_seconds += active.confirmed_seconds;
                record.last_played_unix = Some(active.started_unix);
                recovered.push((id.clone(), active.confirmed_seconds));
            }
        }
        recovered
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(start: i64, confirmed: u64) -> ActiveSession {
        ActiveSession {
            started_unix: start,
            confirmed_seconds: confirmed,
            checkpoint_unix: start + confirmed as i64,
            launch_unix: start,
            game_exe: r"C:\Games\Test\game.exe".to_string(),
            mode: "play".to_string(),
        }
    }

    #[test]
    fn ids_are_unique_and_stable() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
        let g = Game::default();
        let id = g.id.clone();
        let json = serde_json::to_string(&g).unwrap();
        let back: Game = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, id);
    }

    #[test]
    fn selection_survives_reorder_and_falls_back() {
        let mut lib = Library::default();
        let mut a = Game::default();
        a.name = "A".into();
        let mut b = Game::default();
        b.name = "B".into();
        lib.add(a.clone());
        lib.add(b.clone());
        lib.select(&a.id);
        assert_eq!(lib.selected().unwrap().name, "A");
        lib.games.reverse();
        assert_eq!(lib.selected().unwrap().name, "A");
        lib.remove(&a.id);
        assert_eq!(lib.selected().unwrap().name, "B");
    }

    #[test]
    fn two_sessions_accumulate() {
        let mut r = Records::new();
        r.begin("g1", session(1000, 0));
        r.checkpoint("g1", 120, 1120);
        assert_eq!(r.end("g1", 120), Some((120, 120)));
        r.begin("g1", session(2000, 0));
        r.checkpoint("g1", 90, 2090);
        assert_eq!(r.end("g1", 90), Some((90, 210)));
        assert_eq!(r.total_seconds("g1"), 210);
        assert_eq!(r.last_played("g1"), Some(2000));
        assert!(r.active("g1").is_none());
    }

    #[test]
    fn recovery_uses_only_confirmed_time() {
        let mut r = Records::new();
        r.begin("g1", session(1000, 0));
        r.checkpoint("g1", 300, 1300);
        // Simulate a crash: no end() call. Recovery happens much later.
        let recovered = r.recover_stale();
        assert_eq!(recovered, vec![("g1".to_string(), 300)]);
        assert_eq!(r.total_seconds("g1"), 300);
        assert!(r.active("g1").is_none());
        // Second recovery must not add anything again.
        assert!(r.recover_stale().is_empty());
        assert_eq!(r.total_seconds("g1"), 300);
    }

    #[test]
    fn begin_replaces_previous_session_without_losing_time() {
        let mut r = Records::new();
        r.begin("g1", session(1000, 0));
        r.checkpoint("g1", 60, 1060);
        r.begin("g1", session(5000, 0));
        assert_eq!(r.total_seconds("g1"), 60);
        assert_eq!(r.active("g1").unwrap().started_unix, 5000);
    }

    #[test]
    fn checkpoint_never_moves_backwards() {
        let mut r = Records::new();
        r.begin("g1", session(1000, 0));
        r.checkpoint("g1", 100, 1100);
        r.checkpoint("g1", 40, 1040);
        assert_eq!(r.active("g1").unwrap().confirmed_seconds, 100);
    }

    #[test]
    fn default_library_minimizes_on_play() {
        assert!(Library::default().minimize_on_play);
    }
}