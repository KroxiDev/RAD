mod common;

#[test]
fn missing_file_has_no_contents() {
    common::in_directory(|directory| {
        assert_eq!(
            rad_private_file::read(&directory.join("missing"), 4).unwrap(),
            None
        );
    });
}

#[test]
fn reads_a_file_exactly_at_the_limit() {
    common::in_directory(|directory| {
        let path = directory.join("data");
        std::fs::write(&path, b"four").unwrap();
        assert_eq!(rad_private_file::read(&path, 4).unwrap().unwrap(), b"four");
    });
}

#[test]
fn rejects_a_file_larger_than_the_limit() {
    common::in_directory(|directory| {
        let path = directory.join("data");
        std::fs::write(&path, b"four!").unwrap();
        assert!(matches!(
            rad_private_file::read(&path, 4),
            Err(rad_private_file::ReadError::Invalid)
        ));
    });
}

#[test]
fn rejects_a_symlink_to_a_valid_file() {
    common::in_directory(|directory| {
        let path = directory.join("file");
        let link = directory.join("link");
        std::fs::write(&path, b"four").unwrap();
        std::os::unix::fs::symlink(&path, &link).unwrap();

        assert!(matches!(
            rad_private_file::read(&link, 4),
            Err(rad_private_file::ReadError::Invalid)
        ));
        assert_eq!(std::fs::read(path).unwrap(), b"four");
    });
}

#[test]
fn rejects_a_directory() {
    common::in_directory(|directory| {
        assert!(matches!(
            rad_private_file::read(directory, u64::MAX),
            Err(rad_private_file::ReadError::Invalid)
        ));
    });
}

#[test]
fn reports_an_io_error_when_a_parent_is_a_file() {
    common::in_directory(|directory| {
        let parent = directory.join("file");
        std::fs::write(&parent, b"").unwrap();
        assert!(matches!(
            rad_private_file::read(&parent.join("child"), 4),
            Err(rad_private_file::ReadError::Io(_))
        ));
    });
}

#[test]
fn maximum_limit_reads_the_whole_file() {
    common::in_directory(|directory| {
        let path = directory.join("data");
        std::fs::write(&path, b"data").unwrap();
        assert_eq!(
            rad_private_file::read(&path, u64::MAX).unwrap().unwrap(),
            b"data"
        );
    });
}
