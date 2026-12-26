//! Launch planning and process spawning.
//!
//! Programs are started with `Command` (path + argument array + working dir),
//! never through a shell string.

use crate::matching::Matcher;
use crate::model::Game;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    /// Play the game itself.
    Play,
    /// Open the separate launcher only (never counted as play time).
    Launcher,
    /// Game + launcher, or the launcher alone when it starts the game.
    Both,
}

impl LaunchMode {
    pub fn label(self) -> &'static str {
        match self {
            LaunchMode::Play => "游玩",
            LaunchMode::Launcher => "启动器",
            LaunchMode::Both => "同时启动",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            LaunchMode::Play => "play",
            LaunchMode::Launcher => "launcher",
            LaunchMode::Both => "both",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchStep {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub workdir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackTarget {
    /// Nothing to time (launcher only, external link).
    None,
    /// Track the process we spawned directly.
    Direct,
    /// Wait until a process matches this rule.
    Watch(Matcher),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub steps: Vec<LaunchStep>,
    pub track: TrackTarget,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LaunchError {
    pub message: String,
}

impl LaunchError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for LaunchError {}

fn make_step(program: &str, args: &[String], workdir: &str) -> Result<LaunchStep, LaunchError> {
    let program = program.trim().trim_matches('"');
    if program.is_empty() {
        return Err(LaunchError::new("程序路径为空"));
    }
    let path = PathBuf::from(program);
    if !path.is_file() {
        return Err(LaunchError::new(format!("找不到程序文件：{program}")));
    }
    let workdir = workdir.trim().trim_matches('"');
    let workdir = if workdir.is_empty() {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
    } else {
        let dir = PathBuf::from(workdir);
        if !dir.is_dir() {
            return Err(LaunchError::new(format!("工作目录不存在：{workdir}")));
        }
        Some(dir)
    };
    Ok(LaunchStep {
        program: path,
        args: args.to_vec(),
        workdir,
    })
}

fn same_program(a: &Path, b: &Path) -> bool {
    let ca = a.canonicalize().unwrap_or_else(|_| a.to_path_buf());
    let cb = b.canonicalize().unwrap_or_else(|_| b.to_path_buf());
    ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
}

fn normalized_program(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_lowercase()
}

/// When the match rule names a different full exe path than the program we
/// start (for example a loader such as `steamclient_loader.exe` that starts
/// the real game), wait for that process instead of timing the loader.
fn watch_for_other_exe(game: &Game, program: &Path) -> Option<Matcher> {
    let rule = game.match_rule.trim().trim_matches('"');
    if !(rule.contains('\\') || rule.contains('/')) {
        return None;
    }
    if normalized_program(rule) == normalized_program(&program.to_string_lossy()) {
        return None;
    }
    Matcher::parse(rule)
}

/// Build the exact list of programs to start for a mode, plus what to track.
pub fn plan(game: &Game, mode: LaunchMode) -> Result<LaunchPlan, LaunchError> {
    let mut notes = Vec::new();
    match mode {
        LaunchMode::Play => {
            if game.exe.trim().is_empty() {
                return Err(LaunchError::new(
                    "未配置游戏启动程序。请打开「配置」选择游戏 exe。",
                ));
            }
            let step = make_step(&game.exe, &game.args, &game.workdir)?;
            let track = match watch_for_other_exe(game, &step.program) {
                Some(m) => TrackTarget::Watch(m),
                None => TrackTarget::Direct,
            };
            Ok(LaunchPlan {
                steps: vec![step],
                track,
                notes,
            })
        }
        LaunchMode::Launcher => {
            if !game.has_launcher() {
                return Err(LaunchError::new("未配置独立启动器。"));
            }
            let step = make_step(&game.launcher, &game.launcher_args, &game.launcher_workdir)?;
            Ok(LaunchPlan {
                steps: vec![step],
                track: TrackTarget::None,
                notes,
            })
        }
        LaunchMode::Both => {
            if !game.has_launcher() {
                notes.push("未配置独立启动器，只启动游戏".to_string());
                let mut plan = plan(game, LaunchMode::Play)?;
                plan.notes = notes;
                return Ok(plan);
            }
            if game.launcher_runs_game {
                // The launcher is the entry point and starts the game itself:
                // start it exactly once and never start the game exe again.
                let step = make_step(&game.launcher, &game.launcher_args, &game.launcher_workdir)?;
                let track = match Matcher::from_game(game) {
                    Some(m) => TrackTarget::Watch(m),
                    None => {
                        notes.push("未配置游戏程序或进程匹配规则，无法统计游玩时长。".to_string());
                        TrackTarget::None
                    }
                };
                return Ok(LaunchPlan {
                    steps: vec![step],
                    track,
                    notes,
                });
            }
            if game.exe.trim().is_empty() {
                return Err(LaunchError::new(
                    "「同时启动」需要配置游戏程序。若启动器会自行拉起游戏，请在配置中勾选该选项。",
                ));
            }
            let game_step = make_step(&game.exe, &game.args, &game.workdir)?;
            let track = match watch_for_other_exe(game, &game_step.program) {
                Some(m) => TrackTarget::Watch(m),
                None => TrackTarget::Direct,
            };
            let launcher_step =
                make_step(&game.launcher, &game.launcher_args, &game.launcher_workdir)?;
            let mut steps = vec![game_step];
            if same_program(&steps[0].program, &launcher_step.program) {
                notes.push("启动器与游戏程序相同，只启动一次".to_string());
            } else {
                steps.push(launcher_step);
            }
            Ok(LaunchPlan {
                steps,
                track,
                notes,
            })
        }
    }
}

/// Windows ERROR_ELEVATION_REQUIRED: the target's manifest asks for
/// administrator rights, which a plain CreateProcess cannot grant.
const ERROR_ELEVATION_REQUIRED: i32 = 740;
/// Windows ERROR_CANCELLED: the user dismissed the UAC prompt.
#[cfg(windows)]
const ERROR_CANCELLED: u32 = 1223;

/// Build one Windows command-line string from an argument array, following
/// the same quoting rules the C runtime / `CommandLineToArgvW` parse.
#[cfg(any(windows, test))]
pub(crate) fn windows_join_args(args: &[String]) -> String {
    let mut out = String::new();
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let needs_quotes = arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '"');
        if !needs_quotes {
            out.push_str(arg);
            continue;
        }
        out.push('"');
        let mut backslashes = 0usize;
        for ch in arg.chars() {
            match ch {
                '\\' => backslashes += 1,
                '"' => {
                    for _ in 0..backslashes * 2 + 1 {
                        out.push('\\');
                    }
                    out.push('"');
                    backslashes = 0;
                }
                _ => {
                    for _ in 0..backslashes {
                        out.push('\\');
                    }
                    backslashes = 0;
                    out.push(ch);
                }
            }
        }
        // Backslashes before the closing quote must be doubled so they do not
        // escape the quote itself.
        for _ in 0..backslashes * 2 {
            out.push('\\');
        }
        out.push('"');
    }
    out
}

/// Fallback for programs whose manifest requires administrator rights
/// (for example FLiNG trainer launchers). `ShellExecuteExW` with the
/// `runas` verb raises the standard UAC consent prompt and starts the
/// program elevated; returns the new process id (0 if it already exited).
#[cfg(windows)]
fn spawn_elevated(step: &LaunchStep) -> Result<u32, LaunchError> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::GetProcessId;
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
        SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let verb = wide("runas");
    let file = wide(&step.program.to_string_lossy());
    let params = windows_join_args(&step.args);
    let params_w = if params.is_empty() {
        None
    } else {
        Some(wide(&params))
    };
    let dir_w = step.workdir.as_ref().map(|d| wide(&d.to_string_lossy()));

    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    info.lpDirectory = dir_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    info.nShow = SW_SHOWNORMAL;

    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        if code == ERROR_CANCELLED {
            return Err(LaunchError::new(format!(
                "已取消管理员授权，「{}」未启动",
                step.program.display()
            )));
        }
        let detail = std::io::Error::from_raw_os_error(code as i32);
        return Err(LaunchError::new(format!(
            "无法以管理员身份启动「{}」：{detail}",
            step.program.display()
        )));
    }

    if info.hProcess.is_null() {
        return Ok(0);
    }
    let pid = unsafe { GetProcessId(info.hProcess) };
    unsafe {
        CloseHandle(info.hProcess);
    }
    Ok(pid)
}

/// Spawn one planned step and return its process id. The child handle is
/// dropped on purpose: the game keeps running independently of the library.
///
/// Programs that require administrator rights (os error 740) are retried
/// through `ShellExecuteExW` / UAC so trainers and launchers can start.
pub fn spawn_step(step: &LaunchStep) -> Result<u32, LaunchError> {
    let mut cmd = Command::new(&step.program);
    cmd.args(&step.args);
    if let Some(dir) = &step.workdir {
        cmd.current_dir(dir);
    }
    match cmd.spawn() {
        Ok(child) => Ok(child.id()),
        Err(err) if err.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
            #[cfg(windows)]
            {
                let _ = err;
                spawn_elevated(step)
            }
            #[cfg(not(windows))]
            {
                Err(LaunchError::new(format!(
                    "无法启动「{}」：{err}",
                    step.program.display()
                )))
            }
        }
        Err(err) => Err(LaunchError::new(format!(
            "无法启动「{}」：{err}",
            step.program.display()
        ))),
    }
}

/// Open a user configured URL or helper tool. Only ever called from an
/// explicit user action; never used for play-time tracking.
pub fn open_external(target: &str, is_url: bool) -> Result<(), LaunchError> {
    let target = target.trim();
    if target.is_empty() {
        return Err(LaunchError::new("未配置外部链接或辅助工具。"));
    }
    if is_url {
        let lower = target.to_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Err(LaunchError::new(
                "外部链接必须以 http:// 或 https:// 开头。",
            ));
        }
    } else if !Path::new(target).exists() {
        return Err(LaunchError::new(format!("辅助工具不存在：{target}")));
    }
    shell_open(target)
}

#[cfg(windows)]
fn shell_open(target: &str) -> Result<(), LaunchError> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let operation = wide("open");
    let file = wide(target);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err(LaunchError::new(format!("无法打开：{target}")));
    }
    Ok(())
}

#[cfg(not(windows))]
fn shell_open(target: &str) -> Result<(), LaunchError> {
    Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| LaunchError::new(format!("无法打开 {target}：{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mygameviews-launch-{tag}-{}-{}",
            std::process::id(),
            crate::model::unix_now()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        fs::write(path, b"").unwrap();
    }

    fn base_game(dir: &Path) -> Game {
        let game_exe = dir.join("game.exe");
        let launcher = dir.join("launcher.exe");
        touch(&game_exe);
        touch(&launcher);
        let mut g = Game::default();
        g.name = "Test".into();
        g.exe = game_exe.to_string_lossy().to_string();
        g.args = vec!["--level".into(), "two words".into()];
        g.launcher = launcher.to_string_lossy().to_string();
        g
    }

    #[test]
    fn play_keeps_argument_array_and_defaults_workdir() {
        let dir = temp_dir("play");
        let g = base_game(&dir);
        let plan = plan(&g, LaunchMode::Play).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].args, vec!["--level", "two words"]);
        assert_eq!(plan.steps[0].workdir.as_deref(), Some(dir.as_path()));
        assert_eq!(plan.track, TrackTarget::Direct);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_reports_missing_exe_clearly() {
        let dir = temp_dir("missing");
        let mut g = base_game(&dir);
        g.exe = dir.join("nope.exe").to_string_lossy().to_string();
        let err = plan(&g, LaunchMode::Play).unwrap_err();
        assert!(err.message.contains("nope.exe"), "{}", err.message);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unconfigured_game_is_an_error_not_a_crash() {
        let g = Game::default();
        assert!(plan(&g, LaunchMode::Play).is_err());
        assert!(plan(&g, LaunchMode::Launcher).is_err());
    }

    #[test]
    fn launcher_only_never_tracks() {
        let dir = temp_dir("launcher");
        let g = base_game(&dir);
        let plan = plan(&g, LaunchMode::Launcher).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.track, TrackTarget::None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn both_with_self_launching_launcher_starts_only_the_launcher() {
        let dir = temp_dir("selflaunch");
        let mut g = base_game(&dir);
        g.launcher_runs_game = true;
        let plan = plan(&g, LaunchMode::Both).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].program, PathBuf::from(&g.launcher));
        assert!(matches!(plan.track, TrackTarget::Watch(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn both_with_two_programs_starts_game_then_launcher() {
        let dir = temp_dir("two");
        let g = base_game(&dir);
        let plan = plan(&g, LaunchMode::Both).unwrap();
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.steps[0].program, PathBuf::from(&g.exe));
        assert_eq!(plan.steps[1].program, PathBuf::from(&g.launcher));
        assert_eq!(plan.track, TrackTarget::Direct);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_program_is_never_started_twice() {
        let dir = temp_dir("same");
        let mut g = base_game(&dir);
        g.launcher = g.exe.clone();
        let plan = plan(&g, LaunchMode::Both).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.track, TrackTarget::Direct);
        assert!(plan.notes.iter().any(|n| n.contains("只启动一次")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn self_launching_without_rule_warns_and_still_launches() {
        let dir = temp_dir("norule");
        let mut g = base_game(&dir);
        g.exe.clear();
        g.launcher_runs_game = true;
        g.match_rule.clear();
        let plan = plan(&g, LaunchMode::Both).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.track, TrackTarget::None);
        assert!(plan.notes.iter().any(|n| n.contains("无法统计")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_waits_for_real_game_when_match_rule_is_another_exe() {
        let dir = temp_dir("loader");
        let mut g = base_game(&dir);
        let loader = dir.join("steamclient_loader.exe");
        let real = dir.join("GAMER520").join("real game.exe");
        fs::create_dir_all(real.parent().unwrap()).unwrap();
        touch(&loader);
        touch(&real);
        g.exe = loader.to_string_lossy().to_string();
        g.launcher.clear();
        g.match_rule = real.to_string_lossy().to_string();

        let play_plan = plan(&g, LaunchMode::Play).unwrap();
        assert_eq!(play_plan.steps.len(), 1);
        assert_eq!(play_plan.steps[0].program, loader);
        assert_eq!(
            play_plan.track,
            TrackTarget::Watch(Matcher::parse(&g.match_rule).unwrap())
        );

        // With a separate trainer, "both" still starts the loader + trainer
        // and watches the real game process.
        g.launcher = dir.join("launcher.exe").to_string_lossy().to_string();
        let both = plan(&g, LaunchMode::Both).unwrap();
        assert_eq!(both.steps.len(), 2);
        assert_eq!(both.steps[0].program, loader);
        assert!(matches!(both.track, TrackTarget::Watch(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_tracks_direct_when_match_rule_is_same_exe_or_a_file_name() {
        let dir = temp_dir("directrule");
        let g = base_game(&dir);
        let probe = |rule: &str| {
            let mut c = g.clone();
            c.match_rule = rule.to_string();
            plan(&c, LaunchMode::Play).unwrap().track
        };
        assert_eq!(probe(&g.exe), TrackTarget::Direct);
        assert_eq!(probe("game.exe"), TrackTarget::Direct);
        assert_eq!(probe(&g.exe.to_uppercase()), TrackTarget::Direct);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_workdir_is_reported() {
        let dir = temp_dir("badwd");
        let mut g = base_game(&dir);
        g.workdir = dir.join("missing-dir").to_string_lossy().to_string();
        let err = plan(&g, LaunchMode::Play).unwrap_err();
        assert!(err.message.contains("工作目录不存在"), "{}", err.message);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn spawn_failure_is_returned_as_message() {
        let step = LaunchStep {
            program: PathBuf::from(r"C:\definitely-not-here\missing.exe"),
            args: vec![],
            workdir: None,
        };
        let err = spawn_step(&step).unwrap_err();
        assert!(err.message.contains("无法启动"), "{}", err.message);
    }

    #[test]
    fn windows_args_are_quoted_for_elevation() {
        let args = vec![
            "--level".to_string(),
            "two words".to_string(),
            r#"say "hi""#.to_string(),
            r"C:\my dir\".to_string(),
            "plain".to_string(),
            "".to_string(),
        ];
        assert_eq!(
            windows_join_args(&args),
            r#"--level "two words" "say \"hi\"" "C:\my dir\\" plain """#
        );
        assert_eq!(windows_join_args(&[]), "");
    }

    #[test]
    fn external_url_requires_http_scheme() {
        let err = open_external("file:///C:/Windows/System32/calc.exe", true).unwrap_err();
        assert!(err.message.contains("http"), "{}", err.message);
    }
}
