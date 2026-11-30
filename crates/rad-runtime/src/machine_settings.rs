use std::{io, path::Path};

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid private file")
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MachineSettings {
    pub use_stream_deck: bool,
    pub start_with_session: bool,
}
impl MachineSettings {
    /// The directory is the runtime's private local data directory, not the Store.
    pub fn load(directory: &Path) -> io::Result<Self> {
        let bytes = match rad_private_file::read(&directory.join("machine.json"), 4096) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(Self::default()),
            Err(rad_private_file::ReadError::Invalid) => return Err(invalid()),
            Err(rad_private_file::ReadError::Io(error)) => return Err(error),
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if value["version"] != 1 || value.as_object().is_none_or(|o| o.len() != 3) {
            return Err(invalid());
        }
        Ok(Self {
            use_stream_deck: value["use_stream_deck"].as_bool().ok_or_else(invalid)?,
            start_with_session: value["start_with_session"].as_bool().ok_or_else(invalid)?,
        })
    }
    pub fn save(self, directory: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec(
            &serde_json::json!({"version":1,"use_stream_deck":self.use_stream_deck,"start_with_session":self.start_with_session}),
        )?;
        rad_private_file::write(&directory.join("machine.json"), &bytes)
    }
}
