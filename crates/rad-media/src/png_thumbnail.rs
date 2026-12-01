use crate::{DECODER_BYTES, MAX_SIDE, MediaError, THUMBNAIL_SIDE};
use image::{ImageBuffer, Pixel, Rgb, Rgba, RgbaImage};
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
    match reader.output_color_type() {
        (png::ColorType::Rgb, png::BitDepth::Eight) => read_strips::<Rgb<u8>>(reader, scale),
        (png::ColorType::Rgba, png::BitDepth::Eight) => read_strips::<Rgba<u8>>(reader, scale),
        _ => return Err(MediaError::DecodeFailed),
    }
    .map(Some)
}

fn read_strips<P: Pixel<Subpixel = u8> + 'static>(
    mut reader: png::Reader<Cursor<&[u8]>>,
    scale: u32,
) -> Result<RgbaImage, MediaError> {
    let (width, height) = reader.info().size();
    let output_width = width / scale;
    let mut thumbnail = RgbaImage::new(output_width, height / scale);
    let mut stripe = ImageBuffer::<P, Vec<u8>>::new(width, scale);
    let stride = width as usize * usize::from(P::CHANNEL_COUNT);
    for output in thumbnail.rows_mut() {
        for row in stripe.chunks_exact_mut(stride) {
            reader
                .read_row(row)
                .map_err(error)?
                .ok_or(MediaError::DecodeFailed)?;
        }
        let reduced = image::imageops::thumbnail(&stripe, output_width, 1);
        for (dest, pixel) in output.zip(reduced.pixels()) {
            *dest = pixel.to_rgba();
        }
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
