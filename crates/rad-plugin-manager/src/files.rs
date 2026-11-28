use crate::Error;
use rustix::fs::{
    AtFlags, Mode, OFlags, RenameFlags, mkdirat, openat, renameat, renameat_with, unlinkat,
};
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path},
};
pub(crate) struct Directory(File);
fn name(s: &str) -> Result<CString, Error> {
    if s.is_empty() || s.contains('/') || matches!(s, "." | "..") {
        return Err(Error::CorruptState);
    }
    CString::new(s).map_err(|_| Error::CorruptState)
}
impl Directory {
    pub fn open(path: &Path) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Io);
        }
        let mut dir = Self(
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY)
                .open("/")?,
        );
        for c in path.components() {
            match c {
                Component::RootDir => {}
                Component::Normal(s) => {
                    let m = dir.0.metadata()?;
                    if m.mode() & 0o022 != 0 && m.mode() & 0o1000 == 0 {
                        return Err(Error::Io);
                    }
                    let n = CString::new(s.as_bytes()).map_err(|_| Error::Io)?;
                    let fd = openat(
                        &dir.0,
                        n.as_c_str(),
                        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    )
                    .map_err(|_| Error::Io)?;
                    dir = Self(File::from(fd));
                }
                _ => return Err(Error::Io),
            }
        }
        dir.private()?;
        // SAFETY: owned directory descriptor is live for the call.
        if unsafe { libc::flock(dir.0.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(Error::Busy);
        }
        Ok(dir)
    }
    fn private(&self) -> Result<(), Error> {
        let m = self.0.metadata()?;
        // SAFETY: geteuid has no memory or ownership preconditions.
        if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o7777 != 0o700 {
            return Err(Error::Io);
        }
        Ok(())
    }
    pub fn child(&self, s: &str) -> Result<Self, Error> {
        let n = name(s)?;
        let fd = openat(
            &self.0,
            n.as_c_str(),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| Error::Io)?;
        let d = Self(File::from(fd));
        d.private()?;
        Ok(d)
    }
    pub fn mkdir(&self, s: &str) -> Result<Self, Error> {
        let n = name(s)?;
        mkdirat(&self.0, n.as_c_str(), Mode::RWXU).map_err(|_| Error::Io)?;
        self.child(s)
    }
    pub fn names(&self) -> Result<Vec<String>, Error> {
        let mut result = Vec::new();
        for entry in fs::read_dir(format!("/proc/self/fd/{}", self.0.as_raw_fd()))? {
            if result.len() >= 70 {
                return Err(Error::LimitExceeded);
            }
            result.push(
                entry?
                    .file_name()
                    .into_string()
                    .map_err(|_| Error::CorruptState)?,
            );
        }
        result.sort();
        Ok(result)
    }
    pub fn file(&self, s: &str) -> Result<File, Error> {
        let n = name(s)?;
        let fd = openat(
            &self.0,
            n.as_c_str(),
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(|_| Error::Io)?;
        let f = File::from(fd);
        let m = f.metadata()?;
        if !m.is_file()
            || m.uid() != unsafe { libc::geteuid() }
            || m.nlink() != 1
            || m.mode() & 0o7077 != 0
        {
            return Err(Error::CorruptState);
        }
        Ok(f)
    }
    pub fn read(&self, s: &str, max: usize) -> Result<Vec<u8>, Error> {
        let f = self.file(s)?;
        if f.metadata()?.len() > max as u64 {
            return Err(Error::LimitExceeded);
        }
        let mut b = Vec::new();
        f.take(max as u64 + 1).read_to_end(&mut b)?;
        if b.len() > max {
            return Err(Error::LimitExceeded);
        }
        Ok(b)
    }
    pub fn write(&self, s: &str, b: &[u8], mode: u32) -> Result<(), Error> {
        let n = name(s)?;
        let fd = openat(
            &self.0,
            n.as_c_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(mode),
        )
        .map_err(|_| Error::Io)?;
        let mut f = File::from(fd);
        f.write_all(b)?;
        f.sync_all()?;
        Ok(())
    }
    pub fn sync(&self) -> Result<(), Error> {
        self.0.sync_all()?;
        Ok(())
    }
    pub fn publish(&self, from: &str, to: &str) -> Result<(), Error> {
        let a = name(from)?;
        let b = name(to)?;
        self.file(from)?;
        renameat_with(
            &self.0,
            a.as_c_str(),
            &self.0,
            b.as_c_str(),
            RenameFlags::NOREPLACE,
        )
        .map_err(|_| Error::Io)
    }
    pub fn replace(&self, from: &str, to: &str) -> Result<(), Error> {
        let a = name(from)?;
        let b = name(to)?;
        self.file(to)?;
        renameat(&self.0, a.as_c_str(), &self.0, b.as_c_str()).map_err(|_| Error::Io)
    }
    pub fn unlink_file(&self, s: &str) -> Result<(), Error> {
        self.file(s)?;
        let n = name(s)?;
        unlinkat(&self.0, n.as_c_str(), AtFlags::empty()).map_err(|_| Error::Io)
    }
    pub fn remove_slot(&self, s: &str) -> Result<(), Error> {
        let d = self.child(s)?;
        let names = d.names()?;
        if names
            .iter()
            .any(|n| !matches!(n.as_str(), "manifest.json" | "plugin"))
        {
            return Err(Error::CorruptState);
        }
        for n in names {
            d.unlink_file(&n)?;
        }
        d.sync()?;
        let n = name(s)?;
        unlinkat(&self.0, n.as_c_str(), AtFlags::REMOVEDIR).map_err(|_| Error::Io)?;
        self.sync()
    }
}
