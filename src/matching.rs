//! Rules for finding the real game process.

use crate::model::Game;
use crate::procs::ProcessInfo;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matcher {
    /// Normalized full path, when the rule contains a directory separator.
    full_path: Option<String>,
    /// Normalized file name without `.exe`.
    file_name: Option<String>,
}

fn normalize_path(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_lowercase()
}

fn normalize_name(name: &str) -> String {
    let name = name.trim().trim_matches('"').to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

fn file_name_of(path: &str) -> Option<String> {
    let normalized = normalize_path(path);
    normalized
        .rsplit('\\')
        .next()
        .filter(|s| !s.is_empty())
        .map(normalize_name)
}

impl Matcher {
    /// Parse a user supplied rule: a full exe path or just a file name.
    pub fn parse(rule: &str) -> Option<Self> {
        let rule = rule.trim().trim_matches('"');
        if rule.is_empty() {
            return None;
        }
        if rule.contains('\\') || rule.contains('/') {
            Some(Self {
                full_path: Some(normalize_path(rule)),
                file_name: file_name_of(rule),
            })
        } else {
            Some(Self {
                full_path: None,
                file_name: Some(normalize_name(rule)),
            })
        }
    }

    /// Prefer the explicit rule, fall back to the configured game exe.
    pub fn from_game(game: &Game) -> Option<Self> {
        let hint = game.track_hint();
        Self::parse(&hint)
    }

    pub fn describe(&self) -> String {
        match (&self.full_path, &self.file_name) {
            (Some(full), _) => full.clone(),
            (None, Some(name)) => name.clone(),
            _ => "未配置".to_string(),
        }
    }

    pub fn matches(&self, process: &ProcessInfo) -> bool {
        if let (Some(full), Some(path)) = (&self.full_path, &process.exe_path) {
            return normalize_path(path) == *full;
        }
        if let Some(name) = &self.file_name {
            // A full-path rule must not silently match another install by name
            // when the real path is known.
            if self.full_path.is_some() && process.exe_path.is_some() {
                return false;
            }
            return normalize_name(&process.name) == *name;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, path: &str, created: f64) -> ProcessInfo {
        let name = path
            .rsplit('\\')
            .next()
            .unwrap_or(path)
            .to_string();
        ProcessInfo {
            pid,
            exe_path: Some(path.to_string()),
            name,
            created_unix: Some(created),
        }
    }

    #[test]
    fn full_path_is_case_insensitive_and_preferred() {
        let m = Matcher::parse(r"C:\Games\My Game\game.exe").unwrap();
        assert!(m.matches(&proc(1, r"c:\games\my game\GAME.EXE", 100.0)));
        assert!(!m.matches(&proc(2, r"D:\Other\game.exe", 100.0)));
    }

    #[test]
    fn name_rule_matches_any_install() {
        let m = Matcher::parse("game.exe").unwrap();
        assert!(m.matches(&proc(1, r"C:\A\game.exe", 1.0)));
        assert!(m.matches(&proc(2, r"D:\B\Game.EXE", 1.0)));
        assert!(!m.matches(&proc(3, r"C:\A\other.exe", 1.0)));
    }

    #[test]
    fn full_path_rule_does_not_fall_back_when_path_is_known() {
        let m = Matcher::parse(r"C:\A\game.exe").unwrap();
        let mut p = proc(1, r"D:\B\game.exe", 1.0);
        assert!(!m.matches(&p));
        // Access denied: path unknown, name fallback is acceptable.
        p.exe_path = None;
        assert!(m.matches(&p));
    }

    #[test]
    fn empty_rule_has_no_matcher() {
        assert!(Matcher::parse("   ").is_none());
    }

    #[test]
    fn game_without_rule_uses_exe() {
        let mut g = Game::default();
        g.exe = r"C:\Games\A\a.exe".into();
        let m = Matcher::from_game(&g).unwrap();
        assert_eq!(m.describe(), r"c:\games\a\a.exe");
        g.match_rule = "custom.exe".into();
        let m = Matcher::from_game(&g).unwrap();
        assert_eq!(m.describe(), "custom");
    }
}