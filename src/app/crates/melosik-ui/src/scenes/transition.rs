//! A change of track part way, and the bars rising from the plain bar.

use slint::{Image, Model as _, ModelRc, VecModel};

use super::{Art, Scene, connected, long_track, model, now, scene, track, waveform};
use crate::text::Lang;
use crate::transition::blend;
use crate::{AppWindow, CoverPixels, CoverSides, Page, art};

/// A frame between two tracks, set over the final state of the model.
#[derive(Clone, Copy)]
pub enum Midway {
    /// The step of the fade, and the cover of the track before; `None` when it had none.
    Fade(f32, Option<Art>),
    /// The step of the rise.
    Rise(f32),
}

impl Midway {
    pub(crate) fn show(self, ui: &AppWindow, sides: CoverSides) {
        match self {
            Midway::Fade(step, before) => {
                let before = before
                    .and_then(|a| {
                        art::derive(&a.render(600), sides.cover, sides.card, sides.viewport)
                    })
                    .map(|set| CoverPixels::from(&set));
                ui.set_had_cover(before.is_some());
                let from = before.as_ref().map(|set| &set.backdrop);
                let to = ui.get_backdrop().to_rgb8();
                let backdrop = blend::between(from, to.as_ref(), step);
                ui.set_has_backdrop(backdrop.is_some());
                ui.set_backdrop(backdrop.unwrap_or_default());
                if let Some(set) = before {
                    ui.set_old_cover(Image::from_rgb8(set.cover));
                    ui.set_old_clock_cover(Image::from_rgb8(set.card));
                }
                ui.set_fade(step);
                let mut bars: Vec<f32> = ui.get_wave_heights().iter().collect();
                bars.reverse();
                ui.set_wave_from(ModelRc::new(VecModel::from(bars)));
                ui.set_wave_was_shown(true);
                ui.set_wave_rise(step);
            }
            Midway::Rise(step) => {
                ui.set_wave_from(ModelRc::default());
                ui.set_wave_was_shown(false);
                ui.set_wave_rise(step);
            }
        }
    }
}

pub(super) fn all() -> Vec<Scene> {
    let of = |name, page, lang, song, art: Option<Art>, midway| Scene {
        midway: Some(midway),
        ..scene(
            name,
            page,
            model(
                lang,
                &[connected(), now(Some(song), 35), waveform::levels()],
                art.is_some(),
            ),
            art,
        )
    };
    let song = || track("Teardrop", "Massive Attack", "Mezzanine");
    let from = |art| Midway::Fade(0.5, Some(art));
    let (en, fr) = (Lang::En, Lang::Fr);
    let (clock, playing) = (Page::Clock, Page::NowPlaying);
    vec![
        of(
            "now-fade",
            playing,
            en,
            song(),
            Some(Art::Dark),
            from(Art::Warm),
        ),
        of(
            "now-fade-fr",
            playing,
            fr,
            song(),
            Some(Art::Light),
            from(Art::Dark),
        ),
        of(
            "now-fade-long",
            playing,
            en,
            long_track(),
            Some(Art::Dark),
            from(Art::Light),
        ),
        of(
            "now-fade-no-cover",
            playing,
            en,
            song(),
            Some(Art::Warm),
            Midway::Fade(0.5, None),
        ),
        of(
            "now-fade-to-no-cover",
            playing,
            en,
            song(),
            None,
            from(Art::Warm),
        ),
        of(
            "clock-fade",
            clock,
            en,
            song(),
            Some(Art::Dark),
            from(Art::Warm),
        ),
        of(
            "clock-fade-fr",
            clock,
            fr,
            song(),
            Some(Art::Light),
            from(Art::Dark),
        ),
        of(
            "clock-fade-long",
            clock,
            en,
            long_track(),
            Some(Art::Dark),
            from(Art::Light),
        ),
        of(
            "clock-fade-no-cover",
            clock,
            en,
            song(),
            Some(Art::Warm),
            Midway::Fade(0.5, None),
        ),
        of(
            "clock-fade-to-no-cover",
            clock,
            en,
            song(),
            None,
            from(Art::Warm),
        ),
        of(
            "now-rise",
            playing,
            en,
            song(),
            Some(Art::Light),
            Midway::Rise(0.3),
        ),
        of(
            "now-rise-fr",
            playing,
            fr,
            song(),
            Some(Art::Dark),
            Midway::Rise(0.7),
        ),
        of(
            "now-rise-long",
            playing,
            en,
            long_track(),
            Some(Art::Dark),
            Midway::Rise(0.5),
        ),
    ]
}
