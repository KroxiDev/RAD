use eframe::egui::{self, epaint::ClippedShape, layers::ShapeIdx};

const DURATION: f64 = 0.2;

#[derive(Clone, Copy)]
pub(super) enum Region {
    Panel,
    Screen,
}

#[derive(Default)]
pub(super) struct Slide {
    view: Option<(bool, egui::Rect, f32)>,
    current: Vec<ClippedShape>,
    motion: Option<Motion>,
}

struct Motion {
    start: f64,
    entering: bool,
    reversed: bool,
    outgoing: Vec<ClippedShape>,
}

#[derive(Clone, Copy)]
struct Pose {
    x: f32,
    opacity: f32,
}

impl Slide {
    fn update(&mut self, ui: &egui::Ui, open: bool, now: f64) {
        let clip = ui.clip_rect();
        let scale = ui.pixels_per_point();
        if let Some((previous, bounds, pixels)) = self.view {
            if bounds != clip || pixels != scale {
                self.motion = None;
                self.current.clear();
            } else if previous != open {
                let mut next = Motion {
                    start: now,
                    entering: open,
                    reversed: false,
                    outgoing: std::mem::take(&mut self.current),
                };
                if let Some(old) = self
                    .motion
                    .as_ref()
                    .filter(|old| now - old.start < DURATION)
                {
                    next.start -= DURATION - (now - old.start);
                    next.entering = old.entering;
                    next.reversed = !old.reversed;
                }
                self.motion = Some(next);
            }
        }
        self.view = Some((open, clip, scale));
        if self
            .motion
            .as_ref()
            .is_some_and(|m| now - m.start >= DURATION)
        {
            self.motion = None;
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        region: Region,
        open: bool,
        render: impl FnOnce(&mut egui::Ui) -> bool,
    ) {
        let now = ui.input(|i| i.time);
        self.update(ui, open, now);
        let incoming = self
            .motion
            .as_ref()
            .map(|motion| motion.paint_outgoing(ui, region, now));
        let clip = ui.clip_rect();
        let layer = ui.layer_id();
        let start = ui
            .ctx()
            .graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0));
        if incoming.is_some_and(|p| p.opacity <= 0.1) {
            let opacity = ui.opacity();
            ui.disable();
            ui.set_opacity(opacity);
        }
        let changed = render(ui) != open;
        let freeze = changed && !self.current.is_empty();
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            let range = start..list.next_idx().0;
            if freeze {
                for index in range {
                    list.reset_shape(ShapeIdx(index));
                }
                return;
            }
            self.current.clear();
            self.current.extend(list.all_entries().skip(start).cloned());
            if let Some(pose) = incoming {
                for index in range {
                    list.mutate_shape(ShapeIdx(index), |s| pose.apply(s, clip));
                }
            }
        });
        if freeze {
            incoming
                .unwrap_or(Pose { x: 0., opacity: 1. })
                .paint(ui, &self.current);
        }
        if changed {
            ui.ctx().request_repaint();
        }
    }
}

impl Motion {
    fn paint_outgoing(&self, ui: &egui::Ui, region: Region, now: f64) -> Pose {
        let (mut depart, mut arrive) = self.poses(now);
        if matches!(region, Region::Screen) {
            let area = ui.max_rect();
            ui.painter().rect_filled(area, 0., ui.visuals().panel_fill);
            ui.painter().rect_filled(
                area.with_max_y(area.top() + super::bar::HEIGHT),
                0.,
                ui.visuals().window_fill,
            );
            arrive.opacity /= arrive.opacity + depart.opacity;
            depart.opacity = 1. - arrive.opacity;
        }
        depart.paint(ui, &self.outgoing);
        ui.ctx().request_repaint();
        arrive
    }

    fn poses(&self, now: f64) -> (Pose, Pose) {
        let elapsed = ((now - self.start) / DURATION).clamp(0., 1.) as f32;
        let time = if self.reversed { 1. - elapsed } else { elapsed };
        let outgoing = ease(time / 0.405, [0.4, 0.02, 0.56, 1.]);
        let incoming = ease((time - 0.285) / 0.715, [0.21, 0.53, 0.3, 1.]);
        let departing = Pose {
            x: outgoing * if self.entering { -8. } else { 14. },
            opacity: 1. - outgoing,
        };
        let (offset, opacity) = if incoming < 0.49 {
            let progress = incoming / 0.49;
            (1. - 0.54 * progress, 0.86 * progress)
        } else {
            let remaining = (1. - incoming) / 0.51;
            (0.46 * remaining, 1. - 0.14 * remaining)
        };
        let arriving = Pose {
            x: offset * if self.entering { 14. } else { -8. },
            opacity,
        };
        if self.reversed {
            (arriving, departing)
        } else {
            (departing, arriving)
        }
    }
}

fn ease(time: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    if time <= 0. || time >= 1. {
        return time.clamp(0., 1.);
    }
    let cubic = |t: f32, a, b| {
        let s = 1. - t;
        3. * t * s * (s * a + t * b) + t * t * t
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..10 {
        let mid = (low + high) / 2.;
        if cubic(mid, x1, x2) < time {
            low = mid;
        } else {
            high = mid;
        }
    }
    cubic((low + high) / 2., y1, y2)
}

impl Pose {
    fn apply(&self, item: &mut ClippedShape, bounds: egui::Rect) {
        if self.opacity == 0. {
            item.shape = egui::Shape::Noop;
            return;
        }
        let offset = egui::vec2(self.x, 0.);
        item.clip_rect = item.clip_rect.translate(offset).intersect(bounds);
        item.shape.translate(offset);
        let opacity = self.opacity;
        if let egui::Shape::Text(text) = &mut item.shape {
            text.opacity_factor *= opacity;
        } else {
            egui::epaint::shape_transform::adjust_colors(&mut item.shape, move |c| {
                if *c != egui::Color32::PLACEHOLDER {
                    *c = c.gamma_multiply(opacity);
                }
            });
        }
    }

    fn paint(&self, ui: &egui::Ui, snapshot: &[ClippedShape]) {
        if self.opacity == 0. {
            return;
        }
        let textures = ui.ctx().tex_manager();
        let bounds = ui.clip_rect();
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(ui.layer_id());
            let textures = textures.read();
            for item in snapshot {
                let id = item.shape.texture_id();
                if id != egui::TextureId::default() && textures.meta(id).is_none() {
                    continue;
                }
                let mut item = item.clone();
                self.apply(&mut item, bounds);
                list.add(item.clip_rect, item.shape);
            }
        });
    }
}
