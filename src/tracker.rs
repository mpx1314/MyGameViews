//! Play-time tracking.
//!
//! Rules implemented here:
//! * Only a confirmed real game process is counted.
//! * A launcher is never counted, and time before the game process exists is
//!   never back-filled.
//! * One active session per game.
//! * Confirmed seconds are checkpointed periodically so a crash loses at most
//!   one checkpoint interval and never adds offline time.

use crate::launch::{self, LaunchMode, TrackTarget};
use crate::matching::Matcher;
use crate::model::{ActiveSession, Game, Records, unix_now};
use crate::procs::{self, ProcessInfo};
use crate::storage::{self, Paths};
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const CHECKPOINT_SECS: f64 = 10.0;
pub const WATCH_TIMEOUT_SECS: f64 = 90.0;
pub const RESTART_WATCH_SECS: f64 = 20.0;

pub trait Clock: Send + Sync {
    fn unix_now(&self) -> i64;
    fn mono_now(&self) -> f64;
}

pub struct SystemClock {
    base: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self { base: Instant::now() }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn unix_now(&self) -> i64 {
        unix_now()
    }
    fn mono_now(&self) -> f64 {
        self.base.elapsed().as_secs_f64()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    Exited,
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum TrackEvent {
    Started {
        game_id: String,
        pid: u32,
        started_unix: i64,
    },
    Ended {
        game_id: String,
        seconds: u64,
        total: u64,
        reason: EndReason,
    },
    Launched {
        mode: LaunchMode,
        notes: Vec<String>,
    },
    LaunchFailed(String),
    Notice(String),
    Persist,
}

struct WatchState {
    game_id: String,
    matcher: Matcher,
    launch_unix: i64,
    baseline: HashSet<u32>,
    deadline_mono: f64,
    quiet: bool,
    mode: LaunchMode,
}

struct ActiveState {
    game_id: String,
    pid: Option<u32>,
    pid_created: Option<f64>,
    matcher: Option<Matcher>,
    started_unix: i64,
    start_mono: f64,
    last_checkpoint_mono: f64,
    game_exe: String,
    mode: LaunchMode,
    restart_matcher: Option<Matcher>,
}

enum State {
    Idle,
    Watch(WatchState),
    Active(ActiveState),
}

pub struct Engine {
    pub records: Records,
    clock: Arc<dyn Clock>,
    state: State,
    checkpoint_secs: f64,
}

impl Engine {
    pub fn new(records: Records, clock: Arc<dyn Clock>) -> Self {
        Self {
            records,
            clock,
            state: State::Idle,
            checkpoint_secs: CHECKPOINT_SECS,
        }
    }

    pub fn mono_now(&self) -> f64 {
        self.clock.mono_now()
    }

    pub fn unix_now(&self) -> i64 {
        self.clock.unix_now()
    }

    pub fn is_busy(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    pub fn is_tracking(&self, game_id: &str) -> bool {
        matches!(&self.state, State::Active(a) if a.game_id == game_id)
    }

    pub fn tracks_other(&self, game_id: &str) -> bool {
        matches!(&self.state, State::Active(a) if a.game_id != game_id)
    }

    pub fn watching(&self) -> bool {
        matches!(self.state, State::Watch(_))
    }

    /// Track a process we spawned ourselves.
    pub fn arm_direct(
        &mut self,
        game_id: &str,
        pid: u32,
        pid_created: Option<f64>,
        restart_matcher: Option<Matcher>,
        game_exe: &str,
        mode: LaunchMode,
    ) -> Vec<TrackEvent> {
        let now_mono = self.clock.mono_now();
        let now_unix = self.clock.unix_now();
        self.begin_session(
            game_id,
            Some(pid),
            pid_created,
            None,
            now_unix,
            game_exe,
            mode,
            now_mono,
            restart_matcher,
        )
    }

    /// Wait for the real game process (launcher that starts the game, or a
    /// game that restarts itself). `baseline` contains pids that already
    /// matched before the launch and must never start a session.
    pub fn arm_watch(
        &mut self,
        game_id: &str,
        matcher: Matcher,
        launch_unix: i64,
        baseline: HashSet<u32>,
        timeout_secs: f64,
        quiet: bool,
        mode: LaunchMode,
    ) {
        self.state = State::Watch(WatchState {
            game_id: game_id.to_string(),
            matcher,
            launch_unix,
            baseline,
            deadline_mono: self.clock.mono_now() + timeout_secs,
            quiet,
            mode,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_session(
        &mut self,
        game_id: &str,
        pid: Option<u32>,
        pid_created: Option<f64>,
        matcher: Option<Matcher>,
        started_unix: i64,
        game_exe: &str,
        mode: LaunchMode,
        now_mono: f64,
        restart_matcher: Option<Matcher>,
    ) -> Vec<TrackEvent> {
        let mut events = Vec::new();
        let session = ActiveSession {
            started_unix,
            confirmed_seconds: 0,
            checkpoint_unix: started_unix,
            launch_unix: started_unix,
            game_exe: game_exe.to_string(),
            mode: mode.slug().to_string(),
        };
        if let Some(prev) = self.records.begin(game_id, session) {
            // Records::begin already committed the previous session's
            // confirmed seconds and replaced it with the new one.
            events.push(TrackEvent::Ended {
                game_id: game_id.to_string(),
                seconds: prev.confirmed_seconds,
                total: self.records.total_seconds(game_id),
                reason: EndReason::Shutdown,
            });
        }
        self.state = State::Active(ActiveState {
            game_id: game_id.to_string(),
            pid,
            pid_created,
            matcher,
            started_unix,
            start_mono: now_mono,
            last_checkpoint_mono: now_mono,
            game_exe: game_exe.to_string(),
            mode,
            restart_matcher,
        });
        events.push(TrackEvent::Started {
            game_id: game_id.to_string(),
            pid: pid.unwrap_or(0),
            started_unix,
        });
        events.push(TrackEvent::Persist);
        events
    }

    /// Advance the state machine using a process snapshot.
    pub fn tick(&mut self, procs: &[ProcessInfo]) -> Vec<TrackEvent> {
        let now_mono = self.clock.mono_now();
        let now_unix = self.clock.unix_now();
        match &self.state {
            State::Idle => Vec::new(),
            State::Watch(_) => self.tick_watch(procs, now_mono, now_unix),
            State::Active(_) => self.tick_active(procs, now_mono, now_unix),
        }
    }

    fn tick_watch(
        &mut self,
        procs: &[ProcessInfo],
        now_mono: f64,
        now_unix: i64,
    ) -> Vec<TrackEvent> {
        let State::Watch(watch) = &self.state else {
            return Vec::new();
        };
        let candidate = procs
            .iter()
            .filter(|p| !watch.baseline.contains(&p.pid))
            .filter(|p| watch.matcher.matches(p))
            .filter(|p| match p.created_unix {
                Some(created) => created >= watch.launch_unix as f64 - 2.0,
                None => true,
            })
            .min_by(|a, b| {
                a.created_unix
                    .unwrap_or(f64::MAX)
                    .total_cmp(&b.created_unix.unwrap_or(f64::MAX))
            })
            .cloned();
        if let Some(p) = candidate {
            let started_unix = p
                .created_unix
                .map(|c| (c as i64).max(watch.launch_unix))
                .unwrap_or(now_unix)
                .min(now_unix);
            let game_id = watch.game_id.clone();
            let matcher = watch.matcher.clone();
            let game_exe = watch.matcher.describe();
            return self.begin_session(
                &game_id,
                Some(p.pid),
                p.created_unix,
                Some(matcher.clone()),
                started_unix,
                &game_exe,
                watch.mode,
                now_mono,
                Some(matcher),
            );
        }
        if now_mono >= watch.deadline_mono {
            let quiet = watch.quiet;
            self.state = State::Idle;
            if !quiet {
                return vec![TrackEvent::Notice(
                    "等待游戏进程超时，本次不计入游玩时长。".to_string(),
                )];
            }
        }
        Vec::new()
    }

    fn tick_active(
        &mut self,
        procs: &[ProcessInfo],
        now_mono: f64,
        now_unix: i64,
    ) -> Vec<TrackEvent> {
        let State::Active(active) = &self.state else {
            return Vec::new();
        };
        let alive = if let Some(pid) = active.pid {
            match procs.iter().find(|p| p.pid == pid) {
                Some(p) => match (active.pid_created, p.created_unix) {
                    (Some(expected), Some(actual)) => (actual - expected).abs() <= 2.0,
                    _ => true,
                },
                None => false,
            }
        } else if let Some(matcher) = &active.matcher {
            procs.iter().any(|p| {
                matcher.matches(p)
                    && p.created_unix
                        .map(|c| c >= active.started_unix as f64 - 2.0)
                        .unwrap_or(true)
            })
        } else {
            false
        };

        if !alive {
            return self.finish_active(procs, now_mono, now_unix, EndReason::Exited);
        }

        if now_mono - active.last_checkpoint_mono >= self.checkpoint_secs {
            let confirmed = (now_mono - active.start_mono).max(0.0).floor() as u64;
            let game_id = active.game_id.clone();
            self.records.checkpoint(&game_id, confirmed, now_unix);
            if let State::Active(active) = &mut self.state {
                active.last_checkpoint_mono = now_mono;
            }
            return vec![TrackEvent::Persist];
        }
        Vec::new()
    }

    fn finish_active(
        &mut self,
        procs: &[ProcessInfo],
        now_mono: f64,
        now_unix: i64,
        reason: EndReason,
    ) -> Vec<TrackEvent> {
        let State::Active(active) = std::mem::replace(&mut self.state, State::Idle) else {
            return Vec::new();
        };
        let _ = now_unix;
        let confirmed = (now_mono - active.start_mono).max(0.0).floor() as u64;
        let mut events = Vec::new();
        if let Some((seconds, total)) = self.records.end(&active.game_id, confirmed) {
            events.push(TrackEvent::Ended {
                game_id: active.game_id.clone(),
                seconds,
                total,
                reason,
            });
            events.push(TrackEvent::Persist);
        }
        if reason == EndReason::Exited {
            if let Some(matcher) = active.restart_matcher {
                let baseline: HashSet<u32> = procs
                    .iter()
                    .filter(|p| matcher.matches(p))
                    .map(|p| p.pid)
                    .collect();
                self.arm_watch(
                    &active.game_id,
                    matcher,
                    active.started_unix,
                    baseline,
                    RESTART_WATCH_SECS,
                    true,
                    active.mode,
                );
            }
        }
        events
    }

    /// Save the current confirmed duration before closing the app.
    pub fn shutdown(&mut self) -> Vec<TrackEvent> {
        let now_mono = self.clock.mono_now();
        let now_unix = self.clock.unix_now();
        if matches!(self.state, State::Active(_)) {
            return self.finish_active(&[], now_mono, now_unix, EndReason::Shutdown);
        }
        self.state = State::Idle;
        Vec::new()
    }
}

#[derive(Debug)]
pub enum Command {
    Launch { game: Game, mode: LaunchMode },
    Forget { game_id: String },
    Shutdown,
}

pub type Hook = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct Hooks {
    /// Called on the tracker thread whenever an event is queued.
    pub wake: Mutex<Option<Hook>>,
    /// Called when a session ends, so the window can be restored even while
    /// the UI is minimized.
    pub ended: Mutex<Option<Hook>>,
}

impl Hooks {
    fn fire_wake(&self) {
        if let Ok(guard) = self.wake.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }
    fn fire_ended(&self) {
        if let Ok(guard) = self.ended.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }
}

pub struct TrackerHandle {
    tx: Sender<Command>,
    events: Receiver<TrackEvent>,
    records: Arc<Mutex<Records>>,
    recovered: Vec<(String, u64)>,
    hooks: Arc<Hooks>,
    join: Option<JoinHandle<()>>,
}

impl TrackerHandle {
    pub fn launch(&self, game: Game, mode: LaunchMode) {
        let _ = self.tx.send(Command::Launch { game, mode });
    }

    /// Drop stored play records for a deleted game.
    pub fn forget(&self, game_id: &str) {
        let _ = self.tx.send(Command::Forget {
            game_id: game_id.to_string(),
        });
    }

    pub fn poll_events(&self) -> Vec<TrackEvent> {
        let mut out = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            out.push(event);
        }
        out
    }

    pub fn records(&self) -> Records {
        self.records.lock().map(|r| r.clone()).unwrap_or_default()
    }

    pub fn recovered(&self) -> &[(String, u64)] {
        &self.recovered
    }

    /// Register callbacks used to wake the UI and restore it when a session
    /// ends. Safe to call more than once.
    pub fn set_wake(&self, cb: Hook) {
        if let Ok(mut guard) = self.hooks.wake.lock() {
            *guard = Some(cb);
        }
    }

    pub fn set_on_ended(&self, cb: Hook) {
        if let Ok(mut guard) = self.hooks.ended.lock() {
            *guard = Some(cb);
        }
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for TrackerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Start the tracking thread. Stale sessions from a previous run are closed at
/// their last checkpoint before the UI starts.
pub fn spawn(paths: Paths) -> TrackerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
    let (event_tx, event_rx) = mpsc::channel::<TrackEvent>();
    let shared = Arc::new(Mutex::new(Records::new()));
    let shared_thread = shared.clone();
    let hooks = Arc::new(Hooks::default());
    let hooks_thread = hooks.clone();
    let (ready_tx, ready_rx) = mpsc::channel::<Vec<(String, u64)>>();

    let join = thread::Builder::new()
        .name("playtime-tracker".to_string())
        .spawn(move || {
            let (mut records, warning): (Records, _) = storage::load_json(&paths.records_file());
            let recovered = records.recover_stale();
            let mut dirty = !recovered.is_empty();
            if dirty {
                let _ = storage::save_json_atomic(&paths.records_file(), &records);
            }
            if let Some(w) = warning {
                let _ = event_tx.send(TrackEvent::Notice(w));
            }
            if let Ok(mut guard) = shared_thread.lock() {
                *guard = records.clone();
            }
            let _ = ready_tx.send(recovered);

            let mut engine = Engine::new(records, Arc::new(SystemClock::new()));
            let mut last_poll = f64::NEG_INFINITY;
            let mut save_error_reported = false;

            loop {
                // While a session is active we must poll processes, so the
                // channel is drained non-blocking; otherwise wait for a command.
                let wake = if engine.is_busy() {
                    match cmd_rx.try_recv() {
                        Ok(cmd) => Wake::Command(cmd),
                        Err(mpsc::TryRecvError::Empty) => Wake::Timeout,
                        Err(mpsc::TryRecvError::Disconnected) => Wake::Disconnected,
                    }
                } else {
                    match cmd_rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(cmd) => Wake::Command(cmd),
                        Err(mpsc::RecvTimeoutError::Timeout) => Wake::Timeout,
                        Err(mpsc::RecvTimeoutError::Disconnected) => Wake::Disconnected,
                    }
                };

                let mut events = Vec::new();
                match wake {
                    Wake::Command(Command::Launch { game, mode }) => {
                        handle_launch(&mut engine, &game, mode, &mut events);
                    }
                    Wake::Command(Command::Forget { game_id }) => {
                        if !engine.is_tracking(&game_id) {
                            engine.records.games.remove(&game_id);
                            dirty = true;
                        }
                    }
                    Wake::Command(Command::Shutdown) | Wake::Disconnected => {
                        events.extend(engine.shutdown());
                        flush(
                            &engine,
                            &shared_thread,
                            &paths,
                            &event_tx,
                            &hooks_thread,
                            &mut events,
                            &mut dirty,
                            &mut save_error_reported,
                        );
                        break;
                    }
                    Wake::Timeout => {}
                }

                if engine.is_busy() && engine.mono_now() - last_poll >= 0.5 {
                    last_poll = engine.mono_now();
                    let snapshot = procs::snapshot();
                    events.extend(engine.tick(&snapshot));
                }

                flush(
                    &engine,
                    &shared_thread,
                    &paths,
                    &event_tx,
                    &hooks_thread,
                    &mut events,
                    &mut dirty,
                    &mut save_error_reported,
                );
            }
        })
        .expect("failed to start playtime tracker thread");

    let recovered = ready_rx.recv().unwrap_or_default();
    TrackerHandle {
        tx: cmd_tx,
        events: event_rx,
        records: shared,
        recovered,
        hooks,
        join: Some(join),
    }
}

enum Wake {
    Command(Command),
    Timeout,
    Disconnected,
}

fn handle_launch(engine: &mut Engine, game: &Game, mode: LaunchMode, events: &mut Vec<TrackEvent>) {
    if engine.is_tracking(&game.id) {
        events.push(TrackEvent::Notice("该游戏已在计时中。".to_string()));
        return;
    }
    if engine.tracks_other(&game.id) {
        events.push(TrackEvent::Notice(
            "已有其他游戏在计时，请先结束当前游戏。".to_string(),
        ));
        return;
    }
    let plan = match launch::plan(game, mode) {
        Ok(p) => p,
        Err(err) => {
            events.push(TrackEvent::LaunchFailed(err.message));
            return;
        }
    };
    let snapshot = procs::snapshot();
    let baseline: HashSet<u32> = match &plan.track {
        TrackTarget::Watch(m) => snapshot
            .iter()
            .filter(|p| m.matches(p))
            .map(|p| p.pid)
            .collect(),
        _ => HashSet::new(),
    };

    let mut pids = Vec::new();
    let mut failure = None;
    for step in &plan.steps {
        match launch::spawn_step(step) {
            Ok(pid) => pids.push(pid),
            Err(err) => {
                failure = Some(err.message);
                break;
            }
        }
    }
    if let Some(message) = failure {
        if pids.is_empty() {
            events.push(TrackEvent::LaunchFailed(message));
            return;
        }
        events.push(TrackEvent::LaunchFailed(format!(
            "{message}（游戏已启动，计时继续）"
        )));
    }
    events.push(TrackEvent::Launched {
        mode,
        notes: plan.notes.clone(),
    });
    for note in &plan.notes {
        events.push(TrackEvent::Notice(note.clone()));
    }

    let launch_unix = engine.unix_now();
    match plan.track {
        TrackTarget::None => {}
        TrackTarget::Direct => {
            if let Some(pid) = pids.first().copied() {
                let created = procs::creation_unix(pid);
                let restart_matcher = Matcher::from_game(game);
                events.extend(engine.arm_direct(
                    &game.id,
                    pid,
                    created,
                    restart_matcher,
                    &game.track_hint(),
                    mode,
                ));
            }
        }
        TrackTarget::Watch(matcher) => {
            engine.arm_watch(
                &game.id,
                matcher,
                launch_unix,
                baseline,
                WATCH_TIMEOUT_SECS,
                false,
                mode,
            );
        }
    }
}

fn flush(
    engine: &Engine,
    shared: &Arc<Mutex<Records>>,
    paths: &Paths,
    event_tx: &Sender<TrackEvent>,
    hooks: &Hooks,
    events: &mut Vec<TrackEvent>,
    dirty: &mut bool,
    save_error_reported: &mut bool,
) -> bool {
    if events.iter().any(|e| matches!(e, TrackEvent::Persist)) {
        *dirty = true;
    }
    if *dirty {
        match storage::save_json_atomic(&paths.records_file(), &engine.records) {
            Ok(()) => {
                *dirty = false;
                *save_error_reported = false;
            }
            Err(err) => {
                if !*save_error_reported {
                    *save_error_reported = true;
                    let _ = event_tx.send(TrackEvent::Notice(format!(
                        "保存游玩记录失败：{err}"
                    )));
                }
            }
        }
    }
    if let Ok(mut guard) = shared.lock() {
        *guard = engine.records.clone();
    }
    let had_ended = events
        .iter()
        .any(|event| matches!(event, TrackEvent::Ended { .. }));
    let had_events = !events.is_empty();
    for event in events.drain(..) {
        let _ = event_tx.send(event);
    }
    if had_ended {
        hooks.fire_ended();
    }
    if had_events {
        hooks.fire_wake();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

    struct FakeClock {
        unix: AtomicI64,
        mono_bits: AtomicU64,
    }

    impl FakeClock {
        fn new(unix: i64) -> Self {
            Self {
                unix: AtomicI64::new(unix),
                mono_bits: AtomicU64::new(0.0f64.to_bits()),
            }
        }
        fn advance(&self, secs: f64) {
            let mono = f64::from_bits(self.mono_bits.load(Ordering::Relaxed)) + secs;
            self.mono_bits.store(mono.to_bits(), Ordering::Relaxed);
            self.unix.fetch_add(secs as i64, Ordering::Relaxed);
        }
    }

    impl Clock for FakeClock {
        fn unix_now(&self) -> i64 {
            self.unix.load(Ordering::Relaxed)
        }
        fn mono_now(&self) -> f64 {
            f64::from_bits(self.mono_bits.load(Ordering::Relaxed))
        }
    }

    fn engine(unix: i64) -> (Engine, Arc<FakeClock>) {
        let clock = Arc::new(FakeClock::new(unix));
        (Engine::new(Records::new(), clock.clone()), clock)
    }

    fn proc(pid: u32, path: &str, created: f64) -> ProcessInfo {
        ProcessInfo {
            pid,
            exe_path: Some(path.to_string()),
            name: path.rsplit('\\').next().unwrap_or(path).to_string(),
            created_unix: Some(created),
        }
    }

    fn started(events: &[TrackEvent]) -> bool {
        events
            .iter()
            .any(|e| matches!(e, TrackEvent::Started { .. }))
    }

    fn ended(events: &[TrackEvent]) -> Option<(u64, u64)> {
        events.iter().find_map(|e| match e {
            TrackEvent::Ended { seconds, total, .. } => Some((*seconds, *total)),
            _ => None,
        })
    }

    #[test]
    fn direct_session_counts_until_process_exit() {
        let (mut e, clock) = engine(1_000);
        let path = r"C:\Games\Test\game.exe";
        let begin = e.arm_direct("g1", 100, Some(1000.0), None, path, LaunchMode::Play);
        assert!(started(&begin));
        assert!(e.is_tracking("g1"));
        // First tick confirms the process is alive; nothing is counted yet.
        assert!(e.tick(&[proc(100, path, 1000.0)]).is_empty());

        clock.advance(9.0);
        assert!(e.tick(&[proc(100, path, 1000.0)]).is_empty());
        assert_eq!(e.records.active("g1").unwrap().confirmed_seconds, 0);

        clock.advance(3.0);
        let checkpoint = e.tick(&[proc(100, path, 1000.0)]);
        assert!(checkpoint.iter().any(|x| matches!(x, TrackEvent::Persist)));
        assert_eq!(e.records.active("g1").unwrap().confirmed_seconds, 12);

        clock.advance(108.0);
        let end = e.tick(&[]);
        let (seconds, total) = ended(&end).expect("session should end");
        assert_eq!(seconds, 120);
        assert_eq!(total, 120);
        assert!(e.records.active("g1").is_none());
        assert_eq!(e.records.last_played("g1"), Some(1_000));
    }

    #[test]
    fn launcher_only_creates_no_session() {
        let (mut e, clock) = engine(1_000);
        clock.advance(300.0);
        assert!(e.tick(&[proc(1, r"C:\Launcher\launcher.exe", 900.0)]).is_empty());
        assert!(e.records.games.is_empty());
    }

    #[test]
    fn watch_ignores_preexisting_and_prelaunch_processes() {
        let (mut e, clock) = engine(2_000);
        let path = r"C:\Games\Test\game.exe";
        let m = Matcher::parse(path).unwrap();
        let mut baseline = HashSet::new();
        baseline.insert(100);
        e.arm_watch("g1", m, 2_000, baseline, 90.0, false, LaunchMode::Play);

        // Pre-existing process, same path: must not start a session.
        assert!(!started(&e.tick(&[proc(100, path, 1_000.0)])));
        // A stale process not in the baseline but created before launch.
        assert!(!started(&e.tick(&[proc(150, path, 1_500.0)])));

        clock.advance(6.0);
        let events = e.tick(&[proc(100, path, 1_000.0), proc(200, path, 2_005.0)]);
        assert!(started(&events));
        assert_eq!(e.records.active("g1").unwrap().started_unix, 2_005);
        assert_eq!(e.records.active("g1").unwrap().mode, "play");

        clock.advance(60.0);
        e.tick(&[proc(200, path, 2_005.0)]);
        let end = e.tick(&[]);
        assert_eq!(ended(&end), Some((60, 60)));
        assert_eq!(e.records.last_played("g1"), Some(2_005));
    }

    #[test]
    fn watch_timeout_adds_no_time() {
        let (mut e, clock) = engine(1_000);
        let m = Matcher::parse("game.exe").unwrap();
        e.arm_watch("g1", m, 1_000, HashSet::new(), 90.0, false, LaunchMode::Play);
        clock.advance(91.0);
        let events = e.tick(&[]);
        assert!(events
            .iter()
            .any(|x| matches!(x, TrackEvent::Notice(msg) if msg.contains("超时"))));
        assert!(e.records.games.is_empty());
        assert!(!e.is_busy());
    }

    #[test]
    fn two_sessions_accumulate_across_restart() {
        let (mut e, clock) = engine(1_000);
        let path = r"C:\Games\Test\game.exe";
        let matcher = Matcher::parse(path).unwrap();

        e.arm_direct("g1", 100, Some(1000.0), Some(matcher), path, LaunchMode::Play);
        e.tick(&[proc(100, path, 1000.0)]);
        clock.advance(100.0);
        let end = e.tick(&[]);
        assert_eq!(ended(&end), Some((100, 100)));
        assert!(e.watching(), "a restart watch should be armed");

        clock.advance(5.0);
        let events = e.tick(&[proc(300, path, 1_105.0)]);
        assert!(started(&events));
        clock.advance(50.0);
        e.tick(&[proc(300, path, 1_105.0)]);
        let end = e.tick(&[]);
        assert_eq!(ended(&end), Some((50, 150)));
    }

    #[test]
    fn crash_recovery_counts_only_checkpointed_seconds() {
        let (mut e, clock) = engine(1_000);
        let path = r"C:\Games\Test\game.exe";
        e.arm_direct("g1", 100, Some(1000.0), None, path, LaunchMode::Play);
        // Checkpoints happen every 10 s while the process is alive.
        clock.advance(10.0);
        e.tick(&[proc(100, path, 1000.0)]);
        assert_eq!(e.records.active("g1").unwrap().confirmed_seconds, 10);
        clock.advance(10.0);
        e.tick(&[proc(100, path, 1000.0)]);
        assert_eq!(e.records.active("g1").unwrap().confirmed_seconds, 20);
        // Five more seconds pass, but no checkpoint was written before the crash.
        clock.advance(5.0);
        e.tick(&[proc(100, path, 1000.0)]);
        assert_eq!(e.records.active("g1").unwrap().confirmed_seconds, 20);

        // Simulate a crash: records on disk, no end() call.
        let mut on_disk = e.records.clone();
        let recovered = on_disk.recover_stale();
        assert_eq!(recovered, vec![("g1".to_string(), 20)]);
        assert_eq!(on_disk.total_seconds("g1"), 20);
        assert!(on_disk.recover_stale().is_empty());
        assert_eq!(on_disk.total_seconds("g1"), 20);
    }

    #[test]
    fn shutdown_commits_the_active_session() {
        let (mut e, clock) = engine(1_000);
        let path = r"C:\Games\Test\game.exe";
        e.arm_direct("g1", 100, Some(1000.0), None, path, LaunchMode::Play);
        clock.advance(42.0);
        let events = e.shutdown();
        assert_eq!(ended(&events), Some((42, 42)));
        assert_eq!(e.records.total_seconds("g1"), 42);
        assert!(!e.is_busy());
    }

    #[test]
    fn a_different_game_cannot_start_while_one_is_tracked() {
        let (mut e, clock) = engine(1_000);
        let path = r"C:\Games\A\a.exe";
        e.arm_direct("g1", 100, Some(1000.0), None, path, LaunchMode::Play);
        clock.advance(5.0);
        assert!(e.tracks_other("g2"));
        assert!(e.is_tracking("g1"));
    }

    #[test]
    fn records_survive_a_save_and_load_cycle() {
        let dir = std::env::temp_dir().join(format!(
            "mygameviews-records-{}-{}",
            std::process::id(),
            unix_now()
        ));
        let paths = Paths::with_root(&dir);
        let (mut e, clock) = engine(1_000);
        let path = r"C:\Games\Test\game.exe";
        e.arm_direct("g1", 100, Some(1000.0), None, path, LaunchMode::Play);
        clock.advance(90.0);
        e.tick(&[proc(100, path, 1000.0)]);
        e.shutdown();
        storage::save_json_atomic(&paths.records_file(), &e.records).unwrap();

        let (loaded, warning): (Records, _) = storage::load_json(&paths.records_file());
        assert!(warning.is_none());
        assert_eq!(loaded.total_seconds("g1"), 90);
        assert_eq!(loaded.last_played("g1"), Some(1_000));
        let _ = std::fs::remove_dir_all(&dir);
    }
}