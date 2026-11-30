mod common;

use std::fs;

#[test]
fn skips_an_existing_temporary_without_changing_it() {
    common::in_directory(|directory| {
        let path = directory.join("editor.json");
        let collision = directory.join(format!("editor.json.{}.0.tmp", std::process::id()));
        fs::write(&collision, b"other").unwrap();

        rad_private_file::write(&path, b"new").unwrap();

        assert_eq!(fs::read(path).unwrap(), b"new");
        assert_eq!(fs::read(collision).unwrap(), b"other");
        assert_eq!(fs::read_dir(directory).unwrap().count(), 2);
    });
}
