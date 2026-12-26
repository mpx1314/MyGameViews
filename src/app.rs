//! Application state, screen routing and input dispatch.

use crate::covers::ImageStore;
use crate::format;
use crate::input::{Action, Gamepad};
use crate::launch::LaunchMode;
use crate::model::{Game, Library, Records};
use crate::storage::{self, Paths};
use crate::theme;
use crate::tracker::{self, EndReason, TrackEvent, TrackerHandle};
use crate::ui;
use eframe::egui::{self, Key, PointerButton};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Grid,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeZone {
    Covers,
    Actions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeAction {
    Play,
    Launcher,
    Configure,
    Extra,
    AllGames,
}

pub struct HomeState {
    pub zone: HomeZone,
    pub button_focus: usize,
    pub scroll: f32,
    /// False until the first frame positions the shelf for the current width.
    pub scroll_ready: bool,
    pub wheel_accum: f32,
    pub fade_start: Instant,
    pub last_selected: Option<String>,
}

impl Default for HomeState {
    fn default() -> Self {
        Self {
            zone: HomeZone::Covers,
            button_focus: 0,
            scroll: 0.0,
            scroll_ready: false,
            wheel_accum: 0.0,
            fade_start: Instant::now() - Duration::from_secs(1),
            last_selected: None,
        }
    }
}

pub struct GridState {
    pub query: String,
    pub focus: usize,
    pub cols: usize,
    pub bar_focus: Option<usize>,
    pub search_has_focus: bool,
    pub blur_search: bool,
    pub focus_search: bool,
    pub focus_changed: bool,
    pub scroll_to_focus: bool,
}

impl Default for GridState {
    fn default() -> Self {
        Self {
            query: String::new(),
            focus: 0,
            cols: 6,
            bar_focus: None,
            search_has_focus: false,
            blur_search: false,
            focus_search: false,
            focus_changed: false,
            scroll_to_focus: false,
        }
    }
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
    pub error: bool,
}

pub struct App {
    pub paths: Paths,
    pub library: Library,
    pub records: Records,
    pub tracker: TrackerHandle,
    pub covers: ImageStore,
    pub gamepad: Gamepad,
    pub screen: Screen,
    pub home: HomeState,
    pub grid: GridState,
    pub settings: Option<ui::settings::SettingsState>,
    pub toast: Option<Toast>,
    pub warnings: Vec<String>,
    pub confirm_close: bool,
    pub confirm_close_focus: usize,
    pub allow_close: bool,
    pub close_requested: bool,
    pub minimized_by_us: bool,
    /// Our own fullscreen intent; the OS-reported viewport flag can lag after
    /// toggling, so the button and F11 must read a single source of truth.
    pub fullscreen: bool,
    pub library_dirty: bool,
    pub library_dirty_at: Instant,
    pub last_launch: Option<(String, Instant)>,
    pub records_refreshed: Instant,
    pub pending_toasts: Vec<(String, bool)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let paths = Paths::resolve();
        let mut warnings = Vec::new();
        if let Err(err) = paths.ensure_dirs() {
            warnings.push(format!("无法创建数据目录 {}：{err}", paths.root.display()));
        }
        let (mut library, warning): (Library, _) = storage::load_json(&paths.library_file());
        if let Some(warning) = warning {
            warnings.push(warning);
        }
        if library.version == 0 {
            library.version = crate::model::LIBRARY_VERSION;
        }
        // Selection is stored by id. Repair it if the game was removed.
        if library
            .selected_id
            .as_deref()
            .map(|id| library.find(id).is_none())
            .unwrap_or(false)
        {
            library.selected_id = library.games.first().map(|g| g.id.clone());
        }

        let tracker = tracker::spawn(paths.clone());
        let records = tracker.records();
        let recovered = tracker.recovered().to_vec();
        if !recovered.is_empty() {
            let mut total = 0u64;
            let mut names = Vec::new();
            for (id, seconds) in &recovered {
                total += *seconds;
                if let Some(game) = library.find(id) {
                    names.push(game.display_name());
                }
            }
            let label = if names.is_empty() {
                "上次的游戏".to_string()
            } else {
                names.join("、")
            };
            warnings.push(format!(
                "上次退出异常：已恢复 {label} 的 {} 记录（只计到最后保存点）。",
                format::session_length(total)
            ));
        }

        let covers = ImageStore::new(paths.cover_cache_dir());
        let gamepad = Gamepad::new(cc.egui_ctx.clone());

        let ctx = cc.egui_ctx.clone();
        tracker.set_wake(Arc::new(move || ctx.request_repaint()));
        let ctx_end = cc.egui_ctx.clone();
        tracker.set_on_ended(Arc::new(move || {
            // Restore even if the UI was minimized and is not painting.
            ctx_end.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx_end.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx_end.request_repaint();
        }));

        let mut app = Self {
            paths,
            library,
            records,
            tracker,
            covers,
            gamepad,
            screen: Screen::Home,
            home: HomeState::default(),
            grid: GridState::default(),
            settings: None,
            toast: None,
            warnings,
            confirm_close: false,
            confirm_close_focus: 0,
            allow_close: false,
            close_requested: false,
            minimized_by_us: false,
            fullscreen: false,
            library_dirty: false,
            library_dirty_at: Instant::now(),
            last_launch: None,
            records_refreshed: Instant::now(),
            pending_toasts: Vec::new(),
        };
        app.home.scroll = app.library.selected_index() as f32;
        app.home.last_selected = app.library.selected().map(|g| g.id.clone());
        app
    }

    pub fn current_game(&self) -> Option<&Game> {
        self.library.selected()
    }

    pub fn game_name(&self, id: &str) -> String {
        self.library
            .find(id)
            .map(|g| g.display_name())
            .unwrap_or_else(|| "游戏".to_string())
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            until: Instant::now()
                + if error {
                    Duration::from_secs(6)
                } else {
                    Duration::from_secs(3)
                },
            error,
        });
    }

    pub fn home_actions(&self) -> Vec<(HomeAction, bool)> {
        let game = self.library.selected();
        let mut actions = vec![
            (HomeAction::Play, game.is_some()),
            (
                HomeAction::Launcher,
                game.map(|g| g.has_launcher()).unwrap_or(false),
            ),
            (HomeAction::Configure, true),
        ];
        if game.map(|g| g.has_extra_tool()).unwrap_or(false) {
            actions.push((HomeAction::Extra, true));
        }
        actions.push((HomeAction::AllGames, true));
        actions
    }

    pub fn filtered_games(&self) -> Vec<usize> {
        let query = self.grid.query.trim().to_lowercase();
        self.library
            .games
            .iter()
            .enumerate()
            .filter(|(_, game)| {
                if query.is_empty() {
                    return true;
                }
                game.name.to_lowercase().contains(&query)
                    || game.exe.to_lowercase().contains(&query)
                    || game.launcher.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn change_selection(&mut self, delta: i32) {
        if self.library.games.is_empty() {
            return;
        }
        let current = self.library.selected_index() as i32;
        let next = (current + delta).clamp(0, self.library.games.len() as i32 - 1) as usize;
        if next != current as usize {
            self.library.select_index(next);
            self.library_dirty = true;
            self.library_dirty_at = Instant::now();
            self.home.fade_start = Instant::now();
        }
    }

    pub fn select_game(&mut self, index: usize) {
        if index >= self.library.games.len() {
            return;
        }
        self.library.select_index(index);
        self.library_dirty = true;
        self.library_dirty_at = Instant::now();
        self.home.fade_start = Instant::now();
    }

    pub fn play_mode(&mut self, mode: LaunchMode) {
        let Some(game) = self.library.selected().cloned() else {
            self.open_settings(None);
            return;
        };
        if let Some((id, at)) = &self.last_launch {
            if *id == game.id && at.elapsed() < Duration::from_secs(3) {
                self.toast("正在启动，请稍候…", false);
                return;
            }
        }
        let errors = self.library.validate(&game);
        if !errors.is_empty() {
            self.toast(errors[0].clone(), true);
            self.open_settings(Some(&game.id));
            return;
        }
        self.last_launch = Some((game.id.clone(), Instant::now()));
        self.tracker.launch(game, mode);
    }

    pub fn open_extra(&mut self) {
        let Some(game) = self.library.selected().cloned() else {
            return;
        };
        if !game.has_extra_tool() {
            return;
        }
        match crate::launch::open_external(&game.extra_tool, game.extra_tool_is_url) {
            Ok(()) => self.toast("已打开辅助工具（不计入游玩时长）", false),
            Err(err) => self.toast(err.message, true),
        }
    }

    pub fn activate_home(&mut self, action: HomeAction) {
        match action {
            HomeAction::Play => self.play_mode(LaunchMode::Play),
            HomeAction::Launcher => {
                if self
                    .library
                    .selected()
                    .map(|g| g.has_launcher())
                    .unwrap_or(false)
                {
                    self.play_mode(LaunchMode::Launcher);
                } else {
                    self.toast("未配置独立启动器。打开「配置」添加。", false);
                }
            }
            HomeAction::Configure => {
                let id = self.library.selected().map(|g| g.id.clone());
                self.open_settings(id.as_deref());
            }
            HomeAction::Extra => self.open_extra(),
            HomeAction::AllGames => self.open_grid(),
        }
    }

    pub fn activate_focused_home(&mut self) {
        if self.library.games.is_empty() {
            self.open_settings(None);
            return;
        }
        if self.home.zone == HomeZone::Covers {
            self.play_mode(LaunchMode::Play);
            return;
        }
        let actions = self.home_actions();
        if actions.is_empty() {
            return;
        }
        let idx = self.home.button_focus.min(actions.len() - 1);
        self.home.button_focus = idx;
        self.activate_home(actions[idx].0);
    }

    pub fn open_grid(&mut self) {
        self.screen = Screen::Grid;
        self.grid.bar_focus = None;
        self.grid.search_has_focus = false;
        let filtered = self.filtered_games();
        let selected = self.library.selected_index();
        self.grid.focus = filtered
            .iter()
            .position(|i| *i == selected)
            .unwrap_or(0);
        self.grid.scroll_to_focus = true;
    }

    pub fn go_home(&mut self) {
        self.screen = Screen::Home;
        self.settings = None;
        self.home.zone = HomeZone::Covers;
        self.home.fade_start = Instant::now();
    }

    pub fn select_from_grid(&mut self, game_index: usize) {
        self.select_game(game_index);
        self.screen = Screen::Home;
        self.home.zone = HomeZone::Covers;
        self.home.fade_start = Instant::now();
    }

    pub fn open_settings(&mut self, id: Option<&str>) {
        let game = id.and_then(|id| self.library.find(id));
        self.settings = Some(ui::settings::SettingsState::new(game));
        self.screen = Screen::Settings;
    }

    pub fn save_library_now(&mut self) -> bool {
        match storage::save_json_atomic(&self.paths.library_file(), &self.library) {
            Ok(()) => {
                self.library_dirty = false;
                true
            }
            Err(err) => {
                self.toast(format!("保存游戏库失败：{err}"), true);
                false
            }
        }
    }

    pub fn back(&mut self, ctx: &egui::Context) {
        match self.screen {
            Screen::Home => {
                // Home has no parent: never exit and never stop a running game.
            }
            Screen::Grid => {
                if self.grid.search_has_focus {
                    self.grid.blur_search = true;
                } else if self.grid.bar_focus.is_some() {
                    self.grid.bar_focus = None;
                } else {
                    self.go_home();
                }
            }
            Screen::Settings => {
                if self
                    .settings
                    .as_ref()
                    .map(|s| s.dirty)
                    .unwrap_or(false)
                {
                    if let Some(st) = self.settings.as_mut() {
                        st.confirm_discard = true;
                        st.confirm_discard_focus = 0;
                    }
                } else {
                    self.close_settings(ctx);
                }
            }
        }
    }

    pub fn close_settings(&mut self, _ctx: &egui::Context) {
        self.settings = None;
        self.screen = Screen::Home;
        self.home.zone = HomeZone::Covers;
    }

    fn handle_tracker_events(&mut self, ctx: &egui::Context) {
        let events = self.tracker.poll_events();
        if events.is_empty() && self.records_refreshed.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.records = self.tracker.records();
        self.records_refreshed = Instant::now();
        for event in events {
            match event {
                TrackEvent::Started { game_id, .. } => {
                    let name = self.game_name(&game_id);
                    self.toast(format!("已确认游戏进程，开始计时：{name}"), false);
                    if self.library.minimize_on_play {
                        self.minimized_by_us = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                }
                TrackEvent::Ended {
                    game_id,
                    seconds,
                    total,
                    reason,
                } => {
                    let name = self.game_name(&game_id);
                    let suffix = if reason == EndReason::Shutdown {
                        "已保存"
                    } else {
                        "已结束"
                    };
                    self.toast(
                        format!(
                            "{name} {suffix} · 本次 {} · 总计 {}",
                            format::session_length(seconds),
                            format::playtime(total)
                        ),
                        false,
                    );
                    if self.minimized_by_us {
                        self.minimized_by_us = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    // The game ended on its own while the "still running"
                    // close dialog was open: nothing is being tracked anymore,
                    // so dismiss the stale warning.
                    if self.confirm_close {
                        self.confirm_close = false;
                        self.confirm_close_focus = 0;
                    }
                }
                TrackEvent::LaunchFailed(message) => {
                    self.toast(format!("启动失败：{message}"), true);
                }
                TrackEvent::Notice(message) => {
                    self.toast(message, false);
                }
                TrackEvent::Launched { .. } | TrackEvent::Persist => {}
            }
        }
    }

    fn handle_close(&mut self, ctx: &egui::Context) {
        if !self.close_requested || self.allow_close {
            return;
        }
        if self.tracker.records().active_game().is_some() {
            // Keep the window open and ask for confirmation. CancelClose must be
            // emitted from this pass (eframe checks the output of `logic`).
            self.close_requested = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.minimized_by_us {
                self.minimized_by_us = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            self.confirm_close = true;
            self.confirm_close_focus = 0;
        } else {
            // No active session: save confirmed records and let the window close.
            self.tracker.shutdown();
            self.allow_close = true;
        }
    }

    /// Toggle borderless fullscreen (hides the title bar and taskbar).
    pub fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        ctx.request_repaint();
    }

    fn handle_input(&mut self, ctx: &egui::Context, active: bool) {
        let actions = self.gamepad.poll();
        if !active {
            // The window is minimized/hidden: drain the gamepad channel and
            // ignore input so presses meant for the game never reach the library.
            return;
        }
        let alt_enter = ctx.input(|i| {
            i.modifiers.alt
                && i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
        });
        if key_edge(ctx, Key::F11) || alt_enter {
            self.toggle_fullscreen(ctx);
            return;
        }
        // Confirmation dialogs own the keyboard/gamepad until dismissed:
        // Left/Right (D-pad/stick) moves focus, Enter/Space/A activates the
        // focused button, Esc/B cancels. The safe button is focused first.
        if self.confirm_close {
            match modal_nav(ctx, &actions) {
                ModalNav::Cancel => self.confirm_close = false,
                ModalNav::Left | ModalNav::Right => {
                    self.confirm_close_focus = 1 - self.confirm_close_focus.min(1);
                }
                ModalNav::Confirm => {
                    if self.confirm_close_focus.min(1) == 0 {
                        self.confirm_close = false;
                    } else {
                        self.confirm_close_now(ctx);
                    }
                }
                ModalNav::None => {}
            }
            return;
        }
        if let Some(st) = self.settings.as_mut() {
            if st.confirm_delete {
                let mut confirmed_id = None;
                match modal_nav(ctx, &actions) {
                    ModalNav::Cancel => st.confirm_delete = false,
                    ModalNav::Left | ModalNav::Right => {
                        st.confirm_delete_focus = 1 - st.confirm_delete_focus.min(1);
                    }
                    ModalNav::Confirm => {
                        st.confirm_delete = false;
                        if st.confirm_delete_focus.min(1) == 1 {
                            confirmed_id = st.editing_id.clone();
                        }
                    }
                    ModalNav::None => {}
                }
                if let Some(id) = confirmed_id {
                    self.delete_game(&id);
                }
                return;
            }
            if st.confirm_discard {
                let mut confirmed = false;
                match modal_nav(ctx, &actions) {
                    ModalNav::Cancel => st.confirm_discard = false,
                    ModalNav::Left | ModalNav::Right => {
                        st.confirm_discard_focus = 1 - st.confirm_discard_focus.min(1);
                    }
                    ModalNav::Confirm => {
                        st.confirm_discard = false;
                        confirmed = st.confirm_discard_focus.min(1) == 1;
                    }
                    ModalNav::None => {}
                }
                if confirmed {
                    self.close_settings(ctx);
                }
                return;
            }
        }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra1)) {
            self.back(ctx);
            return;
        }
        let text_editing = ctx.memory(|m| m.focused().is_some());
        match self.screen {
            Screen::Home => self.handle_home_input(ctx, &actions, text_editing),
            Screen::Grid => self.handle_grid_input(ctx, &actions, text_editing),
            Screen::Settings => self.handle_settings_input(ctx, &actions, text_editing),
        }
    }

    fn handle_home_input(&mut self, ctx: &egui::Context, actions: &[Action], text_editing: bool) {
        if text_editing {
            return;
        }
        let mut handled_confirm = false;
        for action in actions {
            match action {
                Action::Left => {
                    if self.home.zone == HomeZone::Actions {
                        self.home.button_focus = self.home.button_focus.saturating_sub(1);
                    } else {
                        self.change_selection(-1);
                    }
                }
                Action::Right => {
                    if self.home.zone == HomeZone::Actions {
                        let len = self.home_actions().len();
                        if len > 0 {
                            self.home.button_focus = (self.home.button_focus + 1).min(len - 1);
                        }
                    } else {
                        self.change_selection(1);
                    }
                }
                Action::Up => {
                    self.home.zone = HomeZone::Actions;
                }
                Action::Down => {
                    self.home.zone = HomeZone::Covers;
                }
                Action::Confirm => {
                    self.activate_focused_home();
                    handled_confirm = true;
                }
                Action::Both => self.play_mode(LaunchMode::Both),
                Action::Back => {}
            }
        }
        if key_edge(ctx, Key::ArrowLeft) {
            if self.home.zone == HomeZone::Actions {
                self.home.button_focus = self.home.button_focus.saturating_sub(1);
            } else {
                self.change_selection(-1);
            }
        }
        if key_edge(ctx, Key::ArrowRight) {
            if self.home.zone == HomeZone::Actions {
                let len = self.home_actions().len();
                if len > 0 {
                    self.home.button_focus = (self.home.button_focus + 1).min(len - 1);
                }
            } else {
                self.change_selection(1);
            }
        }
        if key_edge(ctx, Key::ArrowUp) {
            self.home.zone = HomeZone::Actions;
        }
        if key_edge(ctx, Key::ArrowDown) {
            self.home.zone = HomeZone::Covers;
        }
        if !handled_confirm && key_edge(ctx, Key::Enter) {
            self.activate_focused_home();
        }
        if key_edge(ctx, Key::Tab) {
            self.play_mode(LaunchMode::Both);
        }
        // Escape on home is intentionally a no-op: no parent screen, and a
        // running game must keep running.
    }

    fn handle_grid_input(&mut self, ctx: &egui::Context, actions: &[Action], _text_editing: bool) {
        if self.grid.search_has_focus {
            let pad_nav = actions.iter().any(|a| {
                matches!(
                    a,
                    Action::Back | Action::Confirm | Action::Up | Action::Down | Action::Left | Action::Right
                )
            });
            let esc = key_edge(ctx, Key::Escape);
            let enter = key_edge(ctx, Key::Enter);
            let down = key_edge(ctx, Key::ArrowDown);
            if esc || enter || down || pad_nav {
                self.grid.blur_search = true;
            } else {
                return;
            }
            // Esc/Enter/A/B only leave the search box; they must not select a game.
            if esc || enter
                || actions
                    .iter()
                    .any(|a| matches!(a, Action::Back | Action::Confirm))
            {
                return;
            }
            // Arrow-down and gamepad directions fall through to move grid focus.
        }
        let count = self.filtered_games().len();
        if self.grid.focus >= count && count > 0 {
            self.grid.focus = count - 1;
        }
        if self.grid.bar_focus.is_some() {
            let bar = self.grid.bar_focus.unwrap();
            if key_edge(ctx, Key::Escape) || actions.iter().any(|a| *a == Action::Back) {
                self.grid.bar_focus = None;
                return;
            }
            if key_edge(ctx, Key::ArrowLeft) || actions.iter().any(|a| *a == Action::Left) {
                self.grid.bar_focus = Some(bar.saturating_sub(1));
            }
            if key_edge(ctx, Key::ArrowRight) || actions.iter().any(|a| *a == Action::Right) {
                self.grid.bar_focus = Some((bar + 1).min(2));
            }
            if key_edge(ctx, Key::ArrowDown) || actions.iter().any(|a| *a == Action::Down) {
                self.grid.bar_focus = None;
                self.grid.scroll_to_focus = true;
            }
            if key_edge(ctx, Key::Enter) || actions.iter().any(|a| *a == Action::Confirm) {
                match bar {
                    0 => self.go_home(),
                    1 => {
                        self.grid.focus_search = true;
                        self.grid.bar_focus = None;
                    }
                    _ => self.open_settings(None),
                }
            }
            return;
        }
        let cols = self.grid.cols.max(1);
        let mut changed = false;
        if key_edge(ctx, Key::ArrowLeft) || actions.iter().any(|a| *a == Action::Left) {
            self.grid.focus = self.grid.focus.saturating_sub(1);
            changed = true;
        }
        if key_edge(ctx, Key::ArrowRight) || actions.iter().any(|a| *a == Action::Right) {
            if self.grid.focus + 1 < count {
                self.grid.focus += 1;
            }
            changed = true;
        }
        if key_edge(ctx, Key::ArrowUp) || actions.iter().any(|a| *a == Action::Up) {
            if self.grid.focus < cols {
                self.grid.bar_focus = Some(1);
                changed = false;
            } else {
                self.grid.focus -= cols;
                changed = true;
            }
        }
        if key_edge(ctx, Key::ArrowDown) || actions.iter().any(|a| *a == Action::Down) {
            if self.grid.focus + cols < count {
                self.grid.focus += cols;
            }
            changed = true;
        }
        if changed {
            self.grid.focus_changed = true;
            self.grid.scroll_to_focus = true;
        }
        if key_edge(ctx, Key::Escape) || actions.iter().any(|a| *a == Action::Back) {
            self.go_home();
            return;
        }
        if key_edge(ctx, Key::Enter) || actions.iter().any(|a| *a == Action::Confirm) {
            let filtered = self.filtered_games();
            if filtered.is_empty() {
                self.open_settings(None);
            } else if let Some(game_index) = filtered.get(self.grid.focus).copied() {
                self.select_from_grid(game_index);
            }
        }
        if key_edge(ctx, Key::N) {
            self.open_settings(None);
        }
    }

    fn handle_settings_input(&mut self, ctx: &egui::Context, actions: &[Action], text_editing: bool) {
        let Some(st) = self.settings.as_ref() else {
            return;
        };
        let len = st.fs.ids.len().max(1);
        let focus_kind = st.fs.kinds.get(st.fs.focus).copied();
        let mut delta = 0i32;
        if key_edge(ctx, Key::ArrowUp) || actions.iter().any(|a| *a == Action::Up) {
            delta = -1;
        }
        if key_edge(ctx, Key::ArrowDown) || actions.iter().any(|a| *a == Action::Down) {
            delta = 1;
        }
        let nav_ok = focus_kind != Some(ui::settings::FocusKind::Text);
        if nav_ok && (key_edge(ctx, Key::ArrowLeft) || actions.iter().any(|a| *a == Action::Left)) {
            delta = -1;
        }
        if nav_ok && (key_edge(ctx, Key::ArrowRight) || actions.iter().any(|a| *a == Action::Right)) {
            delta = 1;
        }
        if delta != 0 {
            if let Some(st) = self.settings.as_mut() {
                let next = (st.fs.focus as i32 + delta).clamp(0, len as i32 - 1) as usize;
                st.fs.focus = next;
                st.fs.scroll_to_focus = true;
                st.fs.activate = false;
            }
        }
        if key_edge(ctx, Key::Escape) || actions.iter().any(|a| *a == Action::Back) {
            self.back(ctx);
            return;
        }
        if key_edge(ctx, Key::Enter) || actions.iter().any(|a| *a == Action::Confirm) {
            if focus_kind != Some(ui::settings::FocusKind::Text) {
                if let Some(st) = self.settings.as_mut() {
                    st.fs.activate = true;
                }
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.save_settings();
        }
        let _ = text_editing;
    }

    pub fn save_settings(&mut self) {
        let Some(st) = self.settings.take() else {
            return;
        };
        self.commit_settings(st);
    }

    pub fn commit_settings(&mut self, st: ui::settings::SettingsState) {
        let (game, errors) = st.to_game();
        if !errors.is_empty() {
            let mut st = st;
            st.errors = errors.clone();
            st.dirty = true;
            self.settings = Some(st);
            self.toast(errors[0].clone(), true);
            return;
        }
        let existing = self.library.find(&game.id).is_some();
        if existing {
            if let Some(slot) = self.library.find_mut(&game.id) {
                *slot = game.clone();
            }
        } else {
            self.library.add(game.clone());
        }
        self.library.select(&game.id);
        self.save_library_now();
        self.settings = None;
        self.screen = Screen::Home;
        self.home.zone = HomeZone::Covers;
        self.home.fade_start = Instant::now();
        self.home.last_selected = Some(game.id.clone());
        self.toast(
            if existing {
                "已保存配置"
            } else {
                "已添加游戏"
            },
            false,
        );
    }

    pub fn delete_game(&mut self, id: &str) {
        if self.tracker.records().active(id).is_some() {
            self.toast("该游戏正在计时，结束后才能删除。", true);
            return;
        }
        self.library.remove(id);
        self.tracker.forget(id);
        self.save_library_now();
        self.settings = None;
        self.screen = Screen::Home;
        self.home.zone = HomeZone::Covers;
        self.home.fade_start = Instant::now();
        self.toast("已删除游戏（游玩记录同时删除）", false);
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.as_ref() else {
            return;
        };
        let now = Instant::now();
        if now >= toast.until {
            self.toast = None;
            return;
        }
        let remaining = toast.until - now;
        let alpha = if remaining < Duration::from_millis(350) {
            remaining.as_secs_f32() / 0.35
        } else {
            1.0
        };
        let text = toast.text.clone();
        let error = toast.error;
        let fill = if error {
            egui::Color32::from_rgb(58, 24, 24)
        } else {
            egui::Color32::from_rgb(24, 27, 32)
        };
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 66.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(fill.gamma_multiply(alpha))
                    .stroke(egui::Stroke::new(
                        1.0,
                        if error {
                            theme::DANGER.gamma_multiply(alpha)
                        } else {
                            theme::LINE.gamma_multiply(alpha)
                        },
                    ))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        let max_w = (ctx.content_rect().width() - 96.0).clamp(260.0, 760.0);
                        ui.set_max_width(max_w);
                        ui.label(
                            egui::RichText::new(text)
                                .size(14.0)
                                .color(theme::TEXT.gamma_multiply(alpha)),
                        );
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    /// Confirm "退出并保存": stop tracking, persist confirmed time and close.
    pub fn confirm_close_now(&mut self, ctx: &egui::Context) {
        self.confirm_close = false;
        self.confirm_close_focus = 0;
        self.tracker.shutdown();
        self.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn draw_close_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_close {
            return;
        }
        let active = self.records.active_game();
        let (name, confirmed) = active
            .as_ref()
            .map(|(id, session)| (self.game_name(id), session.confirmed_seconds))
            .unwrap_or_else(|| ("游戏".to_string(), 0));
        let focus = self.confirm_close_focus.min(1);
        let mut close_now = false;
        let mut cancel = false;
        egui::Window::new("游戏仍在运行")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(
                    egui::RichText::new(format!(
                        "《{name}》正在运行。退出会保存已确认的 {}，之后不再统计本次游玩。",
                        format::session_length(confirmed)
                    ))
                    .size(15.0),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("提示：默认在游戏运行时会最小化游戏库。")
                        .size(12.5)
                        .color(theme::MUTED),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if theme::action_button(
                        ui,
                        theme::ButtonSpec {
                            label: "继续游玩",
                            kind: theme::ButtonKind::Primary,
                            enabled: true,
                            focused: focus == 0,
                            height: 40.0,
                        },
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                    if theme::action_button(
                        ui,
                        theme::ButtonSpec {
                            label: "退出并保存",
                            kind: theme::ButtonKind::Secondary,
                            enabled: true,
                            focused: focus == 1,
                            height: 40.0,
                        },
                    )
                    .clicked()
                    {
                        close_now = true;
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("←/→ 选择 · Enter/A 确认 · Esc/B 取消")
                        .size(11.5)
                        .color(theme::DIM),
                );
            });
        if cancel {
            self.confirm_close = false;
        }
        if close_now {
            self.confirm_close_now(ctx);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModalNav {
    None,
    Left,
    Right,
    Confirm,
    Cancel,
}

/// Keyboard/gamepad navigation shared by all confirmation dialogs.
fn modal_nav(ctx: &egui::Context, actions: &[Action]) -> ModalNav {
    if key_edge(ctx, Key::Escape) || actions.iter().any(|a| *a == Action::Back) {
        return ModalNav::Cancel;
    }
    if key_edge(ctx, Key::Enter)
        || key_edge(ctx, Key::Space)
        || actions.iter().any(|a| *a == Action::Confirm)
    {
        return ModalNav::Confirm;
    }
    if key_edge(ctx, Key::ArrowLeft) || actions.iter().any(|a| *a == Action::Left) {
        return ModalNav::Left;
    }
    if key_edge(ctx, Key::ArrowRight) || actions.iter().any(|a| *a == Action::Right) {
        return ModalNav::Right;
    }
    ModalNav::None
}

impl eframe::App for App {
    /// Called before every pass, including while the window is hidden or
    /// minimized. Keep all state changes here so tracking continues during play.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.warnings.is_empty() {
            let text = std::mem::take(&mut self.warnings).join("  ");
            self.pending_toasts.push((text, false));
        }
        self.covers.poll(ctx);
        self.handle_tracker_events(ctx);
        self.handle_close(ctx);
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.handle_input(ctx, !minimized && !self.minimized_by_us);

        if !self.pending_toasts.is_empty() {
            let toasts = std::mem::take(&mut self.pending_toasts);
            for (text, error) in toasts {
                self.toast(text, error);
            }
        }
        if self.library_dirty && self.library_dirty_at.elapsed() > Duration::from_millis(250) {
            self.save_library_now();
        }
        if self.minimized_by_us {
            // Keep polling while the window is minimized so we notice when the
            // game exits and can restore the library.
            ctx.request_repaint_after(Duration::from_millis(700));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(game) = self.library.selected() {
            if self.home.last_selected.as_deref() != Some(game.id.as_str()) {
                self.home.last_selected = Some(game.id.clone());
                self.home.fade_start = Instant::now();
            }
        }
        ui.painter().rect_filled(ui.max_rect(), 0, theme::BG);
        match self.screen {
            Screen::Home => ui::home::show(self, ui),
            Screen::Grid => ui::grid::show(self, ui),
            Screen::Settings => ui::settings::show(self, ui),
        }
        self.draw_toast(&ctx);
        self.draw_close_modal(&ctx);
    }

    /// Runs before egui sees the input, including in logic-only (hidden) mode,
    /// so a close request can never be missed while the window is minimized.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if raw_input.viewport().close_requested() {
            self.close_requested = true;
        }
    }
}

pub fn key_edge(ctx: &egui::Context, key: Key) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: pressed_key,
                    pressed: true,
                    repeat: false,
                    ..
                } if *pressed_key == key
            )
        })
    })
}

