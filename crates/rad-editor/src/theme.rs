#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub background: [u8; 3],
    pub foreground: [u8; 3],
    pub accent: [u8; 3],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            background: [23, 24, 27],
            foreground: [245, 245, 247],
            accent: [255, 180, 98],
        }
    }
}
