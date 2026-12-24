//! The full screen preview of a night theme, opened from the "Night theme" list.

use melosik_core::NightTheme;

use super::{Model, theme_label};
use crate::NightPreviewData;
use crate::text::Label;

/// The order of the list, which a swipe and the knob follow without wrapping.
const THEMES: [NightTheme; 3] = [NightTheme::Amber, NightTheme::White, NightTheme::Red];

impl Model {
    pub fn preview_open(&mut self, theme: NightTheme) {
        self.preview = Some(theme);
    }

    pub fn preview_close(&mut self) {
        self.preview = None;
    }

    /// Moves by `steps` themes, stopping at both ends; false when no preview is open. A turn
    /// past an end still counts: the view must know the preview is in use.
    pub fn preview_step(&mut self, steps: i32) -> bool {
        let Some(theme) = self.preview else {
            return false;
        };
        let at = THEMES.iter().position(|t| *t == theme).unwrap_or(0);
        let last = THEMES.len() - 1;
        let by = usize::try_from(steps.unsigned_abs()).unwrap_or(last);
        let to = if steps < 0 {
            at.saturating_sub(by)
        } else {
            at.saturating_add(by).min(last)
        };
        self.preview = Some(THEMES[to]);
        self.preview_turns = self.preview_turns.wrapping_add(1);
        true
    }

    /// None while no preview is open.
    pub fn preview_view(&self) -> Option<NightPreviewData> {
        let theme = self.preview?;
        Some(NightPreviewData {
            theme: theme.into(),
            turns: self.preview_turns,
            name: self.lang.label(theme_label(theme)).into(),
            use_label: self.lang.label(Label::UseTheme).into(),
        })
    }
}
