use super::{
    App, Job,
    look::{Icon, Look},
    settings::layout,
    tr,
};
use crate::Request;
use eframe::egui;
use rad_api::ResponseData;

#[derive(Default)]
pub(super) enum RecentLog {
    #[default]
    Hidden,
    Reading(Option<String>),
    Abandoned,
    Visible {
        plugin: Option<String>,
        text: String,
        dropped: String,
    },
}

impl RecentLog {
    pub(super) fn dismiss_plugin(&mut self) {
        if matches!(
            self,
            Self::Reading(Some(_))
                | Self::Visible {
                    plugin: Some(_),
                    ..
                }
        ) {
            self.dismiss();
        }
    }

    pub(super) fn dismiss(&mut self) {
        *self = match self {
            Self::Reading(_) | Self::Abandoned => Self::Abandoned,
            _ => Self::Hidden,
        };
    }

    pub(super) fn discard_late_error(&mut self) -> bool {
        let abandoned = matches!(self, Self::Abandoned);
        if abandoned || matches!(self, Self::Reading(_)) {
            *self = Self::Hidden;
        }
        abandoned
    }

    pub(super) fn accept(&mut self, data: ResponseData) {
        let Self::Reading(plugin) = std::mem::take(self) else {
            return;
        };
        let (text, dropped) = match data {
            ResponseData::RuntimeLog(log) if plugin.is_none() => {
                let lines = log
                    .entries
                    .iter()
                    .map(crate::diagnostics::log_line)
                    .collect::<Vec<_>>();
                (lines.join("\n"), log.dropped)
            }
            ResponseData::PluginLog(log) if plugin.as_ref() == Some(&log.plugin_id) => {
                (log.lines.join("\n"), "0".into())
            }
            _ => return,
        };
        *self = Self::Visible {
            plugin,
            text,
            dropped,
        };
    }
}

impl App {
    pub(super) fn show_recent_log(&mut self, ui: &mut egui::Ui, look: &Look, plugin: Option<&str>) {
        if !self.connected {
            self.recent_log.dismiss();
            return;
        }
        ui.add_space(12.);
        layout::card(ui, look, |ui| {
            layout::row(
                ui,
                look,
                Some(Icon::Phosphor("clipboard-text")),
                if plugin.is_some() {
                    tr(self.es, "Recent messages from this plugin")
                } else {
                    tr(self.es, "Recent messages from RAD")
                },
                "",
                130.,
                |ui| {
                    if !self.worker.busy() && ui.button(tr(self.es, "View log")).clicked() {
                        let request = match plugin {
                            Some(id) => Request::PluginLog {
                                plugin_id: id.to_owned(),
                            },
                            None => Request::RuntimeLog {},
                        };
                        if self.command(Job::Request(request)) {
                            self.recent_log = RecentLog::Reading(plugin.map(str::to_owned));
                        }
                    }
                },
            );
            let RecentLog::Visible {
                plugin: source,
                text,
                dropped,
            } = &self.recent_log
            else {
                return;
            };
            if source.as_deref() != plugin {
                return;
            }
            if text.is_empty() {
                ui.label(look.muted_text(tr(self.es, "No recent messages")));
            } else {
                ui.add(
                    egui::Label::new(egui::RichText::new(text).monospace())
                        .wrap()
                        .selectable(true),
                );
            }
            if dropped != "0" {
                ui.label(format!(
                    "{dropped} {}",
                    tr(self.es, "older messages were discarded")
                ));
            }
            ui.add_space(14.);
        });
    }
}
