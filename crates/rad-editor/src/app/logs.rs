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
pub(super) struct RecentLog {
    requested: Option<Source>,
    state: State,
}

enum Source {
    Runtime,
    Plugin(String),
}

#[derive(Default)]
enum State {
    #[default]
    Hidden,
    Reading(Source),
    Abandoned,
    Visible {
        plugin: Option<String>,
        text: String,
        dropped: String,
    },
}

impl RecentLog {
    pub(super) fn dismiss_plugin(&mut self) {
        if matches!(self.requested, Some(Source::Plugin(_)))
            || matches!(
                self.state,
                State::Reading(Source::Plugin(_))
                    | State::Visible {
                        plugin: Some(_),
                        ..
                    }
            )
        {
            self.dismiss();
        }
    }

    pub(super) fn dismiss(&mut self) {
        self.requested = None;
        self.state = match self.state {
            State::Reading(_) | State::Abandoned => State::Abandoned,
            _ => State::Hidden,
        };
    }

    pub(super) fn discard_late_error(&mut self) -> bool {
        let abandoned = matches!(self.state, State::Abandoned);
        if abandoned || matches!(self.state, State::Reading(_)) {
            self.state = State::Hidden;
        }
        abandoned
    }

    pub(super) fn accept(&mut self, data: ResponseData) {
        let State::Reading(source) = std::mem::take(&mut self.state) else {
            return;
        };
        let (plugin, text, dropped) = match (source, data) {
            (Source::Runtime, ResponseData::RuntimeLog(log)) => {
                let lines = log
                    .entries
                    .iter()
                    .map(crate::diagnostics::log_line)
                    .collect::<Vec<_>>();
                (None, lines.join("\n"), log.dropped)
            }
            (Source::Plugin(id), ResponseData::PluginLog(log)) if id == log.plugin_id => {
                (Some(id), log.lines.join("\n"), "0".into())
            }
            _ => return,
        };
        self.state = State::Visible {
            plugin,
            text,
            dropped,
        };
    }
}

impl App {
    pub(super) fn send_requested_log(&mut self) -> bool {
        if self.worker.busy() {
            return false;
        }
        let Some(source) = self.recent_log.requested.take() else {
            return false;
        };
        let request = match &source {
            Source::Plugin(id) => Request::PluginLog {
                plugin_id: id.clone(),
            },
            Source::Runtime => Request::RuntimeLog {},
        };
        if self.command(Job::Request(request)) {
            self.recent_log.state = State::Reading(source);
        }
        true
    }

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
                    if ui.button(tr(self.es, "View log")).clicked()
                        && !matches!(self.recent_log.state, State::Reading(_))
                    {
                        self.recent_log.requested = Some(match plugin {
                            Some(id) => Source::Plugin(id.to_owned()),
                            None => Source::Runtime,
                        });
                        self.send_requested_log();
                    }
                },
            );
            let State::Visible {
                plugin: source,
                text,
                dropped,
            } = &self.recent_log.state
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
