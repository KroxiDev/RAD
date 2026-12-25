use crate::{native::PictureRead, preview::Pixels};
use eframe::egui::{self, Color32, ColorImage, TextureHandle};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const SPARE_BYTES: usize = 8 * 1024 * 1024;
const FADE: f64 = 0.15;
const AHEAD_BATCH: usize = 8;
const LARGEST_PICTURE: usize = (256 * 256 + GRAY_SIDE * GRAY_SIDE) * 4;
const GRAY_SIDE: usize = 128;

pub(super) struct Picture {
    color: TextureHandle,
    gray: TextureHandle,
}
impl Picture {
    pub(super) fn load(ctx: &egui::Context, name: &str, pixels: &Pixels) -> Self {
        let color = ColorImage::from_rgba_unmultiplied(pixels.size, &pixels.rgba);
        let gray = gray_copy(&color);
        Self {
            color: ctx.load_texture(name, color, Default::default()),
            gray: ctx.load_texture(format!("{name}:gray"), gray, Default::default()),
        }
    }
    pub(super) fn color(&self) -> &TextureHandle {
        &self.color
    }
    pub(super) fn gray(&self) -> &TextureHandle {
        &self.gray
    }
    fn bytes(&self) -> usize {
        self.color.byte_size() + self.gray.byte_size()
    }
}
fn gray_copy(image: &ColorImage) -> ColorImage {
    let [width, height] = image.size;
    let step = width.max(height).div_ceil(GRAY_SIDE).max(1);
    let size = [width.div_ceil(step), height.div_ceil(step)];
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for top in (0..height).step_by(step) {
        for left in (0..width).step_by(step) {
            let mut sum = [0; 4];
            let mut count = 0;
            for y in top..(top + step).min(height) {
                for x in left..(left + step).min(width) {
                    let pixel = image.pixels[y * width + x].to_array();
                    sum = std::array::from_fn(|c| sum[c] + usize::from(pixel[c]));
                    count += 1;
                }
            }
            let [r, g, b, a] = sum.map(|total| (total / count) as u8);
            pixels.push(gray(Color32::from_rgba_premultiplied(r, g, b, a)));
        }
    }
    ColorImage::new(size, pixels)
}
pub(super) fn gray(color: Color32) -> Color32 {
    let [r, g, b, a] = color.to_array().map(f32::from);
    let luma = (0.299 * r + 0.587 * g + 0.114 * b).round() as u8;
    Color32::from_rgba_premultiplied(luma, luma, luma, a as u8)
}

pub(super) struct Pictures {
    spare: usize,
    held: BTreeMap<String, Held>,
    asked: BTreeSet<String>,
    broken: BTreeSet<String>,
    /// Counts the times the wanted pictures were stated; the lowest mark goes first.
    tick: u64,
}
struct Held {
    picture: Picture,
    wanted: u64,
    fade_from: Option<f64>,
}
impl Default for Pictures {
    fn default() -> Self {
        Self::new(SPARE_BYTES)
    }
}
impl Pictures {
    pub(super) fn new(spare: usize) -> Self {
        Self {
            spare,
            held: BTreeMap::new(),
            asked: BTreeSet::new(),
            broken: BTreeSet::new(),
            tick: 0,
        }
    }
    pub(super) fn get(&self, reference: &str, now: f64) -> Option<(&Picture, f32)> {
        let held = self.held.get(reference)?;
        let shown = held
            .fade_from
            .map_or(1., |from| ((now - from) / FADE).clamp(0., 1.));
        Some((&held.picture, shown as f32))
    }
    pub(super) fn broken(&self, reference: &str) -> bool {
        self.broken.contains(reference)
    }
    pub(super) fn fading(&self, now: f64) -> bool {
        self.held
            .values()
            .any(|held| held.fade_from.is_some_and(|from| now - from < FADE))
    }
    pub(super) fn next(
        &mut self,
        shown: &[PictureRead],
        nearby: &[PictureRead],
    ) -> Vec<PictureRead> {
        self.tick += 1;
        let on_show: BTreeSet<&str> = shown.iter().map(|p| p.reference.as_str()).collect();
        let close: BTreeSet<&str> = nearby.iter().map(|p| p.reference.as_str()).collect();
        for reference in on_show.iter().chain(&close) {
            if let Some(held) = self.held.get_mut(*reference) {
                held.wanted = self.tick;
            }
        }
        self.let_go(&on_show, &close);
        self.broken.retain(|reference| {
            on_show.contains(reference.as_str()) || close.contains(reference.as_str())
        });
        let mut chosen = BTreeSet::new();
        let mut missing = |picture: &&PictureRead| {
            !self.held.contains_key(&picture.reference)
                && !self.asked.contains(&picture.reference)
                && chosen.insert(picture.reference.clone())
        };
        let mut batch: Vec<PictureRead> = shown.iter().filter(&mut missing).cloned().collect();
        let nearby_bytes: usize = close
            .iter()
            .filter(|reference| !on_show.contains(*reference))
            .filter_map(|reference| self.held.get(*reference))
            .map(|held| held.picture.bytes())
            .sum();
        if batch.is_empty() && nearby_bytes < self.spare {
            let fit = ((self.spare - nearby_bytes) / LARGEST_PICTURE).clamp(1, AHEAD_BATCH);
            batch = nearby
                .iter()
                .filter(&mut missing)
                .take(fit)
                .cloned()
                .collect();
        }
        batch
    }
    pub(super) fn asked(&mut self, batch: &[PictureRead]) {
        self.asked
            .extend(batch.iter().map(|picture| picture.reference.clone()));
    }
    fn let_go(&mut self, on_show: &BTreeSet<&str>, close: &BTreeSet<&str>) {
        let mut spare: usize = self
            .held
            .iter()
            .filter(|(reference, _)| !on_show.contains(reference.as_str()))
            .map(|(_, held)| held.picture.bytes())
            .sum();
        while spare > self.spare {
            let Some(oldest) = self
                .held
                .iter()
                .filter(|(reference, _)| {
                    !on_show.contains(reference.as_str()) && !close.contains(reference.as_str())
                })
                .min_by_key(|(_, held)| held.wanted)
                .map(|(reference, _)| reference.clone())
            else {
                break;
            };
            spare -= self
                .held
                .remove(&oldest)
                .map_or(0, |held| held.picture.bytes());
        }
    }
    pub(super) fn arrived(&mut self, reference: String, picture: Picture, fade_from: Option<f64>) {
        self.broken.remove(&reference);
        self.held.insert(
            reference,
            Held {
                picture,
                wanted: self.tick,
                fade_from,
            },
        );
    }
    pub(super) fn failed(&mut self, reference: String) {
        self.broken.insert(reference);
    }
    pub(super) fn changed(&mut self) {
        self.asked.clear();
    }
}
