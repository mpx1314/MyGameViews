#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod args;
mod covers;
mod format;
mod input;
mod launch;
mod matching;
mod model;
mod procs;
mod storage;
mod theme;
mod tracker;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("我的游戏库")
            .with_app_id("MyGameViews")
            .with_inner_size([1600.0, 900.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_maximized(true)
            .with_icon(std::sync::Arc::new(app_icon())),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "MyGameViews",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc)))
        }),
    )
}

/// Bundled app icon (also embedded into the exe resources by `build.rs`).
fn app_icon() -> egui::IconData {
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon-256.png")) {
        let rgba = img.to_rgba8();
        return egui::IconData {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
        };
    }
    fallback_icon()
}

/// Tiny procedural fallback if the bundled icon cannot be decoded.
fn fallback_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let center = 31.5f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (fx - center).abs() - 22.0;
            let dy = (fy - center).abs() - 22.0;
            let inside = dx <= 0.0 || dy <= 0.0 || (dx * dx + dy * dy).sqrt() <= 10.0;
            if !inside {
                continue;
            }
            let mut color = [13u8, 15, 19, 255];
            if point_in_triangle(fx, fy, (24.0, 17.0), (24.0, 47.0), (48.0, 32.0)) {
                color = [214, 255, 74, 255];
            }
            let i = (y * SIZE + x) * 4;
            rgba[i..i + 4].copy_from_slice(&color);
        }
    }
    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn point_in_triangle(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    fn sign(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
        (px - b.0) * (a.1 - b.1) - (a.0 - b.0) * (py - b.1)
    }
    let d1 = sign(px, py, a, b);
    let d2 = sign(px, py, b, c);
    let d3 = sign(px, py, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}