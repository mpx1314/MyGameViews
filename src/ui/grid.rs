//! "All games" grid: searchable, keyboard and gamepad navigable.

use crate::app::App;
use crate::covers::Kind;
use crate::theme::{self, ButtonKind};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Rect, RichText, Sense,
    Stroke, TextEdit, Vec2,
};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0, theme::BG);
    theme::gradient_v(
        ui.painter(),
        Rect::from_min_max(screen.left_top(), egui::Pos2::new(screen.right(), screen.top() + 240.0)),
        Color32::from_rgb(21, 24, 30),
        theme::BG,
    );

    let pad = 54.0;
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        // Back
        let focused = app.grid.bar_focus == Some(0) && !app.grid.search_has_focus;
        let response = theme::action_button(
            ui,
            theme::ButtonSpec {
                label: "← 返回",
                kind: ButtonKind::Ghost,
                enabled: true,
                focused,
                height: 36.0,
            },
        );
        if response.clicked() {
            app.grid.bar_focus = Some(0);
            app.go_home();
        }
        ui.add_space(10.0);
        ui.label(RichText::new("全部游戏").size(24.0).family(theme::bold()).color(theme::TEXT));
        ui.add_space(22.0);

        // Search
        let search_id = egui::Id::new("grid-search");
        let width = (ui.available_width() - 260.0).clamp(220.0, 420.0);
        let response = ui.add_sized(
            [width, 36.0],
            TextEdit::singleline(&mut app.grid.query)
                .id(search_id)
                .hint_text("搜索名称或路径…")
                .margin(Vec2::new(12.0, 8.0)),
        );
        if app.grid.focus_search {
            response.request_focus();
            app.grid.focus_search = false;
        }
        if app.grid.blur_search {
            response.surrender_focus();
            app.grid.blur_search = false;
            app.grid.search_has_focus = false;
        }
        if response.has_focus() {
            app.grid.search_has_focus = true;
            app.grid.bar_focus = Some(1);
        } else if app.grid.bar_focus == Some(1) && !response.has_focus() {
            app.grid.search_has_focus = false;
        }
        if response.changed() {
            app.grid.focus = 0;
            app.grid.scroll_to_focus = true;
        }
        if app.grid.bar_focus == Some(1) && !response.has_focus() {
            theme::focus_ring(ui.painter(), response.rect, CornerRadius::same(8), theme::ACCENT);
        }

        ui.add_space(8.0);
        let focused_add = app.grid.bar_focus == Some(2);
        let add = theme::action_button(
            ui,
            theme::ButtonSpec {
                label: "＋ 添加游戏",
                kind: ButtonKind::Secondary,
                enabled: true,
                focused: focused_add,
                height: 36.0,
            },
        );
        if add.clicked() {
            app.grid.bar_focus = Some(2);
            app.open_settings(None);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = app.filtered_games().len();
            ui.label(
                RichText::new(format!("{count} 款"))
                    .size(13.0)
                    .color(theme::MUTED),
            );
        });
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.label(
            RichText::new("方向键浏览 · Enter 选择 · Esc 返回 · 可直接输入搜索")
                .size(12.0)
                .color(theme::DIM),
        );
    });
    ui.add_space(10.0);

    let filtered = app.filtered_games();
    if app.grid.focus >= filtered.len() && !filtered.is_empty() {
        app.grid.focus = filtered.len() - 1;
    }
    if filtered.is_empty() {
        ui.add_space(90.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(if app.grid.query.trim().is_empty() {
                    "游戏库还是空的"
                } else {
                    "没有匹配的游戏"
                })
                .size(22.0)
                .family(theme::bold()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(if app.grid.query.trim().is_empty() {
                    "添加一个游戏，设置封面和启动程序。"
                } else {
                    "换个关键词，或清空搜索框。"
                })
                .size(14.0)
                .color(theme::MUTED),
            );
            ui.add_space(16.0);
            if theme::action_button(
                ui,
                theme::ButtonSpec {
                    label: "添加游戏",
                    kind: ButtonKind::Primary,
                    enabled: true,
                    focused: true,
                    height: 46.0,
                },
            )
            .clicked()
            {
                app.open_settings(None);
            }
        });
        return;
    }

    let available = ui.available_width() - pad * 2.0;
    let gap = 18.0;
    let min_w = 168.0;
    let cols = (((available + gap) / (min_w + gap)).floor() as usize).clamp(2, 8);
    app.grid.cols = cols;
    let item_w = (available - gap * (cols.saturating_sub(1)) as f32) / cols as f32;
    let cover_h = item_w * 1.34;
    let item_h = cover_h + 30.0;
    let mut scrolled = false;
    let focus = app.grid.focus;
    let bar_focus = app.grid.bar_focus;
    let mut clicked: Option<usize> = None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                    for (row_index, row) in filtered.chunks(cols).enumerate() {
                        ui.horizontal(|ui| {
                            for (col, game_index) in row.iter().enumerate() {
                                let position = row_index * cols + col;
                                let (rect, response) =
                                    ui.allocate_exact_size(Vec2::new(item_w, item_h), Sense::click());
                                let cover_rect = Rect::from_min_size(
                                    rect.min,
                                    Vec2::new(item_w, cover_h),
                                );
                                let focused = position == focus && bar_focus.is_none();
                                draw_item(
                                    app,
                                    ui,
                                    cover_rect,
                                    *game_index,
                                    focused,
                                    response.hovered(),
                                );
                                if focused && app.grid.scroll_to_focus && !scrolled {
                                    ui.scroll_to_rect(rect.expand2(Vec2::new(8.0, 8.0)), Some(Align::Center));
                                    scrolled = true;
                                }
                                if response.clicked() {
                                    clicked = Some(*game_index);
                                }
                            }
                        });
                    }
                });
            });
        });

    if scrolled || !app.grid.scroll_to_focus {
        app.grid.scroll_to_focus = false;
    }
    if let Some(game_index) = clicked {
        app.select_from_grid(game_index);
    }
}

fn draw_item(
    app: &mut App,
    ui: &egui::Ui,
    cover_rect: Rect,
    game_index: usize,
    focused: bool,
    hovered: bool,
) {
    let game = app.library.games[game_index].clone();
    let radius = CornerRadius::same(9);
    let painter = ui.painter();
    painter.rect_filled(
        cover_rect.translate(Vec2::new(0.0, 6.0)).expand(2.0),
        radius,
        Color32::from_black_alpha(80),
    );
    let visible = ui.is_rect_visible(cover_rect);
    let texture = if visible {
        app.covers.texture(&game.cover, Kind::Cover)
    } else {
        None
    };
    match texture {
        Some(texture) => {
            egui::Image::new(egui::load::SizedTexture::new(
                texture.id(),
                texture.size_vec2(),
            ))
            .corner_radius(radius)
            .fit_to_exact_size(cover_rect.size())
            .paint_at(ui, cover_rect);
        }
        None => {
            theme::gradient_v(
                painter,
                cover_rect,
                Color32::from_rgb(36, 40, 48),
                Color32::from_rgb(18, 20, 24),
            );
            let initial = game
                .display_name()
                .chars()
                .next()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "?".to_string());
            painter.text(
                cover_rect.center(),
                Align2::CENTER_CENTER,
                initial,
                FontId::new((cover_rect.height() * 0.22).clamp(24.0, 44.0), theme::bold()),
                Color32::from_rgba_unmultiplied(214, 255, 74, 80),
            );
        }
    }
    if hovered && !focused {
        painter.rect_stroke(
            cover_rect,
            radius,
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 120)),
            egui::StrokeKind::Inside,
        );
    }
    if focused {
        painter.rect_stroke(
            cover_rect.expand(6.0),
            CornerRadius::same(14),
            Stroke::new(5.0, Color32::from_rgba_unmultiplied(214, 255, 74, 30)),
            egui::StrokeKind::Outside,
        );
        painter.rect_stroke(
            cover_rect,
            radius,
            Stroke::new(2.5, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    let name = theme::ellipsize(
        ui,
        &game.display_name(),
        FontId::new(13.5, theme::bold()),
        cover_rect.width(),
    );
    painter.text(
        egui::Pos2::new(cover_rect.left() + 2.0, cover_rect.bottom() + 9.0),
        Align2::LEFT_TOP,
        name,
        FontId::new(13.5, theme::bold()),
        if focused { theme::ACCENT } else { theme::TEXT },
    );
    painter.text(
        egui::Pos2::new(cover_rect.left() + 2.0, cover_rect.bottom() + 25.0),
        Align2::LEFT_TOP,
        if game.exe.trim().is_empty() {
            "未配置程序".to_string()
        } else {
            game.exe
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_string()
        },
        FontId::new(11.0, FontFamily::Monospace),
        theme::DIM,
    );
}