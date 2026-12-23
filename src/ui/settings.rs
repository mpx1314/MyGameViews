//! Game configuration form. Standard egui controls are used here; the home
//! screen is the only heavily custom-painted screen.

use crate::app::App;
use crate::args::{join_args, split_args};
use crate::covers::Kind;
use crate::model::{new_id, unix_now, Game};
use crate::theme::{self, ButtonKind};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Rect, RichText, Sense, Stroke,
    TextEdit, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusKind {
    Text,
    Button,
    Checkbox,
}

pub struct Draft {
    pub name: String,
    pub cover: String,
    pub banner: String,
    pub exe: String,
    pub args: String,
    pub workdir: String,
    pub launcher: String,
    pub launcher_args: String,
    pub launcher_workdir: String,
    pub launcher_runs_game: bool,
    pub match_rule: String,
    pub extra_tool: String,
    pub extra_tool_is_url: bool,
}

impl Draft {
    fn from_game(game: Option<&Game>) -> Self {
        match game {
            Some(g) => Self {
                name: g.name.clone(),
                cover: g.cover.clone(),
                banner: g.banner.clone(),
                exe: g.exe.clone(),
                args: join_args(&g.args),
                workdir: g.workdir.clone(),
                launcher: g.launcher.clone(),
                launcher_args: join_args(&g.launcher_args),
                launcher_workdir: g.launcher_workdir.clone(),
                launcher_runs_game: g.launcher_runs_game,
                match_rule: g.match_rule.clone(),
                extra_tool: g.extra_tool.clone(),
                extra_tool_is_url: g.extra_tool_is_url,
            },
            None => Self {
                name: String::new(),
                cover: String::new(),
                banner: String::new(),
                exe: String::new(),
                args: String::new(),
                workdir: String::new(),
                launcher: String::new(),
                launcher_args: String::new(),
                launcher_workdir: String::new(),
                launcher_runs_game: false,
                match_rule: String::new(),
                extra_tool: String::new(),
                extra_tool_is_url: false,
            },
        }
    }

    pub fn fingerprint(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.name,
            self.cover,
            self.banner,
            self.exe,
            self.args,
            self.workdir,
            self.launcher,
            self.launcher_args,
            self.launcher_workdir,
            self.launcher_runs_game,
            self.match_rule,
            self.extra_tool,
            self.extra_tool_is_url
        )
    }
}

pub struct SettingsState {
    pub editing_id: Option<String>,
    pub added_unix: i64,
    pub draft: Draft,
    pub initial_fingerprint: String,
    pub fs: FocusState,
    pub errors: Vec<String>,
    pub dirty: bool,
    pub confirm_delete: bool,
    pub confirm_discard: bool,
    /// 0 = safe button (取消 / 继续编辑), 1 = destructive button.
    pub confirm_delete_focus: usize,
    pub confirm_discard_focus: usize,
}

impl SettingsState {
    pub fn new(game: Option<&Game>) -> Self {
        let draft = Draft::from_game(game);
        let fingerprint = draft.fingerprint();
        Self {
            editing_id: game.map(|g| g.id.clone()),
            added_unix: game.map(|g| g.added_unix).unwrap_or_else(unix_now),
            draft,
            initial_fingerprint: fingerprint,
            fs: FocusState::default(),
            errors: Vec::new(),
            dirty: false,
            confirm_delete: false,
            confirm_discard: false,
            confirm_delete_focus: 0,
            confirm_discard_focus: 0,
        }
    }

    pub fn to_game(&self) -> (Game, Vec<String>) {
        let mut game = Game::default();
        game.id = self.editing_id.clone().unwrap_or_else(new_id);
        game.added_unix = self.added_unix;
        game.name = self.draft.name.trim().to_string();
        game.cover = self.draft.cover.trim().to_string();
        game.banner = self.draft.banner.trim().to_string();
        game.exe = self.draft.exe.trim().trim_matches('"').to_string();
        game.args = split_args(&self.draft.args);
        game.workdir = self.draft.workdir.trim().trim_matches('"').to_string();
        game.launcher = self.draft.launcher.trim().trim_matches('"').to_string();
        game.launcher_args = split_args(&self.draft.launcher_args);
        game.launcher_workdir = self
            .draft
            .launcher_workdir
            .trim()
            .trim_matches('"')
            .to_string();
        game.launcher_runs_game = self.draft.launcher_runs_game;
        game.match_rule = self.draft.match_rule.trim().trim_matches('"').to_string();
        game.extra_tool = self.draft.extra_tool.trim().to_string();
        game.extra_tool_is_url = self.draft.extra_tool_is_url;
        let mut errors = Vec::new();
        if game.name.is_empty() {
            errors.push("请填写游戏名称。".to_string());
        }
        if game.exe.is_empty() && game.launcher.is_empty() {
            errors.push("请至少配置游戏启动程序或独立启动器。".to_string());
        }
        if game.launcher_runs_game && game.launcher.is_empty() {
            errors.push("勾选「启动器会自行拉起游戏」时必须配置启动器。".to_string());
        }
        if game.extra_tool_is_url
            && !game.extra_tool.is_empty()
            && !(game.extra_tool.to_lowercase().starts_with("http://")
                || game.extra_tool.to_lowercase().starts_with("https://"))
        {
            errors.push("外部链接必须以 http:// 或 https:// 开头。".to_string());
        }
        (game, errors)
    }
}

/// Keyboard / gamepad focus bookkeeping for the settings form. Kept in its
/// own struct so it can be borrowed separately from the draft fields.
#[derive(Default)]
pub struct FocusState {
    pub focus: usize,
    pub ids: Vec<egui::Id>,
    pub kinds: Vec<FocusKind>,
    pub scroll_to_focus: bool,
    pub activate: bool,
}

struct Form<'a> {
    fs: &'a mut FocusState,
}

impl<'a> Form<'a> {
    fn new(fs: &'a mut FocusState) -> Self {
        Self { fs }
    }

    fn register(&mut self, id: egui::Id, kind: FocusKind) -> usize {
        self.fs.ids.push(id);
        self.fs.kinds.push(kind);
        self.fs.ids.len() - 1
    }

    fn text(
        &mut self,
        ui: &mut egui::Ui,
        id: egui::Id,
        value: &mut String,
        hint: &str,
        width: f32,
    ) -> egui::Response {
        let idx = self.register(id, FocusKind::Text);
        let focused = self.fs.focus == idx;
        let response = ui.add_sized(
            [width, 34.0],
            TextEdit::singleline(value)
                .id(id)
                .hint_text(hint)
                .margin(Vec2::new(10.0, 8.0)),
        );
        if response.has_focus() {
            self.fs.focus = idx;
        }
        if focused {
            if self.fs.activate {
                response.request_focus();
                self.fs.activate = false;
            }
            if self.fs.scroll_to_focus {
                ui.scroll_to_rect(response.rect.expand(18.0), Some(Align::Center));
                self.fs.scroll_to_focus = false;
            }
            ui.painter().rect_stroke(
                response.rect.expand(3.0),
                CornerRadius::same(9),
                Stroke::new(1.5, theme::ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        response
    }

    fn button(
        &mut self,
        ui: &mut egui::Ui,
        id: egui::Id,
        label: &str,
        kind: ButtonKind,
    ) -> bool {
        let idx = self.register(id, FocusKind::Button);
        let focused = self.fs.focus == idx;
        let response = theme::action_button(
            ui,
            theme::ButtonSpec {
                label,
                kind,
                enabled: true,
                focused,
                height: 34.0,
            },
        );
        let mut activated = false;
        if focused {
            if self.fs.activate {
                self.fs.activate = false;
                activated = true;
            }
            if self.fs.scroll_to_focus {
                ui.scroll_to_rect(response.rect.expand(14.0), Some(Align::Center));
                self.fs.scroll_to_focus = false;
            }
        }
        if response.clicked() {
            self.fs.focus = idx;
        }
        response.clicked() || activated
    }

    fn checkbox(&mut self, ui: &mut egui::Ui, id: egui::Id, value: &mut bool, label: &str) -> bool {
        let idx = self.register(id, FocusKind::Checkbox);
        let focused = self.fs.focus == idx;
        let mut changed = false;
        if focused && self.fs.activate {
            *value = !*value;
            self.fs.activate = false;
            changed = true;
        }
        let response = ui.checkbox(value, label);
        if response.clicked() {
            self.fs.focus = idx;
        }
        if response.changed() {
            changed = true;
        }
        if focused {
            ui.painter().rect_stroke(
                response.rect.expand(3.0),
                CornerRadius::same(8),
                Stroke::new(1.5, theme::ACCENT),
                egui::StrokeKind::Outside,
            );
            if self.fs.scroll_to_focus {
                ui.scroll_to_rect(response.rect.expand(14.0), Some(Align::Center));
                self.fs.scroll_to_focus = false;
            }
        }
        changed
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let Some(mut st) = app.settings.take() else {
        return;
    };
    st.fs.ids.clear();
    st.fs.kinds.clear();
    st.dirty = st.draft.fingerprint() != st.initial_fingerprint;

    let pad = 54.0;
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0, theme::BG);
    theme::gradient_v(
        ui.painter(),
        Rect::from_min_max(
            screen.left_top(),
            egui::Pos2::new(screen.right(), screen.top() + 220.0),
        ),
        Color32::from_rgb(20, 23, 29),
        theme::BG,
    );

    let mut close = false;
    let mut save = false;
    let mut delete = false;
    let mut deleted = false;
    let mut toggle_minimize = false;

    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        if ui
            .add(
                egui::Button::new(RichText::new("← 返回").size(14.0))
                    .fill(Color32::TRANSPARENT)
                    .corner_radius(CornerRadius::same(8)),
            )
            .clicked()
        {
            if st.dirty {
                st.confirm_discard = true;
                st.confirm_discard_focus = 0;
            } else {
                close = true;
            }
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(if st.editing_id.is_some() {
                "配置游戏"
            } else {
                "添加游戏"
            })
            .size(24.0)
            .family(theme::bold()),
        );
        ui.add_space(14.0);
        ui.label(
            RichText::new(if st.draft.name.trim().is_empty() {
                "未命名"
            } else {
                st.draft.name.trim()
            })
            .size(14.0)
            .color(theme::MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(pad);
            ui.label(
                RichText::new("Esc 返回 · Ctrl+S 保存 · Tab 切换输入框")
                    .size(12.0)
                    .color(theme::DIM),
            );
        });
    });
    ui.add_space(10.0);

    let footer_h = 78.0;
    let max_height = (ui.available_height() - footer_h).max(220.0);
    egui::ScrollArea::vertical()
        .max_height(max_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                // ---------- preview column ----------
                ui.vertical(|ui| {
                    ui.set_width(280.0);
                    ui.label(
                        RichText::new("封面")
                            .size(12.5)
                            .color(theme::MUTED),
                    );
                    let cover_rect = ui.allocate_exact_size(Vec2::new(196.0, 262.0), Sense::hover()).0;
                    draw_preview(app, ui, cover_rect, &st.draft.cover, Kind::Cover, "封面预览");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        if form.button(
                            ui,
                            egui::Id::new("pick-cover"),
                            "选择封面",
                            ButtonKind::Secondary,
                        ) {
                            if let Some(path) = pick_image() {
                                st.draft.cover = path;
                            }
                        }
                        if form.button(ui, egui::Id::new("clear-cover"), "清除", ButtonKind::Ghost) {
                            st.draft.cover.clear();
                        }
                    });
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new("横幅（可选，用于首页背景）")
                            .size(12.5)
                            .color(theme::MUTED),
                    );
                    let banner_rect = ui.allocate_exact_size(Vec2::new(280.0, 118.0), Sense::hover()).0;
                    draw_preview(app, ui, banner_rect, &st.draft.banner, Kind::Banner, "无横幅时使用深色渐变");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        if form.button(
                            ui,
                            egui::Id::new("pick-banner"),
                            "选择横幅",
                            ButtonKind::Secondary,
                        ) {
                            if let Some(path) = pick_image() {
                                st.draft.banner = path;
                            }
                        }
                        if form.button(ui, egui::Id::new("clear-banner"), "清除", ButtonKind::Ghost) {
                            st.draft.banner.clear();
                        }
                    });
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(format!(
                            "ID  {}\n配置目录\n{}",
                            st.editing_id.as_deref().unwrap_or("（保存后生成）"),
                            app.paths.config_dir().display()
                        ))
                        .size(10.5)
                        .family(FontFamily::Monospace)
                        .color(theme::DIM),
                    );
                });
                ui.add_space(30.0);

                // ---------- form column ----------
                ui.vertical(|ui| {
                    let form_w = (ui.available_width() - pad - 8.0).max(360.0);
                    ui.set_width(form_w);
                    let field_w = form_w - 104.0;

                    ui.label(RichText::new("名称").size(12.5).color(theme::MUTED));
                    {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-name"),
                            &mut st.draft.name,
                            "例如：艾尔登法环",
                            form_w,
                        );
                    }

                    ui.add_space(10.0);
                    ui.label(RichText::new("游戏启动程序").size(12.5).color(theme::MUTED));
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-exe"),
                            &mut st.draft.exe,
                            r"选择或粘贴 game.exe 的完整路径",
                            field_w,
                        );
                        if form.button(ui, egui::Id::new("pick-exe"), "浏览", ButtonKind::Secondary) {
                            if let Some(path) = pick_exe() {
                                st.draft.exe = path;
                            }
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(RichText::new("启动参数").size(12.5).color(theme::MUTED));
                    {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-args"),
                            &mut st.draft.args,
                            r#"--windowed -lang zh-CN（含空格的参数用引号）"#,
                            form_w,
                        );
                    }

                    ui.add_space(10.0);
                    ui.label(RichText::new("工作目录（留空则使用程序所在目录）").size(12.5).color(theme::MUTED));
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-workdir"),
                            &mut st.draft.workdir,
                            "可选",
                            field_w,
                        );
                        if form.button(ui, egui::Id::new("pick-workdir"), "浏览", ButtonKind::Secondary) {
                            if let Some(path) = pick_folder() {
                                st.draft.workdir = path;
                            }
                        }
                    });

                    ui.add_space(18.0);
                    ui.separator();
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("独立启动器（可选）")
                            .size(15.0)
                            .family(theme::bold()),
                    );
                    ui.label(
                        RichText::new("只打开启动器不计入游玩时长。")
                            .size(12.0)
                            .color(theme::DIM),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new("启动器程序").size(12.5).color(theme::MUTED));
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-launcher"),
                            &mut st.draft.launcher,
                            r"选择或粘贴 launcher.exe",
                            field_w,
                        );
                        if form.button(ui, egui::Id::new("pick-launcher"), "浏览", ButtonKind::Secondary) {
                            if let Some(path) = pick_exe() {
                                st.draft.launcher = path;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(RichText::new("启动器参数").size(12.5).color(theme::MUTED));
                    {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-launcher-args"),
                            &mut st.draft.launcher_args,
                            "可选",
                            form_w,
                        );
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("启动器工作目录").size(12.5).color(theme::MUTED));
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-launcher-workdir"),
                            &mut st.draft.launcher_workdir,
                            "可选",
                            field_w,
                        );
                        if form.button(ui, egui::Id::new("pick-launcher-workdir"), "浏览", ButtonKind::Secondary) {
                            if let Some(path) = pick_folder() {
                                st.draft.launcher_workdir = path;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    {
                        let mut form = Form::new(&mut st.fs);
                        form.checkbox(
                            ui,
                            egui::Id::new("check-launcher-runs-game"),
                            &mut st.draft.launcher_runs_game,
                            "启动器会自行拉起游戏（「同时启动」只启动启动器一次）",
                        );
                    }

                    ui.add_space(18.0);
                    ui.separator();
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("进程匹配与辅助工具")
                            .size(15.0)
                            .family(theme::bold()),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new("实际游戏进程匹配规则（可选）").size(12.5).color(theme::MUTED));
                    {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-match"),
                            &mut st.draft.match_rule,
                            r"完整 exe 路径或文件名；留空则使用上面的游戏程序",
                            form_w,
                        );
                    }
                    ui.label(
                        RichText::new("启动器拉起游戏、或游戏重启时，用该规则识别真正计时的进程。")
                            .size(11.5)
                            .color(theme::DIM),
                    );
                    ui.add_space(12.0);
                    ui.label(RichText::new("外部网页链接或本地辅助工具（可选）").size(12.5).color(theme::MUTED));
                    ui.horizontal(|ui| {
                        let mut form = Form::new(&mut st.fs);
                        form.text(
                            ui,
                            egui::Id::new("field-extra"),
                            &mut st.draft.extra_tool,
                            "https://… 或工具 exe 路径",
                            field_w,
                        );
                        if form.button(ui, egui::Id::new("pick-extra"), "浏览", ButtonKind::Secondary) {
                            if let Some(path) = pick_any_file() {
                                st.draft.extra_tool = path;
                                st.draft.extra_tool_is_url = false;
                            }
                        }
                    });
                    {
                        let mut form = Form::new(&mut st.fs);
                        form.checkbox(
                            ui,
                            egui::Id::new("check-extra-url"),
                            &mut st.draft.extra_tool_is_url,
                            "这是一个网页链接（只在首页手动打开，不计时）",
                        );
                    }

                    ui.add_space(16.0);
                    let mut minimize = app.library.minimize_on_play;
                    {
                        let mut form = Form::new(&mut st.fs);
                        if form.checkbox(
                            ui,
                            egui::Id::new("check-minimize"),
                            &mut minimize,
                            "游戏运行期间最小化游戏库（计时继续）",
                        ) {
                            toggle_minimize = true;
                        }
                    }
                    if toggle_minimize {
                        app.library.minimize_on_play = minimize;
                        app.library_dirty = true;
                        app.library_dirty_at = std::time::Instant::now();
                    }

                    ui.add_space(20.0);
                    ui.label(
                        RichText::new(format!(
                            "游玩记录目录  {}",
                            app.paths.records_dir().display()
                        ))
                        .size(10.5)
                        .family(FontFamily::Monospace)
                        .color(theme::DIM),
                    );
                });
                ui.add_space(pad);
            });
            ui.add_space(10.0);
        });

    // ---------- errors + footer ----------
    if !st.errors.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(pad);
            for error in &st.errors {
                ui.label(
                    RichText::new(error)
                        .size(12.5)
                        .color(theme::DANGER),
                );
            }
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        let mut cancel_clicked = false;
        {
            let mut form = Form::new(&mut st.fs);
            if form.button(ui, egui::Id::new("btn-save"), "保存", ButtonKind::Primary) {
                save = true;
            }
            if form.button(ui, egui::Id::new("btn-cancel"), "取消", ButtonKind::Ghost) {
                cancel_clicked = true;
            }
            let can_delete = st.editing_id.is_some();
            if can_delete
                && form.button(ui, egui::Id::new("btn-delete"), "删除游戏", ButtonKind::Ghost)
            {
                delete = true;
            }
        }
        if cancel_clicked {
            if st.dirty {
                st.confirm_discard = true;
                st.confirm_discard_focus = 0;
            } else {
                close = true;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(pad);
            ui.label(
                RichText::new(if app.gamepad.connected() {
                    "手柄：已连接"
                } else {
                    "手柄：未检测到"
                })
                .size(11.5)
                .color(theme::DIM),
            );
        });
    });

    // ---------- dialogs ----------
    if st.confirm_delete {
        let focus = st.confirm_delete_focus.min(1);
        egui::Window::new("删除游戏？")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(380.0);
                ui.label("配置和已保存的游玩记录都会删除，且无法恢复。");
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if theme::action_button(
                        ui,
                        theme::ButtonSpec {
                            label: "取消",
                            kind: ButtonKind::Secondary,
                            enabled: true,
                            focused: focus == 0,
                            height: 40.0,
                        },
                    )
                    .clicked()
                    {
                        st.confirm_delete = false;
                    }
                    if theme::action_button(
                        ui,
                        theme::ButtonSpec {
                            label: "确认删除",
                            kind: ButtonKind::Danger,
                            enabled: true,
                            focused: focus == 1,
                            height: 40.0,
                        },
                    )
                    .clicked()
                    {
                        st.confirm_delete = false;
                        if let Some(id) = st.editing_id.clone() {
                            app.delete_game(&id);
                            if app.settings.is_none() && app.screen == crate::app::Screen::Home {
                                deleted = true;
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("←/→ 选择 · Enter/A 确认 · Esc/B 取消")
                        .size(11.5)
                        .color(theme::DIM),
                );
            });
    }
    if st.confirm_discard {
        let focus = st.confirm_discard_focus.min(1);
        egui::Window::new("放弃未保存的修改？")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(380.0);
                ui.label("当前表单还有未保存的修改。");
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if theme::action_button(
                        ui,
                        theme::ButtonSpec {
                            label: "继续编辑",
                            kind: ButtonKind::Primary,
                            enabled: true,
                            focused: focus == 0,
                            height: 40.0,
                        },
                    )
                    .clicked()
                    {
                        st.confirm_discard = false;
                    }
                    if theme::action_button(
                        ui,
                        theme::ButtonSpec {
                            label: "放弃修改",
                            kind: ButtonKind::Secondary,
                            enabled: true,
                            focused: focus == 1,
                            height: 40.0,
                        },
                    )
                    .clicked()
                    {
                        st.confirm_discard = false;
                        close = true;
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("←/→ 选择 · Enter/A 确认 · Esc/B 取消")
                        .size(11.5)
                        .color(theme::DIM),
                );
            });
    }

    if deleted {
        return;
    }
    if save {
        app.commit_settings(st);
        return;
    }
    if delete {
        st.confirm_delete = true;
        st.confirm_delete_focus = 0;
    }
    if close {
        app.close_settings(ui.ctx());
        return;
    }

    if !st.fs.ids.is_empty() {
        st.fs.focus = st.fs.focus.min(st.fs.ids.len() - 1);
    }
    app.settings = Some(st);
}

fn draw_preview(app: &mut App, ui: &egui::Ui, rect: Rect, path: &str, kind: Kind, empty: &str) {
    let radius = CornerRadius::same(8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, Color32::from_rgb(20, 22, 27));
    match app.covers.texture(path, kind) {
        Some(texture) => {
            if kind == Kind::Banner {
                let uv = theme::cover_uv(texture.size_vec2(), rect, false);
                painter.image(texture.id(), rect, uv, Color32::WHITE);
            } else {
                let uv = theme::cover_uv(texture.size_vec2(), rect, false);
                painter.image(texture.id(), rect, uv, Color32::WHITE);
            }
        }
        None => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                empty,
                FontId::new(12.5, FontFamily::Proportional),
                theme::DIM,
            );
        }
    }
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme::LINE),
        egui::StrokeKind::Inside,
    );
}

fn pick_image() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
        .pick_file()
        .map(|p| p.display().to_string())
}

fn pick_exe() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Windows 程序", &["exe", "bat", "cmd"])
        .pick_file()
        .map(|p| p.display().to_string())
}

fn pick_any_file() -> Option<String> {
    rfd::FileDialog::new()
        .pick_file()
        .map(|p| p.display().to_string())
}

fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.display().to_string())
}