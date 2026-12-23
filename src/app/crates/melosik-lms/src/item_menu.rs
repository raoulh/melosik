//! The menu of an item, asked from LMS and decoded: docs/software/lms.md, "Menu of an item".

use melosik_core::{ItemEntry, ItemMenu, KnownAction, MENU_PAGE, MenuCommand, MenuOf};
use serde_json::{Map, Value};

use crate::json::{field_str, field_u32};
use crate::slimbrowse::{ModelError, menu_args, resolve};

/// Without it, the menu of a favourite or a radio has no play or add entry, and a row that LMS
/// marks `touchToPlay` is played instead of answering its menu.
const CONTEXT_MENU: &str = "xmlBrowseInterimCM:1";

/// None when the row's command needs an input.
pub(crate) fn item_menu_args(of: &MenuOf) -> Option<Vec<String>> {
    let mut args = match of {
        MenuOf::Row(command) => {
            let command = MenuCommand {
                paged: true,
                ..command.clone()
            };
            menu_args(&command, 0, MENU_PAGE, None)?
        }
        MenuOf::Queued { track, index } => vec![
            "trackinfo".into(),
            "items".into(),
            "0".into(),
            MENU_PAGE.to_string(),
            "menu:1".into(),
            format!("track_id:{track}"),
            "context:playlist".into(),
            format!("playlist_index:{index}"),
        ],
    };
    args.push(CONTEXT_MENU.into());
    Some(args)
}

const MAX_REFUSAL: usize = 200;

/// LMS answers a source it could not reach with this text, no entry and no error.
pub(crate) fn refused(result: &Value) -> Result<(), ModelError> {
    match field_str(result, "networkerror") {
        Some(why) => Err(ModelError::Refused(why.chars().take(MAX_REFUSAL).collect())),
        None => Ok(()),
    }
}

/// Decodes a menu, asked for the track at `queued` of the queue or for a row. An entry the
/// client cannot run is left out: what is shown is a key that works.
pub fn item_menu_from_slimbrowse(
    result: &Value,
    queued: Option<u32>,
) -> Result<ItemMenu, ModelError> {
    let obj = result.as_object().ok_or(ModelError::NotAnObject)?;
    refused(result)?;
    let empty = Vec::new();
    let items = match obj.get("item_loop") {
        None => &empty,
        Some(Value::Array(a)) => a,
        Some(_) => return Err(ModelError::BadField("item_loop")),
    };
    let base = obj
        .get("base")
        .and_then(|b| b.get("actions"))
        .and_then(Value::as_object);
    let mut menu = ItemMenu {
        title: obj
            .get("window")
            .and_then(|w| field_str(w, "text"))
            .or_else(|| field_str(result, "title")),
        ..ItemMenu::default()
    };
    let total = field_u32(result, "count").unwrap_or(0);
    if total.max(items.len() as u32) > MENU_PAGE {
        tracing::debug!(total, kept = MENU_PAGE, "menu cut");
    }
    for (index, item) in items.iter().take(MENU_PAGE as usize).enumerate() {
        let entry = match entry_from(item, base) {
            Ok(entry) => entry,
            Err(why) => {
                tracing::debug!(index, why, "menu entry left out");
                continue;
            }
        };
        let action = match queued {
            Some(at) => queued_action(&entry.command, at),
            None => known_action(&entry.command),
        };
        match action {
            Some(action) if menu.known(action).is_none() => {
                menu.known.push((action, entry.command));
            }
            _ => menu.entries.push(entry),
        }
    }
    Ok(menu)
}

fn entry_from(item: &Value, base: Option<&Map<String, Value>>) -> Result<ItemEntry, &'static str> {
    let item = item.as_object().ok_or("not an object")?;
    let text = item
        .get("text")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .ok_or("no text")?;
    if item.contains_key("input") {
        return Err("needs an input");
    }
    if item.contains_key("showBigArtwork") {
        return Err("shows the artwork");
    }
    let command = resolve(item, base, "go")
        .or_else(|| resolve(item, base, "do"))
        .ok_or("no command")?;
    if command.needs_input() {
        return Err("needs an input");
    }
    Ok(ItemEntry {
        text: text.to_owned(),
        command: runnable(command)?,
    })
}

/// The command with `paged` telling whether it opens a list. In a menu `go` acts more often
/// than it opens, and page numbers would be taken for arguments by a command that acts.
fn runnable(mut command: MenuCommand) -> Result<MenuCommand, &'static str> {
    let cmd: Vec<&str> = command.cmd.iter().map(String::as_str).collect();
    command.paged = match cmd[..] {
        [] => return Err("empty command"),
        // Sent back to where it came from: it acts and has no list of its own.
        [.., "items"] => !matches!(
            command.next_window.as_deref(),
            Some("parent" | "grandparent")
        ),
        // LMS answers these with a list of "Cancel" and the deletion itself.
        ["jivefavorites" | "jiveplaylists", "delete"] => true,
        // Also a confirmation list, but adding loses nothing: the command it holds is sent at
        // once, with the same parameters.
        ["jivefavorites", "add"] => {
            command.cmd[0] = "favorites".into();
            command.params.retain(|(k, _)| k != "isContextMenu");
            false
        }
        _ => false,
    };
    Ok(command)
}

/// The keys of a queued track act on its index and nothing else: a plugin entry that loads
/// something is not the `Play` of this track.
fn queued_action(command: &MenuCommand, at: u32) -> Option<KnownAction> {
    let cmd: Vec<&str> = command.cmd.iter().map(String::as_str).collect();
    let (action, index) = match cmd[..] {
        ["playlist", "jump", index] => (KnownAction::Play, index),
        ["playlist", "move", index, _] => (KnownAction::PlayNext, index),
        ["playlist", "delete", index] => (KnownAction::Remove, index),
        _ => return None,
    };
    (index.parse() == Ok(at)).then_some(action)
}

/// Tells an action by its command alone: its text is in the server's language.
fn known_action(command: &MenuCommand) -> Option<KnownAction> {
    let cmd: Vec<&str> = command.cmd.iter().map(String::as_str).collect();
    let verb = match cmd[..] {
        ["playlist", "jump", _] => return Some(KnownAction::Play),
        ["playlist", "move", _, _] => return Some(KnownAction::PlayNext),
        ["playlist", "delete", _] => return Some(KnownAction::Remove),
        ["playlistcontrol"] => command.params.iter().find(|(k, _)| k == "cmd")?.1.as_str(),
        // The favourites and the plugins: `<query> playlist play|insert|add`.
        [_, .., "playlist", verb] => verb,
        _ => return None,
    };
    match verb {
        "load" | "play" => Some(KnownAction::Play),
        "insert" => Some(KnownAction::PlayNext),
        "add" => Some(KnownAction::AddToEnd),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
