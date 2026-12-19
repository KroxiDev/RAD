use super::{App, Icon, Look, Section, paint_icon, tr};
use eframe::egui::{self, Align, Align2, FontId, Layout, Sense, Stroke, Ui, vec2};

const SECTIONS: [Section; 7] = [
    Section::General,
    Section::Application,
    Section::Plugins,
    Section::Backup,
    Section::Automation,
    Section::Updates,
    Section::Advanced,
];

impl Section {
    fn presentation(self) -> (&'static str, Icon) {
        match self {
            Self::General => ("Stream Deck", Icon::Deck),
            Self::Application => ("Application", Icon::Phosphor("desktop")),
            Self::Plugins => ("Plugins", Icon::Phosphor("plug")),
            Self::Backup => ("Backups", Icon::Phosphor("file-archive")),
            Self::Automation => ("Automation", Icon::Phosphor("terminal")),
            Self::Updates => ("Updates", Icon::Phosphor("arrows-clockwise")),
            Self::Advanced => ("Advanced", Icon::Phosphor("faders-horizontal")),
        }
    }
}

impl App {
    pub(super) fn section_name(&self, section: Section) -> &'static str {
        tr(self.es, section.presentation().0)
    }

    pub(super) fn settings_navigation(&mut self, ui: &mut Ui, look: &Look, current: Section) {
        let width = ui.available_width();
        if width <= 850. {
            egui::Panel::top("settings-navigation")
                .frame(look.panel(look.surface, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        look.heading(ui, tr(self.es, "Settings"), 20.);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.section_picker(ui, look, current);
                        });
                    });
                });
            return;
        }
        let narrow = width <= 935.;
        let outer = if narrow {
            185.
        } else {
            (width * 0.2).clamp(216., 290.)
        };
        let margin = egui::Margin::symmetric(if narrow { 10 } else { 16 }, 0);
        egui::Panel::left("settings-sidebar")
            .exact_size(outer)
            .resizable(false)
            .frame(look.panel(look.surface, 0).inner_margin(margin))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("sections")
                    .show(ui, |ui| {
                        self.section_list(ui, look, current);
                    });
            });
    }

    fn section_picker(&mut self, ui: &mut Ui, look: &Look, current: Section) {
        super::layout::combo("preferences-section", 175., look)
            .selected_text(self.section_name(current))
            .show_ui(ui, |ui| {
                for section in SECTIONS {
                    if ui
                        .selectable_label(section == current, self.section_name(section))
                        .clicked()
                    {
                        self.open_settings(section);
                    }
                }
            });
    }

    fn section_list(&mut self, ui: &mut Ui, look: &Look, current: Section) {
        ui.spacing_mut().item_spacing.y = 4.;
        let width = ui.available_width();
        ui.add_space(33.);
        let (_, heading) = ui.allocate_space(vec2(width, 30.));
        super::layout::title_at(
            ui,
            look,
            heading.left_center() + vec2(12., 0.),
            tr(self.es, "Settings"),
            24.,
        );
        ui.add_space(20.);
        for section in SECTIONS {
            if matches!(section, Section::Plugins | Section::Updates) {
                let (_, gap) = ui.allocate_space(vec2(width, 13.));
                ui.painter().hline(
                    gap.shrink(12.).x_range(),
                    gap.center().y,
                    Stroke::new(1., look.line),
                );
            }
            let selected = current == section;
            let label = self.section_name(section);
            let (rect, response) = ui.allocate_exact_size(vec2(width, 43.), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    ui.is_enabled(),
                    selected,
                    label,
                )
            });
            if selected || response.hovered() || response.has_focus() {
                ui.painter()
                    .rect_filled(rect, 9, if selected { look.tint } else { look.hover });
            }
            let color = if selected { look.accent } else { look.sub };
            let center = rect.left_center() + vec2(23., 0.);
            paint_icon(ui.painter(), center, section.presentation().1, color);
            ui.painter().text(
                center + vec2(21., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(if width < 172. { 13.5 } else { 14.5 }),
                color,
            );
            let pending = match section {
                Section::General => self.general_unapplied(),
                Section::Automation => self.permissions_unapplied(),
                Section::Plugins => self.plugin_settings_unapplied(),
                _ => false,
            };
            if pending && !selected {
                ui.painter()
                    .circle_filled(rect.right_center() - vec2(12., 0.), 3., look.accent);
            }
            if response.clicked() && !selected {
                self.open_settings(section);
            }
        }
        ui.add_space(24.);
    }
}
