use rad_editor::texts;
use std::collections::BTreeMap;

fn english_catalog() -> BTreeMap<String, String> {
    let (_, source) = texts::EMBEDDED
        .iter()
        .find(|(locale, _)| *locale == "en")
        .unwrap();
    serde_json::from_str(source).unwrap()
}

#[test]
fn every_embedded_catalog_has_the_same_nonempty_keys_and_english_fallback() {
    let en = english_catalog();
    assert!(en.len() > 150);
    for (locale, source) in texts::EMBEDDED {
        let catalog: BTreeMap<String, String> = serde_json::from_str(source).unwrap();
        assert_eq!(
            en.keys().collect::<Vec<_>>(),
            catalog.keys().collect::<Vec<_>>(),
            "{locale}"
        );
        assert!(catalog.values().all(|value| !value.is_empty()));
        assert!(
            rad_editor::preferences::Language::available()
                .any(|language| language.code() == *locale)
        );
        for (key, value) in &catalog {
            assert_eq!(texts::text(locale, key), value);
        }
    }
    for (key, value) in &en {
        assert_eq!(texts::text("unavailable", key), value);
    }
    assert_eq!(texts::text("es", "future.unknown"), "Something went wrong");
}

#[test]
fn every_literal_lookup_in_editor_source_has_a_catalog_entry() {
    let catalog = english_catalog();
    fn files(path: &std::path::Path, result: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, result);
            } else if path.extension().is_some_and(|e| e == "rs") {
                result.push(path);
            }
        }
    }
    let mut paths = vec![];
    files(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut paths,
    );
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        for (position, _) in source.match_indices("tr(") {
            if source[..position]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            let tail = &source[position + 3..];
            let Some((_, key)) = tail.split_once(',') else {
                continue;
            };
            let key = key.trim_start();
            if !key.starts_with('"') {
                continue;
            }
            let mut escaped = false;
            for (i, c) in key.char_indices().skip(1) {
                if c == '"' && !escaped {
                    let name: String = serde_json::from_str(&key[..=i]).unwrap();
                    assert!(
                        catalog.contains_key(&name),
                        "{}: missing {name}",
                        path.display()
                    );
                    break;
                }
                escaped = c == '\\' && !escaped;
            }
        }
    }
}
