use crate::theme::Palette;
use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub(super) const RADIUS: u8 = 8;
pub(super) const KEY_RADIUS: u8 = 10;

#[derive(Clone)]
pub(super) struct Look {
    pub background: Color32,
    pub surface: Color32,
    pub field: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub key: Color32,
    pub bezel: Color32,
    pub empty_key: Color32,
    pub line: Color32,
    pub border: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub tint: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub ok: Color32,
    pub warn: Color32,
}

pub(super) fn single_line(
    painter: &egui::Painter,
    text: &str,
    width: f32,
    size: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap.max_width = width.max(0.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

impl Look {
    pub fn new(palette: &Palette) -> Self {
        let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        Self {
            background: rgb(palette.background),
            surface: rgb([29, 30, 33]),
            field: rgb([22, 23, 26]),
            raised: rgb([37, 38, 43]),
            hover: rgb([45, 47, 52]),
            pressed: rgb([55, 56, 61]),
            key: rgb([42, 43, 48]),
            bezel: rgb([12, 13, 16]),
            empty_key: rgb([25, 26, 30]),
            line: rgb([48, 49, 53]),
            border: rgb([57, 58, 62]),
            text: rgb(palette.foreground),
            sub: rgb([185, 187, 195]),
            muted: rgb([146, 149, 159]),
            accent: rgb(palette.accent),
            tint: rgb([49, 43, 37]),
            on_accent: rgb([45, 27, 7]),
            danger: rgb([255, 139, 131]),
            ok: rgb([120, 214, 172]),
            warn: rgb([255, 198, 103]),
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let look = self.clone();
        ctx.all_styles_mut(move |style| {
            let radius = CornerRadius::same(RADIUS);
            let visuals = &mut style.visuals;
            *visuals = egui::Visuals::dark();
            visuals.panel_fill = look.background;
            visuals.window_fill = look.surface;
            visuals.window_stroke = Stroke::new(1., look.line);
            visuals.window_corner_radius = CornerRadius::same(KEY_RADIUS);
            visuals.extreme_bg_color = look.field;
            visuals.faint_bg_color = look.surface;
            visuals.override_text_color = Some(look.text);
            visuals.weak_text_color = Some(look.muted);
            visuals.warn_fg_color = look.warn;
            visuals.error_fg_color = look.danger;
            visuals.hyperlink_color = look.accent;
            visuals.selection.bg_fill = Color32::from_rgb(88, 62, 37);
            visuals.selection.stroke = Stroke::new(1., look.accent);
            visuals.menu_corner_radius = CornerRadius::same(RADIUS + 2);
            let widgets = &mut visuals.widgets;
            for (state, fill, border) in [
                (&mut widgets.noninteractive, look.surface, look.line),
                (&mut widgets.inactive, look.raised, look.border),
                (&mut widgets.hovered, look.hover, look.muted),
                (&mut widgets.active, look.pressed, look.accent),
                (&mut widgets.open, look.hover, look.border),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = Stroke::new(1., border);
                state.fg_stroke = Stroke::new(1., look.text);
                state.corner_radius = radius;
                state.expansion = 0.;
            }
            style.spacing.window_margin = egui::Margin::same(16);
            style.spacing.item_spacing = egui::vec2(8., 8.);
            style.spacing.button_padding = egui::vec2(10., 5.);
            style.spacing.interact_size.y = 28.;
            for (text_style, size) in [
                (egui::TextStyle::Small, 12.),
                (egui::TextStyle::Body, 14.),
                (egui::TextStyle::Button, 14.),
                (egui::TextStyle::Monospace, 13.),
                (egui::TextStyle::Heading, 18.),
            ] {
                if let Some(font) = style.text_styles.get_mut(&text_style) {
                    font.size = size;
                }
            }
        });
    }

    pub fn panel(&self, fill: Color32, margin: i8) -> egui::Frame {
        egui::Frame::new().fill(fill).inner_margin(margin)
    }
    pub fn heading(&self, ui: &mut egui::Ui, text: &str, size: f32) -> egui::Response {
        let galley = single_line(ui.painter(), text, ui.available_width(), size, self.text);
        self.heading_label(ui, galley)
    }
    pub fn heading_label(
        &self,
        ui: &mut egui::Ui,
        galley: std::sync::Arc<egui::Galley>,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), galley.text())
        });
        self.paint_heading(ui.painter(), rect.min, galley, self.text);
        response
    }
    pub fn paint_heading(
        &self,
        painter: &egui::Painter,
        pos: egui::Pos2,
        galley: std::sync::Arc<egui::Galley>,
        color: Color32,
    ) {
        let weight = if galley.size().y < 19. { 0.45 } else { 0.87 };
        let offset = egui::vec2(1. / painter.pixels_per_point(), 0.);
        painter.galley_with_override_text_color(pos, galley.clone(), color);
        painter.galley_with_override_text_color(pos + offset, galley, color.gamma_multiply(weight));
    }
    pub fn field<'a>(&self, text: &'a mut String, hint: &str) -> egui::TextEdit<'a> {
        egui::TextEdit::singleline(text)
            .hint_text(hint.to_owned())
            .margin(egui::vec2(8., 5.))
    }
    pub fn muted_text(&self, text: impl Into<String>) -> egui::RichText {
        egui::RichText::new(text).color(self.muted)
    }
    pub fn primary<'a>(&self, text: &str) -> egui::Button<'a> {
        egui::Button::new(egui::RichText::new(text).color(self.on_accent).strong())
            .fill(self.accent)
            .stroke(Stroke::NONE)
    }
    pub fn dangerous<'a>(&self, text: &str) -> egui::Button<'a> {
        egui::Button::new(egui::RichText::new(text).color(self.danger))
            .fill(Color32::from_rgb(59, 38, 40))
            .stroke(Stroke::new(1., Color32::from_rgb(102, 58, 58)))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Deck,
    Brand,
    Phosphor(&'static str),
    Back,
    Undo,
    Redo,
    Refresh,
    Apps,
    Plug,
    Grip,
    Close,
}

fn symbol(painter: &egui::Painter, center: egui::Pos2, name: &'static str, tint: Color32) {
    let side = if name == "rad" { 26. } else { 22. };
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(side));
    bundled_image(painter, rect, name, tint, || {
        if name == "rad" {
            return egui::ColorImage::from_rgba_unmultiplied(
                [52, 52],
                &crate::app_icon::png_rgba(52),
            );
        }
        let index = crate::icon_library::ENTRIES
            .iter()
            .position(|icon| icon.id == name)
            .unwrap_or_else(|| panic!("unknown bundled icon {name}"));
        let mask = crate::icon_library::Renderer::default()
            .thumbnail(index)
            .expect("valid bundled icon");
        egui::ColorImage::from_rgba_unmultiplied(mask.size, &mask.rgba)
    });
}

fn bundled_image(
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &'static str,
    tint: Color32,
    pixels: impl FnOnce() -> egui::ColorImage,
) {
    let ctx = painter.ctx();
    let id = egui::Id::new(("rad-symbol", name));
    let texture = ctx
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let texture = ctx.load_texture(name, pixels(), egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    painter.image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
        tint,
    );
}

#[derive(Clone, Copy)]
pub(super) enum KeyMark {
    Unplugged,
    BrokenImage,
    Warning,
}

const UNPLUGGED: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-27 -27 54 54">
<circle r="27" fill="#d63031"/>
<svg x="-19" y="-19" width="38" height="38" viewBox="0 0 256 256" color="#fff" stroke="#fff" stroke-width="7" stroke-linecap="round">"##,
    include_str!("../../assets/phosphor/regular/plug.svg"),
    r##"<path d="M44 44 212 212" stroke="#d63031" stroke-width="58"/>
<path d="M44 44 212 212" stroke-width="24"/>
</svg></svg>"##
);
const BROKEN_IMAGE: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" color="#969cb0" stroke-linecap="round">
<mask id="gap" maskUnits="userSpaceOnUse" x="0" y="0" width="256" height="256">
<rect width="256" height="256" fill="#fff"/><path d="M40 28 216 228" stroke="#000" stroke-width="52"/>
</mask>
<g mask="url(#gap)">"##,
    include_str!("../../assets/phosphor/regular/image.svg"),
    r##"</g><path d="M40 28 216 228" stroke="#969cb0" stroke-width="18"/></svg>"##
);
const WARNING: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="64 0 32 32" stroke-linejoin="round">
<path d="M80 6.36 90.56 24.29 69.44 24.29Z" stroke="#000" stroke-width="8.88"/>
<path d="M80 6.36 90.56 24.29 69.44 24.29Z" fill="#ffbe2d" stroke="#ffbe2d" stroke-width="2.88"/>
<rect x="78.8" y="11.2" width="2.4" height="6.97" rx="1.2" fill="#1a1300"/>
<circle cx="80" cy="21.34" r="1.44" fill="#1a1300"/></svg>"##;

pub(super) fn paint_mark(painter: &egui::Painter, rect: egui::Rect, mark: KeyMark) {
    let (name, svg, side) = match mark {
        KeyMark::Unplugged => ("key-unplugged", UNPLUGGED, 128),
        KeyMark::BrokenImage => ("key-broken-image", BROKEN_IMAGE, 128),
        KeyMark::Warning => ("key-warning", WARNING, 64),
    };
    bundled_image(painter, rect, name, Color32::WHITE, || {
        let pixels = crate::icon_library::draw(svg, side, 1.).expect("valid bundled mark");
        egui::ColorImage::new(
            [side as usize; 2],
            pixels
                .into_iter()
                .map(|[r, g, b, a]| Color32::from_rgba_premultiplied(r, g, b, a))
                .collect(),
        )
    });
}

pub(super) fn paint_icon(painter: &egui::Painter, center: egui::Pos2, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    let at = |x: f32, y: f32| center + egui::vec2(x, y);
    match icon {
        Icon::Brand => symbol(painter, center, "rad", Color32::WHITE),
        Icon::Phosphor(name) => symbol(painter, center, name, color),
        Icon::Deck => {
            let frame = egui::Rect::from_center_size(center, egui::vec2(18., 13.));
            painter.rect_stroke(frame, 3., Stroke::new(1.4, color), egui::StrokeKind::Middle);
            for y in [-2., 2.] {
                for x in [-5.4, -1.8, 1.8, 5.4] {
                    painter.circle_filled(at(x, y), 0.95, color);
                }
            }
        }
        Icon::Back => {
            painter.line(vec![at(2.5, -5.5), at(-3., 0.), at(2.5, 5.5)], stroke);
        }
        Icon::Refresh => {
            let on_circle = |degrees: f32| {
                let angle = degrees.to_radians();
                (at(6. * angle.cos(), 6. * angle.sin()), angle)
            };
            painter.line(
                (0..=12)
                    .map(|step| on_circle(30. + 300. * step as f32 / 12.).0)
                    .collect(),
                stroke,
            );
            let (end, angle) = on_circle(330.);
            let along = egui::vec2(-angle.sin(), angle.cos());
            let across = egui::vec2(angle.cos(), angle.sin());
            let tip = end + along * 2.;
            painter.line(
                vec![
                    tip - along * 4. + across * 3.5,
                    tip,
                    tip - along * 4. - across * 3.5,
                ],
                stroke,
            );
        }
        Icon::Undo | Icon::Redo => {
            let side = if matches!(icon, Icon::Undo) { 1. } else { -1. };
            let at = |x: f32, y: f32| at(x * side, y);
            let mut hook = vec![at(-6.5, -2.5), at(2., -2.5)];
            hook.extend((1..=8).map(|step| {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (step as f32 / 8.);
                at(2. + 3.75 * angle.cos(), 1.25 + 3.75 * angle.sin())
            }));
            hook.push(at(-3.5, 5.));
            painter.line(hook, stroke);
            painter.line(vec![at(-2.5, -6.5), at(-6.5, -2.5), at(-2.5, 1.5)], stroke);
        }
        Icon::Apps => {
            let stroke = Stroke::new(1.3, color);
            for (x, y) in [(-3., -3.), (3., -3.), (-3., 3.), (3., 3.)] {
                let square = egui::Rect::from_center_size(at(x, y), egui::Vec2::splat(4.));
                painter.rect_stroke(
                    square,
                    CornerRadius::same(1),
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icon::Plug => {
            let stroke = Stroke::new(1.4, color);
            painter.line_segment([at(-2.5, -6.5), at(-2.5, -3.)], stroke);
            painter.line_segment([at(2.5, -6.5), at(2.5, -3.)], stroke);
            let body = egui::Rect::from_min_max(at(-4.5, -3.), at(4.5, 2.));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([at(0., 2.), at(0., 6.5)], stroke);
        }
        Icon::Close => {
            let stroke = Stroke::new(1.5, color);
            painter.line_segment([at(-4., -4.), at(4., 4.)], stroke);
            painter.line_segment([at(-4., 4.), at(4., -4.)], stroke);
        }
        Icon::Grip => {
            for (x, y) in [
                (-2.5, -4.),
                (2.5, -4.),
                (-2.5, 0.),
                (2.5, 0.),
                (-2.5, 4.),
                (2.5, 4.),
            ] {
                painter.circle_filled(at(x, y), 1.3, color);
            }
        }
    }
}

pub(super) fn paint_moon(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let mut mesh = egui::Mesh::default();
    let steps = 48;
    for row in 0..steps {
        let y0 = -radius + 2. * radius * row as f32 / steps as f32;
        let y1 = -radius + 2. * radius * (row + 1) as f32 / steps as f32;
        let y = (y0 + y1) / 2.;
        let outer = (radius * radius - y * y).max(0.).sqrt();
        let inner_y = y + radius * 0.36;
        let right = if inner_y.abs() < radius {
            (radius * 0.5 - (radius * radius - inner_y * inner_y).sqrt()).min(outer)
        } else {
            outer
        };
        if right > -outer {
            mesh.add_colored_rect(
                egui::Rect::from_min_max(
                    center + egui::vec2(-outer, y0),
                    center + egui::vec2(right, y1),
                ),
                color,
            );
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn paint_sun(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let stroke = Stroke::new(radius * 0.16, color);
    painter.circle_stroke(center, radius * 0.43, stroke);
    for ray in 0..8 {
        let angle = std::f32::consts::TAU * ray as f32 / 8.;
        let direction = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [
                center + direction * radius * 0.7,
                center + direction * radius,
            ],
            stroke,
        );
    }
}

const NAVIGATION: Color32 = Color32::from_rgb(225, 230, 245);

pub(super) fn paint_folder(painter: &egui::Painter, center: egui::Pos2, radius: f32) {
    let corner = CornerRadius::same((radius * 0.12).round() as u8);
    let part = |left: f32, top: f32, right: f32, bottom: f32| {
        egui::Rect::from_min_max(
            center + egui::vec2(left, top) * radius,
            center + egui::vec2(right, bottom) * radius,
        )
    };
    let back = Color32::from_rgb(150, 156, 176);
    painter.rect_filled(part(-1., -0.75, -0.1, 0.), corner, back);
    painter.rect_filled(part(-1., -0.52, 1., 0.75), corner, back);
    painter.rect_filled(part(-1., -0.26, 1., 0.75), corner, NAVIGATION);
}

pub(super) fn paint_return(painter: &egui::Painter, center: egui::Pos2, radius: f32) {
    let at = |x: f32, y: f32| center + egui::vec2(x, y) * radius;
    let stroke = Stroke::new(radius * 0.2, NAVIGATION);
    let tip = at(-0.8, 0.);
    for end in [at(0.8, 0.), at(-0.2, -0.6), at(-0.2, 0.6)] {
        painter.line_segment([tip, end], stroke);
        painter.circle_filled(end, radius * 0.1, NAVIGATION);
    }
    painter.circle_filled(tip, radius * 0.1, NAVIGATION);
}

pub(super) fn icon_button(
    ui: &mut egui::Ui,
    look: &Look,
    icon: Icon,
    hint: &str,
) -> egui::Response {
    icon_button_with_id(ui, look, icon, hint, None)
}

/// [`icon_button`] whose widget id is `id` when given, for a control that must be found
/// again by something other than its place in the layout.
pub(super) fn icon_button_with_id(
    ui: &mut egui::Ui,
    look: &Look,
    icon: Icon,
    hint: &str,
    id: Option<egui::Id>,
) -> egui::Response {
    let size = egui::vec2(28., 28.);
    let (rect, response) = match id {
        None => ui.allocate_exact_size(size, egui::Sense::click()),
        Some(id) => {
            let (_, rect) = ui.allocate_space(size);
            (rect, ui.interact(rect, id, egui::Sense::click()))
        }
    };
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if ui.is_enabled() && (response.hovered() || response.has_focus()) {
            painter.rect_filled(rect, CornerRadius::same(RADIUS), look.hover);
        }
        let color = if ui.is_enabled() {
            look.text
        } else {
            look.muted
        };
        paint_icon(painter, rect.center(), icon, color);
    }
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), hint));
    response
        .on_hover_text(hint)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn state_pill(
    ui: &mut egui::Ui,
    look: &Look,
    dot: Color32,
    label: &str,
) -> egui::Response {
    let font = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, look.muted);
    let size = egui::vec2(14. + galley.size().x, galley.size().y.max(16.));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(egui::pos2(rect.left() + 3., rect.center().y), 3., dot);
    let text_at = egui::pos2(rect.left() + 14., rect.center().y - galley.size().y / 2.);
    painter.galley(text_at, galley, look.muted);
    response
}
