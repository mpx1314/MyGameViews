//! Home screen: one full-screen composition with the current game as the hero.

use crate::app::{App, HomeAction, HomeZone};
use crate::covers::Kind;
use crate::format;
use crate::theme::{self, ButtonKind};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2,
};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0, theme::BG);

    let h = rect.height();
    let w = rect.width();
    let pad = 54.0;
    let cover_h = (h * 0.205).clamp(146.0, 222.0);
    let cover_w = cover_h * 0.75;
    let strip_bottom = 28.0;
    let strip_top = rect.bottom() - strip_bottom - cover_h;
    let action_h = 50.0;
    let action_y = strip_top - 36.0 - action_h;
    let title_size = (h * 0.062).clamp(40.0, 78.0);

    let game = app.library.selected().cloned();
    let selected_index = app.library.selected_index();
    let now = std::time::Instant::now();
    let fade = ((now - app.home.fade_start).as_secs_f32() / 0.20).clamp(0.0, 1.0);
    if fade < 1.0 {
        ui.ctx().request_repaint();
    }

    // ---- background banner: show the whole artwork, never cropped ----
    // A blurred colour field derived from the same image fills the screen
    // behind it, so non-matching window ratios still look full-bleed.
    let mut banner_drawn = false;
    if let Some(game) = &game {
        if !game.banner.trim().is_empty() {
            if let Some(texture) = app.covers.texture(&game.banner, Kind::Banner) {
                if let Some(backdrop) = app.covers.texture(&game.banner, Kind::Backdrop) {
                    let uv = theme::cover_uv(backdrop.size_vec2(), rect, false);
                    painter.image(backdrop.id(), rect, uv, Color32::WHITE);
                    painter.rect_filled(rect, 0, Color32::from_black_alpha(20));
                } else {
                    theme::gradient_v(
                        &painter,
                        rect,
                        Color32::from_rgb(20, 22, 28),
                        Color32::from_rgb(8, 9, 12),
                    );
                }
                let fitted = theme::contain_rect(texture.size_vec2(), rect);
                painter.image(
                    texture.id(),
                    fitted,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                banner_drawn = true;
            }
        }
    }
    if !banner_drawn {
        theme::gradient_v(
            &painter,
            rect,
            Color32::from_rgb(24, 27, 34),
            Color32::from_rgb(8, 9, 12),
        );
        painter.circle_filled(
            Pos2::new(w * 0.74, h * 0.40),
            h * 0.42,
            Color32::from_rgba_unmultiplied(214, 255, 74, 9),
        );
        painter.circle_filled(
            Pos2::new(w * 0.88, h * 0.30),
            h * 0.26,
            Color32::from_rgba_unmultiplied(120, 190, 255, 7),
        );
    }
    // Fade-in after switching games.
    if fade < 1.0 {
        painter.rect_filled(
            rect,
            0,
            Color32::from_black_alpha(((1.0 - fade) * 170.0) as u8),
        );
    }
    // Left and bottom gradients keep title/buttons readable.
    theme::gradient_h(
        &painter,
        Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + w * 0.74, rect.bottom())),
        Color32::from_rgba_unmultiplied(6, 7, 9, 244),
        Color32::from_rgba_unmultiplied(6, 7, 9, 0),
    );
    theme::gradient_v(
        &painter,
        Rect::from_min_max(
            Pos2::new(rect.left(), strip_top - 170.0),
            rect.right_bottom(),
        ),
        Color32::from_rgba_unmultiplied(6, 7, 9, 0),
        Color32::from_rgba_unmultiplied(6, 7, 9, 246),
    );
    theme::gradient_v(
        &painter,
        Rect::from_min_max(rect.left_top(), Pos2::new(rect.right(), rect.top() + 110.0)),
        Color32::from_rgba_unmultiplied(5, 6, 8, 170),
        Color32::from_rgba_unmultiplied(5, 6, 8, 0),
    );
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(rect.left(), strip_top - 10.0), rect.right_bottom()),
        0,
        Color32::from_rgba_unmultiplied(5, 6, 8, 70),
    );

    // ---- top bar ----
    draw_top_bar(app, ui, &painter, rect, pad, w);

    if app.library.games.is_empty() {
        draw_empty(app, ui, &painter, rect, pad, h);
        return;
    }
    let Some(game) = game else {
        draw_empty(app, ui, &painter, rect, pad, h);
        return;
    };

    // ---- title ----
    let title_font_size = fit_title_size(ui, &game.display_name(), w * 0.56, title_size);
    let title_y = action_y - 34.0 - title_font_size;
    if app.records.active(&game.id).is_some() {
        painter.circle_filled(
            Pos2::new(pad + 5.0, title_y - 18.0),
            4.0,
            theme::ACCENT,
        );
        painter.text(
            Pos2::new(pad + 18.0, title_y - 18.0),
            Align2::LEFT_CENTER,
            "计时中",
            FontId::new(12.5, theme::bold()),
            theme::ACCENT,
        );
    }
    let title_color = theme::TEXT.gamma_multiply(0.55 + 0.45 * fade);
    painter.text(
        Pos2::new(pad, title_y),
        Align2::LEFT_TOP,
        theme::ellipsize(ui, &game.display_name(), FontId::new(title_font_size, theme::bold()), w * 0.62),
        FontId::new(title_font_size, theme::bold()),
        title_color,
    );

    // ---- action bar + records ----
    let actions = app.home_actions();
    let mut x = pad;
    let mut clicked: Option<HomeAction> = None;
    for (idx, (action, enabled)) in actions.iter().enumerate() {
        if *action == HomeAction::AllGames {
            continue;
        }
        let (label, kind) = match action {
            HomeAction::Play => ("游玩", ButtonKind::Primary),
            HomeAction::Launcher => ("启动器", ButtonKind::Secondary),
            HomeAction::Configure => ("配置", ButtonKind::Secondary),
            HomeAction::Extra => ("辅助工具", ButtonKind::Ghost),
            HomeAction::AllGames => continue,
        };
        let focused = app.home.zone == HomeZone::Actions && app.home.button_focus == idx;
        let width = button_width(&painter, label, kind, action_h);
        let button_rect = Rect::from_min_size(Pos2::new(x, action_y), Vec2::new(width, action_h));
        let response = ui.interact(
            button_rect,
            egui::Id::new(("home-action", idx)),
            Sense::click(),
        );
        draw_pill(
            &painter,
            button_rect,
            label,
            kind,
            *enabled,
            focused,
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
        if response.clicked() && *enabled {
            clicked = Some(*action);
        }
        x += width + 12.0;
    }
    if let Some(action) = clicked {
        app.activate_home(action);
    }

    let record = app.records.get(&game.id);
    let total = record.display_total();
    let last = format::last_played(record.last_played_unix, crate::model::unix_now());
    let total_text = format::playtime(total);
    let meta_y = action_y + action_h / 2.0;
    let right_x = rect.right() - pad;
    // Keep the record readout clear of the buttons on narrow windows: drop
    // "上次游玩" first, then the whole readout, rather than overlapping.
    let buttons_end = x - 12.0;
    let meta_room = right_x - buttons_end - 24.0;
    let total_w = theme::meta_width(&painter, "总游玩", &total_text);
    let last_w = theme::meta_width(&painter, "上次游玩", &last);
    if meta_room >= total_w {
        let total_w = theme::meta_pair(
            &painter,
            Pos2::new(right_x, meta_y),
            "总游玩",
            &total_text,
            true,
        );
        if meta_room >= total_w + 26.0 + last_w {
            theme::meta_pair(
                &painter,
                Pos2::new(right_x - total_w - 26.0, meta_y),
                "上次游玩",
                &last,
                true,
            );
        }
    }

    // ---- cover strip ----
    // When every cover fits across the page, center the whole shelf. Otherwise
    // show a centered window of whole cards and clamp the scroll so the
    // selected cover is always inside it.
    let count = app.library.games.len();
    let step = cover_w + 16.0;
    let center_x = rect.center().x;
    let zoom = 1.075;
    let shelf_half = (w / 2.0 - pad).max(0.0);
    // Largest slot offset whose enlarged selected card still respects the page
    // margin.
    let half_slots = ((shelf_half - cover_w * zoom / 2.0) / step)
        .floor()
        .max(0.0);
    let all_fit = count == 0
        || (count as f32 - 1.0) * step / 2.0 + cover_w / 2.0 <= shelf_half;
    let view_center = if all_fit {
        count.saturating_sub(1) as f32 / 2.0
    } else {
        (selected_index as f32).clamp(half_slots, count as f32 - 1.0 - half_slots)
    };
    if !app.home.scroll_ready {
        app.home.scroll = view_center;
        app.home.scroll_ready = true;
    }
    // During scrolling, unselected cards slide in/out at the edges of this
    // band; at rest it hides the next off-window card completely, so only
    // complete cards are ever shown. The selected card is drawn unclipped on
    // top so its glow/focus ring is never cut.
    let shelf_clip = if all_fit {
        None
    } else {
        let band_half = (half_slots + 1.0) * step - cover_w / 2.0 - 0.75;
        Some(Rect::from_min_max(
            Pos2::new(center_x - band_half, rect.top()),
            Pos2::new(center_x + band_half, rect.bottom()),
        ))
    };
    let focus_zone = app.home.zone == HomeZone::Covers;
    let old_clip = ui.clip_rect();
    // Pass 0 draws the neighbours, pass 1 draws the selected card last so it
    // sits above them.
    for pass in 0..2 {
        for i in 0..count {
            let is_selected = i == selected_index;
            if is_selected != (pass == 1) {
                continue;
            }
            let rel = i as f32 - app.home.scroll;
            if !all_fit && rel.abs() > half_slots + 2.0 {
                continue;
            }
            let scale = if is_selected { zoom } else { 1.0 };
            let iw = cover_w * scale;
            let ih = cover_h * scale;
            let lift = if is_selected { 4.0 } else { 0.0 };
            let item_rect = Rect::from_center_size(
                Pos2::new(center_x + rel * step, strip_top + cover_h / 2.0 - lift),
                Vec2::new(iw, ih),
            );
            if item_rect.right() < rect.left() - 140.0 || item_rect.left() > rect.right() + 140.0 {
                continue;
            }
            let clip = match shelf_clip {
                Some(band) if !is_selected => old_clip.intersect(band),
                _ => old_clip,
            };
            ui.set_clip_rect(clip);
            let clipped_painter = painter.with_clip_rect(clip);
            let response = ui.interact(
                item_rect,
                egui::Id::new(("home-cover", i)),
                Sense::click(),
            );
            draw_cover(
                app,
                ui,
                &clipped_painter,
                item_rect,
                i,
                is_selected,
                response.hovered(),
                focus_zone && is_selected,
            );
            if response.clicked() {
                app.select_game(i);
            }
        }
    }
    ui.set_clip_rect(old_clip);

    // ---- wheel: one notch = one game, accumulated for high-resolution wheels ----
    if count > 1 {
        let scroll = ui.input(|i| {
            // Raw wheel events, before egui smooths them: one notch is one game.
            i.raw
                .events
                .iter()
                .map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => match unit {
                        egui::MouseWheelUnit::Point => delta.y,
                        egui::MouseWheelUnit::Line => delta.y * 40.0,
                        egui::MouseWheelUnit::Page => delta.y * 400.0,
                    },
                    _ => 0.0,
                })
                .sum::<f32>()
        });
        if scroll.abs() > 0.01 {
            app.home.wheel_accum += scroll;
            if app.home.wheel_accum.abs() >= 40.0 {
                let dir = if app.home.wheel_accum < 0.0 { 1 } else { -1 };
                app.change_selection(dir);
                app.home.wheel_accum = 0.0;
            }
        } else {
            app.home.wheel_accum *= 0.82;
            if app.home.wheel_accum.abs() < 0.5 {
                app.home.wheel_accum = 0.0;
            }
        }
        if app.home.wheel_accum.abs() > 0.5 {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    // ---- scroll animation, snapped to the clamped shelf position ----
    let target = view_center;
    let diff = target - app.home.scroll;
    if diff.abs() > 0.0008 {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let factor = 1.0 - (-dt * 13.0).exp();
        app.home.scroll += diff * factor;
        ui.ctx().request_repaint();
    } else {
        app.home.scroll = target;
    }

    // Small keyboard hint, deliberately quiet.
    painter.text(
        Pos2::new(pad, rect.bottom() - 8.0),
        Align2::LEFT_BOTTOM,
        "← → 切换游戏   Enter 游玩   Tab 同时启动   F11 全屏   Esc 返回",
        FontId::new(11.5, FontFamily::Proportional),
        theme::DIM,
    );
}

fn draw_top_bar(
    app: &mut App,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    pad: f32,
    w: f32,
) {
    let count = app.library.games.len();
    let title = "我的游戏库";
    let title_galley = painter.layout_no_wrap(
        title.to_string(),
        FontId::new(17.0, theme::bold()),
        theme::TEXT,
    );
    painter.galley(
        Pos2::new(rect.left() + pad, 28.0),
        title_galley.clone(),
        theme::TEXT,
    );
    let count_text = format!(" · {count} 款");
    painter.text(
        Pos2::new(rect.left() + pad + title_galley.size().x, 28.0 + title_galley.size().y / 2.0),
        Align2::LEFT_CENTER,
        count_text,
        FontId::new(14.0, FontFamily::Proportional),
        theme::MUTED,
    );

    // "全部游戏 ▦" entry, also reachable from the gamepad focus ring.
    let actions = app.home_actions();
    let all_index = actions
        .iter()
        .position(|(a, _)| *a == HomeAction::AllGames)
        .unwrap_or(actions.len().saturating_sub(1));
    let focused = app.home.zone == HomeZone::Actions && app.home.button_focus == all_index;
    let label = "全部游戏";
    let galley = painter.layout_no_wrap(
        label.to_string(),
        FontId::new(14.0, theme::bold()),
        theme::TEXT,
    );
    let icon_w = 18.0;
    let pill_w = galley.size().x + icon_w + 26.0;
    let pill_h = 36.0;
    let pill = Rect::from_min_size(
        Pos2::new(rect.right() - pad - pill_w, 18.0),
        Vec2::new(pill_w, pill_h),
    );

    // "全屏 / 退出全屏" pill to the left of "全部游戏" (F11 / Alt+Enter also work).
    let is_fullscreen = app.fullscreen;
    let fs_label = if is_fullscreen { "退出全屏" } else { "全屏" };
    let fs_galley = painter.layout_no_wrap(
        fs_label.to_string(),
        FontId::new(14.0, theme::bold()),
        theme::TEXT,
    );
    let fs_icon_w = 17.0;
    let fs_pill_w = fs_galley.size().x + fs_icon_w + 26.0;
    let fs_pill = Rect::from_min_size(
        Pos2::new(pill.left() - 10.0 - fs_pill_w, 18.0),
        Vec2::new(fs_pill_w, pill_h),
    );
    let fs_response = ui
        .interact(fs_pill, egui::Id::new("home-fullscreen"), Sense::click())
        .on_hover_text("切换全屏 (F11 / Alt+Enter)");
    let fs_fill = if fs_response.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
    };
    painter.rect_filled(fs_pill, CornerRadius::same(18), fs_fill);
    // Four outward corners for fullscreen, four inward corners when active.
    let cx = fs_pill.left() + 14.0 + fs_icon_w / 2.0;
    let cy = fs_pill.center().y;
    let arm = 3.5;
    let reach = 5.5;
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = Pos2::new(cx + sx * reach, cy + sy * reach);
        let dx = if is_fullscreen { -sx } else { sx };
        let dy = if is_fullscreen { -sy } else { sy };
        painter.line_segment(
            [corner, Pos2::new(corner.x + dx * arm, corner.y)],
            Stroke::new(1.6, theme::TEXT),
        );
        painter.line_segment(
            [corner, Pos2::new(corner.x, corner.y + dy * arm)],
            Stroke::new(1.6, theme::TEXT),
        );
    }
    painter.galley(
        Pos2::new(fs_pill.left() + 14.0 + fs_icon_w + 4.0, cy - fs_galley.size().y / 2.0),
        fs_galley,
        theme::TEXT,
    );
    if fs_response.clicked() {
        app.toggle_fullscreen(ui.ctx());
    }
    let response = ui.interact(pill, egui::Id::new("home-all-games"), Sense::click());
    let fill = if response.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
    };
    painter.rect_filled(pill, CornerRadius::same(18), fill);
    let icon_left = pill.left() + 14.0;
    let icon_top = pill.center().y - 7.0;
    for dx in 0..2 {
        for dy in 0..2 {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(icon_left + dx as f32 * 8.0, icon_top + dy as f32 * 8.0),
                    Vec2::splat(6.0),
                ),
                CornerRadius::same(2),
                theme::TEXT,
            );
        }
    }
    painter.galley(
        Pos2::new(icon_left + icon_w + 2.0, pill.center().y - galley.size().y / 2.0),
        galley,
        theme::TEXT,
    );
    if focused {
        theme::focus_ring(painter, pill, CornerRadius::same(18), theme::ACCENT);
    }
    if response.clicked() {
        app.activate_home(HomeAction::AllGames);
    }
    let _ = w;
}

fn draw_empty(app: &mut App, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect, pad: f32, h: f32) {
    let center_y = h * 0.44;
    painter.text(
        Pos2::new(rect.left() + pad, center_y - 70.0),
        Align2::LEFT_TOP,
        "我的游戏库",
        FontId::new((h * 0.06).clamp(40.0, 68.0), theme::bold()),
        theme::TEXT,
    );
    painter.text(
        Pos2::new(rect.left() + pad, center_y + 14.0),
        Align2::LEFT_TOP,
        "还没有添加游戏。选择游戏 exe，设置封面，就可以开始游玩。",
        FontId::new(16.0, FontFamily::Proportional),
        theme::MUTED,
    );
    let label = "添加游戏";
    let width = button_width(painter, label, ButtonKind::Primary, 52.0);
    let button_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad, center_y + 58.0),
        Vec2::new(width, 52.0),
    );
    let response = ui.interact(button_rect, egui::Id::new("empty-add"), Sense::click());
    draw_pill(
        painter,
        button_rect,
        label,
        ButtonKind::Primary,
        true,
        true,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    if response.clicked() {
        app.open_settings(None);
    }
    painter.text(
        Pos2::new(rect.left() + pad, rect.bottom() - 30.0),
        Align2::LEFT_BOTTOM,
        "也支持从「全部游戏」进入网格后添加",
        FontId::new(12.0, FontFamily::Proportional),
        theme::DIM,
    );
}

fn button_width(painter: &egui::Painter, label: &str, kind: ButtonKind, height: f32) -> f32 {
    let font = FontId::new(
        if kind == ButtonKind::Primary { 16.5 } else { 15.0 },
        theme::bold(),
    );
    let galley = painter.layout_no_wrap(label.to_string(), font, theme::TEXT);
    let pad = if kind == ButtonKind::Primary { 30.0 } else { 22.0 };
    galley.size().x + pad * 2.0 + 2.0
}

#[allow(clippy::too_many_arguments)]
fn draw_pill(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    focused: bool,
    hovered: bool,
    pressed: bool,
) {
    let font = FontId::new(
        if kind == ButtonKind::Primary { 16.5 } else { 15.0 },
        theme::bold(),
    );
    let text_color = if !enabled {
        theme::DIM
    } else if kind == ButtonKind::Primary {
        Color32::from_rgb(16, 19, 10)
    } else if kind == ButtonKind::Danger {
        Color32::from_rgb(30, 10, 9)
    } else {
        theme::TEXT
    };
    let galley = painter.layout_no_wrap(label.to_string(), font, text_color);
    let fill = match kind {
        ButtonKind::Primary => {
            if !enabled {
                Color32::from_rgb(44, 48, 34)
            } else if pressed {
                theme::ACCENT.gamma_multiply(0.86)
            } else if hovered {
                Color32::from_rgb(226, 255, 120)
            } else {
                theme::ACCENT
            }
        }
        ButtonKind::Secondary => {
            if !enabled {
                Color32::from_rgba_unmultiplied(255, 255, 255, 7)
            } else if pressed {
                Color32::from_rgb(44, 49, 57)
            } else if hovered {
                Color32::from_rgb(38, 42, 49)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 16)
            }
        }
        ButtonKind::Ghost => {
            if hovered {
                Color32::from_rgba_unmultiplied(255, 255, 255, 12)
            } else {
                Color32::TRANSPARENT
            }
        }
        ButtonKind::Danger => {
            if !enabled {
                Color32::from_rgb(58, 36, 34)
            } else if pressed {
                theme::DANGER.gamma_multiply(0.84)
            } else if hovered {
                Color32::from_rgb(255, 146, 137)
            } else {
                theme::DANGER
            }
        }
    };
    let radius = CornerRadius::same((rect.height() / 2.0) as u8);
    painter.rect_filled(rect, radius, fill);
    if kind == ButtonKind::Secondary && enabled {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    if focused {
        theme::focus_ring(painter, rect, radius, theme::ACCENT);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cover(
    app: &mut App,
    ui: &egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    index: usize,
    selected: bool,
    hovered: bool,
    focus_zone: bool,
) {
    let radius = CornerRadius::same(10);
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 8.0)).expand(2.0),
        radius,
        Color32::from_black_alpha(if selected { 120 } else { 70 }),
    );
    let game = app.library.games[index].clone();
    let texture = if rect.intersects(ui.clip_rect()) {
        app.covers.texture(&game.cover, Kind::Cover)
    } else {
        None
    };
    match texture {
        Some(texture) => {
            let image = egui::Image::new(egui::load::SizedTexture::new(
                texture.id(),
                texture.size_vec2(),
            ))
            .corner_radius(radius)
            .fit_to_exact_size(rect.size());
            image.paint_at(ui, rect);
        }
        None => {
            theme::gradient_v(
                painter,
                rect,
                Color32::from_rgb(38, 42, 50),
                Color32::from_rgb(19, 21, 25),
            );
            let initial = game
                .display_name()
                .chars()
                .next()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "?".to_string());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                initial,
                FontId::new((rect.height() * 0.26).clamp(24.0, 48.0), theme::bold()),
                Color32::from_rgba_unmultiplied(214, 255, 74, 90),
            );
        }
    }
    if hovered && !selected {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 120)),
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        if focus_zone {
            painter.rect_stroke(
                rect.expand(7.0),
                CornerRadius::same(15),
                Stroke::new(5.0, Color32::from_rgba_unmultiplied(214, 255, 74, 34)),
                egui::StrokeKind::Outside,
            );
        }
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(2.5, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.expand(3.0),
            CornerRadius::same(12),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(214, 255, 74, 90)),
            egui::StrokeKind::Outside,
        );
    }
}

fn fit_title_size(ui: &egui::Ui, text: &str, max_width: f32, start: f32) -> f32 {
    let mut size = start;
    while size > 30.0 {
        let galley = ui.painter().layout_no_wrap(
            text.to_string(),
            FontId::new(size, theme::bold()),
            theme::TEXT,
        );
        if galley.size().x <= max_width {
            break;
        }
        size -= 2.0;
    }
    size
}