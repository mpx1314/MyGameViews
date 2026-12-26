//! Visual language: dark, image-first, one accent color.
//! Fonts are loaded from the Windows system font directory at runtime; no font
//! files are bundled, but Chinese titles and paths render correctly.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontFamily, FontId, Pos2, Rect, Response,
    Sense, Stroke, Vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(9, 10, 13);
pub const PANEL: Color32 = Color32::from_rgb(17, 19, 23);
pub const SURFACE: Color32 = Color32::from_rgb(27, 30, 36);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(36, 40, 47);
pub const TEXT: Color32 = Color32::from_rgb(243, 245, 247);
pub const MUTED: Color32 = Color32::from_rgb(154, 161, 170);
pub const DIM: Color32 = Color32::from_rgb(104, 111, 121);
pub const ACCENT: Color32 = Color32::from_rgb(214, 255, 74);
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(39, 46, 13, 46);
pub const DANGER: Color32 = Color32::from_rgb(255, 120, 110);
pub const LINE: Color32 = Color32::from_rgb(40, 43, 50);

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn font_bytes(file: &str) -> Option<Vec<u8>> {
    let windir = std::env::var_os("WINDIR")
        .map(|w| std::path::PathBuf::from(w))
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let path = windir.join("Fonts").join(file);
    std::fs::read(path).ok()
}

/// Load a CJK-capable system font and install a bold family. Falls back to the
/// bundled default fonts if no system font can be read (Latin still renders).
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular_candidates = [
        ("msyh.ttc", 0u32),
        ("msyh.ttf", 0),
        ("simhei.ttf", 0),
        ("Deng.ttf", 0),
        ("simsun.ttc", 0),
    ];
    let mut regular_installed = false;
    for (file, index) in regular_candidates {
        if let Some(bytes) = font_bytes(file) {
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert("cjk".to_owned(), Arc::new(data));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            regular_installed = true;
            break;
        }
    }

    let bold_candidates = [("msyhbd.ttc", 0u32), ("msyhbd.ttf", 0), ("simhei.ttf", 0)];
    let mut bold_installed = false;
    for (file, index) in bold_candidates {
        if let Some(bytes) = font_bytes(file) {
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert("cjk_bold".to_owned(), Arc::new(data));
            fonts.families.insert(
                bold(),
                vec!["cjk_bold".to_owned(), "cjk".to_owned()],
            );
            bold_installed = true;
            break;
        }
    }
    if !bold_installed {
        let mut chain = vec!["cjk".to_owned()];
        if let Some(default_chain) = fonts.families.get(&FontFamily::Proportional) {
            chain = default_chain.clone();
        }
        if regular_installed {
            chain.insert(0, "cjk".to_owned());
        }
        fonts.families.insert(bold(), chain);
    }
    ctx.set_fonts(fonts);

    // egui 0.38 keeps separate light and dark styles and follows the system
    // theme by default. The library has exactly one (dark) look, so pin it and
    // write the style into both slots.
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.global_style()).clone();
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(12, 13, 16);
    visuals.faint_bg_color = Color32::from_rgb(21, 23, 28);
    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = PANEL;
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = Color32::from_rgb(46, 51, 59);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(46, 51, 59);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(72, 78, 88));
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.window_stroke = Stroke::new(1.0, LINE);
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size.y = 30.0;
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(22.0, bold()),
    );
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::new(15.5, FontFamily::Proportional));
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(15.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

/// Paint a horizontal color ramp.
pub fn gradient_h(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paint a vertical color ramp.
pub fn gradient_v(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// UV rectangle that fills `rect` like CSS `background-size: cover`.
pub fn cover_uv(texture: Vec2, rect: Rect, anchor_right: bool) -> Rect {
    if texture.x <= 0.0 || texture.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let scale = (rect.width() / texture.x).max(rect.height() / texture.y);
    let visible = Vec2::new(
        rect.width() / scale / texture.x,
        rect.height() / scale / texture.y,
    );
    let u0 = if anchor_right {
        1.0 - visible.x
    } else {
        (1.0 - visible.x) * 0.5
    };
    let v0 = (1.0 - visible.y) * 0.5;
    Rect::from_min_max(
        Pos2::new(u0, v0),
        Pos2::new(u0 + visible.x, v0 + visible.y),
    )
}

/// Fit the whole texture inside `rect` (like CSS `object-fit: contain`),
/// centered, preserving its aspect ratio so nothing is cropped.
pub fn contain_rect(texture: Vec2, rect: Rect) -> Rect {
    if texture.x <= 0.0 || texture.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return rect;
    }
    let scale = (rect.width() / texture.x).min(rect.height() / texture.y);
    let size = Vec2::new(texture.x * scale, texture.y * scale);
    Rect::from_center_size(rect.center(), size)
}

pub fn focus_ring(painter: &egui::Painter, rect: Rect, radius: CornerRadius, color: Color32) {
    painter.rect_stroke(
        rect.expand(3.0),
        radius,
        Stroke::new(2.0, color),
        egui::StrokeKind::Outside,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    /// Destructive confirmation inside dialogs (solid warning red).
    Danger,
}

pub struct ButtonSpec<'a> {
    pub label: &'a str,
    pub kind: ButtonKind,
    pub enabled: bool,
    pub focused: bool,
    pub height: f32,
}

/// A hand-painted pill button: one solid accent button per screen, quiet
/// secondary buttons, and a clearly visible focus ring.
pub fn action_button(ui: &mut egui::Ui, spec: ButtonSpec<'_>) -> Response {
    let font = FontId::new(
        if spec.kind == ButtonKind::Primary { 16.5 } else { 15.0 },
        bold(),
    );
    let text_color = if !spec.enabled {
        DIM
    } else if spec.kind == ButtonKind::Primary {
        Color32::from_rgb(16, 19, 10)
    } else if spec.kind == ButtonKind::Danger {
        Color32::from_rgb(30, 10, 9)
    } else {
        TEXT
    };
    let galley = ui
        .painter()
        .layout_no_wrap(spec.label.to_string(), font, text_color);
    let pad_x = match spec.kind {
        ButtonKind::Primary => 30.0,
        ButtonKind::Danger => 26.0,
        _ => 22.0,
    };
    let size = Vec2::new(galley.size().x + pad_x * 2.0, spec.height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = if spec.enabled {
        response
    } else {
        response.on_hover_cursor(egui::CursorIcon::NotAllowed)
    };
    let hovered = spec.enabled && response.hovered();
    let pressed = spec.enabled && response.is_pointer_button_down_on();
    let fill = match spec.kind {
        ButtonKind::Primary => {
            if pressed {
                ACCENT.gamma_multiply(0.86)
            } else if hovered {
                Color32::from_rgb(226, 255, 120)
            } else {
                ACCENT
            }
        }
        ButtonKind::Secondary => {
            if pressed {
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
            if pressed {
                DANGER.gamma_multiply(0.84)
            } else if hovered {
                Color32::from_rgb(255, 146, 137)
            } else {
                DANGER
            }
        }
    };
    let radius = CornerRadius::same((spec.height / 2.0) as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    if spec.kind == ButtonKind::Secondary {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        text_color,
    );
    if spec.focused {
        focus_ring(painter, rect, radius, ACCENT);
    }
    response
}

/// Width of a label + value pair, for deciding whether it fits on screen.
pub fn meta_width(painter: &egui::Painter, label: &str, value: &str) -> f32 {
    let label_w = painter
        .layout_no_wrap(
            label.to_string(),
            FontId::new(12.5, FontFamily::Proportional),
            MUTED,
        )
        .size()
        .x;
    let value_w = painter
        .layout_no_wrap(value.to_string(), FontId::new(14.0, bold()), TEXT)
        .size()
        .x;
    label_w + 7.0 + value_w
}

/// Small text label + value pair used for the play records line.
pub fn meta_pair(
    painter: &egui::Painter,
    pos: Pos2,
    label: &str,
    value: &str,
    align_right: bool,
) -> f32 {
    let label_galley = painter.layout_no_wrap(
        label.to_string(),
        FontId::new(12.5, FontFamily::Proportional),
        MUTED,
    );
    let value_galley = painter.layout_no_wrap(
        value.to_string(),
        FontId::new(14.0, bold()),
        TEXT,
    );
    let gap = 7.0;
    let total = label_galley.size().x + gap + value_galley.size().x;
    let x = if align_right { pos.x - total } else { pos.x };
    let y = pos.y;
    painter.galley(Pos2::new(x, y - label_galley.size().y / 2.0), label_galley.clone(), MUTED);
    painter.galley(
        Pos2::new(x + label_galley.size().x + gap, y - value_galley.size().y / 2.0),
        value_galley,
        TEXT,
    );
    total
}

/// Truncate text with an ellipsis so it fits `max_width`.
pub fn ellipsize(ui: &egui::Ui, text: &str, font: FontId, max_width: f32) -> String {
    let painter = ui.painter();
    if painter.layout_no_wrap(text.to_string(), font.clone(), TEXT).size().x <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if painter
            .layout_no_wrap(candidate.clone(), font.clone(), TEXT)
            .size()
            .x
            <= max_width
        {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let take = lo.saturating_sub(1).max(1);
    chars[..take].iter().collect::<String>() + "…"
}

pub fn centered_text(
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    painter.text(center, Align2::CENTER_CENTER, text, font, color);
}