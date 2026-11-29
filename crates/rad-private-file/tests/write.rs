mod common;

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[test]
fn rejects_paths_without_an_absolute_file_name() {
    common::in_directory(|directory| {
        let to_root: PathBuf = std::env::current_dir()
            .unwrap()
            .components()
            .skip(1)
            .map(|_| "..")
            .collect();
        let relative = to_root
            .join(directory.strip_prefix("/").unwrap())
            .join("file.json");
        for path in [relative, directory.join(".."), Path::new("/").to_owned()] {
            assert_eq!(
                rad_private_file::write(&path, b"bytes").unwrap_err().kind(),
                ErrorKind::InvalidInput
            );
        }
        assert!(fs::read_dir(directory).unwrap().next().is_none());
    });
}

#[test]
fn replaces_the_destination_with_a_private_file() {
    use std::os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    };

    common::in_directory(|directory| {
        let path = directory.join(std::ffi::OsStr::from_bytes(b"private-\xff.json"));
        let link = directory.join("old");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        fs::hard_link(&path, &link).unwrap();

        rad_private_file::write(&path, b"new").unwrap();

        let published = fs::metadata(&path).unwrap();
        assert_eq!(published.mode() & 0o777, 0o600);
        assert_ne!(published.ino(), fs::metadata(&link).unwrap().ino());
        assert_eq!(fs::read(path).unwrap(), b"new");
        assert_eq!(fs::read(link).unwrap(), b"old");
    });
}

#[test]
fn leaves_a_missing_parent_absent() {
    common::in_directory(|directory| {
        let parent = directory.join("missing");
        assert_eq!(
            rad_private_file::write(&parent.join("file.json"), b"new")
                .unwrap_err()
                .kind(),
            ErrorKind::NotFound
        );
        assert!(!parent.exists());
    });
}

#[test]
fn failed_publication_preserves_the_destination_and_removes_its_temporary() {
    common::in_directory(|directory| {
        let path = directory.join("file.json");
        fs::create_dir(&path).unwrap();
        let sentinel = path.join("existing");
        fs::write(&sentinel, b"untouched").unwrap();

        assert!(rad_private_file::write(&path, b"new").is_err());

        assert_eq!(fs::read(sentinel).unwrap(), b"untouched");
        assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
    });
}
