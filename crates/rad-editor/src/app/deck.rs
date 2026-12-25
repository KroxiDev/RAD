use super::{
    App, Drag, FolderMove,
    look::{Icon, KEY_RADIUS, KeyMark, Look, icon_button, paint_icon, paint_mark, single_line},
    pictures::{Picture, gray},
    string, tr,
};
use eframe::egui::{
    self, Color32, CornerRadius, Stroke, StrokeKind, epaint::shape_transform::adjust_colors,
};
use rad_api::{ResolvedText, TextPosition, Usability};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use crate::session::KeyView;
const GAP_RATIO: f32 = 0.126;
const BEZEL_RATIO: f32 = 0.185;
const HEADING: f32 = 36.;
const FOOTER: f32 = 25.;
const SPACING: f32 = 19.;
const UNUSABLE_LIGHT: f32 = 0.3;
const BEHIND_SYMBOL_LIGHT: f32 = 0.22;
const UNPLUGGED_SIDE: f32 = 54.;
const BROKEN_IMAGE_SIDE: f32 = 52.;
const SYMBOL_HOLD: Duration = Duration::from_secs(3);
const SYMBOL_FADE: Duration = Duration::from_millis(250);

fn key_radius(rect: egui::Rect) -> u8 {
    (rect.height() * 0.15).round() as u8
}

pub(super) fn native_icon(appearance: &serde_json::Value) -> Option<rad_api::NativeIcon> {
    match appearance["native_icon"].as_str() {
        Some("sleep") => Some(rad_api::NativeIcon::Sleep),
        Some("brightness") => Some(rad_api::NativeIcon::Brightness),
        Some("folder") => Some(rad_api::NativeIcon::Folder),
        Some("return") => Some(rad_api::NativeIcon::Return),
        _ => None,
    }
}

pub(super) struct DropHint {
    key: egui::Rect,
    label: String,
}

enum KeyDrop {
    Swap,
    Enter { folder: String, label: String },
    Unknown,
}

#[derive(Default)]
pub(super) struct UnavailableSymbols(BTreeMap<String, Instant>);

impl UnavailableSymbols {
    pub(super) fn show(&mut self, button: String) {
        self.0.insert(button, Instant::now());
    }
    fn retain(&mut self, unusable: impl Fn(&str) -> bool) {
        self.0.retain(|button, since| {
            since.elapsed() < SYMBOL_HOLD + SYMBOL_FADE && unusable(button)
        });
    }
    fn opacity(&self, button: &str) -> f32 {
        self.0.get(button).map_or(0., |since| {
            let fading = since.elapsed().saturating_sub(SYMBOL_HOLD);
            1. - fading.div_duration_f32(SYMBOL_FADE).min(1.)
        })
    }
    fn next_change(&self) -> Option<Duration> {
        self.0
            .values()
            .map(|since| SYMBOL_HOLD.saturating_sub(since.elapsed()))
            .min()
    }
}

#[derive(Clone, Copy)]
pub(super) enum Cover<'a> {
    Plain,
    Picture(&'a egui::TextureHandle, f32),
    Native(rad_api::NativeIcon),
    Broken,
}

impl<'a> Cover<'a> {
    pub(super) fn picture((picture, shown): (&'a Picture, f32), unusable: bool) -> Self {
        let texture = if unusable {
            picture.gray()
        } else {
            picture.color()
        };
        Self::Picture(texture, shown)
    }
    fn behind_text(self) -> Option<f32> {
        match self {
            Self::Picture(_, shown) => Some(shown),
            Self::Native(_) => Some(1.),
            Self::Plain | Self::Broken => None,
        }
    }
}

pub(super) struct GridFace<'a> {
    pub fill: Color32,
    pub text: ResolvedText<'a>,
    pub cover: Cover<'a>,
    pub broken: bool,
    pub stale: bool,
}

pub(super) fn text_or_name<'a>(
    text: ResolvedText<'a>,
    own: &'a str,
    name: &'a str,
) -> ResolvedText<'a> {
    ResolvedText {
        text: [text.text, own, name]
            .into_iter()
            .find(|text| !text.is_empty())
            .unwrap_or_default(),
        position: match text.position {
            TextPosition::Hidden => TextPosition::Bottom,
            position => position,
        },
        ..text
    }
}

pub(super) fn paint_key(
    ui: &egui::Ui,
    fill: Color32,
    rect: egui::Rect,
    text: ResolvedText<'_>,
    grid: bool,
    cover: Cover<'_>,
) {
    paint_cover(ui, fill, rect, text, cover);
    if matches!(cover, Cover::Broken) {
        let mark = (KeyMark::BrokenImage, BROKEN_IMAGE_SIDE);
        paint_mark_above_text(ui, rect, text, grid, mark);
    } else {
        paint_text(ui, rect, text, grid, cover.behind_text());
    }
}

pub(super) fn paint_warning(ui: &egui::Ui, rect: egui::Rect) {
    let unit = rect.height() / 96.;
    let corner = egui::Rect::from_min_size(
        rect.min + egui::vec2(64., 0.) * unit,
        egui::Vec2::splat(32. * unit),
    );
    paint_mark(ui.painter(), corner, KeyMark::Warning);
}

fn paint_unusable(ui: &egui::Ui, rect: egui::Rect, face: &GridFace<'_>, symbol: f32) {
    let light = UNUSABLE_LIGHT + (BEHIND_SYMBOL_LIGHT - UNUSABLE_LIGHT) * symbol;
    recolor(
        ui,
        move |color| dimmed(color, light),
        || paint_cover(ui, face.fill, rect, face.text, face.cover),
    );
    recolor(
        ui,
        move |color| dimmed(color, UNUSABLE_LIGHT).gamma_multiply(1. - symbol),
        || {
            paint_text(ui, rect, face.text, true, face.cover.behind_text());
        },
    );
    if symbol > 0. {
        recolor(
            ui,
            move |color| color.gamma_multiply(symbol),
            || {
                let mark = (KeyMark::Unplugged, UNPLUGGED_SIDE);
                paint_mark_above_text(ui, rect, face.text, true, mark);
            },
        );
    }
}

fn paint_mark_above_text(
    ui: &egui::Ui,
    rect: egui::Rect,
    text: ResolvedText<'_>,
    grid: bool,
    (mark, side): (KeyMark, f32),
) {
    let text = ResolvedText {
        position: TextPosition::Bottom,
        ..text
    };
    let unit = rect.height() / 96.;
    let room = paint_text(ui, rect, text, grid, None) - rect.top();
    let area = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + room / 2.),
        egui::Vec2::splat((side * unit).min(room - 4. * unit).max(0.)),
    );
    paint_mark(ui.painter(), area, mark);
}

fn dimmed(color: Color32, light: f32) -> Color32 {
    let [r, g, b, a] = gray(color).to_array();
    let [r, g, b] = [r, g, b].map(|channel| (f32::from(channel) * light).round() as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

fn recolor(
    ui: &egui::Ui,
    adjust: impl Fn(Color32) -> Color32 + Copy + Send + Sync + 'static,
    paint: impl FnOnce(),
) {
    let layer = ui.layer_id();
    let next = || {
        ui.ctx()
            .graphics_mut(|layers| layers.entry(layer).next_idx())
    };
    let start = next();
    paint();
    let end = next();
    ui.ctx().graphics_mut(|layers| {
        let shapes = layers.entry(layer);
        for index in start.0..end.0 {
            shapes.mutate_shape(egui::layers::ShapeIdx(index), |painted| {
                adjust_colors(&mut painted.shape, move |color| {
                    if *color != Color32::PLACEHOLDER {
                        *color = adjust(*color);
                    }
                });
            });
        }
    });
}

fn paint_cover(
    ui: &egui::Ui,
    fill: Color32,
    rect: egui::Rect,
    text: ResolvedText<'_>,
    cover: Cover<'_>,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let radius = CornerRadius::same(key_radius(rect));
    painter.rect_filled(rect, radius, fill);
    let unit = rect.height() / 96.;
    let picture_height = 96. - text_band(text) - 2.;
    let area = match (text.text.is_empty(), text.position) {
        (false, TextPosition::AboveImage) => {
            rect.with_min_y(rect.top() + (96. - picture_height) * unit)
        }
        (false, TextPosition::BelowImage) => rect.with_max_y(rect.top() + picture_height * unit),
        _ => rect,
    };
    let icon_radius = 22. * unit * (area.height() / (62. * unit)).min(1.);
    match cover {
        Cover::Picture(texture, shown) => {
            let size = texture.size_vec2();
            let fitted = size * (area.width() / size.x).min(area.height() / size.y);
            egui::Image::from_texture((texture.id(), fitted))
                .corner_radius(radius)
                .tint(Color32::WHITE.gamma_multiply(shown))
                .paint_at(ui, egui::Rect::from_center_size(area.center(), fitted));
        }
        Cover::Native(rad_api::NativeIcon::Sleep) => {
            super::look::paint_moon(
                &painter,
                area.center(),
                icon_radius,
                Color32::from_rgb(175, 206, 255),
            );
        }
        Cover::Native(rad_api::NativeIcon::Brightness) => {
            super::look::paint_sun(
                &painter,
                area.center(),
                icon_radius,
                Color32::from_rgb(255, 217, 147),
            );
        }
        Cover::Native(rad_api::NativeIcon::Folder) => {
            super::look::paint_folder(&painter, area.center(), icon_radius);
        }
        Cover::Native(rad_api::NativeIcon::Return) => {
            super::look::paint_return(&painter, area.center(), icon_radius);
        }
        Cover::Plain | Cover::Broken => {}
    }
}

fn text_band(text: ResolvedText<'_>) -> f32 {
    (32. * f32::from(text.size) / 13.).ceil()
}

fn paint_text(
    ui: &egui::Ui,
    rect: egui::Rect,
    text: ResolvedText<'_>,
    grid: bool,
    behind: Option<f32>,
) -> f32 {
    let label = text.text;
    if label.is_empty() || text.position == TextPosition::Hidden {
        return rect.bottom();
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let unit = rect.height() / 96.;
    let text_color = Color32::from_rgb(text.color[0], text.color[1], text.color[2]);
    let font = egui::FontId::proportional(text_font_size(text.size, rect.height(), grid));
    let mut job = egui::text::LayoutJob::simple(
        label.chars().take(128).collect(),
        font,
        text_color,
        rect.width() - 4. * unit,
    );
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    let height = galley.size().y;
    let clamp_text_top_to_key =
        |top: f32| top.min(rect.bottom() - height - 2. * unit).max(rect.top());
    let (top, band) = match text.position {
        TextPosition::Top => {
            let top = clamp_text_top_to_key(rect.top() + 2. * unit);
            (top, Some((rect.top(), top + height + 3. * unit)))
        }
        TextPosition::Bottom => {
            let top = clamp_text_top_to_key(rect.bottom() - height - 3. * unit);
            (top, Some((top - 3. * unit, rect.bottom())))
        }
        TextPosition::AboveImage => (clamp_text_top_to_key(rect.top() + 2. * unit), None),
        TextPosition::BelowImage => (
            clamp_text_top_to_key(rect.top() + (96. - text_band(text)) * unit),
            None,
        ),
        TextPosition::Middle | TextPosition::Hidden => {
            let top = rect.center().y - height / 2.;
            (top, Some((top - 3. * unit, top + height + 3. * unit)))
        }
    };
    if text.band
        && let (Some((from, to)), Some(behind)) = (band, behind)
    {
        let band =
            egui::Rect::from_min_max(egui::pos2(rect.left(), from), egui::pos2(rect.right(), to));
        let corners = CornerRadius {
            nw: if from <= rect.top() {
                key_radius(rect)
            } else {
                0
            },
            ne: if from <= rect.top() {
                key_radius(rect)
            } else {
                0
            },
            sw: if to >= rect.bottom() {
                key_radius(rect)
            } else {
                0
            },
            se: if to >= rect.bottom() {
                key_radius(rect)
            } else {
                0
            },
        };
        painter.rect_filled(
            band,
            corners,
            Color32::from_black_alpha((153. * behind) as u8),
        );
    }
    painter.galley(egui::pos2(rect.center().x, top), galley, text_color);
    top
}

const LIFTED: f32 = 0.35;
const CARRIED: f32 = 0.9;
const CARRIED_OVER_FOLDER: f32 = 0.5;

impl App {
    pub(super) fn drag_ghost(&self, ctx: &egui::Context, look: &Look) {
        let (Some(payload), Some(pointer)) = (
            egui::DragAndDrop::payload::<Drag>(ctx),
            ctx.pointer_interact_pos(),
        ) else {
            return;
        };
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("drag-ghost"));
        let painter = ctx.layer_painter(layer);
        let label = match &*payload {
            Drag::Button { id, face } => {
                let Some(view) = self.key_view(id) else {
                    return;
                };
                let rect = face.translate(pointer.to_vec2());
                // The face is only painted, never laid out: the ghost takes no room, so
                // the key under the pointer still gets the drop.
                let mut ui = egui::Ui::new(
                    ctx.clone(),
                    layer.id.with(id),
                    egui::UiBuilder::new().layer_id(layer).max_rect(rect),
                );
                painter.add(ui.style().visuals.popup_shadow.as_shape(rect, KEY_RADIUS));
                ui.multiply_opacity(if self.drop_hint.is_some() {
                    CARRIED_OVER_FOLDER
                } else {
                    CARRIED
                });
                self.key_face(&ui, look, view, rect);
                if let Some(hint) = &self.drop_hint {
                    paint_drop_hint(&painter, look, hint);
                }
                return;
            }
            Drag::Add { label, .. } => label.clone(),
            Drag::Folder => tr(self.es, "Folder").into(),
            Drag::Reorder(_) => return,
        };
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(13.), look.on_accent);
        let rect = egui::Rect::from_min_size(
            pointer + egui::vec2(12., 12.),
            galley.size() + egui::vec2(16., 10.),
        );
        painter.rect_filled(rect, CornerRadius::same(KEY_RADIUS), look.accent);
        painter.galley(rect.min + egui::vec2(8., 5.), galley, look.on_accent);
    }
    pub(super) fn key_view(&self, id: &str) -> Option<&KeyView> {
        self.board
            .as_ref()?
            .buttons
            .iter()
            .find(|b| b.entity["id"] == id)
    }
    pub(super) fn usability(&self, view: &KeyView) -> Usability {
        self.plugin_visual(view)
            .map_or(view.usability, |face| face.usability)
    }
    fn key_face(&self, ui: &egui::Ui, look: &Look, view: &KeyView, rect: egui::Rect) {
        let usability = self.usability(view);
        let unusable = usability == Usability::Unusable;
        let now = ui.input(|i| i.time);
        let face = if view.appearance["visual_type"].is_string() {
            self.plugin_face(look, view, unusable, now)
        } else {
            self.own_face(look, view, unusable, now)
        };
        if unusable {
            let button = view.entity["id"].as_str().unwrap_or_default();
            paint_unusable(ui, rect, &face, self.symbols.opacity(button));
            return;
        }
        paint_key(ui, face.fill, rect, face.text, true, face.cover);
        if face.broken || usability == Usability::Partial {
            paint_warning(ui, rect);
        } else if face.stale {
            self.paint_plugin_status(ui, look, rect, "stale");
        }
    }
    fn own_face<'a>(
        &'a self,
        look: &Look,
        view: &'a KeyView,
        unusable: bool,
        now: f64,
    ) -> GridFace<'a> {
        let style = super::text_style::from_view(&view.appearance);
        let label = view.appearance["text"].as_str().unwrap_or_default();
        let name = view.entity["fields"]["name"].as_str().unwrap_or_default();
        let icon = native_icon(&view.appearance);
        let image = view.appearance["image"].as_str();
        let broken = image.is_some_and(|reference| self.pictures.broken(reference));
        let cover = match (
            image.and_then(|reference| self.pictures.get(reference, now)),
            icon,
        ) {
            (Some(picture), _) => Cover::picture(picture, unusable),
            (None, Some(icon)) => Cover::Native(icon),
            (None, None) if broken && !unusable => Cover::Broken,
            (None, None) => Cover::Plain,
        };
        let text = match icon {
            Some(icon @ (rad_api::NativeIcon::Folder | rad_api::NativeIcon::Return)) => {
                style.resolve_navigation(label, name, icon == rad_api::NativeIcon::Return)
            }
            _ => style.resolve(label, image.is_some() || icon.is_some(), None, Some(name)),
        };
        let text = if broken {
            text_or_name(text, label, name)
        } else {
            text
        };
        GridFace {
            fill: look.key,
            text,
            cover,
            broken,
            stale: false,
        }
    }
    fn key_drop(&self, source: &str, target: Option<&str>) -> KeyDrop {
        use rad_api::KeyNavigation;
        let Some(target) = target else {
            return KeyDrop::Swap;
        };
        let Some(view) = self.key_view(target) else {
            return KeyDrop::Unknown;
        };
        let returns = self
            .key_view(source)
            .is_some_and(|key| matches!(key.navigation, Some(KeyNavigation::Return { .. })));
        match &view.navigation {
            Some(KeyNavigation::EnterFolder { folder_id }) if !returns => {
                let name = string(&view.entity["fields"]["name"]);
                let name = if name.is_empty() {
                    tr(self.es, "Folder")
                } else {
                    &name
                };
                KeyDrop::Enter {
                    folder: folder_id.clone(),
                    label: tr(self.es, "Move to {folder}").replace("{folder}", name),
                }
            }
            Some(KeyNavigation::Return { folder_id }) if !returns => KeyDrop::Enter {
                folder: folder_id.clone(),
                label: tr(self.es, "Move to the parent folder").to_owned(),
            },
            _ => KeyDrop::Swap,
        }
    }
    fn move_into(&mut self, source: &str, folder: String) {
        if self.selected().as_deref() == Some(source) && !self.can_leave_key() {
            return;
        }
        if self.command(crate::native::Job::Request(crate::Request::Edit {
            expected_revision: None,
            changes: vec![rad_api::Change::MoveInto {
                id: source.to_owned(),
                folder_id: folder,
            }],
        })) {
            self.moving_keys
                .insert(source.to_owned(), FolderMove::Submitted);
            self.force = true;
        }
    }
    pub(super) fn deck(&mut self, ui: &mut egui::Ui, look: &Look) {
        self.drop_hint = None;
        let Some(model) = self.board.as_ref().map(|board| board.grid) else {
            if self.prepare_status(ui) {
                self.status_line(ui, look);
            }
            return;
        };
        let mut symbols = std::mem::take(&mut self.symbols);
        symbols.retain(|button| {
            self.key_view(button)
                .is_none_or(|view| self.usability(view) == Usability::Unusable)
        });
        self.symbols = symbols;
        let columns = model.columns();
        let rows = model.rows();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let available = ui.available_size();
            let units =
                |count: usize| count as f32 + GAP_RATIO * (count - 1) as f32 + 2. * BEZEL_RATIO;
            let body_units = egui::vec2(units(columns), units(rows));
            let controls = HEADING + FOOTER + 2. * SPACING;
            let key = (available.x * 0.92 / body_units.x)
                .min((available.y - controls - 18.) / body_units.y)
                .clamp(52., 112.);
            let body_size = body_units * key;
            let area = (body_size + egui::vec2(32., controls + 18.)).max(available);
            let (rect, _) = ui.allocate_exact_size(area, egui::Sense::hover());
            let center = rect.center() + egui::vec2(0., (HEADING - FOOTER) / 2.);
            let body = egui::Rect::from_center_size(center, body_size);
            let top = body.left_top() - egui::vec2(0., SPACING + HEADING);
            let heading = egui::Rect::from_min_size(top, egui::vec2(body.width(), HEADING));
            let mut heading_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(heading)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            heading_ui.add_enabled_ui(!self.transfer_active, |ui| self.board_heading(ui, look));
            let radius = CornerRadius::same((key * 0.29).round() as u8);
            let painter = ui.painter();
            painter.add(
                egui::epaint::Shadow {
                    offset: [0, 9],
                    blur: 30,
                    color: egui::Color32::from_black_alpha(45),
                    ..Default::default()
                }
                .as_shape(body, radius),
            );
            painter.rect(
                body,
                radius,
                look.bezel,
                Stroke::new(1., look.line),
                StrokeKind::Inside,
            );
            let origin = body.min + egui::Vec2::splat(key * BEZEL_RATIO);
            let mut cells = ui.new_child(egui::UiBuilder::new().max_rect(body));
            if self.transfer_active {
                cells.disable();
            }
            for position in 0..columns * rows {
                let cell = egui::vec2((position % columns) as f32, (position / columns) as f32)
                    * (key * (1. + GAP_RATIO));
                let key_rect = egui::Rect::from_min_size(origin + cell, egui::Vec2::splat(key));
                self.key(&mut cells, look, position, key_rect);
            }
            let foot = egui::Rect::from_min_max(
                body.left_bottom() + egui::vec2(0., SPACING),
                egui::pos2(body.right(), rect.bottom()),
            );
            let mut footer = ui.new_child(egui::UiBuilder::new().max_rect(foot));
            self.board_footer(&mut footer, look);
            ui.expand_to_include_rect(footer.min_rect());
        });
        if self.pictures.fading(ui.input(|i| i.time)) {
            ui.ctx().request_repaint();
        }
        if let Some(wait) = self.symbols.next_change() {
            ui.ctx().request_repaint_after(wait);
        }
    }
    fn board_footer(&mut self, ui: &mut egui::Ui, look: &Look) {
        let pick = self.picked_action_name();
        let has_status = self.prepare_status(ui);
        if pick.is_none() && has_status {
            self.status_line(ui, look);
            return;
        }
        let width = ui.available_width();
        let tip = if let Some(name) = &pick {
            tr(self.es, "Choose a key for {action}").replace("{action}", name)
        } else {
            tr(self.es, "Select a key to edit it").to_owned()
        };
        let size = if width < 570. { 11.5 } else { 12.5 };
        let muted = if pick.is_some() {
            look.accent
        } else {
            look.muted
        };
        let label = super::look::single_line(ui.painter(), &tip, width - 160., size, muted);
        let text = |s: &str, px, color| {
            ui.painter().layout_no_wrap(
                tr(self.es, s).to_owned(),
                egui::FontId::proportional(px),
                color,
            )
        };
        let key = text("Esc", 11., look.sub);
        let back = text("to go back", size, look.muted);
        let span = if pick.is_some() {
            36.
        } else {
            key.size().x + back.size().x + 54.
        };
        let start = ((width - label.size().x - 23. - span) * 0.5).max(0.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.;
            ui.add_space(start);
            let (mouse, _) = ui.allocate_exact_size(egui::Vec2::splat(16.), egui::Sense::hover());
            paint_icon(ui.painter(), mouse.center(), Icon::Phosphor("mouse"), muted);
            ui.label(label);
            if pick.is_some() {
                if icon_button(ui, look, Icon::Close, tr(self.es, "Cancel")).clicked() {
                    self.cancel_action_pick();
                }
            } else {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(6., 12.), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 1., look.muted);
                let (rect, _) =
                    ui.allocate_exact_size(key.size() + egui::vec2(12., 5.), egui::Sense::hover());
                ui.painter().rect(
                    rect,
                    5.,
                    look.surface,
                    Stroke::new(1., look.border),
                    StrokeKind::Inside,
                );
                ui.painter()
                    .galley(rect.center() - key.size() / 2., key, look.sub);
                ui.label(back);
            }
        });
        if pick.is_some() && has_status {
            self.status_line(ui, look);
        }
    }
    fn key(&mut self, ui: &mut egui::Ui, look: &Look, position: usize, rect: egui::Rect) {
        let id = self.slot_id(position);
        let view = id.as_deref().and_then(|id| self.key_view(id));
        let name = view.map(|b| string(&b.entity["fields"]["name"]));
        let response = ui.interact(
            rect,
            ui.id().with(("key", position)),
            egui::Sense::click_and_drag(),
        );
        if let (Some(id), Some(grab)) = (&id, ui.input(|i| i.pointer.press_origin())) {
            response.dnd_set_drag_payload(Drag::Button {
                id: id.clone(),
                face: rect.translate(-grab.to_vec2()),
            });
        }
        let lifted = egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_some_and(
            |drag| matches!(&*drag, Drag::Button { id: source, .. } if id.as_ref() == Some(source)),
        );
        let accepts_drop = response
            .dnd_hover_payload::<Drag>()
            .is_some_and(|drag| match &*drag {
                Drag::Button { id: source, .. } => Some(source) != id.as_ref(),
                Drag::Add { .. } => true,
                Drag::Folder => id.is_none(),
                Drag::Reorder(_) => false,
            });
        let carried = response
            .dnd_hover_payload::<Drag>()
            .and_then(|drag| match &*drag {
                Drag::Button { id: source, .. } if accepts_drop => {
                    Some(self.key_drop(source, id.as_deref()))
                }
                _ => None,
            });
        let enters = matches!(carried, Some(KeyDrop::Enter { .. }));
        if ui.is_rect_visible(rect) {
            let radius = CornerRadius::same(key_radius(rect));
            let selected = self.selected_slot == Some(position);
            if let Some(view) = view {
                ui.painter().rect_filled(
                    rect.translate(egui::vec2(0., 2.)),
                    radius,
                    egui::Color32::from_black_alpha(85),
                );
                if lifted {
                    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    left.multiply_opacity(LIFTED);
                    self.key_face(&left, look, view, rect);
                } else {
                    self.key_face(ui, look, view, rect);
                }
                if enters {
                    ui.painter()
                        .rect_filled(rect, radius, look.accent.gamma_multiply(0.3));
                } else if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, radius, egui::Color32::from_white_alpha(10));
                }
            } else {
                let painter = ui.painter();
                painter.rect_filled(rect, radius, look.empty_key);
                if response.hovered() || accepts_drop || selected {
                    painter.rect_filled(
                        rect,
                        radius,
                        if selected || accepts_drop {
                            look.tint
                        } else {
                            look.raised
                        },
                    );
                    let c = rect.center();
                    let stroke = Stroke::new(1.5, look.muted);
                    painter.line_segment([c - egui::vec2(6., 0.), c + egui::vec2(6., 0.)], stroke);
                    painter.line_segment([c - egui::vec2(0., 6.), c + egui::vec2(0., 6.)], stroke);
                }
            }
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1., egui::Color32::from_white_alpha(6)),
                StrokeKind::Inside,
            );
            if accepts_drop || selected || response.hovered() || response.has_focus() {
                ui.painter().rect_stroke(
                    rect.expand(2.),
                    radius + 2,
                    if accepts_drop || selected {
                        Stroke::new(2., look.accent)
                    } else {
                        Stroke::new(1.5, look.muted)
                    },
                    StrokeKind::Outside,
                );
            }
        }
        if let Some(KeyDrop::Enter { label, .. }) = carried {
            self.drop_hint = Some(DropHint { key: rect, label });
        }
        if response.drag_started() && id.is_some() {
            self.cancel_action_pick();
            self.last_key_click = None;
        }
        if response.clicked() {
            let previous = self.last_key_click.take();
            if self.choose_indicator_slot(position) || self.place_picked_action(position) {
                return;
            }
            if self.selected_slot != Some(position) || self.selected() != id {
                if !self.can_leave_key() {
                    return;
                }
                self.select(position, id.clone());
            }
            self.last_key_click = Some((position, self.selection));
            if response.double_clicked() && id.is_some() && previous == self.last_key_click {
                self.try_selected(ui.ctx());
            }
        }
        if accepts_drop && let Some(drag) = response.dnd_release_payload::<Drag>() {
            self.last_key_click = None;
            if matches!(*drag, Drag::Folder | Drag::Add { .. }) {
                self.cancel_action_pick();
                if self.selected_slot != Some(position) {
                    if !self.can_leave_key() {
                        return;
                    }
                    self.select(position, id.clone());
                } else if self.adding_action() {
                    self.leave_inspector();
                }
            }
            match &*drag {
                Drag::Button { id: source, .. } => match self.key_drop(source, id.as_deref()) {
                    KeyDrop::Swap => self.send(crate::Request::Edit {
                        expected_revision: None,
                        changes: vec![rad_api::Change::Move {
                            id: source.clone(),
                            position,
                        }],
                    }),
                    KeyDrop::Enter { folder, .. } => self.move_into(source, folder),
                    KeyDrop::Unknown => self.warn(tr(
                        self.es,
                        "The deck changed. Choose the destination again.",
                    )),
                },
                Drag::Folder => self.create(position, true),
                Drag::Add { action, .. } => self.place_action(position, action),
                Drag::Reorder(_) => {}
            }
        }
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            response.on_hover_text(name);
        }
    }
}

fn paint_drop_hint(painter: &egui::Painter, look: &Look, hint: &DropHint) {
    let galley = single_line(painter, &hint.label, 240., 13., look.on_accent);
    let size = galley.size() + egui::vec2(16., 10.);
    let bounds = painter.ctx().content_rect().shrink(4.);
    let above = hint.key.top() - 6. - size.y;
    let min = egui::pos2(
        (hint.key.center().x - size.x / 2.)
            .min(bounds.right() - size.x)
            .max(bounds.left()),
        if above < bounds.top() {
            hint.key.bottom() + 6.
        } else {
            above
        },
    );
    let rect = egui::Rect::from_min_size(min, size);
    painter.rect_filled(rect, CornerRadius::same(KEY_RADIUS), look.accent);
    painter.galley(min + egui::vec2(8., 5.), galley, look.on_accent);
}

fn text_font_size(size: u8, side: f32, grid: bool) -> f32 {
    let scaled = f32::from(size) * side / 96.;
    if grid { scaled.max(9.) } else { scaled }
}
#[cfg(test)]
mod input_tests {
    use super::*;
    use crate::{
        Request,
        app::{
            NewAction,
            reload_tests::{event, worker},
        },
        native::{Job, Reply},
        session::{Board, Grid, Inspection},
    };
    use serde_json::json;
    use std::{sync::mpsc, time::Duration};

    fn editor() -> (App, mpsc::Receiver<Job>) {
        let root = std::env::temp_dir().join(format!("rad-key-input-{}", std::process::id()));
        let mut app = App::with_preferences_path(root, None);
        app.connected = true;
        let (sent, received) = mpsc::channel();
        app.worker = worker(move |job| {
            sent.send(job).unwrap();
            event(Ok(Reply::Theme))
        });
        app.board = Some(Board {
            grid: Grid::XL,
            folder: json!({"id":"f1","view_revision":"1","fields":{"slots":[{"id":"b1"}]}}),
            buttons: vec![],
        });
        (app, received)
    }

    fn inspected_key() -> Inspection {
        Inspection {
            button: json!({"id":"b1","view_revision":"1","fields":{"name":"Key"}}),
            appearance: serde_json::Value::Null,
            actions: vec![],
        }
    }

    #[test]
    fn displaced_indicator_requires_a_free_slot_and_explicit_confirmation() {
        use crate::{
            app::clipboard_tests::click_view,
            plugins::{FormDraft, FormTarget, IndicatorSlot, LoadedForm},
            preferences::Language,
        };
        let definition: rad_plugin_contract::Definition = serde_json::from_value(json!({
            "id":"playing", "label":"Playing", "credential_slots":[],
            "schema":{"version":1, "fields":[{"id":"player","label":"Player",
                "required":true,"kind":{"type":"dynamic_choice","depends_on":[]}}]}
        }))
        .unwrap();
        for (full, es) in [(false, Language::En), (true, Language::Es)] {
            let (mut app, requests) = editor();
            app.es = es;
            let ctx = egui::Context::default();
            app.board.as_mut().unwrap().folder["fields"]["slots"] =
                json!(vec![serde_json::Value::Null; 32]);
            app.select(0, None);
            let mut form = FormDraft::new(definition.clone());
            form.set(0, Some("Chosen player".to_owned()));
            let slot = IndicatorSlot {
                folder: "f1".into(),
                position: 0,
                name: "Playing".into(),
            };
            app.plugins.form = Some((
                FormTarget::NewIndicator(slot),
                LoadedForm {
                    type_key: "org.test.music#playing".into(),
                    id: None,
                    form: Some(form),
                    original: vec![],
                },
            ));
            let board = app.board.as_mut().unwrap();
            board.folder["view_revision"] = json!("2");
            if full {
                board.folder["fields"]["slots"] =
                    json!(vec![json!({"visibility":"restricted"}); 32]);
            }
            board.folder["fields"]["slots"][0] = json!({"id":"b3","visibility":"visible"});
            app.follow_selection(false);
            assert!(app.key_form_open() && app.plugins.form_edited());
            assert!(app.selected().is_none() && app.selected_slot.is_none());
            let look = Look::new(&app.palette);
            let view = ctx.run_ui(Default::default(), |ui| app.inspector(ui, &look));
            let apply = tr(es, "Apply");
            assert!(
                !view
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == apply))
            );
            assert!(!app.can_leave_key());
            if full {
                click_view(&ctx, &mut app, tr(es, "Discard"), App::inspector);
                assert!(!app.key_form_open() && !app.worker.busy());
                continue;
            }
            click_view(&ctx, &mut app, tr(es, "Keep editing"), App::inspector);
            let pos = egui::pos2(100., 100.);
            let rect = egui::Rect::from_center_size(pos, egui::Vec2::splat(80.));
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput::default();
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = pressed {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let _ = ctx.run_ui(input, |ui| app.key(ui, &look, 1, rect));
            }
            assert!(!app.worker.busy() && requests.try_recv().is_err());
            click_view(&ctx, &mut app, apply, App::inspector);
            let Job::CreateIndicator { slot, source } =
                requests.recv_timeout(Duration::from_secs(2)).unwrap()
            else {
                panic!("Wrong operation")
            };
            assert_eq!((slot.folder.as_str(), slot.position), ("f1", 1));
            assert_eq!(
                serde_json::to_value(source.parameters).unwrap()["values"]["player"],
                "Chosen player"
            );
            assert!(requests.try_recv().is_err());
        }
    }

    #[test]
    fn double_click_to_place_an_action_does_not_run_the_destination() {
        let (mut app, requests) = editor();
        app.key_panel.pick = Some(Drag::Add {
            action: NewAction::Wait(300),
            label: "Wait".into(),
        });
        let ctx = egui::Context::default();
        let look = Look::new(&app.palette);
        let pos = egui::pos2(100., 100.);
        let rect = egui::Rect::from_center_size(pos, egui::Vec2::splat(80.));
        let render = |app: &mut App, time, pressed: Option<bool>| {
            let mut input = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run_ui(input, |ui| app.key(ui, &look, 0, rect));
        };
        let double_click = |app: &mut App, start| {
            for time in [start, start + 0.1] {
                render(app, time, Some(true));
                render(app, time + 0.01, Some(false));
            }
        };
        render(&mut app, 0., None);
        double_click(&mut app, 1.);
        assert!(app.editing_action());
        assert!(!app.worker.busy());
        double_click(&mut app, 2.);
        assert!(!app.worker.busy());
        app.leave_inspector();
        app.adopt_inspection(inspected_key());
        app.draft.name = "Unsaved".into();
        double_click(&mut app, 3.);
        assert!(!app.worker.busy());
        app.draft.name = "Key".into();
        double_click(&mut app, 4.);
        let job = requests.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(job, Job::Request(Request::Run { id }) if id == "b1"));
    }

    #[test]
    fn key_shortcuts_only_apply_on_the_main_key_page() {
        let (mut app, requests) = editor();
        app.select(0, Some("b1".into()));
        app.adopt_inspection(inspected_key());
        app.copied_key = Some("b2".into());
        let ctx = egui::Context::default();
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let send = |app: &mut App, event| {
            let input = egui::RawInput {
                events: vec![event],
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| app.shortcuts(ui.ctx()));
        };
        let protected = |app: &mut App| {
            send(app, delete.clone());
            send(app, egui::Event::Paste("rad-key:b2".into()));
            send(app, egui::Event::Copy);
            assert!(!app.worker.busy());
            assert_eq!(app.copied_key.as_deref(), Some("b2"));
        };
        app.choose_action(0, NewAction::Wait(500));
        protected(&mut app);
        app.leave_inspector();
        app.icon_library.begin("b1", None);
        protected(&mut app);
        app.icon_library.cancel();
        app.draft.name = "Pending".into();
        assert!(!app.can_leave_key());
        protected(&mut app);
        app.leave_inspector();
        app.draft.name = "Key".into();
        app.key_panel.pick = Some(Drag::Folder);
        protected(&mut app);
        app.cancel_action_pick();
        send(&mut app, delete);
        let job = requests.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(job, Job::Request(Request::Delete { id, .. }) if id == "b1"));
    }
}

#[cfg(test)]
mod style_tests {
    use super::*;
    #[test]
    fn preview_scales_exactly_while_grid_keeps_a_nine_pixel_minimum() {
        assert_eq!(text_font_size(8, 48., false), 4.);
        assert_eq!(text_font_size(8, 48., true), 9.);
        assert_eq!(text_font_size(24, 80., false), 20.);
        assert_eq!(text_font_size(13, 96., true), 13.);
    }
    #[test]
    fn middle_band_keeps_equal_scaled_padding_above_and_below_text() {
        for side in [48., 80., 96.] {
            let ctx = egui::Context::default();
            let texture = ctx.load_texture(
                "test",
                egui::ColorImage::filled([1, 1], egui::Color32::WHITE),
                Default::default(),
            );
            let output = ctx.run_ui(Default::default(), |ui| {
                let style = rad_api::TextStyle {
                    position: Some(rad_api::TextPosition::Middle),
                    ..Default::default()
                };
                paint_key(
                    ui,
                    Look::new(&crate::theme::Palette::default()).key,
                    egui::Rect::from_min_size(egui::pos2(10., 10.), egui::Vec2::splat(side)),
                    style.resolve("X", true, None, None),
                    false,
                    Cover::Picture(&texture, 1.),
                );
            });
            let mut band = None;
            let mut text = None;
            for shape in output.shapes {
                match shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill == egui::Color32::from_black_alpha(153) =>
                    {
                        band = Some(rect.rect)
                    }
                    egui::Shape::Text(shape) => text = Some((shape.pos.y, shape.galley.size().y)),
                    _ => {}
                }
            }
            let band = band.expect("text band");
            let (top, height) = text.expect("text");
            let padding = 3. * side / 96.;
            assert!((top - band.top() - padding).abs() < 0.001);
            assert!((band.bottom() - top - height - padding).abs() < 0.001);
        }
    }

    #[test]
    fn large_text_leaves_native_icons_inside_their_picture_area() {
        for position in [
            rad_api::TextPosition::AboveImage,
            rad_api::TextPosition::BelowImage,
        ] {
            for icon in [rad_api::NativeIcon::Sleep, rad_api::NativeIcon::Brightness] {
                let ctx = egui::Context::default();
                let output = ctx.run_ui(Default::default(), |ui| {
                    let style = rad_api::TextStyle {
                        position: Some(position),
                        size: 24,
                        ..Default::default()
                    };
                    paint_key(
                        ui,
                        Look::new(&crate::theme::Palette::default()).key,
                        egui::Rect::from_min_size(egui::pos2(10., 10.), egui::Vec2::splat(96.)),
                        style.resolve("TEXT", true, None, None),
                        false,
                        Cover::Native(icon),
                    );
                });
                let (top, bottom) = if position == rad_api::TextPosition::AboveImage {
                    (72., 106.)
                } else {
                    (10., 44.)
                };
                let mut icons = 0;
                for shape in output.shapes {
                    if matches!(
                        shape.shape,
                        egui::Shape::Mesh(_)
                            | egui::Shape::Path(_)
                            | egui::Shape::Circle(_)
                            | egui::Shape::LineSegment { .. }
                    ) {
                        icons += 1;
                        let bounds = shape.shape.visual_bounding_rect();
                        assert!(
                            bounds.top() >= top && bounds.bottom() <= bottom,
                            "{position:?}: {bounds:?}"
                        );
                    }
                }
                assert!(icons > 0);
            }
        }
    }

    #[test]
    fn long_text_uses_the_deck_character_limit_and_proportional_wrap_width() {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(Default::default(), |ui| {
            let style = rad_api::TextStyle {
                size: 8,
                ..Default::default()
            };
            paint_key(
                ui,
                Look::new(&crate::theme::Palette::default()).key,
                egui::Rect::from_min_size(egui::pos2(10., 10.), egui::Vec2::splat(48.)),
                style.resolve(&"i".repeat(140), false, None, None),
                false,
                Cover::Plain,
            );
        });
        let text = output
            .shapes
            .into_iter()
            .find_map(|shape| match shape.shape {
                egui::Shape::Text(text) => Some(text),
                _ => None,
            })
            .unwrap();
        assert_eq!(text.galley.job.text.chars().count(), 128);
        assert_eq!(text.galley.job.wrap.max_width, 46.);
    }
}
