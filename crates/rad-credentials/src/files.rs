use crate::Error;
use rustix::{
    fs::{AtFlags, Mode, OFlags, RenameFlags, mkdirat, openat, renameat_with, unlinkat},
    io::Errno,
};
use std::{
    ffi::CString,
    fs::{self, File},
    io::{Read, Write},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Component, Path},
};
use zeroize::Zeroizing;
fn path_error(error: Errno) -> Error {
    match error {
        Errno::LOOP | Errno::NOTDIR => Error::UnsafePath,
        _ => Error::Io,
    }
}
fn name(s: &str) -> Result<CString, Error> {
    CString::new(s).map_err(|_| Error::UnsafePath)
}
pub fn private(f: &File, dir: bool) -> Result<(), Error> {
    let m = f.metadata().map_err(|_| Error::Io)?;
    // SAFETY: geteuid has no preconditions.
    if m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o7777 != if dir { 0o700 } else { 0o600 }
        || if dir {
            !m.is_dir()
        } else {
            !m.is_file() || m.nlink() != 1
        }
    {
        return Err(Error::UnsafePath);
    }
    Ok(())
}
pub fn child(dir: &File, s: &str, flags: OFlags) -> Result<Option<File>, Error> {
    let n = name(s)?;
    match openat(
        dir,
        n.as_c_str(),
        flags | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::RUSR | Mode::WUSR,
    ) {
        Ok(fd) => Ok(Some(File::from(fd))),
        Err(Errno::NOENT) => Ok(None),
        Err(error) => Err(path_error(error)),
    }
}
pub fn directory(parent: &File, s: &str, create: bool) -> Result<Option<File>, Error> {
    if create {
        let n = name(s)?;
        match mkdirat(parent, n.as_c_str(), Mode::RWXU) {
            Ok(()) => parent.sync_all().map_err(|_| Error::Io)?,
            Err(Errno::EXIST) => {}
            Err(error) => return Err(path_error(error)),
        }
    }
    let f = child(parent, s, OFlags::RDONLY | OFlags::DIRECTORY)?;
    if let Some(f) = &f {
        private(f, true)?;
        if create {
            parent.sync_all().map_err(|_| Error::Io)?;
        }
    }
    Ok(f)
}
pub fn root(path: &Path) -> Result<File, Error> {
    if !path.is_absolute() {
        return Err(Error::UnsafePath);
    }
    let mut d = File::open("/").map_err(|_| Error::Io)?;
    let parts: Vec<_> = path.components().collect();
    for (i, c) in parts.iter().enumerate() {
        match c {
            Component::RootDir => {}
            Component::Normal(n) => {
                let s = n.to_str().ok_or(Error::UnsafePath)?;
                d = if i == parts.len() - 1 {
                    directory(&d, s, true)?.ok_or(Error::Io)?
                } else {
                    child(&d, s, OFlags::RDONLY | OFlags::DIRECTORY)?.ok_or(Error::Io)?
                };
            }
            _ => return Err(Error::UnsafePath),
        }
    }
    private(&d, true)?;
    Ok(d)
}
pub fn read(
    dir: &File,
    s: &str,
    min: usize,
    max: usize,
) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
    let Some(f) = child(dir, s, OFlags::RDONLY)? else {
        return Ok(None);
    };
    private(&f, false)?;
    let len = f.metadata().map_err(|_| Error::Io)?.len();
    if len < min as u64 || len > max as u64 {
        return Err(Error::Unavailable);
    }
    let mut b = Zeroizing::new(Vec::with_capacity(len as usize));
    f.take(max as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|_| Error::Io)?;
    if b.len() != len as usize {
        return Err(Error::Unavailable);
    }
    Ok(Some(b))
}
pub fn entries(dir: &File) -> Result<Vec<String>, Error> {
    fs::read_dir(format!("/proc/self/fd/{}", dir.as_raw_fd()))
        .map_err(|_| Error::Io)?
        .map(|entry| {
            entry
                .map_err(|_| Error::Io)?
                .file_name()
                .into_string()
                .map_err(|_| Error::UnsafePath)
        })
        .collect()
}
pub fn unlink(dir: &File, s: &str) -> Result<(), Error> {
    let n = name(s)?;
    match unlinkat(dir, n.as_c_str(), AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => Ok(()),
        Err(error) => Err(path_error(error)),
    }
}
pub fn publish(dir: &File, dest: &str, bytes: &[u8], exclusive: bool) -> Result<(), Error> {
    #[cfg(test)]
    fail(Fault::Rng)?;
    let mut random = [0; 16];
    self::random(&mut random)?;
    #[cfg(test)]
    TEMP_RANDOM.with(|value| {
        if let Some(bytes) = value.take() {
            random = bytes;
        }
    });
    let temp = format!(
        ".pending-{}",
        random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let mut owned = false;
    let result = (|| {
        let mut f =
            child(dir, &temp, OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL)?.ok_or(Error::Io)?;
        owned = true;
        private(&f, false)?;
        #[cfg(test)]
        fail(Fault::Write)?;
        #[cfg(test)]
        if FAULT.with(|fault| fault.get() == Some(Fault::PartialWrite)) {
            f.write_all(&bytes[..bytes.len() / 2])
                .map_err(|_| Error::Io)?;
            fail(Fault::PartialWrite)?;
        }
        f.write_all(bytes).map_err(|_| Error::Io)?;
        #[cfg(test)]
        fail(Fault::FileSync)?;
        f.sync_all().map_err(|_| Error::Io)?;
        let src = name(&temp)?;
        let dst = name(dest)?;
        #[cfg(test)]
        fail(Fault::Rename)?;
        let flags = if exclusive {
            RenameFlags::NOREPLACE
        } else {
            RenameFlags::empty()
        };
        match renameat_with(dir, src.as_c_str(), dir, dst.as_c_str(), flags) {
            Ok(()) => {}
            Err(Errno::EXIST) if exclusive => return Ok(()),
            Err(_) => return Err(Error::Uncertain),
        }
        #[cfg(test)]
        fail(Fault::DirectorySync)?;
        dir.sync_all().map_err(|_| Error::Uncertain)
    })();
    if owned {
        let _ = unlink(dir, &temp);
    }
    result
}
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    Rng,
    Write,
    PartialWrite,
    FileSync,
    Rename,
    DirectorySync,
}
#[cfg(test)]
thread_local! {pub(crate) static FAULT:std::cell::Cell<Option<Fault>>=const{std::cell::Cell::new(None)};}
#[cfg(test)]
fn fail(at: Fault) -> Result<(), Error> {
    FAULT.with(|v| {
        if v.get() == Some(at) {
            v.set(None);
            Err(if matches!(at, Fault::Rename | Fault::DirectorySync) {
                Error::Uncertain
            } else {
                Error::Io
            })
        } else {
            Ok(())
        }
    })
}
pub fn random(bytes: &mut [u8]) -> Result<(), Error> {
    #[cfg(test)]
    fail(Fault::Rng)?;
    getrandom::fill(bytes).map_err(|_| Error::Unavailable)
}
pub fn sync_directory(dir: &File) -> Result<(), Error> {
    #[cfg(test)]
    fail(Fault::DirectorySync)?;
    dir.sync_all().map_err(|_| Error::Uncertain)
}
pub fn sync_file(file: &File) -> Result<(), Error> {
    #[cfg(test)]
    fail(Fault::FileSync)?;
    file.sync_all().map_err(|_| Error::Io)
}

#[cfg(test)]
thread_local! {pub(crate) static TEMP_RANDOM:std::cell::Cell<Option<[u8;16]>>=const{std::cell::Cell::new(None)};}
