use super::{Icon, Look, paint_icon};
use eframe::egui::{self, Align, FontId, Layout, Rect, Sense, Stroke, Ui, UiBuilder, vec2};

pub(in crate::app) fn card(ui: &mut Ui, look: &Look, body: impl FnOnce(&mut Ui)) {
    let margin = if ui.available_width() < 550. { 16 } else { 24 };
    egui::Frame::new()
        .fill(look.surface)
        .stroke(Stroke::new(1., look.line))
        .corner_radius(14)
        .inner_margin(egui::Margin::symmetric(margin, 0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            body(ui);
        });
}

pub(in crate::app) fn heading(ui: &mut Ui, look: &Look, title: &str) {
    ui.add_space(17.);
    look.heading(ui, title, 16.);
    ui.add_space(6.);
}

pub(super) fn title_at(ui: &Ui, look: &Look, left: egui::Pos2, title: &str, size: f32) {
    let galley =
        ui.painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(size), look.text);
    let pos = left - vec2(0., galley.size().y * 0.5);
    look.paint_heading(ui.painter(), pos, galley, look.text);
}

pub(in crate::app) fn combo(id: &'static str, width: f32, look: &Look) -> egui::ComboBox {
    let stroke = Stroke::new(1., look.sub);
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .icon(move |ui, rect, _, open| {
            let c = rect.center();
            let h = if open { -2. } else { 2. };
            ui.painter().line(
                vec![c + vec2(-4.5, -h), c + vec2(0., h), c + vec2(4.5, -h)],
                stroke,
            );
        })
}

pub(in crate::app) fn divider(ui: &mut Ui, look: &Look) {
    let rect = ui.available_rect_before_wrap();
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1., look.line));
    ui.add_space(1.);
}

pub(in crate::app) fn row(
    ui: &mut Ui,
    look: &Look,
    icon: Option<Icon>,
    title: &str,
    help: &str,
    controls_width: f32,
    controls: impl FnOnce(&mut Ui),
) {
    let width = ui.available_width();
    let icon = icon.filter(|_| width >= 380.);
    let indent = if icon.is_some() { 34. } else { 0. };
    let stacked = width < controls_width + indent + 150.;
    let reserve = if stacked { 0. } else { controls_width + 16. };
    let label_width = (width - indent - reserve).max(1.);
    let label = ui.painter().layout(
        title.to_owned(),
        FontId::proportional(14.5),
        look.text,
        label_width,
    );
    let detail = (!help.is_empty()).then(|| {
        ui.painter().layout(
            help.to_owned(),
            FontId::proportional(13.5),
            look.muted,
            label_width,
        )
    });
    let text_height = label.size().y + detail.as_ref().map_or(0., |text| 4. + text.size().y);
    let height = (text_height + 31.).max(68.);
    let (_, rect) = ui.allocate_space(vec2(width, height + if stacked { 44. } else { 0. }));
    let line = rect.with_max_y(rect.top() + height);
    if let Some(icon) = icon {
        paint_icon(
            ui.painter(),
            line.left_center() + vec2(9., 0.),
            icon,
            look.sub,
        );
    }
    let pos = line.left_center() + vec2(indent, -text_height * 0.5);
    let next = pos + vec2(0., label.size().y + 4.);
    ui.painter().galley(pos, label, look.text);
    if let Some(detail) = detail {
        ui.painter().galley(next, detail, look.muted);
    }
    let area = if stacked {
        Rect::from_min_max(
            line.left_bottom() - vec2(0., 8.),
            rect.right_bottom() - vec2(0., 8.),
        )
    } else {
        line.with_min_x(line.right() - controls_width)
    };
    let mut right = ui.new_child(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::right_to_left(Align::Center)),
    );
    right.spacing_mut().interact_size.y = 36.;
    controls(&mut right);
}

pub(in crate::app) fn toggle(ui: &mut Ui, look: &Look, label: &str, enabled: bool) -> bool {
    let (hitbox, mut response) = ui.allocate_exact_size(vec2(39., 34.), Sense::click());
    let clicked = response.clicked();
    if clicked {
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), enabled, label)
    });
    let t = ui.ctx().animate_bool_with_time(response.id, enabled, 0.14);
    let track = Rect::from_center_size(hitbox.center(), vec2(39., 23.));
    let fill = look.pressed.lerp_to_gamma(look.accent, t);
    ui.painter().rect_filled(track, 12, fill);
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(2.),
            14,
            Stroke::new(1., look.sub),
            egui::StrokeKind::Outside,
        );
    }
    let knob = track.center() + vec2(16. * t - 8., 0.);
    ui.painter()
        .circle_filled(knob, 7.5, look.sub.lerp_to_gamma(look.on_accent, t));
    response.on_hover_text(label);
    clicked
}
