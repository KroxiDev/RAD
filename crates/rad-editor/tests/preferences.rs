use rad_editor::preferences::Preferences;
use std::{
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};

fn directory(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(root).unwrap();
    let path = root.join(format!("preferences-{name}-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    path
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn saving_preferences_creates_private_directories_and_file() {
    let root = directory("save");
    let config = root.join("config");
    let rad = config.join("rad");
    let path = rad.join("editor.json");
    Preferences::default().save(&path).unwrap();
    assert_eq!(mode(&config), 0o700);
    assert_eq!(mode(&rad), 0o700);
    assert_eq!(mode(&path), 0o600);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_preference_files_report_the_editor_error() {
    let root = directory("invalid");
    let valid = root.join("editor.json");
    let link = root.join("linked.json");
    let oversized = root.join("oversized.json");
    let valid_json = br#"{"version":1,"language":"es"}"#;
    fs::write(&valid, valid_json).unwrap();
    symlink(&valid, &link).unwrap();
    let mut padded = valid_json.to_vec();
    padded.resize(4097, b' ');
    fs::write(&oversized, padded).unwrap();

    for path in [&root, &link, &oversized] {
        let error = Preferences::load(path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "invalid editor preferences");
    }
    fs::remove_dir_all(root).unwrap();
}
