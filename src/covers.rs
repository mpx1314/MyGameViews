//! Asynchronous cover/banner loading with a disk thumbnail cache.
//!
//! Decoding happens on two worker threads. The UI only requests images for
//! the current item, its neighbours and visible grid cells. Textures are
//! uploaded on the UI thread when a decode finishes.

use eframe::egui::{self, TextureHandle, Vec2};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Cover,
    Banner,
}

impl Kind {
    fn max_side(self) -> u32 {
        match self {
            Kind::Cover => 560,
            Kind::Banner => 1920,
        }
    }
    fn tag(self) -> &'static str {
        match self {
            Kind::Cover => "cover",
            Kind::Banner => "banner",
        }
    }
}

struct Job {
    key: String,
    path: PathBuf,
    kind: Kind,
    cache_path: PathBuf,
}

struct Decoded {
    key: String,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

enum Entry {
    Loading,
    Ready(TextureHandle, Vec2),
    Failed,
}

pub struct ImageStore {
    jobs: Sender<Job>,
    results: Receiver<Result<Decoded, String>>,
    entries: HashMap<String, Entry>,
    order: VecDeque<String>,
}

impl ImageStore {
    pub fn new(cache_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&cache_dir);
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let (result_tx, result_rx) = mpsc::channel::<Result<Decoded, String>>();
        for n in 0..2 {
            let rx = job_rx.clone();
            let tx = result_tx.clone();
            thread::Builder::new()
                .name(format!("cover-loader-{n}"))
                .spawn(move || loop {
                    let job = match rx.lock() {
                        Ok(guard) => guard.recv(),
                        Err(_) => return,
                    };
                    let Ok(job) = job else {
                        return;
                    };
                    let result = load_job(job);
                    if tx.send(result).is_err() {
                        return;
                    }
                })
                .ok();
        }
        Self {
            jobs: job_tx,
            results: result_rx,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut any = false;
        while let Ok(result) = self.results.try_recv() {
            any = true;
            match result {
                Ok(decoded) => {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [decoded.width, decoded.height],
                        &decoded.rgba,
                    );
                    let size = Vec2::new(decoded.width as f32, decoded.height as f32);
                    let texture = ctx.load_texture(
                        format!("image:{}", decoded.key),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.entries
                        .insert(decoded.key, Entry::Ready(texture, size));
                }
                Err(key) => {
                    self.entries.insert(key, Entry::Failed);
                }
            }
        }
        while self.entries.len() > 180 {
            if let Some(key) = self.order.pop_front() {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
        if any {
            ctx.request_repaint();
        }
        if self.entries.values().any(|e| matches!(e, Entry::Loading)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    /// Request (or return) the texture for an image path. Returns `None` while
    /// the image is still being decoded.
    pub fn texture(&mut self, path: &str, kind: Kind) -> Option<TextureHandle> {
        let path = path.trim();
        if path.is_empty() {
            return None;
        }
        let key = format!("{}:{}", kind.tag(), path);
        match self.entries.get(&key) {
            Some(Entry::Ready(texture, _)) => return Some(texture.clone()),
            Some(Entry::Loading) | Some(Entry::Failed) => return None,
            None => {}
        }
        let source = Path::new(path);
        if !source.is_file() {
            self.entries.insert(key.clone(), Entry::Failed);
            return None;
        }
        let cache_path = cache_path_for(source, kind);
        self.entries.insert(key.clone(), Entry::Loading);
        self.order.push_back(key.clone());
        if self
            .jobs
            .send(Job {
                key,
                path: source.to_path_buf(),
                kind,
                cache_path,
            })
            .is_err()
        {
            // Worker threads are gone; fail quietly instead of blocking the UI.
        }
        None
    }

    pub fn size(&self, path: &str, kind: Kind) -> Option<Vec2> {
        let key = format!("{}:{}", kind.tag(), path.trim());
        match self.entries.get(&key) {
            Some(Entry::Ready(_, size)) => Some(*size),
            _ => None,
        }
    }
}

fn cache_path_for(source: &Path, kind: Kind) -> PathBuf {
    let key = crate::storage::cover_cache_key(source);
    let dir = crate::storage::Paths::resolve().cover_cache_dir();
    dir.join(format!("{}-{}-{}.png", kind.tag(), key, kind.max_side()))
}

fn load_job(job: Job) -> Result<Decoded, String> {
    let cached = job
        .cache_path
        .is_file()
        .then(|| image::open(&job.cache_path).ok())
        .flatten();
    let image = match cached {
        Some(image) => image,
        None => {
            let reader = image::ImageReader::open(&job.path)
                .map_err(|e| format!("{}: {e}", job.path.display()))?
                .with_guessed_format()
                .map_err(|e| format!("{}: {e}", job.path.display()))?;
            let image = reader
                .decode()
                .map_err(|e| format!("{}: {e}", job.path.display()))?;
            let image = resize_to_max(image, job.kind.max_side());
            if let Some(parent) = job.cache_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = image.save(&job.cache_path);
            image
        }
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Decoded {
        key: job.key,
        width: width as usize,
        height: height as usize,
        rgba: rgba.into_raw(),
    })
}

fn resize_to_max(image: image::DynamicImage, max_side: u32) -> image::DynamicImage {
    let (w, h) = (image.width(), image.height());
    let longest = w.max(h);
    if longest <= max_side || longest == 0 {
        return image;
    }
    let scale = max_side as f32 / longest as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    image.resize_exact(nw, nh, image::imageops::FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_changes_with_content_metadata() {
        let dir = std::env::temp_dir().join(format!(
            "mygameviews-cache-{}-{}",
            std::process::id(),
            crate::model::unix_now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        std::fs::write(&file, b"123").unwrap();
        let first = crate::storage::cover_cache_key(&file);
        std::fs::write(&file, b"123456").unwrap();
        let second = crate::storage::cover_cache_key(&file);
        assert_ne!(first, second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resize_keeps_aspect_ratio_and_caps_long_side() {
        let image = image::DynamicImage::new_rgb8(2000, 1000);
        let resized = resize_to_max(image, 500);
        assert_eq!(resized.width(), 500);
        assert_eq!(resized.height(), 250);
    }

    #[test]
    fn small_images_are_not_upscaled() {
        let image = image::DynamicImage::new_rgba8(320, 480);
        let resized = resize_to_max(image, 560);
        assert_eq!(resized.width(), 320);
        assert_eq!(resized.height(), 480);
    }
}