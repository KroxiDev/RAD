use crate::{DECODER_BYTES, MAX_SIDE, MediaError, THUMBNAIL_SIDE};
use image::{DynamicImage, RgbaImage};
use std::io::Cursor;

pub(crate) fn by_strips(input: &[u8]) -> Result<Option<RgbaImage>, MediaError> {
    let Some(header) = input.get(12..29) else {
        return Ok(None);
    };
    if &header[..4] != b"IHDR" || header[12] != 8 || !matches!(header[13], 2 | 6) || header[16] != 0
    {
        return Ok(None);
    }
    let width = u32::from_be_bytes(header[4..8].try_into().unwrap());
    let height = u32::from_be_bytes(header[8..12].try_into().unwrap());
    let longest = width.max(height);
    let scale = longest / THUMBNAIL_SIDE;
    if !(2 * THUMBNAIL_SIDE..=MAX_SIDE).contains(&longest)
        || !longest.is_multiple_of(THUMBNAIL_SIDE)
        || width == 0
        || height == 0
        || !width.is_multiple_of(scale)
        || !height.is_multiple_of(scale)
    {
        return Ok(None);
    }

    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(input),
        png::Limits {
            bytes: DECODER_BYTES,
        },
    );
    decoder.set_ignore_text_chunk(false);
    decoder.set_transformations(png::Transformations::EXPAND);
    let reader = decoder.read_info().map_err(error)?;
    if reader.info().size() != (width, height) || reader.info().interlaced {
        return Err(MediaError::DecodeFailed);
    }
    read_strips(reader, scale).map(Some)
}

fn read_strips(
    mut reader: png::Reader<Cursor<&[u8]>>,
    scale: u32,
) -> Result<RgbaImage, MediaError> {
    let (width, height) = reader.info().size();
    let mut stripe = match reader.output_color_type() {
        (png::ColorType::Rgb, png::BitDepth::Eight) => DynamicImage::new_rgb8(width, scale),
        (png::ColorType::Rgba, png::BitDepth::Eight) => DynamicImage::new_rgba8(width, scale),
        _ => return Err(MediaError::DecodeFailed),
    };
    let output_width = width / scale;
    let stride = width as usize * usize::from(stripe.color().bytes_per_pixel());
    let mut thumbnail = RgbaImage::new(output_width, height / scale);
    for output in thumbnail.chunks_exact_mut(output_width as usize * 4) {
        let pixels: &mut [u8] = match &mut stripe {
            DynamicImage::ImageRgb8(rgb) => rgb,
            DynamicImage::ImageRgba8(rgba) => rgba,
            _ => unreachable!(),
        };
        for row in pixels.chunks_exact_mut(stride) {
            reader
                .read_row(row)
                .map_err(error)?
                .ok_or(MediaError::DecodeFailed)?;
        }
        let reduced = stripe.thumbnail_exact(output_width, 1).into_rgba8();
        output.copy_from_slice(&reduced);
    }
    if reader.next_row().map_err(error)?.is_some() {
        return Err(MediaError::DecodeFailed);
    }
    Ok(thumbnail)
}

fn error(e: png::DecodingError) -> MediaError {
    match e {
        png::DecodingError::LimitsExceeded => MediaError::DecoderLimit,
        _ => MediaError::DecodeFailed,
    }
}
