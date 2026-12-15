use image::{
    DynamicImage, ExtendedColorType, ImageEncoder, ImageError, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use std::{
    fs::OpenOptions,
    io::{Cursor, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
        mpsc::{self, SyncSender},
    },
};

/// Side of the square picture the plugin publishes, in pixels.
pub const SIZE: u32 = 96;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_IN_FLIGHT: usize = 2;
const MAX_SIDE: u32 = 2048;
const MAX_ALLOC: u64 = 64 * 1024 * 1024;
const MAX_JPEG: usize = 8 * 1024;
const BACKGROUND: [u8; 3] = [0, 0, 0];
const QUALITIES: [u8; 9] = [90, 80, 70, 60, 50, 40, 30, 20, 10];

#[derive(Debug, PartialEq, Eq)]
pub enum CoverError {
    /// Not a `file://` URL on this machine: nothing is downloaded.
    NotLocal,
    /// The file cannot be opened or read, or is not a regular file.
    Unreadable,
    /// The file or the picture is bigger than the limits allow.
    TooBig,
    /// Not a PNG or JPEG picture.
    NotAPicture,
}

impl From<ImageError> for CoverError {
    fn from(error: ImageError) -> Self {
        match error {
            ImageError::Limits(_) => Self::TooBig,
            _ => Self::NotAPicture,
        }
    }
}

/// The file a `file://` cover URL names. A URL naming another host is refused.
pub fn path_of(art_url: &str) -> Result<PathBuf, CoverError> {
    match glib::filename_from_uri(art_url) {
        Ok((path, None)) if art_url.starts_with("file://") => Ok(path),
        _ => Err(CoverError::NotLocal),
    }
}

fn read_file(path: &Path) -> Result<Vec<u8>, CoverError> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .map_err(|_| CoverError::Unreadable)?;
    let metadata = file.metadata().map_err(|_| CoverError::Unreadable)?;
    if !metadata.is_file() {
        return Err(CoverError::Unreadable);
    }
    if metadata.len() > MAX_FILE {
        return Err(CoverError::TooBig);
    }
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(0));
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| CoverError::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(CoverError::TooBig);
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, CoverError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| CoverError::NotAPicture)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    Ok(reader.decode()?)
}

fn fitted(picture: &DynamicImage) -> RgbImage {
    let small = picture.resize(SIZE, SIZE, FilterType::Triangle).to_rgba8();
    let mut canvas = RgbImage::from_pixel(SIZE, SIZE, Rgb(BACKGROUND));
    let (left, top) = ((SIZE - small.width()) / 2, (SIZE - small.height()) / 2);
    for (x, y, pixel) in small.enumerate_pixels() {
        let alpha = u32::from(pixel[3]);
        let behind = canvas.get_pixel_mut(left + x, top + y);
        for channel in 0..3 {
            let over = u32::from(pixel[channel]) * alpha;
            let under = u32::from(behind[channel]) * (255 - alpha);
            behind[channel] = ((over + under + 127) / 255) as u8;
        }
    }
    canvas
}

fn small_jpeg(canvas: &RgbImage) -> Result<Vec<u8>, CoverError> {
    for quality in QUALITIES {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, quality)
            .write_image(canvas.as_raw(), SIZE, SIZE, ExtendedColorType::Rgb8)
            .map_err(|_| CoverError::NotAPicture)?;
        if bytes.len() <= MAX_JPEG {
            return Ok(bytes);
        }
    }
    Err(CoverError::TooBig)
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

/// The cover in `path` as a `SIZE` x `SIZE` JPEG in lowercase hex, small enough to publish. The
/// kind of picture is taken from its content, not from the name of the file.
pub fn jpeg_hex(path: &Path) -> Result<String, CoverError> {
    convert(&read_file(path)?)
}

pub fn jpeg_hex_from_url(art_url: &str) -> Result<String, CoverError> {
    jpeg_hex(&path_of(art_url)?)
}

fn convert(bytes: &[u8]) -> Result<String, CoverError> {
    let picture = decode(bytes)?;
    Ok(hex(&small_jpeg(&fitted(&picture))?))
}

type Conversion = (Vec<u8>, SyncSender<Result<String, CoverError>>);

#[derive(Default)]
pub(crate) struct Converter {
    sender: OnceLock<Option<SyncSender<Conversion>>>,
    in_flight: Mutex<usize>,
    available: Condvar,
}

struct CoverSlot<'a>(&'a Converter);

impl Drop for CoverSlot<'_> {
    fn drop(&mut self) {
        *self.0.lock_count() -= 1;
        self.0.available.notify_one();
    }
}

impl Converter {
    #[cfg(feature = "fixture-tests")]
    pub(crate) fn with_fixture_gate(mut gate: std::os::unix::net::UnixStream) -> Self {
        use std::io::Write;
        let timeout = Some(std::time::Duration::from_secs(5));
        let configured = gate
            .set_read_timeout(timeout)
            .and_then(|()| gate.set_write_timeout(timeout));
        let (sender, receiver) = mpsc::sync_channel::<Conversion>(0);
        let spawned = configured.is_ok()
            && std::thread::Builder::new()
                .name("media-cover-fixture".into())
                .spawn(move || {
                    let mut first = true;
                    let mut released = false;
                    while let Ok((bytes, reply)) = receiver.recv() {
                        if first {
                            first = false;
                            let mut permit = [0];
                            released = gate
                                .write_all(b"E")
                                .and_then(|()| gate.read_exact(&mut permit))
                                .is_ok()
                                && permit == *b"R";
                        }
                        let result = if released {
                            convert(&bytes)
                        } else {
                            Err(CoverError::Unreadable)
                        };
                        let _ = reply.send(result);
                    }
                })
                .is_ok();
        Self {
            sender: OnceLock::from(spawned.then_some(sender)),
            ..Self::default()
        }
    }
    #[cfg(test)]
    pub(crate) fn stalled() -> (Self, mpsc::Receiver<Conversion>) {
        let (sender, receiver) = mpsc::sync_channel(0);
        (
            Self {
                sender: OnceLock::from(Some(sender)),
                ..Self::default()
            },
            receiver,
        )
    }

    fn lock_count(&self) -> MutexGuard<'_, usize> {
        self.in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn reserve(&self) -> CoverSlot<'_> {
        let mut count = self
            .available
            .wait_while(self.lock_count(), |n| *n >= MAX_IN_FLIGHT)
            .unwrap_or_else(PoisonError::into_inner);
        *count += 1;
        CoverSlot(self)
    }

    pub(crate) fn jpeg_hex(&self, path: &Path) -> Result<String, CoverError> {
        let _slot = self.reserve();
        let bytes = read_file(path)?;
        let sender = self
            .sender
            .get_or_init(|| {
                let (sender, receiver) = mpsc::sync_channel::<Conversion>(0);
                std::thread::Builder::new()
                    .name("media-cover".into())
                    .spawn(move || {
                        while let Ok((bytes, reply)) = receiver.recv() {
                            let _ = reply.send(convert(&bytes));
                        }
                    })
                    .ok()
                    .map(|_| sender)
            })
            .as_ref()
            .ok_or(CoverError::Unreadable)?;
        let (reply, result) = mpsc::sync_channel(1);
        sender
            .send((bytes, reply))
            .map_err(|_| CoverError::Unreadable)?;
        result.recv().map_err(|_| CoverError::Unreadable)?
    }
}

#[cfg(all(test, feature = "fixture-tests"))]
mod fixture_gate_tests {
    use super::*;
    use std::{io::Read, os::unix::net::UnixStream, time::Duration};

    #[test]
    fn fixture_gate_retains_real_conversion_and_controller_drop_releases_it() {
        let path = std::env::temp_dir().join(format!("rad-cover-gate-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(2, 2, image::Rgba([80, 40, 20, 255]))
            .save(&path)
            .unwrap();
        let (gate, mut controller) = UnixStream::pair().unwrap();
        controller
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let converter = Converter::with_fixture_gate(gate);
        let input = path.clone();
        let reader = std::thread::spawn(move || converter.jpeg_hex(&input));
        let mut entered = [0];
        let observed = controller.read_exact(&mut entered);
        let retained = !reader.is_finished();
        drop(controller);
        let answer = reader.join().unwrap();
        std::fs::remove_file(path).unwrap();
        observed.expect("the fixture must announce an accepted conversion before decoding");
        assert_eq!(entered, [b'E']);
        assert!(retained, "conversion must remain owned until release/EOF");
        assert!(
            answer.is_err(),
            "controller EOF rejects the held conversion"
        );
    }
}

#[test]
fn failed_reads_and_sends_release_capacity_while_another_cover_is_held() {
    use std::{sync::Arc, time::Duration};
    let timeout = Duration::from_secs(2);
    let path = std::env::temp_dir().join(format!("rad-cover-errors-{}", std::process::id()));
    std::fs::File::create_new(&path).unwrap();
    let (converter, receiver) = Converter::stalled();
    let converter = Arc::new(converter);
    let first = Arc::clone(&converter);
    let input = path.clone();
    let held = std::thread::spawn(move || first.jpeg_hex(&input));
    let pending = receiver.recv_timeout(timeout).unwrap();
    drop(receiver);
    let (done, finished) = mpsc::channel();
    let input = path.clone();
    let other = std::thread::spawn(move || {
        for _ in 0..3 {
            assert_eq!(
                converter.jpeg_hex(&input.join("missing")),
                Err(CoverError::Unreadable)
            );
            assert_eq!(converter.jpeg_hex(&input), Err(CoverError::Unreadable));
        }
        done.send(()).unwrap();
    });
    let result = finished.recv_timeout(timeout);
    drop(pending);
    std::fs::remove_file(path).unwrap();
    result.expect("another cover must progress through repeated failures");
    other.join().unwrap();
    assert_eq!(held.join().unwrap(), Err(CoverError::Unreadable));
}

#[test]
fn a_third_cover_reads_its_file_only_after_a_conversion_finishes() {
    use std::{sync::Arc, time::Duration};
    let timeout = Duration::from_secs(2);
    let path = std::env::temp_dir().join(format!("rad-cover-slots-{}", std::process::id()));
    std::fs::File::create_new(&path).unwrap();
    let (converter, receiver) = Converter::stalled();
    let converter = Arc::new(converter);
    let start = || {
        let converter = Arc::clone(&converter);
        let input = path.clone();
        let (ready, started) = mpsc::sync_channel(0);
        let reader = std::thread::spawn(move || {
            ready.send(()).unwrap();
            converter.jpeg_hex(&input)
        });
        started.recv_timeout(timeout).unwrap();
        reader
    };
    let first = start();
    let (_, release) = receiver.recv_timeout(timeout).unwrap();
    let second = start();
    let (_, held) = receiver.recv_timeout(timeout).unwrap();
    let third = start();
    assert!(matches!(
        receiver.recv_timeout(Duration::from_millis(100)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    std::fs::write(&path, b"updated").unwrap();
    release.send(Ok("aa".into())).unwrap();
    let (bytes, resumed) = receiver.recv_timeout(timeout).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(bytes, b"updated");
    resumed.send(Ok("cc".into())).unwrap();
    held.send(Ok("bb".into())).unwrap();
    assert_eq!(first.join().unwrap().unwrap(), "aa");
    assert_eq!(second.join().unwrap().unwrap(), "bb");
    assert_eq!(third.join().unwrap().unwrap(), "cc");
}
