use std::{fs, io, path::Path};

pub fn in_directory(test: impl FnOnce(&Path)) {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(root).unwrap();
    for nonce in 0.. {
        let path = root.join(format!("private-file-{}-{nonce}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => {
                test(&path);
                fs::remove_dir_all(path).unwrap();
                return;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("could not create fixture: {error}"),
        }
    }
}
