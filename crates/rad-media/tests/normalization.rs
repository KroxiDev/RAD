use image::{DynamicImage, ImageFormat, RgbaImage};
use rad_media::{DisplayImage, normalize};
use std::io::Cursor;
fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        width,
        height,
        image::Rgb([210, 40, 70]),
    ));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}
fn pixels(bytes: &[u8]) -> RgbaImage {
    image::load_from_memory(bytes).unwrap().to_rgba8()
}

use rad_media::MediaError;

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut result = Vec::new();
    result.extend_from_slice(&(data.len() as u32).to_be_bytes());
    result.extend_from_slice(kind);
    result.extend_from_slice(data);
    result.extend_from_slice(&crc32fast::hash(&result[4..]).to_be_bytes());
    result
}
fn with_png_chunk(image: &[u8], kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    const IHDR_END: usize = 33;
    [
        &image[..IHDR_END],
        png_chunk(kind, data).as_slice(),
        &image[IHDR_END..],
    ]
    .concat()
}

fn profile_fixture(expanded: usize) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    let block = [0; 8192];
    for _ in 0..expanded / block.len() {
        encoder.write_all(&block).unwrap();
    }
    encoder.write_all(&block[..expanded % block.len()]).unwrap();
    let compressed = encoder.finish().unwrap();
    assert!((32768..65520).contains(&compressed.len()));
    let mut profile = b"rad\0\0".to_vec();
    profile.extend_from_slice(&compressed);
    let mut base = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(RgbaImage::new(1, 1))
        .write_to(&mut base, ImageFormat::Png)
        .unwrap();
    with_png_chunk(base.get_ref(), b"iCCP", &profile)
}
#[test]
fn png_decoder_budget_is_enforced_at_the_real_locked_metadata_boundary() {
    let at_budget = profile_fixture(67_043_452);
    let over_budget = profile_fixture(67_043_453);
    assert!(at_budget.len() < 8 * 1024 * 1024);
    assert_eq!(normalize(&at_budget).unwrap().dimensions(), (1, 1));
    assert_eq!(normalize(&over_budget), Err(MediaError::DecoderLimit));
}

fn noise_pixels() -> RgbaImage {
    let mut seed = 17u32;
    RgbaImage::from_fn(256, 256, |_, _| {
        let mut pixel = [0; 4];
        for byte in &mut pixel {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *byte = seed as u8;
        }
        image::Rgba(pixel)
    })
}

fn checked_display_images(original: RgbaImage) -> (DisplayImage, DisplayImage) {
    let mut source = Cursor::new(Vec::new());
    original.write_to(&mut source, ImageFormat::Png).unwrap();
    let normalized = normalize(source.get_ref()).unwrap();
    let plain = DisplayImage::from(normalized.clone());
    assert_eq!(plain.png_bytes(), normalized.png_bytes());
    let compact = DisplayImage::compact(normalized);
    assert_eq!(pixels(compact.png_bytes()), original);
    assert!(compact.png_bytes().len() <= plain.png_bytes().len());
    (plain, compact)
}

#[test]
fn display_png_preserves_exact_rgba_and_never_grows() {
    let icon = RgbaImage::from_fn(256, 256, |x, y| {
        if x.abs_diff(y) < 20 {
            image::Rgba([220, 90, 35, 255])
        } else {
            image::Rgba([30, 42, 54, 255])
        }
    });
    let transparent = RgbaImage::from_fn(83, 47, |x, y| {
        image::Rgba([180, x as u8, 240, if y < 17 { 0 } else { 127 }])
    });
    let (plain, compact) = checked_display_images(icon);
    assert!(compact.png_bytes().len() * 10 < plain.png_bytes().len());
    checked_display_images(transparent);
    let (plain, compact) = checked_display_images(noise_pixels());
    assert_eq!(compact.png_bytes(), plain.png_bytes());
}

#[test]
fn strips_metadata_and_has_deterministic_reachable_encoder_bound() {
    let noise = noise_pixels();
    let mut source = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(noise.clone())
        .write_to(&mut source, ImageFormat::Png)
        .unwrap();
    let tagged = with_png_chunk(source.get_ref(), b"tEXt", b"author\0private");
    let first = normalize(&tagged).unwrap();
    assert_eq!(pixels(first.png_bytes()), noise);
    assert_eq!(first, normalize(&tagged).unwrap());
    assert_eq!(first, normalize(source.get_ref()).unwrap());
    let filtered_bytes = noise.as_raw().len() + noise.height() as usize;
    let stored_block_headers = 5 * filtered_bytes.div_ceil(u16::MAX as usize);
    const ZLIB_FRAMING_BYTES: usize = 6;
    const PNG_FRAMING_BYTES: usize = 57;
    assert_eq!(
        first.png_bytes().len(),
        filtered_bytes + stored_block_headers + ZLIB_FRAMING_BYTES + PNG_FRAMING_BYTES
    );
    assert!(first.png_bytes().len() < 512 * 1024);
    let mut offset = 8;
    while offset < first.png_bytes().len() {
        let bytes = first.png_bytes();
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        assert!(matches!(
            &bytes[offset + 4..offset + 8],
            b"IHDR" | b"IDAT" | b"IEND"
        ));
        offset += length + 12;
    }
    let jpeg = encoded(10, 5, ImageFormat::Jpeg);
    let commented = [&jpeg[..2], &[255, 254, 0, 9], b"private", &jpeg[2..]].concat();
    assert_eq!(normalize(&jpeg).unwrap(), normalize(&commented).unwrap());
}

#[test]
fn largest_rgba16_pixel_buffer_is_bounded_and_normalized() {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 2048, 2048);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Sixteen);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![255; 2048 * 2048 * 8])
            .unwrap();
    }
    assert!(bytes.len() <= 8 * 1024 * 1024);
    let normal = normalize(&bytes).unwrap();
    assert_eq!(normal.dimensions(), (256, 256));
    assert_eq!(
        rad_media::NormalizedImage::validate(normal.png_bytes()).unwrap(),
        normal
    );
}

#[test]
fn integer_scale_pngs_keep_the_canonical_full_image_thumbnail() {
    for (width, height, alpha, transparent) in [
        (768, 513, false, true),
        (512, 1024, true, false),
        (1792, 7, false, false),
        (769, 513, true, false),
    ] {
        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, width, height);
            encoder.set_color(if alpha {
                png::ColorType::Rgba
            } else {
                png::ColorType::Rgb
            });
            encoder.set_depth(png::BitDepth::Eight);
            if transparent {
                encoder.set_trns(vec![0, 0, 0, 0, 0, 0]);
            }
            let mut data = Vec::new();
            for y in 0..height {
                for x in 0..width {
                    data.extend_from_slice(&[(3 * x) as u8, (5 * y) as u8, (y + x) as u8]);
                    if alpha {
                        data.push(((x + y) % 17 * 15) as u8);
                    }
                }
            }
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&data)
                .unwrap();
        }
        let expected = image::load_from_memory(&encoded)
            .unwrap()
            .thumbnail(256, 256);
        let mut small = Cursor::new(Vec::new());
        expected.write_to(&mut small, ImageFormat::Png).unwrap();
        assert_eq!(
            normalize(&encoded).unwrap(),
            normalize(small.get_ref()).unwrap(),
            "{width} x {height}"
        );
    }
}
