use super::{
    App, Drag, NewAction, SEARCH_DEBOUNCE_MS,
    inspector::{padding, title_bar},
    look::{Icon, Look, RADIUS, icon_button, paint_icon, single_line},
    tr,
};
use eframe::egui::{self, CornerRadius};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Category {
    Native,
    Indicators,
    Plugin(String),
    Applications,
}

enum Badge<'a> {
    Icon(Icon),
    Application(
        &'a mut super::application_icons::ApplicationIcons,
        &'a str,
        std::time::Duration,
    ),
}

pub(super) fn header(
    ui: &mut egui::Ui,
    look: &Look,
    title: &str,
    icon: Icon,
    open: bool,
    foldable: bool,
) -> egui::Response {
    let height = if ui.clip_rect().height() < 470. {
        41.
    } else {
        50.
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        if foldable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.hline(rect.x_range(), rect.top(), egui::Stroke::new(1., look.line));
        if foldable && ui.is_enabled() && (response.hovered() || response.has_focus()) {
            painter.rect_filled(
                rect.shrink2(egui::vec2(0., 4.)),
                CornerRadius::same(RADIUS),
                look.hover,
            );
        }
        let color = if open { look.accent } else { look.sub };
        paint_icon(
            painter,
            rect.left_center() + egui::vec2(19., 0.),
            icon,
            color,
        );
        let galley = single_line(painter, title, rect.width() - 74., 14.5, look.text);
        look.paint_heading(
            painter,
            rect.left_center() + egui::vec2(40., -galley.size().y / 2.),
            galley,
            look.text,
        );
        if foldable {
            let caret = if open { "caret-down" } else { "caret-right" };
            paint_icon(
                painter,
                rect.right_center() - egui::vec2(17., 0.),
                Icon::Phosphor(caret),
                look.muted,
            );
        }
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::CollapsingHeader,
            ui.is_enabled(),
            open,
            title,
        )
    });
    response
}

fn row(
    ui: &mut egui::Ui,
    look: &Look,
    badge: Badge<'_>,
    name: &str,
    drag: &Drag,
    selected: bool,
) -> egui::Response {
    let compact = ui.clip_rect().height() < 470.;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), if compact { 36. } else { 43. }),
        egui::Sense::click_and_drag(),
    );
    if response.drag_started() {
        response.dnd_set_drag_payload(drag.clone());
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, name)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hover = ui.is_enabled() && (response.hovered() || response.has_focus());
        if selected || hover {
            painter.rect_filled(
                rect,
                CornerRadius::same(RADIUS),
                if selected { look.tint } else { look.hover },
            );
        }
        let middle = rect.left_center();
        let side = if compact { 26. } else { 29. };
        let square = egui::Rect::from_center_size(
            middle + egui::vec2(10. + side / 2., 0.),
            egui::Vec2::splat(side),
        );
        painter.rect_filled(
            square,
            CornerRadius::same(7),
            if hover { look.surface } else { look.hover },
        );
        match badge {
            Badge::Icon(icon) => paint_icon(painter, square.center(), icon, look.text),
            Badge::Application(icons, desktop, now) => {
                if let Some((texture, alpha)) = icons.show(ui.ctx(), desktop, now) {
                    if let Some(texture) = texture {
                        let size = texture.size_vec2();
                        let size = size * (18. / size.x.max(size.y));
                        painter.image(
                            texture.id(),
                            egui::Rect::from_center_size(square.center(), size),
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                            egui::Color32::WHITE.gamma_multiply(alpha),
                        );
                    } else {
                        paint_icon(
                            painter,
                            square.center(),
                            Icon::Apps,
                            look.muted.gamma_multiply(alpha),
                        );
                    }
                }
            }
        }
        let color = if selected {
            look.accent
        } else if hover {
            look.text
        } else {
            look.sub
        };
        let width = rect.width() - side - 54.;
        let galley = single_line(painter, name, width, 14., color);
        let at = middle + egui::vec2(21. + side, -galley.size().y / 2.);
        painter.galley(at, galley, color);
        if hover {
            paint_icon(
                painter,
                rect.right_center() - egui::vec2(17., 0.),
                Icon::Grip,
                look.muted,
            );
        }
    }
    response
}

pub(super) fn search_box(
    ui: &mut egui::Ui,
    look: &Look,
    query: &mut String,
    hint: &str,
    clear: &str,
) -> bool {
    let search = ui.add(
        look.field(query, hint)
            .margin(egui::Margin {
                left: 38,
                right: 34,
                top: 10,
                bottom: 10,
            })
            .desired_width(f32::INFINITY),
    );
    paint_icon(
        ui.painter(),
        search.rect.left_center() + egui::vec2(18., 0.),
        Icon::Phosphor("magnifying-glass"),
        look.muted,
    );
    if !query.is_empty() {
        let rect = egui::Rect::from_center_size(
            search.rect.right_center() - egui::vec2(17., 0.),
            egui::Vec2::splat(28.),
        );
        let button = ui.interact(rect, search.id.with("clear"), egui::Sense::click());
        paint_icon(
            ui.painter(),
            rect.center(),
            Icon::Close,
            if button.hovered() {
                look.text
            } else {
                look.muted
            },
        );
        if button.on_hover_text(clear).clicked() {
            query.clear();
            search.request_focus();
            return true;
        }
    }
    search.changed()
}

impl App {
    pub(super) fn picked_action_name(&self) -> Option<String> {
        match self.key_panel.pick.as_ref()? {
            Drag::Add { action, .. } => Some(self.action_name(action)),
            Drag::Folder => Some(tr(self.es, "Folder").to_owned()),
            _ => None,
        }
    }
    pub(super) fn cancel_action_pick(&mut self) {
        self.key_panel.pick = None;
    }
    pub(super) fn place_picked_action(&mut self, position: usize) -> bool {
        let Some(pick) = self.key_panel.pick.take() else {
            return false;
        };
        let button = self.slot_id(position);
        if matches!(pick, Drag::Folder) && button.is_some() {
            self.warn(tr(self.es, "Choose an empty key for the folder"));
            self.key_panel.pick = Some(pick);
            return true;
        }
        if self.selected_slot != Some(position) {
            self.select(position, button);
        } else if self.adding_action() {
            self.leave_inspector();
        }
        match pick {
            Drag::Add { action, .. } => self.choose_action(position, action),
            Drag::Folder => self.create(position, true),
            _ => return false,
        }
        true
    }
    fn pick_action(&mut self, pick: Drag) {
        self.key_panel.pick = Some(pick);
        if let Some(position) = self.selected_slot {
            self.place_picked_action(position);
        }
    }
    fn matches_query(&self, label: &str) -> bool {
        label
            .to_lowercase()
            .contains(&self.catalog.query.trim().to_lowercase())
    }
    fn native_matches(&self, label: &str) -> bool {
        self.matches_query(label) || self.matches_query(tr(self.es, "RAD"))
    }
    fn category(&mut self, ui: &mut egui::Ui, look: &Look, category: Category) -> bool {
        let (title, icon) = match &category {
            Category::Native => (tr(self.es, "RAD").to_owned(), Icon::Apps),
            Category::Indicators => (tr(self.es, "Indicators").to_owned(), Icon::Phosphor("eye")),
            Category::Plugin(id) => (self.plugin_group_name(id), super::plugins::plugin_icon(id)),
            Category::Applications => (
                tr(self.es, "Applications").to_owned(),
                Icon::Phosphor("desktop"),
            ),
        };
        let searching = !self.catalog.query.trim().is_empty();
        let open = self.expanded.contains(&category) || searching;
        if header(ui, look, &title, icon, open, !searching).clicked() {
            if open {
                self.expanded.remove(&category);
            } else {
                self.expanded.insert(category);
            }
        }
        open
    }
    pub(super) fn actions(&mut self, ui: &mut egui::Ui, look: &Look) {
        let adding = self.adding_action();
        let pad = padding(ui);
        let mut reset_scroll = false;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(pad, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                title_bar(ui, |ui| {
                    let title = if adding {
                        if icon_button(
                            ui,
                            look,
                            Icon::Phosphor("arrow-left"),
                            tr(self.es, "Back to key (Esc)"),
                        )
                        .clicked()
                        {
                            self.leave_inspector();
                        }
                        tr(self.es, "Add action")
                    } else {
                        tr(self.es, "Actions")
                    };
                    look.heading(ui, title, 18.);
                });
                if search_box(
                    ui,
                    look,
                    &mut self.catalog.query,
                    tr(self.es, "Search actions"),
                    tr(self.es, "Clear search"),
                ) {
                    self.cancel_action_pick();
                    self.catalog.entries.clear();
                    self.catalog.next = None;
                    self.catalog_more = false;
                    self.catalog_due = Some(self.now_ms() + SEARCH_DEBOUNCE_MS);
                    if let Some(wake) = &self.search_wake {
                        wake.schedule(std::time::Duration::from_millis(SEARCH_DEBOUNCE_MS));
                    }
                    reset_scroll = true;
                }
                ui.add_space(5.);
            });
        let mut list = egui::ScrollArea::vertical()
            .id_salt(("palette", adding))
            .auto_shrink(false);
        if reset_scroll {
            list = list.vertical_scroll_offset(0.);
        }
        list.show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(pad - 10, 0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    self.palette_groups(ui, look);
                });
        });
    }

    fn palette_groups(&mut self, ui: &mut egui::Ui, look: &Look) {
        let natives: Vec<_> = [
            (Icon::Phosphor("folder-plus"), None),
            (Icon::Phosphor("arrow-square-out"), Some(NewAction::OpenApp)),
            (
                Icon::Phosphor("hourglass"),
                Some(NewAction::Wait(super::DEFAULT_WAIT_MS)),
            ),
            (
                Icon::Phosphor("sun"),
                Some(NewAction::Brightness(
                    rad_api::BrightnessDirection::Increase,
                )),
            ),
            (Icon::Phosphor("moon"), Some(NewAction::Sleep)),
        ]
        .into_iter()
        .filter(|(_, action)| match action {
            Some(action) => self.native_matches(&self.action_name(action)),
            None => self.control.selected().is_none() && self.native_matches(tr(self.es, "Folder")),
        })
        .collect();
        let mut found = !natives.is_empty();
        if found && self.category(ui, look, Category::Native) {
            for (icon, action) in natives {
                let badge = Badge::Icon(icon);
                match action {
                    Some(action) => self.list_action(ui, look, badge, action),
                    None => self.navigation_rows(ui, look, badge),
                }
            }
            ui.add_space(10.);
        }
        found |= self.plugin_rows(ui, look);
        let applications = self.catalog.query.trim().is_empty()
            || self.application_catalog_loading(super::launcher::CatalogTarget::Actions)
            || !self.catalog.entries.is_empty();
        if applications && self.category(ui, look, Category::Applications) {
            self.application_rows(ui, look);
        }
        if !found && !applications {
            ui.add_space(22.);
            ui.vertical_centered(|ui| {
                ui.label(look.muted_text(tr(self.es, "No matches. Try another search.")));
            });
        }
        ui.add_space(12.);
    }

    fn plugin_group_name(&self, id: &str) -> String {
        if let Some(item) = self.plugins.status["items"]
            .as_array()
            .and_then(|items| items.iter().find(|i| i["id"] == id))
        {
            super::plugins::plugin_name(item, self.es)
        } else {
            super::plugins::plugin_name(&serde_json::json!({"id":id}), self.es)
        }
    }
    fn plugin_rows(&mut self, ui: &mut egui::Ui, look: &Look) -> bool {
        if !self.connected {
            return false;
        }
        let mut groups = std::collections::BTreeMap::<Category, Vec<_>>::new();
        let actions_only = self.adding_action() && self.control.selected().is_some();
        for entry in self.plugins.catalog.iter().filter(|entry| {
            entry.ready && (!entry.visual || (!actions_only && entry.is_indicator()))
        }) {
            if let Some(id) = crate::plugins::plugin_id(&entry.type_key)
                && (self.matches_query(entry.shown(self.es))
                    || (entry.visual && self.matches_query(tr(self.es, "Indicators")))
                    || self.matches_query(&self.plugin_group_name(id)))
            {
                let group = if entry.visual {
                    Category::Indicators
                } else {
                    Category::Plugin(id.to_owned())
                };
                groups
                    .entry(group)
                    .or_default()
                    .push((super::plugins::plugin_icon(id), entry.clone()));
            }
        }
        let found = !groups.is_empty();
        let usable = !self.plugins.form_pending && !self.plugins.form_loading;
        for (category, entries) in groups {
            if self.category(ui, look, category) {
                ui.add_enabled_ui(usable, |ui| {
                    for (icon, entry) in entries {
                        self.list_action(ui, look, Badge::Icon(icon), NewAction::Plugin(entry));
                    }
                });
                ui.add_space(10.);
            }
        }
        found
    }

    fn list_action(&mut self, ui: &mut egui::Ui, look: &Look, badge: Badge<'_>, action: NewAction) {
        let label = self.action_name(&action);
        let selected = match &self.key_panel.pick {
            Some(Drag::Add { action: picked, .. }) => match (&action, picked) {
                (NewAction::Plugin(a), NewAction::Plugin(b)) => a.type_key == b.type_key,
                (NewAction::Launcher(a), NewAction::Launcher(b)) => {
                    a.desktop_entry == b.desktop_entry
                }
                _ => std::mem::discriminant(&action) == std::mem::discriminant(picked),
            },
            _ => false,
        };
        let hint = if self.adding_action() {
            label.as_str()
        } else if matches!(&action,NewAction::Plugin(entry) if entry.visual) {
            tr(self.es, "Choose a key to change its appearance")
        } else {
            tr(self.es, "Drag onto a key or click to choose a key")
        };
        let drag = Drag::Add {
            action,
            label: label.clone(),
        };
        let badge = match &drag {
            Drag::Add {
                action: NewAction::Launcher(entry),
                ..
            } => Badge::Application(
                &mut self.application_icons,
                &entry.desktop_entry,
                self.started.elapsed(),
            ),
            _ => badge,
        };
        let response = row(ui, look, badge, &label, &drag, selected).on_hover_text(hint);
        if response.clicked() {
            self.pick_action(drag);
        } else if response.drag_started() {
            self.cancel_action_pick();
        }
    }
    fn navigation_rows(&mut self, ui: &mut egui::Ui, look: &Look, badge: Badge) {
        let selected = matches!(self.key_panel.pick, Some(Drag::Folder));
        let folder = row(
            ui,
            look,
            badge,
            tr(self.es, "Folder"),
            &Drag::Folder,
            selected,
        );
        if folder.clicked() {
            self.pick_action(Drag::Folder);
        } else if folder.drag_started() {
            self.cancel_action_pick();
        }
    }
    fn application_rows(&mut self, ui: &mut egui::Ui, look: &Look) {
        let loading = self.application_catalog_loading(super::launcher::CatalogTarget::Actions);
        if loading {
            ui.spinner();
        } else if self.catalog.entries.is_empty() {
            ui.add_space(4.);
            ui.label(look.muted_text(tr(self.es, "No applications found")));
        }
        for entry in self.catalog.entries.clone() {
            self.list_action(
                ui,
                look,
                Badge::Icon(Icon::Apps),
                NewAction::Launcher(entry),
            );
        }
        if self.catalog.next.is_some() && !loading {
            ui.add_space(6.);
            if ui.button(tr(self.es, "More…")).clicked() {
                self.catalog_more = true;
                self.catalog_due = Some(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn application_icons_are_requested_only_for_visible_open_rows() {
        let mut app = App::with_preferences_path("/nonexistent/rad-test".into(), None);
        app.catalog.entries.push(crate::catalog::Entry {
            desktop_entry: "x.desktop".into(),
            name: "X".into(),
        });
        let ctx = egui::Context::default();
        let look = Look::new(&crate::theme::Palette::default());
        let draw = |app: &mut App, visible: bool| {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                if !visible {
                    ui.set_clip_rect(egui::Rect::NOTHING);
                }
                app.actions(ui, &look);
            });
        };
        draw(&mut app, true);
        assert!(!app.application_icons.requested(), "folded category");
        app.expanded.insert(Category::Applications);
        draw(&mut app, false);
        assert!(!app.application_icons.requested(), "clipped rows");
        draw(&mut app, true);
        assert!(
            app.application_icons.requested(),
            "visible open row requests its icon"
        );
        app.application_icons = Default::default();
        app.expanded.remove(&Category::Applications);
        app.catalog.query = "X".into();
        draw(&mut app, true);
        assert!(
            app.application_icons.requested(),
            "search reveals folded rows"
        );
    }
}
