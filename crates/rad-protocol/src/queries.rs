use super::*;
use rad_authority::{Cursor, QueryError};
pub(super) fn read(
    a: &Authority,
    c: IncomingContext,
    request: &rad_api::Request,
) -> Checked<Value> {
    let rev = views::revision(a, c)?;
    let mut overhead = 1024;
    let mut entry_size = |encoded: Vec<u8>| encoded.len() + 1 + std::mem::take(&mut overhead);
    use rad_api::Request as R;
    match request {
        R::Get { id } => Ok(json!(views::get(a, c, parse_id(id)?, &rev)?)),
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
            Ok(json!(rad_api::EntityPage {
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
                    let v = views::appearance(a, &button, source);
                    let mut items = vec![
                        json!({"name":"states","value":v.states}),
                        json!({"name":"text","value":v.text}),
                        json!({"name":"image","value":v.image}),
                        json!({"name":"text_position","value":v.text_position}),
                        json!({"name":"text_position_automatic","value":v.text_position_automatic}),
                        json!({"name":"text_size","value":v.text_size}),
                        json!({"name":"text_color","value":v.text_color}),
                        json!({"name":"text_band","value":v.text_band}),
                    ];
                    if let Some(icon) = v.native_icon {
                        items.push(json!({"name":"native_icon","value":icon}));
                    }
                    Ok(
                        json!({"visual_type":v.visual_type,"section":"appearance","items":items,"next_cursor":null,"view_revision":rev}),
                    )
                }
                rad_api::Section::Actions => {
                    let page = a
                        .actions(c.connection, c.origin, id, cursor.as_ref(), |e| {
                            entry_size(serde_json::to_vec(&views::visible_action(e, &rev)).unwrap())
                        })
                        .map_err(query_error)?;
                    Ok(json!(rad_api::ActionsSection {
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
