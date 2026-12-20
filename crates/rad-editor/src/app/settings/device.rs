use super::{
    App, Icon, Look,
    layout::{card, combo, divider, heading, row, title_at},
    tr,
};
use crate::{
    preferences::{Language, Preferences},
    session::Grid,
};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, Stroke, Ui, vec2};
use serde_json::json;

const SLEEP_MINUTES: [u64; 7] = [0, 1, 5, 10, 15, 30, 60];

fn interval_label(language: Language, minutes: u64) -> String {
    match minutes {
        0 => tr(language, "Never").into(),
        1 => tr(language, "1 minute").into(),
        60 => tr(language, "1 hour").into(),
        _ => tr(language, "{count} minutes").replace("{count}", &minutes.to_string()),
    }
}

fn brightness_slider(ui: &mut Ui, look: &Look, value: &mut u8, suffix: &str) {
    ui.spacing_mut().button_padding = vec2(1., 4.);
    ui.spacing_mut().slider_width = 186.;
    ui.spacing_mut().slider_rail_height = 5.;
    ui.spacing_mut().interact_size.y = 20.;
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_fill = look.border;
    widgets.inactive.bg_stroke = Stroke::NONE;
    widgets.inactive.corner_radius = egui::CornerRadius::same(3);
    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            for state in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                state.fg_stroke = Stroke::new(7.5, look.accent);
            }
            ui.add(
                egui::Slider::new(value, 10..=100)
                    .trailing_fill(true)
                    .step_by(1.)
                    .show_value(false),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::DragValue::new(value).range(10..=100).suffix(suffix));
        });
    });
}

impl App {
    pub(super) fn device(&mut self, ui: &mut Ui, look: &Look) {
        let brightness = self.settings["brightness_percent"]
            .as_u64()
            .unwrap_or(100)
            .clamp(10, 100) as u8;
        card(ui, look, |ui| {
            self.deck_overview(ui, look, brightness);
            divider(ui, look);
            row(
                ui,
                look,
                Some(Icon::Phosphor("sun")),
                tr(self.es, "Brightness"),
                "",
                242.,
                |ui| {
                    let mut value = brightness;
                    brightness_slider(ui, look, &mut value, tr(self.es, " %"));
                    if value != brightness {
                        self.settings["brightness_percent"] = json!(value);
                    }
                },
            );
            divider(ui, look);
            self.sleep_timer(ui, look);
        });
        heading(ui, look, tr(self.es, "Key presses"));
        card(ui, look, |ui| {
            self.milliseconds(
                ui,
                look,
                "press_threshold_ms",
                "Hold to press",
                "At 0, keys respond immediately.",
            );
            divider(ui, look);
            self.milliseconds(
                ui,
                look,
                "long_press_threshold_ms",
                "Long press",
                "Time until a long press is recognized.",
            );
        });
    }

    fn deck_overview(&mut self, ui: &mut Ui, look: &Look, brightness: u8) {
        let grid = self
            .board
            .as_ref()
            .map(|board| board.grid)
            .or_else(|| Grid::from_status(&self.status).ok());
        let width = ui.available_width();
        let height = if width >= 460. { 107. } else { 82. };
        ui.allocate_ui_with_layout(
            vec2(width, height),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.set_min_height(height);
                let mut left = ui.max_rect().left_center();
                let title = if grid == Some(Grid::XL) {
                    if width >= 460. {
                        let light = if self
                            .machine
                            .is_some_and(|settings| settings.use_stream_deck)
                        {
                            f32::from(brightness) / 100.
                        } else {
                            0.
                        };
                        let scale = if width < 550. { 0.78 } else { 1. };
                        mini_deck(
                            ui.painter(),
                            left + vec2(63. * scale, 0.),
                            look,
                            light,
                            scale,
                        );
                        left.x += 147. * scale;
                    }
                    tr(self.es, "Stream Deck XL")
                } else {
                    tr(self.es, "Stream Deck")
                };
                title_at(
                    ui,
                    look,
                    left - vec2(0., if grid.is_some() { 12. } else { 0. }),
                    title,
                    18.,
                );
                if let Some(grid) = grid {
                    let subtitle = tr(self.es, "{count} keys · {columns} × {rows}")
                        .replace("{count}", &grid.key_count().to_string())
                        .replace("{columns}", &grid.columns().to_string())
                        .replace("{rows}", &grid.rows().to_string());
                    ui.painter().text(
                        left + vec2(0., 13.),
                        Align2::LEFT_CENTER,
                        subtitle,
                        FontId::proportional(13.5),
                        look.muted,
                    );
                }
                self.deck_switch(ui, look);
            },
        );
    }

    fn sleep_timer(&mut self, ui: &mut Ui, look: &Look) {
        let value = self.settings["sleep_ms"]
            .as_str()
            .unwrap_or("0")
            .parse::<u64>()
            .ok();
        let preset = SLEEP_MINUTES
            .into_iter()
            .find(|minutes| !self.custom_sleep && Some(minutes * 60_000) == value);
        row(
            ui,
            look,
            Some(Icon::Phosphor("moon")),
            tr(self.es, "Sleep timer"),
            tr(
                self.es,
                "Turns off the displays after a period of inactivity.",
            ),
            140.,
            |ui| {
                let label = preset.map_or_else(
                    || tr(self.es, "Custom").to_owned(),
                    |minutes| interval_label(self.es, minutes),
                );
                combo("sleep-interval", 140., look)
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for minutes in SLEEP_MINUTES {
                            if ui
                                .selectable_label(
                                    preset == Some(minutes),
                                    interval_label(self.es, minutes),
                                )
                                .clicked()
                            {
                                self.settings["sleep_ms"] = json!((minutes * 60_000).to_string());
                                self.custom_sleep = false;
                            }
                        }
                        if ui
                            .selectable_label(preset.is_none(), tr(self.es, "Custom"))
                            .clicked()
                        {
                            self.custom_sleep = true;
                        }
                    });
            },
        );
        if preset.is_none() {
            divider(ui, look);
            self.milliseconds(
                ui,
                look,
                "sleep_ms",
                "Exact time",
                "Set to 0 to keep the displays on.",
            );
        }
    }

    fn milliseconds(&mut self, ui: &mut Ui, look: &Look, key: &str, title: &str, help: &str) {
        row(
            ui,
            look,
            None,
            tr(self.es, title),
            tr(self.es, help),
            124.,
            |ui| {
                ui.label(look.muted_text(tr(self.es, "ms")).size(13.));
                let mut value = self.settings[key].as_str().unwrap_or_default().to_owned();
                if ui
                    .add(
                        look.field(&mut value, "")
                            .id_salt(key)
                            .desired_width(95.)
                            .horizontal_align(Align::Max)
                            .margin(vec2(10., 9.)),
                    )
                    .changed()
                {
                    self.settings[key] = json!(value);
                    if key == "sleep_ms" {
                        self.custom_sleep = true;
                    }
                }
            },
        );
    }

    pub(super) fn application(&mut self, ui: &mut Ui, look: &Look) {
        card(ui, look, |ui| {
            row(
                ui,
                look,
                Some(Icon::Phosphor("globe")),
                tr(self.es, "Editor language"),
                "",
                140.,
                |ui| {
                    let mut language = self.preferences.language;
                    let system = tr(self.es, "System");
                    combo("editor-language", 140., look)
                        .selected_text(language.map_or(system, Language::name))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut language, None, system);
                            for available in Language::available() {
                                ui.selectable_value(
                                    &mut language,
                                    Some(available),
                                    available.name(),
                                );
                            }
                        });
                    if language != self.preferences.language {
                        self.save_language(Preferences { language });
                    }
                },
            );
            self.machine_section(ui, look);
        });
        self.show_recent_log(ui, look, None);
    }

    fn save_language(&mut self, preferences: Preferences) {
        let result = self
            .preferences_path
            .as_deref()
            .ok_or_else(|| std::io::Error::other("preferences path unavailable"))
            .and_then(|path| preferences.save(path));
        match result {
            Ok(()) => {
                self.preferences = preferences;
                self.es = preferences.language(&crate::preferences::system_locale());
            }
            Err(error) => {
                self.warn_with_detail(
                    tr(self.es, "Language not saved — try again"),
                    error.to_string(),
                );
            }
        }
    }
}

fn mini_deck(painter: &egui::Painter, center: Pos2, look: &Look, light: f32, scale: f32) {
    let angle = egui::emath::Rot2::from_angle(-5_f32.to_radians());
    let tile = |rect: Rect, radius: f32, color: Color32, stroke: Stroke| {
        let mut path = Vec::new();
        egui::epaint::tessellator::path::rounded_rectangle(&mut path, rect, radius.into());
        for point in &mut path {
            let v = angle * point.to_vec2();
            *point = center + vec2(v.x * (1. + v.y * 0.0009), v.y * 0.94) * scale;
        }
        painter.add(egui::Shape::convex_polygon(path, color, stroke));
    };
    let case = Rect::from_center_size(Pos2::ZERO, vec2(119., 65.));
    tile(
        case.translate(vec2(0., 4.)),
        9.,
        Color32::from_black_alpha(85),
        Stroke::NONE,
    );
    tile(case, 9., look.bezel, Stroke::new(1., look.border));
    for index in 0..Grid::XL.key_count() {
        let x = (index % Grid::XL.columns()) as f32 - 3.5;
        let y = (index / Grid::XL.columns()) as f32 - 1.5;
        let key = Rect::from_center_size(egui::pos2(x * 13.5, y * 13.5), vec2(10.5, 10.5));
        let color = match index {
            0..=2 | 8 | 9 | 17..=19 | 31 => look.raised.lerp_to_gamma(look.accent, light),
            i if (i + 1) % 4 == 0 || (i + 1) % 7 == 0 => look.raised,
            _ => look.raised.lerp_to_gamma(look.sub, light * 0.32),
        };
        tile(
            key,
            2.3,
            color,
            Stroke::new(0.5, Color32::from_white_alpha(18)),
        );
    }
}
