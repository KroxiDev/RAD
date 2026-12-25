use super::{App, Look, brightness_key};
use eframe::egui;
use serde_json::{Value, json};

fn render(
    ctx: &egui::Context,
    app: &mut App,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let look = Look::new(&Default::default());
    look.apply(ctx);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            if app.navigation.screen() == crate::screens::Screen::Keys {
                egui::vec2(372., 616.)
            } else {
                egui::vec2(410., 1550.)
            },
        )),
        events,
        ..Default::default()
    };
    ctx.run_ui(input, |ui| {
        if app.navigation.screen() == crate::screens::Screen::Keys {
            app.inspector(ui, &look);
        } else {
            app.settings_screen(ui, &look);
        }
    })
    .shapes
    .into_iter()
    .filter_map(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            Some((
                text.galley.job.text.clone(),
                egui::Rect::from_min_size(text.pos, text.galley.size()).intersect(shape.clip_rect),
            ))
        } else {
            None
        }
    })
    .collect()
}

fn click(ctx: &egui::Context, app: &mut App, label: &str) {
    let rendered = render(ctx, app, vec![]);
    let xy = rendered
        .iter()
        .find(|(t, r)| t == label && r.is_positive())
        .unwrap_or_else(|| panic!("missing {label} in {rendered:?}"))
        .1
        .center();
    for pressed in [true, false] {
        render(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(xy),
                egui::Event::PointerButton {
                    pos: xy,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn canceling_the_first_action_leaves_an_empty_position_unpublished() {
    use super::super::reload_tests::{event, worker};
    for (name, field) in [
        ("Wait", "Duration"),
        ("Brightness", "Direction"),
        ("Open App", "Choose application"),
    ] {
        let mut app = brightness_key();
        app.connected = true;
        app.worker = worker(|_| event(Err(crate::session::Error::protocol())));
        app.board = Some(crate::session::Board {
            grid: crate::session::Grid::XL,
            folder: json!({"id":"f1","view_revision":"1","fields":{"slots":vec![Value::Null;32]}}),
            buttons: vec![],
        });
        app.select(2, None);
        let ctx = egui::Context::default();
        click(&ctx, &mut app, "Choose action");
        click(&ctx, &mut app, name);
        let rendered = render(&ctx, &mut app, vec![]);
        assert!(!app.worker.busy(), "{name} was submitted immediately");
        assert!(
            rendered
                .iter()
                .any(|(label, r)| label == field && r.is_positive()),
            "{rendered:?}"
        );
        click(&ctx, &mut app, "Cancel");
        assert!(!app.worker.busy(), "{name} sent after Cancel");
        assert_eq!(app.selected_slot, Some(2));
        let rendered = render(&ctx, &mut app, vec![]);
        assert!(
            rendered
                .iter()
                .any(|(label, r)| label == "Choose action" && r.is_positive())
        );
    }
}

#[test]
fn native_action_editor_keeps_local_changes_and_reloads_untouched_fields() {
    let mut app = brightness_key();
    app.control.select(Some("b2".into()));
    app.selected_slot = Some(1);
    let ctx = egui::Context::default();
    click(&ctx, &mut app, "Brightness");
    let mut fresh = app.inspection.clone().unwrap();
    fresh.actions[0]["fields"]["parameters"]["direction"] = json!("decrease");
    app.adopt_inspection(fresh);
    click(&ctx, &mut app, "Apply");
    assert!(
        !app.unsaved(),
        "applying an untouched field would replace a concurrent edit"
    );
    click(&ctx, &mut app, "Brightness");
    click(&ctx, &mut app, "Increase (+10)");
    let saved = app.inspection.take().unwrap();
    render(&ctx, &mut app, vec![]);
    app.adopt_inspection(saved);
    assert!(
        !app.can_leave_key(),
        "changing keys would discard a local change"
    );
    click(&ctx, &mut app, "Keep editing");
    click(&ctx, &mut app, "Apply");
    assert!(app.unsaved());
    let rendered = render(&ctx, &mut app, vec![]);
    assert!(rendered.iter().any(|(label, _)| label == "Increase (+10)"));
}

#[test]
fn a_queued_folder_move_waits_for_a_new_board_after_an_unknown_result() {
    use crate::app::reload_tests::{board, event, inspection, worker};
    use crate::native::{Job, Reply};
    use crate::session::{Error, Refresh};

    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    let root = board(7);
    let view = inspection(
        7,
        vec![json!({"id":"a2","fields":{"type":"enter_folder","folder_id":"f2"}})],
    );
    app.ahead.follow(&root);
    app.ahead.keep_inspection(&root, &view);
    app.board = Some(root.clone());
    app.select(1, Some("b2".into()));
    let (sent, received) = std::sync::mpsc::channel();
    app.worker = worker(move |job| match job {
        Job::Refresh { board: true, .. } => event(Ok(Reply::Refresh(Refresh {
            status: Value::Null,
            board: Some(root.clone()),
            inspection: None,
        }))),
        Job::MoveFolder { .. } => {
            sent.send(()).unwrap();
            event(Err(Error {
                code: "io_error".into(),
                unknown: true,
                ..Error::protocol()
            }))
        }
        other => panic!("unexpected {other:?}"),
    });
    click(&ctx, &mut app, "Move folder");
    click(&ctx, &mut app, "1");
    assert!(app.command(Job::Refresh {
        board: true,
        overview: false,
        selected: None
    }));
    click(&ctx, &mut app, "Move");
    click(&ctx, &mut app, "Key");
    assert!(!ctx.text_edit_focused(), "the move is in flight");
    finish_job(&ctx, &mut app);
    click(&ctx, &mut app, "Key");
    assert!(!ctx.text_edit_focused(), "the first read predates the move");
    app.pump_reads();
    finish_job(&ctx, &mut app);
    click(&ctx, &mut app, "Key");
    assert!(ctx.text_edit_focused(), "the key is still in the folder");
    assert_eq!(received.try_iter().count(), 1, "no replay");
}

fn applied_event(operation: &str) -> crate::native::Event {
    use crate::app::reload_tests::event;
    use crate::native::Reply;
    event(Ok(Reply::Response {
        operation: operation.into(),
        response: rad_api::Response {
            v: 1,
            id: None,
            session_id: None,
            status: rad_api::Status::Applied,
            error: None,
            data: rad_api::ResponseData::Applied(rad_api::Applied {
                changed: true,
                revision: "8".into(),
            }),
        },
    }))
}

#[test]
fn restoring_the_original_name_after_save_still_requires_confirming_discard() {
    use crate::app::reload_tests::{board, event, inspection, worker};
    use crate::native::{Job, Reply};
    use crate::session::{Error, Refresh};

    for unknown in [false, true] {
        let ctx = egui::Context::default();
        let mut app = brightness_key();
        app.connected = true;
        app.board = Some(board(7));
        app.select(1, Some("b2".into()));
        app.adopt_inspection(inspection(7, vec![]));
        app.worker = worker(move |job| match job {
            Job::Request(crate::Request::Edit { .. }) if unknown => event(Err(Error {
                code: "io_error".into(),
                unknown: true,
                ..Error::protocol()
            })),
            Job::Request(crate::Request::Edit { .. }) => applied_event("edit"),
            Job::Refresh { board: true, .. } => {
                let mut published = board(8);
                published.buttons[0].entity["fields"]["name"] = json!("Sent");
                event(Ok(Reply::Refresh(Refresh {
                    status: Value::Null,
                    board: Some(published),
                    inspection: None,
                })))
            }
            other => panic!("unexpected {other:?}"),
        });
        app.draft.name = "Sent".into();
        app.save();
        app.draft.name = "Key".into();
        assert!(app.unsaved(), "a later edit must survive while saving");
        finish_job(&ctx, &mut app);
        assert!(app.unsaved(), "the reply precedes the new inspection");
        app.pump_reads();
        finish_job(&ctx, &mut app);
        assert!(app.inspection.is_none());
        app.leave_inspector();
        assert_eq!(app.selected().as_deref(), Some("b2"));
        assert_eq!(app.draft.name, "Key");
        click(&ctx, &mut app, "Discard");
        assert!(app.selected().is_none());
        assert!(!app.unsaved());
    }
}

#[test]
fn reverting_an_indicator_choice_during_undo_still_requires_confirming_discard() {
    use crate::app::reload_tests::{board, event, inspection, worker};
    use crate::native::{Job, Reply};
    use crate::session::Refresh;

    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    let indicator = |revision, values: Value| {
        let mut board = board(revision);
        board.buttons[0].appearance["visual_type"] = json!("org.rad.metrics#cpu");
        let mut view = inspection(revision, vec![]);
        view.appearance = board.buttons[0].appearance.clone();
        view.appearance["visual_parameters"] = json!({"schema_version":1,"values":values});
        (board, view)
    };
    let (initial, view) = indicator(7, json!({}));
    app.board = Some(initial);
    app.select(1, Some("b2".into()));
    app.adopt_inspection(view);
    app.worker = worker(move |job| match job {
        Job::Request(crate::Request::Undo {}) => applied_event("undo"),
        Job::Refresh { board: true, .. } => {
            let (board, view) = indicator(8, json!({"style":"bar","label":"hidden"}));
            event(Ok(Reply::Refresh(Refresh {
                status: Value::Null,
                board: Some(board),
                inspection: Some(view),
            })))
        }
        other => panic!("unexpected {other:?}"),
    });
    let original = app.draft.visual_parameters.clone();
    app.draft.visual_parameters =
        serde_json::from_value(json!({"schema_version":1,"values":{"style":"bar"}})).unwrap();
    app.send(crate::Request::Undo {});
    app.draft.visual_parameters = original;
    assert!(app.unsaved());
    finish_job(&ctx, &mut app);
    assert!(!app.can_leave_key());
    click(&ctx, &mut app, "Keep editing");
    app.pump_reads();
    finish_job(&ctx, &mut app);
    assert_eq!(
        serde_json::to_value(&app.draft.visual_parameters).unwrap()["values"],
        json!({"label":"hidden"})
    );
    assert!(app.unsaved());
}

#[test]
fn discarding_only_the_later_edit_keeps_the_confirmed_key_on_the_next_save() {
    use crate::app::reload_tests::{board, inspection, worker};
    use crate::native::Job;

    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    app.board = Some(board(7));
    app.select(1, Some("b2".into()));
    app.adopt_inspection(inspection(7, vec![]));
    let (sent, received) = std::sync::mpsc::channel();
    app.worker = worker(move |job| match job {
        Job::Request(request @ crate::Request::Edit { .. }) => {
            sent.send(request.arguments()).unwrap();
            applied_event("edit")
        }
        other => panic!("unexpected {other:?}"),
    });
    app.draft.name = "Sent".into();
    app.draft.text = "Caption".into();
    app.save();
    finish_job(&ctx, &mut app);
    assert!(!app.unsaved());
    app.draft.text = "Key".into();
    app.leave_inspector();
    click(&ctx, &mut app, "Keep editing");
    app.draft.name = "Discard this".into();
    click(&ctx, &mut app, "Discard");
    assert!(!app.unsaved());
    assert_eq!(app.draft.text, "Caption");
    app.draft.text = "New caption".into();
    click(&ctx, &mut app, "Save");
    finish_job(&ctx, &mut app);
    for text in ["Caption", "New caption"] {
        let request = received.try_recv().unwrap();
        let changes = request["changes"].as_array().unwrap();
        assert!(
            changes
                .iter()
                .any(|c| c["field"] == "name" && c["value"] == "Sent")
        );
        assert!(
            changes
                .iter()
                .any(|c| c["field"] == "appearance" && c["value"]["text"] == text)
        );
    }
}

#[test]
fn confirming_history_keeps_the_save_queued_after_it_and_the_next_local_edit() {
    use crate::Request;
    use crate::app::reload_tests::{board, inspection, worker};
    use crate::native::Job;

    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    app.board = Some(board(7));
    app.select(1, Some("b2".into()));
    app.adopt_inspection(inspection(7, vec![]));
    let (sent, received) = std::sync::mpsc::channel();
    app.worker = worker(move |job| match job {
        Job::Request(Request::Undo {}) => applied_event("undo"),
        Job::Request(request @ Request::Edit { .. }) => {
            sent.send(request.arguments()).unwrap();
            applied_event("edit")
        }
        other => panic!("unexpected {other:?}"),
    });
    app.send(Request::Undo {});
    app.draft.name = "Later name".into();
    app.save();
    app.draft.text = "Later text".into();
    finish_job(&ctx, &mut app);
    assert_eq!(app.draft.name, "Later name");
    assert_eq!(app.draft.text, "Later text");
    assert!(app.unsaved());
    click(&ctx, &mut app, "Save");
    finish_job(&ctx, &mut app);
    assert!(!app.unsaved());
    for text in ["Key", "Later text"] {
        let request = received.try_recv().unwrap();
        let changes = request["changes"].as_array().unwrap();
        assert!(
            changes
                .iter()
                .any(|c| c["field"] == "name" && c["value"] == "Later name")
        );
        assert!(
            changes
                .iter()
                .any(|c| c["field"] == "appearance" && c["value"]["text"] == text)
        );
    }
}

#[test]
fn a_stale_save_after_undo_preserves_the_later_edit_to_the_original_caption() {
    use crate::app::reload_tests::{board, event, inspection, worker};
    use crate::native::{Job, Reply};
    use crate::session::{Error, Refresh};

    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    app.board = Some(board(7));
    app.select(1, Some("b2".into()));
    app.adopt_inspection(inspection(7, vec![]));
    app.worker = worker(|job| match job {
        Job::Request(crate::Request::Undo {}) => applied_event("undo"),
        Job::Request(crate::Request::Edit { .. }) => event(Err(Error {
            code: "cursor_expired".into(),
            ..Error::protocol()
        })),
        Job::Refresh { board: true, .. } => {
            let mut restored = board(8);
            restored.buttons[0].entity["fields"]["name"] = json!("From history");
            restored.buttons[0].appearance["text"] = json!("Restored");
            let mut view = inspection(8, vec![]);
            view.button = restored.buttons[0].entity.clone();
            view.appearance = restored.buttons[0].appearance.clone();
            event(Ok(Reply::Refresh(Refresh {
                status: Value::Null,
                board: Some(restored),
                inspection: Some(view),
            })))
        }
        other => panic!("unexpected {other:?}"),
    });
    app.send(crate::Request::Undo {});
    app.draft.text = "Sent".into();
    app.save();
    app.draft.text = "Key".into();
    finish_job(&ctx, &mut app);
    assert!(!app.can_leave_key());
    click(&ctx, &mut app, "Keep editing");
    app.pump_reads();
    finish_job(&ctx, &mut app);
    assert_eq!(app.draft.name, "From history");
    assert_eq!(app.draft.text, "Key");
    assert!(app.unsaved());
}

#[test]
fn retrying_a_stale_save_keeps_the_latest_name_and_wait_duration() {
    use crate::app::reload_tests::{board, event, inspection, worker};
    use crate::native::Job;
    use crate::session::Error;

    let view = |revision, name: &str, duration| {
        let wait =
            json!({"id":"a3","fields":{"type":"wait","parameters":{"milliseconds":duration}}});
        let mut view = inspection(revision, vec![wait]);
        view.button["fields"]["name"] = json!(name);
        view.appearance["visual_type"] = json!("org.rad.audio#microphone");
        view.appearance["states"] = json!({"muted":{"text":"Quiet"}});
        view
    };
    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    app.board = Some(board(7));
    app.select(1, Some("b2".into()));
    app.adopt_inspection(view(7, "Original", 100));
    let (tx, rx) = std::sync::mpsc::channel();
    app.worker = worker(move |job| match job {
        Job::Request(request @ crate::Request::Edit { .. }) => {
            tx.send(request.arguments()).unwrap();
            event(Err(Error {
                code: "cursor_expired".into(),
                ..Error::protocol()
            }))
        }
        other => panic!("unexpected {other:?}"),
    });
    app.draft.select_state("muted".into());
    app.draft.text = "Edited".into();
    app.save();
    app.adopt_inspection(view(8, "First", 200));
    finish_job(&ctx, &mut app);
    assert_eq!(rx.try_recv().unwrap()["expected_revision"], "7");
    app.adopt_inspection(view(9, "Latest", 300));
    app.save();
    finish_job(&ctx, &mut app);
    let retry = rx.try_recv().unwrap();
    assert_eq!(retry["expected_revision"], "9");
    let changes = retry["changes"].as_array().unwrap();
    assert!(
        changes
            .iter()
            .any(|c| c["field"] == "name" && c["value"] == "Latest")
    );
    assert!(changes.iter().any(|c| c["id"] == "a3" && c["value"] == 300));
    assert!(
        changes
            .iter()
            .any(|c| c["value"]["states"]["muted"]["text"] == "Edited")
    );
}

#[test]
fn global_permissions_need_a_fresh_overview_before_another_submission() {
    use crate::app::reload_tests::{event, worker};
    use crate::native::{Job, Reply};
    use crate::screens::Section;
    use crate::session::{Error, Refresh};

    for confirmed in [true, false] {
        let ctx = egui::Context::default();
        let mut app = brightness_key();
        app.connected = true;
        app.status = json!({"view_revision":"7","global_permissions":{"consult":false,"modify":false,"execute":false}});
        app.open_settings(Section::Automation);
        app.global_permissions["own"]["consult"] = json!(true);
        let mut overview = app.status.clone();
        overview["view_revision"] = json!("9");
        app.worker = worker(move |job| match job {
            Job::Request(crate::Request::SetPermissions { target, .. }) if target == "global" => {
                if confirmed {
                    applied_event("set_permissions")
                } else {
                    let mut lost = event(Err(Error {
                        code: "runtime_unavailable".into(),
                        unknown: true,
                        ..Error::protocol()
                    }));
                    lost.connected = false;
                    lost
                }
            }
            Job::Connect => event(Ok(Reply::Connected)),
            Job::Refresh { overview: read, .. } => event(Ok(Reply::Refresh(Refresh {
                board: None,
                status: if read { overview.clone() } else { Value::Null },
                inspection: None,
            }))),
            other => panic!("unexpected {other:?}"),
        });
        click(&ctx, &mut app, "Apply global permissions");
        finish_job(&ctx, &mut app);
        if !confirmed {
            assert!(app.command(Job::Connect));
            finish_job(&ctx, &mut app);
        }
        let can_apply = |app: &mut App| {
            render(&ctx, app, vec![])
                .iter()
                .any(|(label, _)| label == "Apply global permissions")
        };
        for read in [false, true] {
            assert!(
                !can_apply(&mut app),
                "a stale overview would allow a duplicate submission"
            );
            assert!(app.command(Job::Refresh {
                board: false,
                overview: read,
                selected: None
            }));
            finish_job(&ctx, &mut app);
        }
        assert_eq!(can_apply(&mut app), !confirmed);
        assert_eq!(app.update_drafts(), !confirmed);
        assert_eq!(app.global_permissions["own"]["consult"], !confirmed);
        app.global_permissions["own"]["consult"] = json!(true);
        app.global_permissions["own"]["execute"] = json!(true);
        assert!(can_apply(&mut app), "the overview must unlock editing");
    }
}

#[test]
fn unapplied_permissions_survive_other_edits_but_do_not_use_key_save() {
    use crate::app::reload_tests::{event, worker};
    use crate::native::{Job, Reply};
    use crate::screens::Section;
    use crate::session::{Board, Grid, KeyView};
    let mut app = brightness_key();
    let (sent, received) = std::sync::mpsc::channel();
    app.worker = worker(move |job| {
        let Job::Request(crate::Request::SetPermissions { target, value }) = job else {
            panic!("unexpected {job:?}");
        };
        let applied = target == "b2";
        sent.send((target, json!(value))).unwrap();
        if applied {
            applied_event("set_permissions")
        } else {
            event(Err(crate::session::Error {
                code: "busy".into(),
                ..crate::session::Error::protocol()
            }))
        }
    });
    app.connected = true;
    let denied = json!({"consult":false,"modify":false,"execute":false});
    let own = json!({"consult":true,"modify":false,"execute":true});
    app.status = json!({"global_permissions":denied,"view_revision":"7"});
    let mut view = app.inspection.clone().unwrap();
    view.button["view_revision"] = json!("7");
    view.button["fields"]["permissions"] = json!({"inherit":true});
    view.button["fields"]["effective_permissions"] = denied.clone();
    view.button["fields"]["folder_id"] = json!("f1");
    view.button["fields"]["position"] = json!(1);
    view.actions[0]["view_revision"] = json!("7");
    view.actions[0]["fields"]["parent_id"] = json!("b2");
    view.actions[0]["fields"]["permissions"] = json!({"own":own});
    view.actions[0]["fields"]["effective_permissions"] = own.clone();
    let mut slots = vec![Value::Null; 32];
    slots[1] = json!({"id":"b2"});
    let board = Board {
        grid: Grid::XL,
        folder: json!({"id":"f1","view_revision":"7","fields":{"slots":slots}}),
        buttons: vec![KeyView {
            entity: view.button.clone(),
            appearance: view.appearance.clone(),
            navigation: None,
            usability: Default::default(),
        }],
    };
    app.ahead.follow(&board);
    app.ahead.keep_inspection(&board, &view);
    app.board = Some(board);
    app.select(1, Some("b2".into()));
    let ctx = egui::Context::default();
    let fields = render(&ctx, &mut app, vec![]);
    assert!(
        !fields
            .iter()
            .any(|(label, _)| matches!(label.as_str(), "Inherit" | "Execute" | "b2" | "a3" | "f1"))
    );
    assert!(
        !app.unsaved(),
        "opening the key editor created a permissions edit"
    );

    app.open_settings(Section::Automation);
    let fields = render(&ctx, &mut app, vec![]);
    assert!(!fields.iter().any(|(label, _)| label == "b2"));
    click(&ctx, &mut app, "Exceptions and IDs");
    let fields = render(&ctx, &mut app, vec![]);
    for label in ["f1", "b2", "a3"] {
        assert!(fields.iter().any(|(text, _)| text == label), "{fields:?}");
    }
    assert!(!app.update_drafts());
    click(&ctx, &mut app, "Use global permissions");
    assert!(
        app.update_drafts(),
        "a permission draft must block updates and backups"
    );
    assert!(!app.unsaved(), "key save cannot publish permissions");
    assert!(received.try_recv().is_err(), "editing applied permissions");
    app.open_settings(Section::Application);
    app.leave_settings();
    assert!(app.navigation.asking(app.settings_unapplied()));
    app.open_settings(Section::Automation);

    view.button["fields"]["name"] = json!("Other edit");
    app.ahead
        .keep_inspection(app.board.as_ref().unwrap(), &view);
    app.adopt_inspection(view.clone());
    assert!(app.permissions_unapplied());
    click(&ctx, &mut app, "Apply permissions");
    let sent = received
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(sent, ("b2".into(), json!({"own":denied})));
    if render(&ctx, &mut app, vec![])
        .iter()
        .any(|(label, _)| label == "Apply permissions")
    {
        click(&ctx, &mut app, "Apply permissions");
    }
    app.open_settings(Section::Application);
    finish_job(&ctx, &mut app);
    assert!(
        received.try_recv().is_err(),
        "a pending change was submitted twice"
    );
    assert!(
        !app.update_drafts(),
        "an applied permission should not block leaving from another section"
    );
    app.open_settings(Section::Automation);
    view.button["fields"]["permissions"] = json!({"own":denied});
    app.ahead
        .keep_inspection(app.board.as_ref().unwrap(), &view);
    app.adopt_inspection(view.clone());
    render(&ctx, &mut app, vec![]);
    assert!(
        !app.update_drafts(),
        "publication must clear the permission draft"
    );

    click(&ctx, &mut app, "Use key permissions");
    assert!(
        app.update_drafts(),
        "action permissions also need an explicit application"
    );
    view.actions.insert(
        0,
        json!({"id":"a4","view_revision":"7","fields":{
            "type":"wait","parent_id":"b2","parameters":{"milliseconds":200},
            "permissions":{"inherit":true},"effective_permissions":denied
        }}),
    );
    app.ahead
        .keep_inspection(app.board.as_ref().unwrap(), &view);
    app.adopt_inspection(view.clone());
    click(&ctx, &mut app, "Apply permissions");
    let sent = received
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(sent, ("a3".into(), json!({"inherit":true})));
    finish_job(&ctx, &mut app);
    assert!(app.update_drafts());
    view.actions.remove(1);
    app.ahead
        .keep_inspection(app.board.as_ref().unwrap(), &view);
    app.adopt_inspection(view);
    let fields = render(&ctx, &mut app, vec![]);
    assert!(
        app.update_drafts(),
        "a missing action must not discard the edit"
    );
    assert!(!fields.iter().any(|(label, _)| label == "Apply permissions"));
    click(&ctx, &mut app, "Discard");
    assert!(!app.update_drafts());
    assert!(
        received.try_recv().is_err(),
        "discarding an orphan must not change a replacement action"
    );
    let mut current = app.inspection.clone().unwrap();
    current.actions[0]["id"] = json!("a8");
    let board = app.board.clone();
    let status = app.status.clone();
    let mut unavailable = true;
    app.worker = worker(move |job| {
        event(Ok(match job {
            Job::Connect => Reply::Connected,
            Job::Inspect(id) if id == "b2" => Reply::Inspection(current.clone()),
            Job::Refresh { .. } if unavailable => {
                unavailable = false;
                return event(Err(crate::session::Error {
                    code: "resource_exhausted".into(),
                    ..crate::session::Error::protocol()
                }));
            }
            Job::Refresh {
                board: read,
                overview,
                ..
            } => Reply::Refresh(crate::session::Refresh {
                board: if read { board.clone() } else { None },
                status: if overview {
                    status.clone()
                } else {
                    Value::Null
                },
                inspection: None,
            }),
            other => panic!("unexpected {other:?}"),
        }))
    });
    assert!(app.command(Job::Connect));
    finish_job(&ctx, &mut app);
    let fields = render(&ctx, &mut app, vec![]);
    assert!(
        !fields.iter().any(|(label, _)| matches!(
            label.as_str(),
            "a4" | "b2" | "f1" | "Use global permissions"
        )),
        "permissions and IDs from an older connection were reused before a fresh board"
    );
    assert!(app.command(Job::Inspect("b2".into())));
    finish_job(&ctx, &mut app);
    assert!(
        !render(&ctx, &mut app, vec![])
            .iter()
            .any(|(label, _)| label == "a8")
    );
    app.pump_reads();
    finish_job(&ctx, &mut app);
    let fields = render(&ctx, &mut app, vec![]);
    assert!(!fields.iter().any(|(label, _)| label == "a8"));
    click(&ctx, &mut app, "Read permissions again");
    prepare_automation_reads(&mut app);
    settle_automation_reads(&ctx, &mut app);
    let fields = render(&ctx, &mut app, vec![]);
    assert!(
        fields.iter().any(|(label, _)| label == "a8"),
        "the fresh inspection was lost when its board arrived"
    );
    assert!(!fields.iter().any(|(label, _)| label == "a4"));
}

fn finish_job(ctx: &egui::Context, app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while app.worker.busy() {
        let _ = app.pump_replies(ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
}

fn prepare_automation_reads(app: &mut App) {
    app.catalog_due = None;
    app.machine_due = false;
    app.plugins
        .dependencies
        .accept(json!({"view_revision":app.status["view_revision"],"next_cursor":null,"items":[]}))
        .unwrap();
    app.plugins.catalog_loaded = true;
    app.plugins.dependency_status_due = false;
}

fn settle_automation_reads(ctx: &egui::Context, app: &mut App) {
    for _ in 0..6 {
        app.pump_reads();
        finish_job(ctx, app);
    }
}

#[test]
fn automation_browses_folders_without_navigating_or_retargeting_an_action() {
    use crate::app::reload_tests::{event, worker};
    use crate::native::{Job, Reply};
    use crate::screens::Section;
    use crate::session::{Board, Grid, Inspection, KeyView};
    fn board(id: &str, name: &str, parent: Option<&str>, keys: &[(usize, &str, &str)]) -> Board {
        let mut slots = vec![Value::Null; 32];
        let buttons = keys
            .iter()
            .map(|&(position, key, label)| {
                slots[position] = json!({"id":key});
                KeyView {
                    entity: json!({"id":key,"view_revision":"3","fields":{
                        "name":label, "folder_id":id, "position":position,
                        "permissions":{"own":{"consult":true,"modify":false,"execute":true}},
                        "effective_permissions":{"consult":true,"modify":false,"execute":true}
                    }}),
                    appearance: Value::Null,
                    navigation: None,
                    usability: Default::default(),
                }
            })
            .collect();
        Board {
            grid: Grid::XL,
            folder: json!({"id":id,"view_revision":"3","fields":{"name":name,"parent_id":parent,"slots":slots}}),
            buttons,
        }
    }
    fn inspect(key: &KeyView, action: &str, kind: &str, dest: Option<&str>) -> Inspection {
        Inspection {
            button: key.entity.clone(),
            appearance: Value::Null,
            actions: vec![json!({"id":action,"view_revision":"3","fields":{
                "type":kind,"folder_id":dest,"parent_id":key.entity["id"],
                "permissions":{"inherit":true},"effective_permissions":key.entity["fields"]["effective_permissions"]
            }})],
        }
    }
    let ctx = egui::Context::default();
    let mut app = brightness_key();
    app.connected = true;
    app.deselect();
    app.status = json!({"view_revision":"3","global_permissions":{"consult":false,"modify":false,"execute":false}});
    app.open_settings(Section::Automation);
    let main = board("f1", "", None, &[(2, "b1", "Studio")]);
    let sub = board("f2", "Studio", Some("f1"), &[(2, "b2", "Audio")]);
    let deep = board(
        "f3",
        "Audio",
        Some("f2"),
        &[(1, "b5", "Mic"), (8, "b7", "Mic")],
    );
    app.ahead.follow(&main);
    app.ahead.keep_inspection(
        &main,
        &inspect(&main.buttons[0], "a2", "enter_folder", Some("f2")),
    );
    app.board = Some(main);
    app.force = false;
    app.overview_due = false;
    let (sent, received) = std::sync::mpsc::channel();
    app.worker = worker(move |job| {
        event(Ok(match job {
            Job::FolderBoard(id) if id == "f2" => Reply::FolderBoard(sub.clone()),
            Job::FolderBoard(id) if id == "f3" => Reply::FolderBoard(deep.clone()),
            Job::InspectAhead(id) if id == "b2" => {
                Reply::InspectedAhead(inspect(&sub.buttons[0], "a4", "enter_folder", Some("f3")))
            }
            Job::InspectAhead(id) if id == "b5" => {
                Reply::InspectedAhead(inspect(&deep.buttons[0], "a9", "sleep", None))
            }
            Job::InspectAhead(id) if id == "b7" => {
                Reply::InspectedAhead(inspect(&deep.buttons[1], "a11", "sleep", None))
            }
            Job::Request(crate::Request::SetPermissions { target, value }) => {
                sent.send((target, json!(value))).unwrap();
                Reply::Theme
            }
            other => panic!("unexpected job while browsing: {other:?}"),
        }))
    });
    prepare_automation_reads(&mut app);
    let read = |app: &mut App| settle_automation_reads(&ctx, app);
    read(&mut app);
    assert!(
        app.ahead
            .inspection(app.board.as_ref().unwrap(), "b2")
            .is_none()
    );
    click(&ctx, &mut app, "Exceptions and IDs");
    click(&ctx, &mut app, "Main");
    click(&ctx, &mut app, "3 · Studio");
    read(&mut app);
    click(&ctx, &mut app, "Studio");
    click(&ctx, &mut app, "3 · Audio");
    read(&mut app);
    click(&ctx, &mut app, "Choose a key");
    click(&ctx, &mut app, "9 · Mic");
    let fields = render(&ctx, &mut app, vec![]);
    for id in ["f3", "b7", "a11"] {
        assert!(fields.iter().any(|(label, _)| label == id), "{fields:?}");
    }
    assert!(
        !fields
            .iter()
            .any(|(label, _)| label == "b5" || label == "a9")
    );
    click(&ctx, &mut app, "Use key permissions");
    click(&ctx, &mut app, "Apply permissions");
    finish_job(&ctx, &mut app);
    assert_eq!(
        received.try_recv().unwrap(),
        (
            "a11".into(),
            json!({"own":{"consult":true,"modify":false,"execute":true}})
        )
    );
    assert_eq!(app.folder().as_deref(), Some("f1"));
    assert_eq!(app.selected(), None);

    let mut fresh = app.board.clone().unwrap();
    fresh.folder["view_revision"] = json!("4");
    fresh.buttons[0].entity["view_revision"] = json!("4");
    app.status["view_revision"] = json!("4");
    app.ahead.follow(&fresh);
    app.ahead.keep_inspection(
        &fresh,
        &inspect(&fresh.buttons[0], "a2", "enter_folder", Some("f2")),
    );
    app.board = Some(fresh);
    read(&mut app);
    let fields = render(&ctx, &mut app, vec![]);
    assert!(
        !fields
            .iter()
            .any(|(label, _)| matches!(label.as_str(), "a11" | "Apply permissions")),
        "a stale folder must not accept writes"
    );
    assert!(app.update_drafts());
    assert!(
        fields.iter().any(|(label, _)| label == "Retry"),
        "a stale read cannot strand the user"
    );
    click(&ctx, &mut app, "Discard");
    assert!(!app.update_drafts());
    assert!(received.try_recv().is_err());
}
