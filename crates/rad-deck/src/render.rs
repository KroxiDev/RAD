use crate::{DeckError, KeyVisual, NavigationIcon, TextPlacement};

const SIDE: u32 = 96;
const PICTURE: u32 = 62;
const PRESSED_SIDE: u32 = 84;
const FAILURE_BORDER: u32 = 4;
const UNAVAILABLE_LIGHT: f32 = 0.30;
const BEHIND_SYMBOL_LIGHT: f32 = 0.22;
const SYMBOL_RADIUS: f32 = 27.;
const SYMBOL_RED: [u8; 3] = [214, 48, 49];
const WHITE: [u8; 3] = [255; 3];
const AMBER: [u8; 3] = [255, 190, 45];
const GREY: [u8; 3] = [150, 156, 176];
const ICON_UNITS: f32 = 256.;

pub fn rgb(key: &KeyVisual) -> Result<image::RgbImage, DeckError> {
    let mut canvas = if key.unavailable {
        unavailable_face(key)?
    } else {
        face(key, true)?
    };
    if key.attention && !key.unavailable {
        attention(&mut canvas);
    } else if key.stale && !key.unavailable {
        for y in 4..16 {
            for x in [80, 81, 82, 87, 88, 89] {
                canvas.put_pixel(x, y, image::Rgb(AMBER));
            }
        }
    }
    if key.pressed {
        canvas = pressed(&canvas);
    }
    if key.failed {
        for (x, y, p) in canvas.enumerate_pixels_mut() {
            if x.min(y).min(SIDE - 1 - x).min(SIDE - 1 - y) < FAILURE_BORDER {
                *p = image::Rgb([255, 45, 45]);
            }
        }
    }
    image::imageops::rotate180_in_place(&mut canvas);
    Ok(canvas)
}
fn face(key: &KeyVisual, with_text: bool) -> Result<image::RgbImage, DeckError> {
    let rgba = key.background.unwrap_or([0, 0, 0, 255]);
    let background = image::Rgb(std::array::from_fn(|c| {
        (u16::from(rgba[c]) * u16::from(rgba[3]) / 255) as u8
    }));
    let mut canvas = image::RgbImage::from_pixel(SIDE, SIDE, background);
    if key.broken_image {
        let label = Label::new(key);
        crossed_image(&mut canvas, Label::free_height(label.as_ref()), background);
        if let Some(label) = label.filter(|_| with_text) {
            label.paint(&mut canvas, key.text_color, label.bottom());
        }
        return Ok(canvas);
    }
    let picture_height = SIDE - text_band(key) as u32 - 2;
    let (top, height) = match (key.text.is_empty(), key.text_placement) {
        (false, TextPlacement::BelowPicture) => (0, picture_height),
        (false, TextPlacement::AbovePicture) => (SIDE - picture_height, picture_height),
        _ => (0, SIDE),
    };
    if let Some(image) = &key.image {
        let decoded =
            image::load_from_memory_with_format(image.png_bytes(), image::ImageFormat::Png)
                .map_err(|_| DeckError::Protocol)?;
        let fitted = decoded
            .resize(SIDE, height, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let x = (SIDE - fitted.width()) / 2;
        let y = top + (height - fitted.height()) / 2;
        for (dx, dy, p) in fitted.enumerate_pixels() {
            canvas.put_pixel(
                x + dx,
                y + dy,
                image::Rgb(std::array::from_fn(|c| {
                    ((u16::from(p[c]) * u16::from(p[3])
                        + u16::from(background[c]) * u16::from(255 - p[3]))
                        / 255) as u8
                })),
            );
        }
    }
    let centred_text = !key.text.is_empty() && key.text_placement == TextPlacement::Middle;
    let generic = key.image.is_none() && key.generic_launcher && !centred_text;
    let moon = key.image.is_none() && key.sleep_icon;
    let sun = key.image.is_none() && key.brightness_icon && !moon;
    if moon {
        let center_y = top as f32 + height as f32 / 2.;
        let scale = (height as f32 / PICTURE as f32).min(1.0);
        let radius = 22. * scale;
        for y in top..top + height {
            for x in 0..SIDE {
                let dx = x as f32 + 0.5 - 48.;
                let dy = y as f32 + 0.5 - center_y;
                if dx * dx + dy * dy <= radius * radius
                    && (dx - 11. * scale).powi(2) + (dy + 8. * scale).powi(2) > radius * radius
                {
                    canvas.put_pixel(x, y, image::Rgb([225, 230, 245]));
                }
            }
        }
    }
    if sun {
        let center_y = top as f32 + height as f32 / 2.;
        let scale = (height as f32 / PICTURE as f32).min(1.0);
        let rays: [(f32, f32); 8] = std::array::from_fn(|ray| {
            let angle = std::f32::consts::TAU * ray as f32 / 8.;
            (angle.cos(), angle.sin())
        });
        for y in top..top + height {
            for x in 0..SIDE {
                let dx = x as f32 + 0.5 - 48.;
                let dy = y as f32 + 0.5 - center_y;
                let distance = dx * dx + dy * dy;
                let ring = ((7.5 * scale).powi(2)..=(11. * scale).powi(2)).contains(&distance);
                let ray = rays.iter().any(|(vx, vy)| {
                    (15.4 * scale..=22. * scale).contains(&(dx * vx + dy * vy))
                        && (dx * vy - dy * vx).abs() <= 1.7 * scale
                });
                if ring || ray {
                    canvas.put_pixel(x, y, image::Rgb([225, 230, 245]));
                }
            }
        }
    }
    let navigation = key
        .navigation_icon
        .filter(|_| key.image.is_none() && !moon && !sun);
    if let Some(icon) = navigation {
        navigation_icon(&mut canvas, icon, top, height);
    }
    if generic && !moon && !sun {
        let icon_height = height.min(PICTURE);
        let offset = top + (height - icon_height) / 2;
        for y in 12..54 {
            for x in 22..74 {
                let c = if !(25..=70).contains(&x) || !(21..=50).contains(&y) {
                    180
                } else {
                    45
                };
                canvas.put_pixel(
                    48 - 26 * icon_height / PICTURE + (x - 22) * icon_height / PICTURE,
                    offset + y * icon_height / PICTURE,
                    image::Rgb([c, c, c]),
                );
            }
        }
    }
    if let Some(label) = Label::new(key).filter(|_| with_text) {
        text(
            &mut canvas,
            key,
            &label,
            key.image.is_some() || generic || moon || sun || navigation.is_some(),
        );
    }
    Ok(canvas)
}
fn unavailable_face(key: &KeyVisual) -> Result<image::RgbImage, DeckError> {
    if key.symbol_percent == 100 {
        return symbol_face(key);
    }
    let mut canvas = face(key, true)?;
    grey(&mut canvas, UNAVAILABLE_LIGHT);
    if key.symbol_percent > 0 {
        let shown = f32::from(key.symbol_percent) / 100.;
        let symbol = symbol_face(key)?;
        for (pixel, over) in canvas.pixels_mut().zip(symbol.pixels()) {
            mix(pixel, over.0, shown);
        }
    }
    Ok(canvas)
}
fn symbol_face(key: &KeyVisual) -> Result<image::RgbImage, DeckError> {
    let mut canvas = face(key, false)?;
    grey(&mut canvas, BEHIND_SYMBOL_LIGHT);
    let label = Label::new(key);
    let center_y = Label::free_height(label.as_ref()) / 2.;
    let radius = SYMBOL_RADIUS.min(center_y - 2.);
    let unit = 38. / ICON_UNITS * radius / SYMBOL_RADIUS;
    for (px, py, pixel) in canvas.enumerate_pixels_mut() {
        let (x, y) = (px as f32 + 0.5 - 48., py as f32 + 0.5 - center_y);
        cover(pixel, x.hypot(y) - radius, SYMBOL_RED);
        let turn = std::f32::consts::FRAC_1_SQRT_2 / unit;
        let (across, along) = ((x + y) * turn, (x - y) * turn);
        cover(pixel, (plug(across.abs(), along) - 11.5) * unit, WHITE);
        let slash = segment(across.abs(), along, [0., 0., 118.8, 0.]);
        cover(pixel, (slash - 29.) * unit, SYMBOL_RED);
        cover(pixel, (slash - 12.) * unit, WHITE);
    }
    if let Some(label) = label {
        label.paint(&mut canvas, key.text_color, label.bottom());
    }
    Ok(canvas)
}
fn plug(across: f32, along: f32) -> f32 {
    let bar = segment(across, along, [0., 56.6, 79.2, 56.6]);
    let prong = segment(across, along, [33.9, 56.6, 33.9, 113.1]);
    let cable = segment(across, along, [0., -135.8, 0., -58.4]);
    let cup = if along <= 56.6 {
        let corner = (across - 30.2).max(0.).hypot((along + 26.4).min(0.));
        (corner - 32.).abs()
    } else {
        f32::INFINITY
    };
    bar.min(prong).min(cable).min(cup)
}
fn crossed_image(canvas: &mut image::RgbImage, height: f32, background: image::Rgb<u8>) {
    let unit = 52f32.min(height - 4.) / ICON_UNITS;
    for (px, py, pixel) in canvas.enumerate_pixels_mut() {
        let x = (px as f32 + 0.5 - 48.) / unit;
        let y = (py as f32 + 0.5 - height / 2.) / unit;
        let frame = rounded_box(x, y, [96., 80.], 8.).abs();
        let hills = [
            [-88., 32.7, -36., -19.3],
            [-36., -19.3, 55.3, 72.],
            [25., 30.3, 50.6, 4.7],
            [50.6, 4.7, 88., 42.1],
        ]
        .into_iter()
        .fold(frame, |near, hill| near.min(segment(x, y, hill)));
        let sun = (x - 28.).hypot(y + 28.) - 12.;
        cover(pixel, (hills - 8.).min(sun) * unit, GREY);
        let slash = segment(x, y, [-88., -100., 88., 100.]);
        cover(pixel, (slash - 26.) * unit, background.0);
        cover(pixel, (slash - 9.) * unit, GREY);
    }
}
fn attention(canvas: &mut image::RgbImage) {
    let corners = [[80., 6.4], [90.6, 24.3], [69.4, 24.3f32]];
    for (px, py, pixel) in canvas.enumerate_pixels_mut() {
        let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
        let mut near = f32::INFINITY;
        let mut inside = true;
        for (from, [bx, by]) in corners.into_iter().enumerate() {
            let [ax, ay] = corners[(from + 2) % 3];
            near = near.min(segment(x, y, [ax, ay, bx, by]));
            inside &= (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.;
        }
        let distance = if inside { -near } else { near };
        cover(pixel, distance - 4.4, [0; 3]);
        cover(pixel, distance - 1.4, AMBER);
        let bang =
            (segment(x, y, [80., 12.4, 80., 17.]) - 1.2).min((x - 80.).hypot(y - 21.3) - 1.4);
        cover(pixel, bang, [26, 19, 0]);
    }
}
fn grey(canvas: &mut image::RgbImage, light: f32) {
    for p in canvas.pixels_mut() {
        let [r, g, b] = p.0.map(f32::from);
        p.0 = [((0.299 * r + 0.587 * g + 0.114 * b) * light).round() as u8; 3];
    }
}
fn mix(pixel: &mut image::Rgb<u8>, color: [u8; 3], shown: f32) {
    pixel.0 = std::array::from_fn(|c| {
        (f32::from(pixel.0[c]) * (1. - shown) + f32::from(color[c]) * shown).round() as u8
    });
}
fn cover(pixel: &mut image::Rgb<u8>, distance: f32, color: [u8; 3]) {
    let shown = (0.5 - distance).clamp(0., 1.);
    if shown > 0. {
        mix(pixel, color, shown);
    }
}
fn segment(x: f32, y: f32, [ax, ay, bx, by]: [f32; 4]) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - ax - along * dx).hypot(y - ay - along * dy)
}
fn rounded_box(x: f32, y: f32, [half_width, half_height]: [f32; 2], corner: f32) -> f32 {
    let dx = x.abs() - half_width + corner;
    let dy = y.abs() - half_height + corner;
    dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - corner
}
fn navigation_icon(canvas: &mut image::RgbImage, icon: NavigationIcon, top: u32, height: u32) {
    let radius = 22. * (height as f32 / PICTURE as f32).min(1.);
    let center_y = top as f32 + height as f32 / 2.;
    let rectangle = |x: f32, y: f32, [left, top, right, bottom]: [f32; 4]| {
        let corner = 0.12;
        let dx = ((left + corner) - x).max(x - (right - corner));
        let dy = ((top + corner) - y).max(y - (bottom - corner));
        dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - corner
    };
    for py in top..top + height {
        for px in 0..SIDE {
            let x = (px as f32 + 0.5 - 48.) / radius;
            let y = (py as f32 + 0.5 - center_y) / radius;
            let mut paint = |distance: f32, color: [u8; 3]| {
                cover(canvas.get_pixel_mut(px, py), distance * radius, color);
            };
            match icon {
                NavigationIcon::Folder => {
                    let back = rectangle(x, y, [-1., -0.75, -0.1, 0.]).min(rectangle(
                        x,
                        y,
                        [-1., -0.52, 1., 0.75],
                    ));
                    paint(back, GREY);
                    paint(rectangle(x, y, [-1., -0.26, 1., 0.75]), [225, 230, 245]);
                }
                NavigationIcon::Return => paint(
                    segment(x, y, [-0.8, 0., 0.8, 0.])
                        .min(segment(x, y, [-0.8, 0., -0.2, -0.6]))
                        .min(segment(x, y, [-0.8, 0., -0.2, 0.6]))
                        - 0.1,
                    [225, 230, 245],
                ),
            }
        }
    }
}
fn pressed(face: &image::RgbImage) -> image::RgbImage {
    let mut small = image::imageops::resize(
        face,
        PRESSED_SIDE,
        PRESSED_SIDE,
        image::imageops::FilterType::Triangle,
    );
    for p in small.pixels_mut() {
        p.0 = p.0.map(|c| (u16::from(c) * 13 / 20) as u8);
    }
    let mut canvas = image::RgbImage::new(SIDE, SIDE);
    let margin = i64::from((SIDE - PRESSED_SIDE) / 2);
    image::imageops::replace(&mut canvas, &small, margin, margin);
    canvas
}
struct Label {
    fonts: epaint::text::Fonts,
    galley: std::sync::Arc<epaint::Galley>,
    height: f32,
}
impl Label {
    fn new(key: &KeyVisual) -> Option<Self> {
        use epaint::{
            Color32, FontId,
            text::{FontDefinitions, Fonts, LayoutJob, TextOptions},
        };
        if key.text.is_empty() {
            return None;
        }
        let mut fonts = Fonts::new(
            TextOptions {
                max_texture_side: 1024,
                ..Default::default()
            },
            FontDefinitions::default(),
        );
        let mut job = LayoutJob::simple(
            key.text.clone(),
            FontId::proportional(f32::from(key.text_size)),
            Color32::WHITE,
            92.0,
        );
        job.wrap.max_rows = 2;
        let galley = fonts.with_pixels_per_point(1.0).layout_job(job);
        let height = galley.size().y.min(text_band(key));
        Some(Self {
            fonts,
            galley,
            height,
        })
    }
    fn bottom(&self) -> f32 {
        (SIDE as f32 - self.height - 3.0).floor()
    }
    fn free_height(label: Option<&Self>) -> f32 {
        label.map_or(SIDE as f32, Self::bottom)
    }
    fn paint(&self, canvas: &mut image::RgbImage, color: [u8; 3], origin: f32) {
        let atlas = self.fonts.texture_atlas().image();
        for row in &self.galley.rows {
            let ox = (SIDE as f32 - row.size.x) / 2.0;
            for glyph in &row.glyphs {
                let uv = glyph.uv_rect;
                let width = uv.max[0] - uv.min[0];
                let height = uv.max[1] - uv.min[1];
                let left = (ox + row.pos.x + glyph.pos.x + uv.offset.x).round() as i32;
                let top = (origin + row.pos.y + glyph.pos.y + uv.offset.y).round() as i32;
                for y in 0..height {
                    for x in 0..width {
                        let dx = left + x as i32;
                        let dy = top + y as i32;
                        if (0..SIDE as i32).contains(&dx) && (0..SIDE as i32).contains(&dy) {
                            let pixel = atlas.pixels[(uv.min[1] + y) as usize * atlas.size[0]
                                + (uv.min[0] + x) as usize];
                            let a = pixel.a();
                            let old = canvas.get_pixel(dx as u32, dy as u32);
                            let rgb = std::array::from_fn(|c| {
                                ((u16::from(old[c]) * (255 - u16::from(a))
                                    + u16::from(color[c]) * u16::from(a))
                                    / 255) as u8
                            });
                            canvas.put_pixel(dx as u32, dy as u32, image::Rgb(rgb));
                        }
                    }
                }
            }
        }
    }
}
fn text_band(key: &KeyVisual) -> f32 {
    (32.0 * f32::from(key.text_size) / 13.0).ceil()
}
fn text(canvas: &mut image::RgbImage, key: &KeyVisual, label: &Label, over_picture: bool) {
    let block = label.height;
    let side = SIDE as f32;
    let (origin, band) = match key.text_placement {
        TextPlacement::Top => (2.0, Some(0.0..block + 5.0)),
        TextPlacement::Middle => {
            let origin = ((side - block) / 2.0).floor();
            (origin, Some(origin - 3.0..origin + block + 3.0))
        }
        TextPlacement::Bottom => {
            let origin = label.bottom();
            (origin, Some(origin - 3.0..side))
        }
        TextPlacement::AbovePicture => (2.0, None),
        TextPlacement::BelowPicture => (side - text_band(key), None),
    };
    if let (Some(band), true) = (band, over_picture && key.text_band) {
        for y in band.start.max(0.0) as u32..(band.end.ceil() as u32).min(SIDE) {
            for x in 0..SIDE {
                let p = canvas.get_pixel_mut(x, y);
                p.0 = p.0.map(|c| (u16::from(c) * 2 / 5) as u8);
            }
        }
    }
    label.paint(canvas, key.text_color, origin);
}
pub fn jpeg(key: &KeyVisual) -> Result<Vec<u8>, DeckError> {
    let image = rgb(key)?;
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode(image.as_raw(), 96, 96, image::ExtendedColorType::Rgb8)
        .map_err(|_| DeckError::Protocol)?;
    Ok(bytes)
}
