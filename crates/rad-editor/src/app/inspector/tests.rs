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
            egui::vec2(372., 616.),
        )),
        events,
        ..Default::default()
    };
    ctx.run_ui(input, |ui| {
        app.inspector(ui, &look);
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
fn unapplied_permissions_survive_other_edits_but_do_not_use_key_save() {
    let mut app = brightness_key();
    app.control.select(Some("b2".into()));
    app.selected_slot = Some(1);
    let ctx = egui::Context::default();
    click(&ctx, &mut app, "Advanced");
    render(&ctx, &mut app, vec![]);
    assert!(
        !app.unsaved(),
        "opening Advanced created a permissions edit"
    );
    click(&ctx, &mut app, "Execute");
    assert!(
        app.update_drafts(),
        "a permission draft must block updates and backups"
    );
    let fields = render(&ctx, &mut app, vec![]);
    assert!(
        !fields.iter().any(|(label, _)| label == "Save"),
        "key save cannot publish permissions"
    );
    assert!(!app.can_leave_key(), "a permission draft would be lost");
    click(&ctx, &mut app, "Keep editing");

    let mut view = app.inspection.clone().unwrap();
    view.button["fields"]["name"] = json!("Other edit");
    app.adopt_inspection(view.clone());
    assert_eq!(app.draft.permissions["own"]["execute"], true);
    assert!(app.unsaved());
    view.button["fields"]["permissions"] = app.draft.permissions.clone();
    app.adopt_inspection(view.clone());
    assert!(
        !app.unsaved(),
        "publication must clear the permission draft"
    );

    app.draft.action_permissions[0] = json!({"inherit":true});
    assert!(
        app.unsaved(),
        "action permissions also need an explicit application"
    );
    view.actions.insert(
        0,
        json!({"id":"a4","fields":{"type":"wait","parameters":{"milliseconds":200}}}),
    );
    app.adopt_inspection(view);
    assert_eq!(app.draft.action_permissions[1], json!({"inherit":true}));
    assert!(app.draft.action_permissions[0].is_null());
    assert!(app.unsaved());
    click(&ctx, &mut app, "Discard");
    assert!(!app.unsaved());
}
