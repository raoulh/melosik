//! Now Playing with its waveform, at the start, part way and at the end of the track.

use std::time::Duration;

use melosik_core::{NowPlaying, PlayMode, Repeat, Shuffle, Track, UiUpdate, Waveform, WaveformKey};

use super::{Art, Scene, model, scene, track};
use crate::Page;
use crate::text::Lang;

/// A fade in, a verse, a chorus, a silent break, a verse, a part at full scale and a fade out.
#[rustfmt::skip]
const LEVELS: [u8; Waveform::LEVELS] = [
    7, 25, 26, 14, 14, 23, 30, 37, 47, 48, 35, 43, 71, 61, 45, 56,
    61, 64, 74, 84, 30, 48, 34, 46, 66, 60, 57, 56, 55, 54, 142, 142,
    142, 152, 133, 45, 71, 68, 51, 63, 151, 133, 115, 133, 139, 131, 144, 143,
    166, 154, 130, 134, 122, 115, 116, 117, 100, 136, 112, 120, 122, 121, 108, 112,
    122, 165, 133, 140, 159, 137, 81, 79, 75, 74, 69, 97, 87, 93, 106, 94,
    113, 122, 131, 127, 126, 77, 56, 49, 99, 101, 236, 197, 231, 242, 217, 228,
    236, 236, 198, 244, 94, 92, 98, 106, 80, 216, 221, 243, 197, 236, 163, 148,
    138, 160, 165, 138, 160, 167, 132, 145, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 158, 61, 46, 68, 73, 51, 143, 157, 143, 149,
    161, 63, 48, 53, 68, 70, 65, 64, 72, 53, 47, 40, 50, 31, 38, 57,
    41, 32, 39, 51, 29, 56, 56, 30, 31, 35, 170, 167, 173, 192, 160, 49,
    38, 41, 45, 54, 163, 166, 145, 171, 177, 173, 205, 192, 183, 171, 56, 48,
    34, 42, 49, 152, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 125, 100, 98, 178, 174, 143, 162, 154,
    64, 53, 45, 51, 27, 85, 81, 64, 61, 46, 4, 12, 0, 12, 0, 0,
];

/// Levels for the track of the scenes.
pub(crate) fn levels() -> UiUpdate {
    levels_over(super::LENGTH)
}

fn levels_over(duration: Duration) -> UiUpdate {
    UiUpdate::Waveform {
        key: WaveformKey {
            url: super::URL.into(),
            duration,
        },
        levels: Waveform::new(LEVELS),
    }
}

pub(super) fn all() -> Vec<Scene> {
    let of = |name, lang, art, elapsed: u64| {
        let song = track("Teardrop", "Massive Attack", "Mezzanine");
        let playing = UiUpdate::NowPlaying(NowPlaying {
            mode: PlayMode::Play,
            volume: Some(35),
            elapsed: Duration::from_secs(elapsed),
            tracks: 12,
            index: Some(2),
            track: Some(song),
            repeat: Some(Repeat::Off),
            shuffle: Some(Shuffle::Off),
            ..Default::default()
        });
        let model = model(lang, &[playing, levels()], true);
        scene(name, Page::NowPlaying, model, Some(art))
    };
    // Its times are the widest the bar has at its sides.
    let mix = || {
        const LENGTH: Duration = Duration::from_secs(12 * 3600 + 34 * 60 + 56);
        let song = Track {
            duration: Some(LENGTH),
            ..track("Teardrop", "Massive Attack", "Mezzanine")
        };
        let playing = UiUpdate::NowPlaying(NowPlaying {
            mode: PlayMode::Play,
            volume: Some(35),
            elapsed: Duration::from_secs(10 * 3600 + 2 * 60 + 48),
            tracks: 1,
            index: Some(0),
            track: Some(song),
            ..Default::default()
        });
        let model = model(Lang::En, &[playing, levels_over(LENGTH)], true);
        scene(
            "now-waveform-hours",
            Page::NowPlaying,
            model,
            Some(Art::Dark),
        )
    };
    vec![
        mix(),
        of("now-waveform-light", Lang::En, Art::Light, 80),
        of("now-waveform-light-start", Lang::En, Art::Light, 0),
        of("now-waveform-light-end", Lang::En, Art::Light, 245),
        of("now-waveform-light-fr", Lang::Fr, Art::Light, 80),
        of("now-waveform-dark", Lang::En, Art::Dark, 80),
        of("now-waveform-dark-start", Lang::En, Art::Dark, 0),
        of("now-waveform-dark-end", Lang::En, Art::Dark, 245),
        of("now-waveform-dark-fr", Lang::Fr, Art::Dark, 80),
    ]
}
