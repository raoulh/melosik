//! Names of the window keys, as the config writes them.

use slint::platform::Key;

/// Canonical name and accepted aliases of the keys that do not print a character.
fn named() -> [(char, &'static str, &'static str); 11] {
    [
        (Key::UpArrow.into(), "Up", "UpArrow"),
        (Key::DownArrow.into(), "Down", "DownArrow"),
        (Key::LeftArrow.into(), "Left", "LeftArrow"),
        (Key::RightArrow.into(), "Right", "RightArrow"),
        (Key::Return.into(), "Return", "Enter"),
        (Key::Space.into(), "Space", "Space"),
        (Key::Escape.into(), "Escape", "Esc"),
        (Key::Tab.into(), "Tab", "Tab"),
        (Key::Backspace.into(), "Backspace", "Backspace"),
        (Key::PageUp.into(), "PageUp", "PageUp"),
        (Key::PageDown.into(), "PageDown", "PageDown"),
    ]
}

/// The name a config key resolves to, or `None` when no window key would ever match it.
pub fn canonical(name: &str) -> Option<String> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return printable(c).then(|| name.to_owned());
    }
    named()
        .into_iter()
        .find(|(_, n, alias)| n.eq_ignore_ascii_case(name) || alias.eq_ignore_ascii_case(name))
        .map(|(_, n, _)| n.to_owned())
}

/// The name of the key behind a window key event text, `None` for a composed text.
pub fn from_text(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    match named().into_iter().find(|(k, ..)| *k == c) {
        Some((_, name, _)) => Some(name.to_owned()),
        None => printable(c).then(|| c.to_string()),
    }
}

/// Modifiers and function keys use control or private-use characters: never a config key.
fn printable(c: char) -> bool {
    !c.is_control() && !c.is_whitespace() && !('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// One knob step per wheel event: the pixel delta depends on the platform.
pub fn wheel_steps(delta_y: f32) -> i32 {
    if delta_y > 0.0 {
        1
    } else if delta_y < 0.0 {
        -1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_names_resolve_to_one_spelling() {
        assert_eq!(canonical("Up").as_deref(), Some("Up"));
        assert_eq!(canonical("uparrow").as_deref(), Some("Up"));
        assert_eq!(canonical("Enter").as_deref(), Some("Return"));
        assert_eq!(canonical("S").as_deref(), Some("S"));
        assert_eq!(canonical("é").as_deref(), Some("é"));
        assert_eq!(canonical("F13"), None);
        assert_eq!(canonical(""), None);
        assert_eq!(canonical(" "), None);
    }

    #[test]
    fn window_texts_give_the_same_names() {
        let text = |k: Key| char::from(k).to_string();
        assert_eq!(from_text(&text(Key::UpArrow)).as_deref(), Some("Up"));
        assert_eq!(from_text(&text(Key::Return)).as_deref(), Some("Return"));
        assert_eq!(from_text(&text(Key::Space)).as_deref(), Some("Space"));
        assert_eq!(from_text("s").as_deref(), Some("s"));
        assert_eq!(from_text(&text(Key::Shift)), None);
        assert_eq!(from_text(&text(Key::F1)), None);
        assert_eq!(from_text("ab"), None);
        assert_eq!(from_text(""), None);
    }

    #[test]
    fn the_wheel_gives_one_step_per_event() {
        assert_eq!(wheel_steps(120.0), 1);
        assert_eq!(wheel_steps(-0.5), -1);
        assert_eq!(wheel_steps(0.0), 0);
    }
}
