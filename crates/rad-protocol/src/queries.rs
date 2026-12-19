use super::*;
use rad_api::{AppearanceField, ResponseData};
use rad_authority::{Cursor, QueryError};
pub(super) fn read(
    a: &Authority,
    c: IncomingContext,
    request: &rad_api::Request,
) -> Checked<ResponseData> {
    let rev = views::revision(a, c)?;
    let mut overhead = 1024;
    let mut entry_size = |encoded: Vec<u8>| encoded.len() + 1 + std::mem::take(&mut overhead);
    use rad_api::Request as R;
    match request {
        R::Get { id } => views::get(a, c, parse_id(id)?, &rev).map(ResponseData::Entity),
        R::List {
            cursor: cursor_value,
            limit,
        } => {
            if *limit != 32 {
                return Err("invalid_request");
            };
            let cursor = cursor(cursor_value.as_deref())?;
            let page = a
                .list(c.connection, c.origin, cursor.as_ref(), |e| {
                    entry_size(serde_json::to_vec(&views::entity(e, &rev)).unwrap())
                })
                .map_err(query_error)?;
            Ok(ResponseData::EntityPage(rad_api::EntityPage {
                items: page
                    .entries
                    .iter()
                    .map(|e| views::entity(e, &rev))
                    .collect(),
                next_cursor: page.next.as_ref().map(encode_cursor),
                view_revision: rev,
            }))
        }
        R::GetSection {
            id,
            section,
            cursor: cursor_value,
        } => {
            let id = parse_id(id)?;
            let cursor = cursor(cursor_value.as_deref())?;
            match section {
                rad_api::Section::Appearance => {
                    if cursor.is_some() {
                        return Err("cursor_expired");
                    };
                    let (button, source) = views::read_button(a, c, id)?;
                    let view = views::appearance(a, &button, source);
                    let mut items = vec![
                        AppearanceField::States(view.states),
                        AppearanceField::Text(view.text),
                        AppearanceField::Image(view.image),
                        AppearanceField::TextPosition(view.text_position),
                        AppearanceField::TextPositionAutomatic(view.text_position_automatic),
                        AppearanceField::TextSize(view.text_size),
                        AppearanceField::TextColor(view.text_color),
                        AppearanceField::TextBand(view.text_band),
                    ];
                    if let Some(icon) = view.native_icon {
                        items.push(AppearanceField::NativeIcon(icon));
                    }
                    Ok(ResponseData::Appearance(rad_api::AppearanceSection {
                        section: rad_api::AppearanceSectionName::Appearance,
                        items,
                        next_cursor: None,
                        view_revision: rev,
                        visual_type: view.visual_type,
                    }))
                }
                rad_api::Section::Actions => {
                    let page = a
                        .actions(c.connection, c.origin, id, cursor.as_ref(), |e| {
                            entry_size(serde_json::to_vec(&views::visible_action(e, &rev)).unwrap())
                        })
                        .map_err(query_error)?;
                    Ok(ResponseData::Actions(rad_api::ActionsSection {
                        section: rad_api::ActionsSectionName::Actions,
                        items: page
                            .entries
                            .iter()
                            .map(|e| views::visible_action(e, &rev))
                            .collect(),
                        next_cursor: page.next.as_ref().map(encode_cursor),
                        view_revision: rev,
                    }))
                }
            }
        }
        _ => Err("invalid_request"),
    }
}
fn query_error(e: QueryError) -> &'static str {
    match e {
        QueryError::NotFound => "not_found",
        QueryError::CursorExpired => "cursor_expired",
        QueryError::Capacity => "resource_exhausted",
    }
}
fn encode_cursor(c: &Cursor) -> String {
    c.to_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
fn cursor(value: Option<&str>) -> Checked<Option<Cursor>> {
    match value {
        None => Ok(None),
        Some(s)
            if s.len() == 102
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) =>
        {
            let bytes = (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
                .collect::<Vec<_>>();
            Cursor::from_bytes(&bytes).map(Some).map_err(query_error)
        }
        _ => Err("invalid_request"),
    }
}
