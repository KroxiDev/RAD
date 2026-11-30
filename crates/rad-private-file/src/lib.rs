use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug)]
pub enum ReadError {
    Invalid,
    Io(io::Error),
}

pub fn read(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, ReadError> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(ReadError::Io(error)),
        Ok(metadata) if metadata.is_file() && metadata.len() <= limit => {}
        Ok(_) => return Err(ReadError::Invalid),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(ReadError::Io)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(ReadError::Io)?;
    if bytes.len() as u64 > limit {
        return Err(ReadError::Invalid);
    }
    Ok(Some(bytes))
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (Some(directory), Some(name)) =
        (path.parent().filter(|p| p.is_absolute()), path.file_name())
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an absolute file path",
        ));
    };
    static NEXT_NONCE: AtomicU64 = AtomicU64::new(0);
    let (mut file, mut temporary) = loop {
        let nonce = NEXT_NONCE.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = name.to_os_string();
        temporary_name.push(format!(".{}.{nonce}.tmp", std::process::id()));
        let temporary = directory.join(temporary_name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
        {
            Ok(file) => {
                break (
                    file,
                    PendingFile {
                        path: temporary,
                        published: false,
                    },
                );
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&temporary.path, path)?;
    temporary.published = true;
    fs::File::open(directory)?.sync_all()
}

struct PendingFile {
    path: PathBuf,
    published: bool,
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(&self.path);
        }
    }
}
