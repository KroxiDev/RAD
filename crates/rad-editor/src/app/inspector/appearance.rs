use super::{Page, labeled_button};
use crate::{
    app::{
        App,
        deck::{Cover, native_icon, paint_key, paint_warning, text_or_name},
        icon_library,
        look::{Icon, Look, paint_icon},
        plugins::Face,
        text_style, tr,
    },
    native::{Job, TransferKind},
    plugins::CatalogEntry,
};
use eframe::egui;
use rad_api::NativeIcon;
use std::path::PathBuf;

fn style_choice<T: Copy + Eq>(
    ui: &mut egui::Ui,
    look: &Look,
    language: crate::preferences::Language,
    label: &str,
    current: T,
    options: &[(T, &str)],
) -> Option<T> {
    let mut choice = None;
    let (_, selected) = options.iter().find(|(value, _)| *value == current)?;
    ui.horizontal(|ui| {
        ui.label(look.muted_text(tr(language, label)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::ComboBox::from_id_salt(label)
                .width(180.)
                .selected_text(tr(language, selected))
                .show_ui(ui, |ui| {
                    for &(value, label) in options {
                        if ui
                            .selectable_label(value == current, tr(language, label))
                            .clicked()
                        {
                            choice = Some(value);
                        }
                    }
                });
        });
    });
    choice
}

impl App {
    pub(super) fn indicator_entry(&self) -> Option<&CatalogEntry> {
        let key = self.draft.visual_type.as_deref()?;
        self.plugins
            .catalog
            .iter()
            .find(|e| e.type_key == key && e.is_indicator())
    }

    pub(super) fn key_appearance(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        id: &str,
        side: f32,
    ) -> bool {
        let entry = self.indicator_entry();
        let indicator = entry.is_some();
        let form =
            entry.and_then(|entry| entry.indicator_form(self.draft.visual_parameters.as_ref()));
        if entry.is_some_and(|entry| entry.states().is_empty()) {
            self.indicator_header(ui, look, id, side, form.is_some());
        } else {
            self.face_controls(ui, look, id, side, form.is_some());
        }
        if let Some(mut form) = form {
            let width = side + 16. - ui.spacing().item_spacing.x;
            crate::app::plugins::form_ui(ui, look, &mut form, self.es, Some(width));
            if form.dirty
                && let Some(original) = self
                    .draft
                    .source
                    .as_ref()
                    .and_then(crate::session::Inspection::visual_parameters)
            {
                form.restore_implicit_choices(&original);
                if let Ok(Some(value)) = form.publish() {
                    self.draft.visual_parameters =
                        Some(serde_json::from_value(value).expect("validated plugin draft"));
                } else {
                    self.warn(tr(
                        self.es,
                        "Not saved: check required fields, types and limits",
                    ));
                }
            }
            if self.key_changes().indicator {
                ui.label(
                    look.muted_text(tr(self.es, "The preview updates when you save."))
                        .small(),
                );
            }
        }
        indicator
    }

    fn indicator_header(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        id: &str,
        side: f32,
        inline: bool,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            let (preview, _) =
                ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
            self.paint_preview(ui, look, id, preview);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                ui.add_space(4.);
                ui.label(look.muted_text(tr(self.es, "Indicator")));
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(
                        self.appearance_visible() && self.key_changes().can_switch_visual(),
                        |ui| {
                            self.appearance_control(ui, look, id, inline);
                        },
                    );
                });
            });
        });
    }

    fn face_controls(&mut self, ui: &mut egui::Ui, look: &Look, id: &str, side: f32, inline: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            let (preview, response) =
                ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
            self.paint_preview(ui, look, id, preview);
            if response
                .on_hover_text(tr(self.es, "Change the image"))
                .clicked()
            {
                self.key_panel.page = Page::Image;
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                if self.state_entries().is_some() {
                    ui.horizontal(|ui| self.state_tabs(ui));
                } else {
                    ui.add_space(4.);
                    ui.label(
                        egui::RichText::new(tr(self.es, "Text on key"))
                            .size(13.5)
                            .color(look.sub),
                    );
                }
                let named = match self.draft_native_icon() {
                    Some(NativeIcon::Folder | NativeIcon::Return) => {
                        !self.draft_resolved_text().text.is_empty()
                    }
                    _ => !self.draft_has_image(),
                };
                let placeholder = if self.draft.state.is_none() && named {
                    self.draft.name.as_str()
                } else {
                    tr(self.es, "No text")
                };
                let controls = text_style::controls(
                    self.draft.style,
                    self.draft_resolved_text().position,
                    self.draft_has_image(),
                );
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 44.).max(32.);
                    ui.add_enabled(
                        controls.text,
                        look.field(&mut self.draft.text, placeholder)
                            .desired_width(width)
                            .margin(egui::Margin::symmetric(8, 10)),
                    );
                    let button = ui.add_sized([36., 36.], egui::Button::new(""));
                    paint_icon(
                        ui.painter(),
                        button.rect.center(),
                        Icon::Phosphor("faders-horizontal"),
                        look.sub,
                    );
                    if button.on_hover_text(tr(self.es, "Text style")).clicked() {
                        self.key_panel.page = Page::Style;
                    }
                });
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 6.;
            ui.spacing_mut().item_spacing.x = 16.;
            if labeled_button(
                ui,
                Icon::Phosphor("image"),
                tr(self.es, "Image"),
                look.text,
                true,
                side,
            )
            .on_hover_text(tr(self.es, "Change the image"))
            .clicked()
            {
                self.key_panel.page = Page::Image;
            }
            if self.appearance_visible() {
                ui.add_enabled_ui(self.key_changes().can_switch_visual(), |ui| {
                    self.appearance_control(ui, look, id, inline);
                });
            } else {
                ui.label(look.muted_text(tr(self.es, "Manual")))
                    .on_hover_text(tr(self.es, "Appearance"));
            }
        });
    }

    fn state_entries(&self) -> Option<crate::plugins::CatalogEntry> {
        let key = self.current_visual()?;
        self.plugins
            .catalog
            .iter()
            .find(|e| e.type_key == key && !e.states().is_empty())
            .cloned()
    }
    pub(super) fn prepare_state_tab(&mut self, ui: &egui::Ui) {
        let Some(entry) = self.state_entries() else {
            return;
        };
        let observed = self
            .plugins
            .visuals
            .get(&self.draft.id)
            .filter(|f| f.state == "current" || f.state == "stale")
            .and_then(|f| f.visual_state.as_deref())
            .filter(|id| entry.states().iter().any(|s| s.id == *id));
        self.draft.initial_state(
            observed,
            &entry.states()[1].id,
            self.icon_library.open || self.icon_library.dirty_for(&self.draft.id),
        );
        self.plugins.state_icons.retain(|key, _| {
            self.plugins.catalog.iter().any(|e| {
                e.states()
                    .iter()
                    .any(|state| key == &format!("{}:{}", e.type_key, state.id))
            })
        });
        for state in entry.states() {
            let Some(hex) = &state.icon else {
                continue;
            };
            let key = format!("{}:{}", entry.type_key, state.id);
            if self
                .plugins
                .state_icons
                .get(&key)
                .is_some_and(|(old, _)| old == hex)
            {
                continue;
            }
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<_>, _>>();
            if let Ok(bytes) = bytes
                && let Ok(pixels) = crate::preview::decode(&bytes)
            {
                let texture = ui.ctx().load_texture(
                    &key,
                    egui::ColorImage::from_rgba_unmultiplied(pixels.size, &pixels.rgba),
                    Default::default(),
                );
                self.plugins.state_icons.insert(key, (hex.clone(), texture));
            }
        }
    }
    fn state_tabs(&mut self, ui: &mut egui::Ui) {
        let Some(entry) = self.state_entries() else {
            return;
        };
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
        for state in entry.states() {
            let label = entry.texts.get(self.es, &state.label);
            if ui
                .add_sized(
                    [width, 28.],
                    egui::Button::selectable(self.draft.state.as_deref() == Some(&state.id), label)
                        .truncate(),
                )
                .on_hover_text(label)
                .clicked()
            {
                self.draft.state_initialized = true;
                if self.draft.state.as_deref() != Some(&state.id) {
                    self.icon_library.reset();
                    self.draft.select_state(state.id.clone());
                }
            }
        }
    }
    pub(in crate::app) fn paint_preview(
        &self,
        ui: &egui::Ui,
        look: &Look,
        id: &str,
        preview: egui::Rect,
    ) {
        let face = self.plugins.visuals.get(id);
        let state = self.draft.state.as_ref();
        let observed = face.filter(|face| state.is_none() || face.visual_state.as_ref() == state);
        let now = ui.input(|i| i.time);
        let state_key = state.map(|state| {
            format!(
                "{}:{state}",
                self.draft.visual_type.as_deref().unwrap_or("")
            )
        });
        let picture = self
            .icon_library
            .preview(id)
            .map(|texture| (texture, 1.))
            .or_else(|| {
                let (picture, shown) = self.pictures.get(&self.draft.image, now)?;
                Some((picture.color(), shown))
            })
            .or_else(|| {
                state_key
                    .as_ref()
                    .and_then(|key| self.plugins.state_icons.get(key))
                    .map(|(_, texture)| (texture, 1.))
            })
            .or_else(|| {
                observed
                    .and_then(|face| face.texture.as_ref())
                    .map(|texture| (texture.color(), 1.))
            });
        let broken = self.icon_library.preview(id).is_none()
            && if self.draft.image.is_empty() {
                observed.is_some_and(|face| face.broken_image)
            } else {
                self.pictures.broken(&self.draft.image)
            };
        let cover = match (picture, self.draft_native_icon()) {
            (Some((texture, shown)), _) => Cover::Picture(texture, shown),
            (None, Some(icon)) => Cover::Native(icon),
            (None, None) if broken => Cover::Broken,
            (None, None) => Cover::Plain,
        };
        let text = self.draft_resolved_text();
        let text = if matches!(cover, Cover::Broken) {
            text_or_name(text, &self.draft.text, &self.draft.name)
        } else {
            text
        };
        let fill = face.and_then(Face::fill).unwrap_or(look.key);
        paint_key(ui, fill, preview, text, false, cover);
        if let Some(face) = face.filter(|face| !face.broken_image) {
            let below_warning = preview.top() + preview.height() / 3.;
            let area = if broken {
                preview.with_min_y(below_warning)
            } else {
                preview
            };
            self.paint_plugin_status(ui, look, area, &face.state);
        }
        if broken {
            paint_warning(ui, preview);
        }
    }
    fn draft_native_icon(&self) -> Option<NativeIcon> {
        if !self.draft.image.is_empty() || self.icon_library.preview(&self.draft.id).is_some() {
            return None;
        }
        let view = self
            .inspection
            .as_ref()
            .filter(|view| view.appearance["visual_type"].is_null())?;
        native_icon(&view.appearance).or_else(|| {
            view.actions
                .iter()
                .find_map(|a| match a["fields"]["type"].as_str() {
                    Some("sleep") => Some(NativeIcon::Sleep),
                    Some("brightness") => Some(NativeIcon::Brightness),
                    Some("enter_folder") => Some(NativeIcon::Folder),
                    Some("return") => Some(NativeIcon::Return),
                    _ => None,
                })
        })
    }
    fn draft_has_image(&self) -> bool {
        if !self.draft.image.is_empty() || self.icon_library.preview(&self.draft.id).is_some() {
            return true;
        }
        if let Some(state) = &self.draft.state {
            let key = format!(
                "{}:{state}",
                self.draft.visual_type.as_deref().unwrap_or("")
            );
            self.plugins.state_icons.contains_key(&key)
                || self
                    .plugins
                    .visuals
                    .get(&self.draft.id)
                    .is_some_and(|face| {
                        face.visual_state.as_ref() == Some(state) && face.texture.is_some()
                    })
        } else {
            self.plugins
                .visuals
                .get(&self.draft.id)
                .is_some_and(|face| face.texture.is_some())
                || self.draft_native_icon().is_some()
        }
    }
    pub(super) fn draft_resolved_text(&self) -> rad_api::ResolvedText<'_> {
        let plugin = self
            .draft
            .state
            .is_none()
            .then(|| self.plugins.visuals.get(&self.draft.id))
            .flatten()
            .and_then(|face| face.source_text.as_deref());
        if plugin.is_none()
            && self.draft.state.is_none()
            && let Some(icon @ (NativeIcon::Folder | NativeIcon::Return)) = self.draft_native_icon()
        {
            return self.draft.style.resolve_navigation(
                &self.draft.text,
                &self.draft.name,
                icon == NativeIcon::Return,
            );
        }
        self.draft.style.resolve(
            &self.draft.text,
            self.draft_has_image(),
            plugin,
            self.draft
                .state
                .is_none()
                .then_some(self.draft.name.as_str()),
        )
    }
    pub(super) fn text_style_editor(&mut self, ui: &mut egui::Ui, look: &Look) {
        use rad_api::TextPosition as P;
        let effective = self.draft_resolved_text().position;
        let controls = text_style::controls(self.draft.style, effective, self.draft_has_image());
        let position = match effective {
            P::AboveImage => P::Top,
            P::BelowImage => P::Bottom,
            p => p,
        };
        let beside = matches!(effective, P::AboveImage | P::BelowImage);
        let positions = [
            (P::Top, "Top"),
            (P::Middle, "Middle"),
            (P::Bottom, "Bottom"),
            (P::Hidden, "No text"),
        ];
        let es = self.es;
        if let Some(value) = style_choice(ui, look, es, "Position", position, &positions) {
            self.draft.style.position = Some(match (value, beside) {
                (P::Top, true) => P::AboveImage,
                (P::Bottom, true) => P::BelowImage,
                _ => value,
            });
        }
        if controls.placement
            && let Some(move_image) = style_choice(
                ui,
                look,
                es,
                "Image",
                beside,
                &[(false, "Over the image"), (true, "Moves the image")],
            )
        {
            self.draft.style.position = Some(match (position, move_image) {
                (P::Top, true) => P::AboveImage,
                (P::Top, false) => P::Top,
                (_, true) => P::BelowImage,
                (_, false) => P::Bottom,
            });
        }
        if controls.size_color {
            ui.horizontal(|ui| {
                ui.label(look.muted_text(tr(es, "Size")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().slider_width = 138.;
                    ui.add(
                        egui::Slider::new(&mut self.draft.style.size, 8..=24)
                            .step_by(1.)
                            .suffix(" px"),
                    );
                });
            });
            icon_library::color_row(
                ui,
                look,
                es,
                "Text color",
                &mut self.draft.style.color,
                [255; 3],
            );
        }
        if controls.band {
            ui.checkbox(&mut self.draft.style.band, tr(es, "Bar behind the text"));
        }
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr(es, "Done")).clicked() {
                    self.key_panel.page = Page::Key;
                }
            })
        });
    }
    pub(super) fn image_editor(&mut self, ui: &mut egui::Ui, look: &Look) {
        let full_width = [ui.available_width(), 36.];
        let has_image = !self.draft.image.is_empty() || self.icon_library.dirty_for(&self.draft.id);
        let icon_available = !has_image
            && self
                .inspection
                .as_ref()
                .is_some_and(|i| crate::icons::wanted(i).is_some());

        let manual = self
            .inspection
            .as_ref()
            .is_some_and(|i| i.appearance["visual_type"].is_null());
        if (manual || self.draft.state.is_some())
            && ui
                .add_sized(full_width, egui::Button::new(tr(self.es, "Icon library")))
                .clicked()
        {
            let recalled = crate::icon_memory::default_path()
                .and_then(|path| crate::icon_memory::recall(&path, &self.draft.image));
            self.icon_library.begin(&self.draft.id, recalled);
            self.key_panel.page = Page::Key;
        }
        if icon_available
            && ui
                .add_sized(full_width, egui::Button::new(tr(self.es, "Use app icon")))
                .on_hover_text(tr(
                    self.es,
                    "Take the installed icon of the application this key opens first",
                ))
                .clicked()
            && self.command(Job::AppIcon {
                button: self.draft.id.clone(),
                application: None,
            })
        {
            self.icon_library.reset();
            self.image_target = Some((self.draft.id.clone(), self.draft.state.clone()));
            self.icon_asked = true;
            self.key_panel.page = Page::Key;
        }
        if manual || icon_available {
            ui.separator();
        }
        ui.label(look.muted_text(tr(self.es, "From a PNG or JPEG file")));
        ui.horizontal(|ui| {
            ui.add(
                look.field(
                    &mut self.image_path,
                    tr(self.es, "/path/to/image.png or .jpg"),
                )
                .desired_width((ui.available_width() - 100.).max(80.)),
            );
            if ui
                .add_enabled(
                    !self.image_path.trim().is_empty(),
                    egui::Button::new(tr(self.es, "Import")),
                )
                .clicked()
                && self.command(Job::Transfer {
                    path: PathBuf::from(self.image_path.trim()),
                    kind: TransferKind::Image,
                })
            {
                self.image_target = Some((self.draft.id.clone(), self.draft.state.clone()));
                self.icon_library.reset();
                self.transfer_active = true;
                self.key_panel.page = Page::Key;
            }
        });
        if has_image {
            ui.separator();
            if ui
                .add_sized(full_width, look.dangerous(tr(self.es, "Remove image")))
                .clicked()
            {
                self.icon_library.reset();
                self.draft.image.clear();
                self.discard_unused_imports();
                self.key_panel.page = Page::Key;
            }
        }
    }
}
