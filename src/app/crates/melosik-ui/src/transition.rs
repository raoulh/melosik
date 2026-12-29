//! The soft change of track on Now Playing and the Clock: the new cover fades in over the old
//! one, the background goes through one half-way image, the bars of the waveform rise from the
//! plain progress bar.
//!
//! Stepped by the caller's timer and not by Slint's `animate`, which redraws at every refresh
//! of the screen: here the theme bounds the number of frames, and a late one skips steps.

use std::time::Duration;

use melosik_core::{CoverRef, Track};
use slint::{ComponentHandle, Image, ModelRc, Rgb8Pixel, SharedPixelBuffer};

use crate::waveform::{Bars, Played, Span};
use crate::{AppWindow, CoverPixels, Model, Page, Theme, set_cover_pixels};

pub(crate) mod blend;

use blend::Mixed;
pub use blend::{Blend, half_to_page};

/// How long the old cover, and the title that goes with it, stay for a cover that does not come.
pub const COVER_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub time: Duration,
    pub steps: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub fade: Pace,
    pub rise: Pace,
}

impl Motion {
    pub fn of(ui: &AppWindow) -> Self {
        let theme = ui.global::<Theme>();
        let pace = |ms: i64, steps: i32| Pace {
            time: Duration::from_millis(ms.max(0).unsigned_abs()),
            steps: steps.max(1).unsigned_abs(),
        };
        Self {
            fade: pace(theme.get_fade_time(), theme.get_fade_steps()),
            rise: pace(theme.get_wave_rise_time(), theme.get_wave_rise_steps()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Run {
    start: Duration,
    pace: Pace,
}

impl Run {
    /// From 1: the first frame already shows a change.
    fn step(&self, at: Duration) -> u32 {
        let steps = self.pace.steps;
        let passed = (at.saturating_sub(self.start).as_nanos() * u128::from(steps))
            .checked_div(self.pace.time.as_nanos())
            .unwrap_or(u128::from(steps));
        u32::try_from(passed + 1).map_or(steps, |step| step.min(steps))
    }

    fn progress(&self, at: Duration) -> f32 {
        self.step(at) as f32 / self.pace.steps as f32
    }

    /// When the next step is due; `None` once the last one is reached.
    fn next(&self, at: Duration) -> Option<Duration> {
        let step = self.step(at);
        let due =
            (self.pace.time.as_nanos() * u128::from(step)).div_ceil(u128::from(self.pace.steps));
        (step < self.pace.steps)
            .then(|| self.start + Duration::from_nanos(u64::try_from(due).unwrap_or(u64::MAX)))
    }
}

/// What of the change of track can be seen: the rest takes its final state at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Seen {
    cover: bool,
    bar: bool,
}

impl Seen {
    /// The one place that tells that a page slides or has changed: a slide redraws the whole
    /// window at each frame, a fade on top of it would cost frames to both.
    fn of(ui: &AppWindow, model: &mut Model) -> Self {
        let page = ui.get_page();
        let last = model.transition.page.replace(page);
        let moved = last.is_some_and(|last| last != page) || ui.get_sliding();
        // A menu that closes still shows over the page until its shade is gone.
        let covered = ui.get_menu_open() || ui.get_menu_shade() > 0.0 || ui.get_editor().open;
        if moved || covered || ui.get_powering() || model.covered() || model.ringing() {
            return Self::default();
        }
        Self {
            cover: matches!(page, Page::Clock | Page::NowPlaying),
            bar: page == Page::NowPlaying,
        }
    }
}

/// What the progress bar of Now Playing draws.
#[derive(Clone, Debug, Default)]
pub struct WaveView {
    pub shown: bool,
    pub heights: ModelRc<f32>,
    /// Before the change; the plain bar when not `was_shown`.
    pub was_shown: bool,
    pub from: ModelRc<f32>,
    pub rise: f32,
    pub played: i32,
}

/// Where the screens stand between two tracks. Without a [`Motion`], every change is immediate.
#[derive(Clone, Debug, Default)]
pub struct Transition {
    motion: Option<Motion>,
    /// At the last look: a fade or a rise ends with the page it began on.
    page: Option<Page>,
    /// Of the set on the window; `None` also for one that came without its key.
    cover: Option<CoverRef>,
    pub(crate) has_cover: bool,
    /// Until when the cover of the current track is waited for.
    awaited: Option<Duration>,
    /// The track whose texts stay with its cover, and until when.
    held: Option<(Track, Duration)>,
    /// How far the bars that stay with that cover were played.
    held_played: Option<Played>,
    fade: Option<Run>,
    /// The backgrounds of that fade; `None` when they change in one frame.
    backdrops: Option<Mixed>,
    bars: Option<Bars>,
    bars_before: Option<Bars>,
    rise: Option<Run>,
}

impl Transition {
    pub(crate) fn set_motion(&mut self, motion: Motion) {
        self.motion = Some(motion);
    }

    /// The current track goes from `old`, played up to `played`, to `new`.
    pub(crate) fn change(
        &mut self,
        old: Option<&Track>,
        played: Played,
        new: Option<&Track>,
        at: Duration,
    ) {
        if self.motion.is_none() {
            return;
        }
        let face = |t: &Track| (t.id, t.title.clone(), t.artist.clone(), t.album.clone());
        if old.map(face) == new.map(face) && cover_of(old) == cover_of(new) {
            return;
        }
        self.fade = None;
        let Some(new) = new else {
            self.release();
            return;
        };
        if new.cover == self.cover && new.cover.is_some() == self.has_cover {
            self.release();
            return;
        }
        // A radio changes its title under one cover: it is waited for once.
        if new.cover.is_none() || old.is_some_and(|old| old.cover == new.cover) {
            return;
        }
        let until = at + COVER_WAIT;
        self.awaited = Some(until);
        self.held_played.get_or_insert(played);
        // Not restarted by each of a run of skips, which would freeze the title.
        if self.held.as_ref().is_none_or(|(_, end)| *end <= at) {
            self.held = old.map(|old| (old.clone(), until));
        }
    }

    fn release(&mut self) {
        self.awaited = None;
        self.held = None;
        self.held_played = None;
    }

    /// The track whose title goes with the cover on the window.
    pub(crate) fn texts<'a>(&'a self, current: &'a Track, at: Duration) -> &'a Track {
        match &self.held {
            Some((track, until)) if at < *until => track,
            _ => current,
        }
    }

    /// The covers to put on the window now, `Some(None)` for the missing state.
    fn due(
        &mut self,
        current: Option<&CoverRef>,
        arrived: Option<Option<CoverPixels>>,
        at: Duration,
    ) -> Option<Option<CoverPixels>> {
        match arrived {
            Some(Some(covers)) if covers.of.is_none() || covers.of.as_ref() == current => {
                return Some(Some(covers));
            }
            // While a cover is waited for, this may be about the one before it.
            Some(None) if self.awaited.is_none() => {
                // About a track without a cover that came and went in the same turn: the set on
                // the window, already the right one, is on its way again.
                if self.motion.is_some() && self.shows(current) {
                    self.awaited = Some(at + COVER_WAIT);
                    return None;
                }
                return self.has_cover.then_some(None);
            }
            _ => {}
        }
        let given_up = self.awaited.is_some_and(|until| until <= at);
        if self.motion.is_some() && (given_up || current.is_none()) {
            self.release();
            return self.has_cover.then_some(None);
        }
        None
    }

    fn shows(&self, current: Option<&CoverRef>) -> bool {
        self.has_cover && current.is_some() && current == self.cover.as_ref()
    }

    /// `covers` goes on the window: whether it fades in over the one there.
    fn swap(&mut self, covers: Option<&CoverPixels>, same: bool, seen: Seen, at: Duration) -> bool {
        self.release();
        let of = covers.and_then(|c| c.of.clone());
        // The set on the window at new sizes: a fade in progress goes on.
        let resized = covers.is_some() && of.is_some() && of == self.cover;
        self.cover = of;
        self.has_cover = covers.is_some();
        if resized {
            return false;
        }
        self.fade = None;
        if same || !seen.cover {
            return false;
        }
        self.fade = self.motion.map(|m| Run {
            start: at,
            pace: m.fade,
        });
        self.fade.is_some()
    }

    /// Ends what is not seen any more, or is over.
    fn settle(&mut self, seen: Seen, at: Duration) {
        let over = |run: Option<Run>| run.is_some_and(|run| run.next(at).is_none());
        if !seen.cover || over(self.fade) {
            self.fade = None;
        }
        if !seen.bar || over(self.rise) {
            self.rise = None;
        }
    }

    fn follow_bars(
        &mut self,
        current: Option<&CoverRef>,
        bars: Option<Bars>,
        seen: Seen,
        at: Duration,
    ) {
        // They change with the cover, not before it.
        if self.awaited.is_some() && !self.shows(current) {
            return;
        }
        if bars.as_ref().map(|b| &b.key) == self.bars.as_ref().map(|b| &b.key) {
            self.bars = bars;
            return;
        }
        self.bars_before = std::mem::replace(&mut self.bars, bars);
        self.rise = self.motion.filter(|_| seen.bar).map(|m| Run {
            start: at,
            // One pace, so that both share their frames.
            pace: match &self.fade {
                Some(fade) if fade.start == at => fade.pace,
                _ => m.rise,
            },
        });
    }

    /// How far the new cover is over the old one, 1 when it is alone.
    fn fade(&self, at: Duration) -> f32 {
        self.fade.map_or(1.0, |run| run.progress(at))
    }

    /// `bars` are those of the current track.
    pub(crate) fn wave(
        &self,
        bars: Option<&Bars>,
        played: Played,
        span: Span,
        at: Duration,
    ) -> WaveView {
        let bars = if self.motion.is_some() {
            self.bars.as_ref()
        } else {
            bars
        };
        let mut view = WaveView {
            shown: bars.is_some(),
            heights: bars.map(|b| b.heights(span)).unwrap_or_default(),
            rise: 1.0,
            played: self.held_played.unwrap_or(played).bars(span),
            ..Default::default()
        };
        let progress = self.rise.map_or(1.0, |run| run.progress(at));
        if progress < 1.0 {
            // Fast at first, as the page slide.
            view.rise = 1.0 - (1.0 - progress).powi(2);
            view.was_shown = self.bars_before.is_some();
            view.from = self
                .bars_before
                .as_ref()
                .map(|b| b.heights(span))
                .unwrap_or_default();
        }
        view
    }

    /// When a step is due or a wait ends.
    pub(crate) fn next(&self, at: Duration) -> Option<Duration> {
        let step = |run: &Option<Run>| run.and_then(|run| run.next(at));
        let held = self.held.as_ref().map(|(_, until)| *until);
        [
            step(&self.fade),
            step(&self.rise),
            self.awaited,
            held.filter(|until| *until > at),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

fn cover_of(track: Option<&Track>) -> Option<&CoverRef> {
    track.and_then(|t| t.cover.as_ref())
}

/// Moves the change of track on to `at`: before [`crate::present`], after the updates. `arrived`
/// is what the art thread sent, if anything.
pub fn follow(
    ui: &AppWindow,
    model: &mut Model,
    arrived: Option<Option<CoverPixels>>,
    at: Duration,
) {
    let seen = Seen::of(ui, model);
    let current = model.track().and_then(|t| t.cover.clone());
    let bars = model.current_bars().cloned();
    let playing = model.track().is_some();
    let transition = &mut model.transition;
    transition.settle(seen, at);
    end_backdrops(ui, transition);
    if let Some(covers) = transition.due(current.as_ref(), arrived, at) {
        let same = covers.as_ref().is_some_and(|c| same_cover(ui, c));
        let had_cover = transition.has_cover;
        let seen = Seen {
            cover: seen.cover && playing,
            ..seen
        };
        if transition.swap(covers.as_ref(), same, seen, at) {
            ui.set_old_cover(ui.get_cover());
            ui.set_old_clock_cover(ui.get_clock_cover());
            ui.set_had_cover(had_cover);
            let shown = ui.get_backdrop();
            transition.backdrops = match &covers {
                Some(covers) => Mixed::new(covers, &shown),
                None => Mixed::to_page(&shown),
            };
        } else if !same {
            transition.backdrops = None;
        }
        if !same {
            set_cover_pixels(ui, covers.as_ref());
        }
    }
    transition.follow_bars(current.as_ref(), bars, seen, at);
}

/// The page has changed: before its first frame, and without waiting for the next [`follow`].
pub(crate) fn leave(ui: &AppWindow, model: &mut Model, at: Duration) {
    let seen = Seen::of(ui, model);
    model.transition.settle(seen, at);
    end_backdrops(ui, &mut model.transition);
    show(ui, model, at);
}

/// Once the fade is over, or cut short: the final background, and the mixed one freed.
fn end_backdrops(ui: &AppWindow, transition: &mut Transition) {
    if transition.fade.is_none()
        && let Some(backdrops) = transition.backdrops.take()
    {
        set_background(ui, backdrops.at(1.0));
    }
}

fn set_background(ui: &AppWindow, shown: Option<Image>) {
    ui.set_has_backdrop(shown.is_some());
    ui.set_backdrop(shown.unwrap_or_default());
}

/// LMS gives each track of an album its own cover id: only the pixels tell it is one cover.
fn same_cover(ui: &AppWindow, new: &CoverPixels) -> bool {
    // The background follows the window, whose size can change alone.
    let sizes = same_size(&ui.get_backdrop(), &new.backdrop)
        && same_size(&ui.get_clock_cover(), &new.card)
        && same_size(&ui.get_menu_cover(), &new.tile)
        && same_size(&ui.get_cover(), &new.cover);
    sizes
        && ui
            .get_cover()
            .to_rgb8()
            .is_some_and(|shown| shown.as_bytes() == new.cover.as_bytes())
}

fn same_size(shown: &Image, new: &SharedPixelBuffer<Rgb8Pixel>) -> bool {
    let size = shown.size();
    (size.width, size.height) == (new.width(), new.height())
}

pub(crate) fn show(ui: &AppWindow, model: &Model, at: Duration) {
    let fade = model.transition.fade(at);
    ui.set_fade(fade);
    if fade >= 1.0 {
        ui.set_old_cover(Image::default());
        ui.set_old_clock_cover(Image::default());
        ui.set_had_cover(false);
    }
    if let Some(backdrops) = &model.transition.backdrops {
        set_background(ui, backdrops.at(fade));
    }
    let wave = model.wave_view(Span::of(ui.get_wave_pitches()), at);
    ui.set_wave_shown(wave.shown);
    ui.set_wave_heights(wave.heights);
    ui.set_wave_was_shown(wave.was_shown);
    ui.set_wave_from(wave.from);
    ui.set_wave_rise(wave.rise);
    ui.set_wave_played(wave.played);
}

#[cfg(test)]
mod tests;
