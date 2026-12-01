use rad_core::{configuration::Configuration, identity::IdentityRegistry};
use rad_runtime::transfers::*;

fn root() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "rad-transfers-B-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

use rad_core::configuration::Origin;

fn ctx(connection: u64, now_ms: u64) -> Context {
    Context {
        connection,
        now_ms,
        origin: Origin::Editor,
    }
}
fn fixture() -> (std::path::PathBuf, rad_store::Store, Transfers) {
    let path = root();
    std::fs::create_dir(&path).unwrap();
    let c = Configuration::prepare_new(&IdentityRegistry::new(88).unwrap()).unwrap();
    let store = rad_store::Store::create(&path.join("db"), &c).unwrap();
    let transfers = Transfers::create(&path.join("transfers"), 123).unwrap();
    (path, store, transfers)
}
fn begin(
    t: &mut Transfers,
    s: &mut rad_store::Store,
    c: Context,
    kind: Kind,
    size: Option<u64>,
) -> String {
    match t
        .execute(
            s,
            c,
            Operation::Begin {
                kind,
                size,
                export_revision: None,
                export_snapshot: None,
            },
        )
        .unwrap()
    {
        Output::Begun { transfer_id } => transfer_id,
        _ => panic!("begin"),
    }
}
#[test]
fn quotas_origin_connection_and_expiry_are_enforced_before_io() {
    let (path, mut store, mut t) = fixture();
    assert!(matches!(
        t.execute(
            &mut store,
            Context {
                origin: Origin::Automation,
                ..ctx(1, 0)
            },
            Operation::Begin {
                kind: Kind::Restore,
                size: None,
                export_revision: None,
                export_snapshot: None,
            }
        ),
        Err(Error::NotAllowed)
    ));
    let id = begin(&mut t, &mut store, ctx(1, 0), Kind::Restore, None);
    assert_eq!(t.metadata().reserved_bytes, 512 * 1024 * 1024);
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(2, 0),
            Operation::Begin {
                kind: Kind::ImageImport,
                size: Some(1),
                export_revision: None,
                export_snapshot: None,
            }
        ),
        Err(Error::Capacity)
    ));
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(2, 0),
            Operation::Drop {
                transfer_id: id.clone()
            }
        ),
        Err(Error::NotFound)
    ));
    t.execute(&mut store, ctx(1, 30_000), Operation::Reap)
        .unwrap();
    assert!(t.metadata().handles.is_empty());
    assert_eq!(t.take_released(), vec![id]);
    let first = begin(
        &mut t,
        &mut store,
        ctx(1, 30_001),
        Kind::ImageImport,
        Some(1),
    );
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(1, 30_001),
            Operation::Begin {
                kind: Kind::ImageImport,
                size: Some(1),
                export_revision: None,
                export_snapshot: None,
            }
        ),
        Err(Error::Capacity)
    ));
    let second = begin(
        &mut t,
        &mut store,
        ctx(2, 30_001),
        Kind::ImageImport,
        Some(1),
    );
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(3, 30_001),
            Operation::Begin {
                kind: Kind::ImageImport,
                size: Some(1),
                export_revision: None,
                export_snapshot: None,
            }
        ),
        Err(Error::Capacity)
    ));
    t.execute(
        &mut store,
        ctx(1, 30_002),
        Operation::Drop { transfer_id: first },
    )
    .unwrap();
    t.execute(
        &mut store,
        ctx(2, 30_002),
        Operation::Drop {
            transfer_id: second,
        },
    )
    .unwrap();
    drop(t);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 0,
    5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
fn with_image(store: &rad_store::Store, key: String) -> rad_core::configuration::Candidate {
    use rad_core::configuration::{Appearance, Edit};
    let loaded = store.load().unwrap();
    let position = loaded.configuration.data().buttons.len();
    let c = loaded
        .configuration
        .prepare_edit(
            &loaded.registry,
            Origin::Editor,
            Edit::CreateButton {
                folder: loaded.configuration.data().principal,
                position,
                name: "Image".into(),
            },
        )
        .unwrap();
    c.configuration()
        .prepare_edit(
            c.registry(),
            Origin::Editor,
            Edit::SetAppearance {
                button: c.configuration().data().buttons[position]
                    .binding
                    .identity(),
                appearance: Appearance {
                    states: Default::default(),
                    text: "Image".into(),
                    image: Some(key),
                    text_style: Default::default(),
                },
            },
        )
        .unwrap()
}

#[test]
fn prepared_source_survives_disconnect_expiry_and_uncertain_until_resolved() {
    let (path, mut store, mut t) = fixture();
    let id = begin(
        &mut t,
        &mut store,
        ctx(1, 0),
        Kind::ImageImport,
        Some(PNG.len() as u64),
    );
    t.execute(
        &mut store,
        ctx(1, 1),
        Operation::Write {
            transfer_id: id.clone(),
            offset: 0,
            bytes: PNG.to_vec(),
        },
    )
    .unwrap();
    let key = match t
        .execute(
            &mut store,
            ctx(1, 2),
            Operation::Finish {
                transfer_id: id.clone(),
            },
        )
        .unwrap()
    {
        Output::ImagePrepared { media_ref } => media_ref,
        _ => panic!(),
    };
    let c = with_image(&store, key);
    let outcome = t.commit(&mut store, &c, 1, &id);
    assert!(matches!(outcome, rad_store::CommitOutcome::Applied { .. }));
    t.resolved(
        &id,
        &rad_store::CommitOutcome::Uncertain {
            revision: 2,
            error: rad_store::StoreError::Io,
        },
    )
    .unwrap();
    t.execute(&mut store, ctx(1, 200_000), Operation::Disconnect)
        .unwrap();
    assert_eq!(t.metadata().handles.len(), 1);
    assert!(t.metadata().handles[0].pending);
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(1, 200_001),
            Operation::Drop {
                transfer_id: id.clone()
            }
        ),
        Err(Error::Busy)
    ));
    t.resolved(&id, &outcome).unwrap();
    assert!(t.metadata().handles.is_empty());
    drop(t);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn admitted_image_lease_survives_client_close_before_queued_commit() {
    let (path, mut store, mut t) = fixture();
    let id = begin(&mut t, &mut store, ctx(1, 0), Kind::ImageImport, None);
    t.execute(
        &mut store,
        ctx(1, 1),
        Operation::Write {
            transfer_id: id.clone(),
            offset: 0,
            bytes: PNG.to_vec(),
        },
    )
    .unwrap();
    let key = match t
        .execute(
            &mut store,
            ctx(1, 2),
            Operation::Finish {
                transfer_id: id.clone(),
            },
        )
        .unwrap()
    {
        Output::ImagePrepared { media_ref } => media_ref,
        _ => panic!(),
    };
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(1, 3),
            Operation::RetainImage {
                media_ref: key.clone()
            }
        )
        .unwrap(),
        Output::Retained { .. }
    ));
    t.execute(&mut store, ctx(1, 4), Operation::Disconnect)
        .unwrap();
    let c = with_image(&store, key);
    let result = t.commit(&mut store, &c, 1, &id);
    assert!(matches!(result, rad_store::CommitOutcome::Applied { .. }));
    t.resolved(&id, &result).unwrap();
    drop(t);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn two_prepared_state_images_commit_together_and_survive_reload() {
    use rad_core::configuration::{Appearance, Edit, StateFace};
    let (path, mut store, mut t) = fixture();
    let mut images = vec![];
    for (index, bytes) in [
        include_bytes!("../../../plugins/audio/icons/microphone-muted.png").as_slice(),
        include_bytes!("../../../plugins/audio/icons/microphone-unmuted.png").as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let id = begin(
            &mut t,
            &mut store,
            ctx(1, index as u64 * 3),
            Kind::ImageImport,
            Some(bytes.len() as u64),
        );
        t.execute(
            &mut store,
            ctx(1, index as u64 * 3 + 1),
            Operation::Write {
                transfer_id: id.clone(),
                offset: 0,
                bytes: bytes.to_vec(),
            },
        )
        .unwrap();
        let Output::ImagePrepared { media_ref } = t
            .execute(
                &mut store,
                ctx(1, index as u64 * 3 + 2),
                Operation::Finish {
                    transfer_id: id.clone(),
                },
            )
            .unwrap()
        else {
            panic!()
        };
        images.push((id, media_ref));
    }
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(1, 6),
            Operation::Begin {
                kind: Kind::ImageImport,
                size: Some(1),
                export_revision: None,
                export_snapshot: None
            }
        ),
        Err(Error::Capacity)
    ));
    for refs in [
        vec![images[0].1.clone(), "missing".into()],
        vec![images[0].1.clone(); 3],
    ] {
        assert!(
            t.execute(
                &mut store,
                ctx(1, 6),
                Operation::RetainImages { media_refs: refs }
            )
            .is_err()
        );
    }
    assert!(matches!(
        t.execute(
            &mut store,
            ctx(2, 6),
            Operation::RetainImages {
                media_refs: vec![images[0].1.clone()]
            }
        ),
        Err(Error::NotFound)
    ));
    let c = with_image(&store, images[0].1.clone());
    let c = c
        .configuration()
        .prepare_edit(
            c.registry(),
            Origin::Editor,
            Edit::SetAppearance {
                button: c.configuration().data().buttons[0].binding.identity(),
                appearance: Appearance {
                    states: [
                        (
                            "muted".into(),
                            StateFace {
                                text_style: Default::default(),
                                text: "Quiet".into(),
                                image: Some(images[0].1.clone()),
                            },
                        ),
                        (
                            "unmuted".into(),
                            StateFace {
                                text_style: Default::default(),
                                text: "Live".into(),
                                image: Some(images[1].1.clone()),
                            },
                        ),
                    ]
                    .into(),
                    ..Default::default()
                },
            },
        )
        .unwrap();
    let Output::Retained { transfer_id } = t
        .execute(
            &mut store,
            ctx(1, 6),
            Operation::RetainImages {
                media_refs: images.iter().map(|(_, key)| key.clone()).collect(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    t.execute(&mut store, ctx(1, 7), Operation::Disconnect)
        .unwrap();
    t.execute(&mut store, ctx(2, 100_000), Operation::Reap)
        .unwrap();
    assert_eq!(t.metadata().handles.len(), 2);
    let outcome = t.commit(&mut store, &c, 1, &transfer_id);
    assert!(
        matches!(outcome, rad_store::CommitOutcome::Applied { .. }),
        "{outcome:?}"
    );
    assert!(
        matches!(t.unretain_images(&transfer_id), Err(Error::Busy)),
        "started persistence cannot be returned to prepared"
    );
    t.resolved(
        &transfer_id,
        &rad_store::CommitOutcome::Uncertain {
            revision: 2,
            error: rad_store::StoreError::Uncertain,
        },
    )
    .unwrap();
    t.execute(&mut store, ctx(2, 200_000), Operation::Reap)
        .unwrap();
    assert_eq!(t.metadata().handles.len(), 2);
    assert!(
        matches!(
            t.commit(&mut store, &c, 1, &transfer_id),
            rad_store::CommitOutcome::NotApplied(_)
        ),
        "an uncertain edit is never replayed"
    );
    t.resolved(&transfer_id, &outcome).unwrap();
    assert!(t.metadata().handles.is_empty());
    assert!(store.image(&images[0].1).is_ok());
    assert!(store.image(&images[1].1).is_ok());
    assert_eq!(
        store.load().unwrap().configuration.data().buttons[0]
            .appearance
            .states
            .len(),
        2
    );
    drop(t);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn view_conflict_unretains_both_images_without_extending_expiry() {
    for finish in ["expire", "cancel", "disconnect"] {
        let (path, mut store, mut transfers) = fixture();
        let mut images = vec![];
        for (index, bytes) in [
            include_bytes!("../../../plugins/audio/icons/microphone-muted.png").as_slice(),
            include_bytes!("../../../plugins/audio/icons/microphone-unmuted.png").as_slice(),
        ]
        .into_iter()
        .enumerate()
        {
            let id = begin(
                &mut transfers,
                &mut store,
                ctx(1, index as u64 * 3),
                Kind::ImageImport,
                Some(bytes.len() as u64),
            );
            transfers
                .execute(
                    &mut store,
                    ctx(1, index as u64 * 3 + 1),
                    Operation::Write {
                        transfer_id: id.clone(),
                        offset: 0,
                        bytes: bytes.to_vec(),
                    },
                )
                .unwrap();
            let Output::ImagePrepared { media_ref } = transfers
                .execute(
                    &mut store,
                    ctx(1, index as u64 * 3 + 2),
                    Operation::Finish {
                        transfer_id: id.clone(),
                    },
                )
                .unwrap()
            else {
                panic!()
            };
            images.push((id, media_ref));
        }
        let deadline = transfers.metadata().next_deadline_ms;
        for now in [10, 30_000, 59_000] {
            let Output::Retained { transfer_id } = transfers
                .execute(
                    &mut store,
                    ctx(1, now),
                    Operation::RetainImages {
                        media_refs: images.iter().map(|(_, key)| key.clone()).collect(),
                    },
                )
                .unwrap()
            else {
                panic!()
            };
            transfers.unretain_images(&transfer_id).unwrap();
            assert!(transfers.metadata().handles.iter().all(|h| !h.pending));
            assert_eq!(
                transfers.metadata().next_deadline_ms,
                deadline,
                "rejection must not renew original lease"
            );
        }
        match finish {
            "expire" => {
                transfers
                    .execute(&mut store, ctx(1, 60_006), Operation::Reap)
                    .unwrap();
            }
            "cancel" => {
                for (id, _) in &images {
                    transfers
                        .execute(
                            &mut store,
                            ctx(1, 59_001),
                            Operation::Drop {
                                transfer_id: id.clone(),
                            },
                        )
                        .unwrap();
                }
            }
            _ => {
                transfers
                    .execute(&mut store, ctx(1, 59_001), Operation::Disconnect)
                    .unwrap();
            }
        }
        assert!(transfers.metadata().handles.is_empty(), "{finish}");
        drop(transfers);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

fn publish_image(t: &mut Transfers, store: &mut rad_store::Store, bytes: &[u8]) -> String {
    let id = begin(
        t,
        store,
        ctx(1, 0),
        Kind::ImageImport,
        Some(bytes.len() as u64),
    );
    for (index, chunk) in bytes.chunks(CHUNK).enumerate() {
        t.execute(
            store,
            ctx(1, 0),
            Operation::Write {
                transfer_id: id.clone(),
                offset: (index * CHUNK) as u64,
                bytes: chunk.to_vec(),
            },
        )
        .unwrap();
    }
    let Output::ImagePrepared { media_ref } = t
        .execute(
            store,
            ctx(1, 0),
            Operation::Finish {
                transfer_id: id.clone(),
            },
        )
        .unwrap()
    else {
        panic!("expected a prepared image");
    };
    let candidate = with_image(store, media_ref.clone());
    let outcome = t.commit(store, &candidate, 1, &id);
    assert!(matches!(outcome, rad_store::CommitOutcome::Applied { .. }));
    t.resolved(&id, &outcome).unwrap();
    media_ref
}

struct MediaFixture {
    path: std::path::PathBuf,
    store: rad_store::Store,
    empty: rad_store::Store,
    transfers: Transfers,
    key: String,
}

impl MediaFixture {
    fn new() -> Self {
        let (path, mut store, mut transfers) = fixture();
        let initial = Configuration::prepare_new(&IdentityRegistry::new(89).unwrap()).unwrap();
        let empty = rad_store::Store::create(&path.join("empty"), &initial).unwrap();
        let key = publish_image(
            &mut transfers,
            &mut store,
            include_bytes!("../../../packaging/rad.png"),
        );
        Self {
            path,
            store,
            empty,
            transfers,
            key,
        }
    }
    fn read(&mut self, now: u64, offset: usize) -> Result<Output, Error> {
        self.transfers
            .execute(&mut self.store, ctx(1, now), media(&self.key, offset))
    }

    fn read_from_empty(&mut self, now: u64, offset: usize) -> Result<Output, Error> {
        self.transfers
            .execute(&mut self.empty, ctx(1, now), media(&self.key, offset))
    }
}

impl Drop for MediaFixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.path).unwrap();
    }
}

fn media(key: &str, offset: usize) -> Operation {
    Operation::MediaRead {
        resolved_key: key.to_owned(),
        offset: offset as u64,
    }
}

#[test]
fn media_chunks_complete_one_validated_image_and_release_it_at_eof() {
    let mut f = MediaFixture::new();
    let expected = f.store.image(&f.key).unwrap();
    assert!(expected.png_bytes().len() > CHUNK);
    let mut bytes = Vec::new();
    for (index, part) in expected.png_bytes().chunks(CHUNK).enumerate() {
        let output = if index == 0 {
            f.read(0, bytes.len())
        } else {
            f.read_from_empty(0, bytes.len())
        };
        let Output::Chunk { bytes: chunk, eof } = output.unwrap() else {
            panic!("expected a media chunk");
        };
        bytes.extend_from_slice(&chunk);
        assert_eq!(chunk.len(), part.len());
        assert_eq!(eof, bytes.len() == expected.png_bytes().len());
    }
    assert_eq!(bytes, expected.png_bytes());
    assert_eq!(f.transfers.metadata().next_deadline_ms, None);
    assert!(matches!(f.read_from_empty(0, CHUNK), Err(Error::NotFound)));
}

#[test]
fn abandoned_media_expires_five_seconds_after_its_last_chunk() {
    let mut f = MediaFixture::new();
    f.read(100, 0).unwrap();
    assert_eq!(f.transfers.metadata().next_deadline_ms, Some(5100));
    f.transfers
        .execute(&mut f.empty, ctx(1, 5099), Operation::Reap)
        .unwrap();
    f.read_from_empty(5099, 1).unwrap();
    assert_eq!(f.transfers.metadata().next_deadline_ms, Some(10099));
    f.transfers
        .execute(&mut f.empty, ctx(1, 10099), Operation::Reap)
        .unwrap();
    assert_eq!(f.transfers.metadata().next_deadline_ms, None);
    assert!(matches!(f.read_from_empty(10099, 1), Err(Error::NotFound)));
}

#[test]
fn media_restarts_revalidate_and_invalid_offsets_release_partial_reads() {
    let mut f = MediaFixture::new();
    f.read(0, 0).unwrap();
    assert!(matches!(f.read_from_empty(0, 0), Err(Error::NotFound)));
    assert!(matches!(f.read_from_empty(0, CHUNK), Err(Error::NotFound)));
    f.read(0, 0).unwrap();
    let end = f.store.image(&f.key).unwrap().png_bytes().len();
    assert!(matches!(f.read_from_empty(0, end + 1), Err(Error::Invalid)));
    assert_eq!(f.transfers.metadata().next_deadline_ms, None);
    assert!(matches!(f.read_from_empty(0, CHUNK), Err(Error::NotFound)));
}

#[test]
fn recovery_requires_a_store_even_during_a_media_read() {
    let mut f = MediaFixture::new();
    f.read(0, 0).unwrap();
    assert!(matches!(
        f.transfers
            .execute_with(None, ctx(1, 0), media(&f.key, CHUNK)),
        Err(Error::NotAllowed)
    ));
}

#[test]
fn interleaved_media_reads_never_return_another_images_bytes() {
    let mut f = MediaFixture::new();
    let other = publish_image(&mut f.transfers, &mut f.store, PNG);
    let expected = f.store.image(&f.key).unwrap();
    f.read(0, 0).unwrap();
    let Output::Chunk { bytes, eof } = f
        .transfers
        .execute(&mut f.store, ctx(2, 0), media(&other, 1))
        .unwrap()
    else {
        panic!("expected a media chunk")
    };
    assert!(eof);
    assert_eq!(bytes, f.store.image(&other).unwrap().png_bytes()[1..]);
    assert!(matches!(f.read_from_empty(0, CHUNK), Err(Error::NotFound)));
    let Output::Chunk { bytes, .. } = f.read(0, CHUNK).unwrap() else {
        panic!("expected a media chunk")
    };
    assert_eq!(bytes, expected.png_bytes().chunks(CHUNK).nth(1).unwrap());
}

#[test]
fn media_reads_preserve_the_existing_transfer_quota_and_earlier_expiration() {
    let mut f = MediaFixture::new();
    let id = begin(
        &mut f.transfers,
        &mut f.store,
        ctx(2, 0),
        Kind::ImageImport,
        Some(25),
    );
    let before = f.transfers.metadata();
    f.read(29_000, 0).unwrap();
    let during = f.transfers.metadata();
    assert_eq!(during.handles.len(), 1);
    assert_eq!(during.handles[0].transfer_id, id);
    assert_eq!(during.reserved_bytes, before.reserved_bytes);
    assert_eq!(during.next_deadline_ms, before.next_deadline_ms);
    f.transfers
        .execute(&mut f.store, ctx(2, 30_000), Operation::Reap)
        .unwrap();
    let after = f.transfers.metadata();
    assert!(after.handles.is_empty());
    assert_eq!(after.reserved_bytes, 0);
    assert_eq!(after.next_deadline_ms, Some(34_000));
}
