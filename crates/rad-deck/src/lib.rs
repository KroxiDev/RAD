mod protocol;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckError {
    Absent,
    Held,
    Identity,
    Io,
    Protocol,
    Overflow,
    InvalidDesired,
    Unavailable,
}
use std::sync::Arc;
/// Where a key's text is painted. At the top, in the middle or at the bottom the picture
/// fills the key behind it; above or below, the picture keeps clear of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextPlacement {
    Top,
    Middle,
    #[default]
    Bottom,
    AbovePicture,
    BelowPicture,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationIcon {
    Folder,
    Return,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyVisual {
    text: String,
    text_placement: TextPlacement,
    text_size: u8,
    text_color: [u8; 3],
    text_band: bool,
    image: Option<Arc<rad_media::DisplayImage>>,
    unavailable: bool,
    symbol_percent: u8,
    attention: bool,
    broken_image: bool,
    stale: bool,
    background: Option<[u8; 4]>,
    generic_launcher: bool,
    sleep_icon: bool,
    brightness_icon: bool,
    navigation_icon: Option<NavigationIcon>,
    pressed: bool,
    failed: bool,
}
impl Default for KeyVisual {
    fn default() -> Self {
        Self::new("", None, false, false)
    }
}
impl KeyVisual {
    pub fn new(
        text: &str,
        image: Option<Arc<rad_media::DisplayImage>>,
        unavailable: bool,
        generic_launcher: bool,
    ) -> Self {
        Self {
            text: text.chars().take(128).collect(),
            text_placement: TextPlacement::default(),
            text_size: 13,
            text_color: [255; 3],
            text_band: true,
            image,
            unavailable,
            symbol_percent: 0,
            attention: false,
            broken_image: false,
            stale: false,
            background: None,
            generic_launcher,
            sleep_icon: false,
            brightness_icon: false,
            navigation_icon: None,
            pressed: false,
            failed: false,
        }
    }
    /// Native fallback only: a custom image always takes precedence.
    pub fn sleep_icon(mut self, sleep: bool) -> Self {
        self.sleep_icon = sleep;
        self
    }
    /// Native fallback only: a custom image always takes precedence.
    pub fn brightness_icon(mut self, brightness: bool) -> Self {
        self.brightness_icon = brightness;
        self
    }
    pub fn navigation_icon(mut self, icon: Option<NavigationIcon>) -> Self {
        self.navigation_icon = icon;
        self
    }
    pub fn symbol(mut self, percent: u8) -> Self {
        self.symbol_percent = percent.min(100);
        self
    }
    pub fn attention(mut self, attention: bool) -> Self {
        self.attention = attention;
        self
    }
    pub fn broken_image(mut self, broken: bool) -> Self {
        self.broken_image = broken;
        self
    }
    /// Last known content is not live. Presentation only; never an execution gate.
    pub fn stale(mut self, stale: bool) -> Self {
        self.stale = stale;
        self
    }
    /// Plugin color is independent of text/image and execution availability.
    pub fn background_color(mut self, color: Option<[u8; 4]>) -> Self {
        self.background = color;
        self
    }
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }
    pub fn failed(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }
    /// Text styling in device pixels; domain validation constrains size to 8–24.
    pub fn text_style(mut self, size: u8, color: [u8; 3], band: bool) -> Self {
        self.text_size = size.clamp(8, 24);
        self.text_color = color;
        self.text_band = band;
        self
    }
    pub fn text_at(mut self, placement: TextPlacement) -> Self {
        self.text_placement = placement;
        self
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desired {
    keys: [KeyVisual; 32],
    brightness: u8,
    asleep: bool,
}
impl Desired {
    pub fn new(keys: [KeyVisual; 32], brightness: u8, asleep: bool) -> Result<Self, DeckError> {
        if brightness > 100 {
            return Err(DeckError::InvalidDesired);
        }
        Ok(Self {
            keys,
            brightness,
            asleep,
        })
    }
}
mod hidraw;
mod render;
#[cfg(test)]
mod render_characterization;
/// The device RAD may open. Building it opens nothing: the user's consent is the machine
/// setting «Usar el Stream Deck con RAD» (ADR 0006), which the runtime checks before it
/// spawns a deck. Not a client capability.
#[derive(Clone, Copy, Debug)]
pub struct DeviceConfig {
    _private: (),
}
impl DeviceConfig {
    pub fn xl() -> Self {
        Self { _private: () }
    }
}
mod worker;
pub use worker::{Deck, Event};
