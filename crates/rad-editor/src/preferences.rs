use std::{
    fs, io,
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language(&'static str);
impl Language {
    #[allow(non_upper_case_globals)]
    pub const En: Self = Self("en");
    #[allow(non_upper_case_globals)]
    pub const Es: Self = Self("es");
    pub fn from_locale(locale: &str) -> Self {
        Self(crate::texts::locale(locale))
    }
    pub fn code(self) -> &'static str {
        self.0
    }
    pub fn available() -> impl Iterator<Item = Self> {
        crate::texts::EMBEDDED
            .iter()
            .map(|(locale, _)| Self(locale))
    }
    pub fn name(self) -> &'static str {
        crate::texts::text(self.0, "language.name")
    }
}
impl From<bool> for Language {
    fn from(es: bool) -> Self {
        if es { Self::Es } else { Self::En }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Preferences {
    pub language: Option<Language>,
}
impl Preferences {
    pub fn language(self, locale: &str) -> Language {
        self.language
            .unwrap_or_else(|| Language::from_locale(locale))
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match rad_private_file::read(path, 4096) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(Self::default()),
            Err(rad_private_file::ReadError::Invalid) => return Err(invalid()),
            Err(rad_private_file::ReadError::Io(error)) => return Err(error),
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        let object = value.as_object().ok_or_else(invalid)?;
        if value["version"] != 1 || object.keys().any(|k| k != "version" && k != "language") {
            return Err(invalid());
        }
        let language = match value.get("language") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(code)) => Some(Language::from_locale(code)),
            _ => return Err(invalid()),
        };
        Ok(Self { language })
    }
    pub fn save(self, path: &Path) -> io::Result<()> {
        let language = self.language.map(Language::code);
        let bytes = serde_json::to_vec(&serde_json::json!({"version":1,"language":language}))?;
        write_private(path, &bytes)
    }
}
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let parent = path
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not an absolute path"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    rad_private_file::write(path, bytes)
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid editor preferences")
}
pub fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default()
}
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    base.is_absolute().then(|| base.join("rad/editor.json"))
}
