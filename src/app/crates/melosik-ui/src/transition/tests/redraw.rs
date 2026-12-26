//! What each frame draws again, on a screen that keeps its previous frame.

use melosik_core::{Repeat, Shuffle};

use super::*;
use crate::modes_screen::ModesScreen;
use crate::render::{Partial, damage};

/// Left, top, right, bottom.
#[derive(Clone, Copy, Debug)]
struct Zone(i32, i32, i32, i32);

const PAGE: Zone = Zone(0, 0, 720, 720);
const PLAYING_COVER: Zone = Zone(24, 104, 324, 404);
/// The texts right of the cover, down to the length of the track.
const TEXTS: Zone = Zone(348, 104, 696, 532);
const ELAPSED: Zone = Zone(24, 456, 108, 520);
const WAVE: Zone = Zone(112, 444, 608, 532);
/// The plain bar with its knob, which goes past both ends by half its width and its shadow.
const PLAIN_BAR: Zone = Zone(90, 444, 630, 532);
/// The elapsed time, the bar and the length of the track.
const TIMES: Zone = Zone(24, 444, 696, 532);
const CARD_COVER: Zone = Zone(474, 460, 594, 580);
const CARD_TITLE: Zone = Zone(372, 592, 696, 664);

type Area = (i32, i32, i32, i32);

/// The renderer gives a region as bands: one band may run over two zones side by side.
fn within(areas: &[Area], zones: &[Zone]) {
    for &(x, y, width, height) in areas {
        let mut left = x;
        while let Some(zone) = zones
            .iter()
            .find(|z| left >= z.0 && left < z.2 && y >= z.1 && y + height <= z.3)
        {
            left = zone.2;
        }
        assert!(
            left >= x + width,
            "{x},{y} {width}x{height} of {areas:?} in {zones:?}"
        );
    }
}

fn surface(areas: &[Area]) -> i32 {
    areas
        .iter()
        .map(|(_, _, width, height)| width * height)
        .sum()
}

fn touch(areas: &[Area], zone: Zone) -> bool {
    areas.iter().any(|&(x, y, width, height)| {
        x < zone.2 && x + width > zone.0 && y < zone.3 && y + height > zone.1
    })
}

fn covers_page(areas: &[Area]) -> bool {
    surface(areas) == PAGE.2 * PAGE.3
}

/// On the track "one", its bars risen.
fn with_bars() -> Rig {
    let mut rig = Rig::new();
    rig.model.apply(&levels("one"), START + MS(500));
    rig.step(None, START + MS(500));
    rig.step(None, START + MS(1000));
    assert!(rig.ui.get_wave_shown());
    assert_eq!(rig.ui.get_wave_rise(), 1.0);
    rig
}

#[test]
fn a_second_draws_the_elapsed_time_and_the_bar_reached() {
    let mut rig = with_bars();
    let (mut reached, mut idle) = (0, 0);
    for second in 2..12 {
        let before = rig.ui.get_wave_played();
        let areas = damage(|| rig.step(None, START + MS(1000 * second)));
        within(&areas, &[ELAPSED, WAVE]);
        assert!(touch(&areas, ELAPSED), "second {second}");
        let bars: Vec<Area> = areas.iter().copied().filter(|a| a.0 >= WAVE.0).collect();
        if rig.ui.get_wave_played() == before {
            idle += 1;
            assert_eq!(bars, [], "second {second}");
        } else {
            reached += 1;
            // One bar out of 55.
            let width: i32 = bars.iter().map(|a| a.2).sum();
            assert!((1..=18).contains(&width), "second {second}: {areas:?}");
        }
    }
    assert!(reached >= 2 && idle >= 2, "{reached} {idle}");
}

#[test]
fn a_second_of_the_plain_bar_draws_nothing_else() {
    let mut rig = Rig::new();
    for second in 2..6 {
        let areas = damage(|| rig.step(None, START + MS(1000 * second)));
        assert!(touch(&areas, ELAPSED), "second {second}");
        within(&areas, &[ELAPSED, PLAIN_BAR]);
    }
}

fn seek(rig: &mut Rig, elapsed: u64, at: Duration) {
    let now = NowPlaying {
        mode: PlayMode::Play,
        volume: Some(35),
        tracks: 12,
        track: Some(song("one", Some("one"))),
        elapsed: Duration::from_secs(elapsed),
        ..Default::default()
    };
    rig.model.apply(&UiUpdate::NowPlaying(now), at);
    rig.step(None, at);
}

/// What is drawn piece by piece is what a whole frame would draw. The whole frame comes from
/// a second window: one that keeps its previous frame no longer draws a whole one.
#[test]
fn the_bars_drawn_one_by_one_are_those_of_a_whole_frame() {
    let mut rig = with_bars();
    let mut screen = Partial::new(&rig.ui, 720, 720);
    let mut at = START + MS(1000);
    // Forward, then a seek far ahead and one back.
    for elapsed in [3, 4, 90, 4] {
        at += MS(1000);
        seek(&mut rig, elapsed, at);
        assert!(screen.frame(Duration::ZERO).is_some(), "{elapsed} s");
        let mut other = with_bars();
        seek(&mut other, elapsed, at);
        let whole = render_capture(&other.ui, 720, 720).unwrap();
        assert!(screen.pixels == whole.pixels, "{elapsed} s");
    }
}

#[test]
fn a_title_under_the_same_cover_draws_the_texts_and_the_times() {
    let mut rig = with_bars();
    let at = START + MS(2000);
    let areas = damage(|| {
        rig.play(&song("two", Some("one")), at);
        rig.step(None, at);
    });
    assert_eq!(rig.title(), "two");
    assert!(touch(&areas, TEXTS));
    within(&areas, &[TEXTS, TIMES]);
}

#[test]
fn the_same_title_on_the_clock_draws_its_line_of_the_card() {
    let mut rig = Rig::new();
    rig.rest_on(Page::Clock, START + MS(1000));
    let at = START + MS(2000);
    let areas = damage(|| {
        rig.play(&song("two", Some("one")), at);
        rig.step(None, at);
    });
    assert!(!areas.is_empty());
    within(&areas, &[CARD_TITLE]);
    // Nothing of the second that passes is on this page.
    let areas = damage(|| rig.step(None, at + MS(1000)));
    assert_eq!(areas, []);
}

/// The frames of a fade: how many draw the whole page, the others kept within `cover`.
fn fade_frames(rig: &mut Rig, set: Option<CoverPixels>, start: Duration, cover: Zone) -> usize {
    let mut whole = 0;
    let (mut at, mut arrived) = (start, Some(set));
    loop {
        let areas = damage(|| rig.step(arrived.take(), at));
        if covers_page(&areas) {
            whole += 1;
        } else {
            // The last frame only frees the old images.
            assert!(touch(&areas, cover) || rig.ui.get_fade() >= 1.0);
            within(&areas, &[cover]);
        }
        match rig.next(at) {
            Some(next) => at = next,
            None => return whole,
        }
    }
}

#[test]
fn a_step_of_the_fade_draws_the_cover_and_two_the_background() {
    let pages = [(Page::NowPlaying, PLAYING_COVER), (Page::Clock, CARD_COVER)];
    for ((page, zone), mixed) in pages.into_iter().flat_map(|p| [(p, true), (p, false)]) {
        let mut rig = Rig::new();
        if page != Page::NowPlaying {
            rig.rest_on(page, START + MS(1000));
        }
        let at = START + MS(2000);
        rig.play(&song("two", Some("two")), at);
        rig.step(None, at);
        let two = if mixed {
            rig.mixed("two", 55)
        } else {
            pixels("two", 55)
        };
        let whole = fade_frames(&mut rig, Some(two), at + MS(100), zone);
        assert_eq!(rig.ui.get_fade(), 1.0);
        assert_eq!(whole, if mixed { 2 } else { 1 }, "{page:?}");
    }
}

#[test]
fn a_fade_to_no_cover_draws_the_background_twice() {
    for (page, zone) in [(Page::NowPlaying, PLAYING_COVER), (Page::Clock, CARD_COVER)] {
        let mut rig = Rig::new();
        if page != Page::NowPlaying {
            rig.rest_on(page, START + MS(1000));
        }
        let at = START + MS(2000);
        rig.play(&song("bare", None), at);
        assert_eq!(fade_frames(&mut rig, None, at, zone), 2, "{page:?}");
        assert!(rig.ui.get_fade() >= 1.0 && !rig.ui.get_has_backdrop());
    }
}

/// The playback pill, between the two keys of the header.
const PILL: Zone = Zone(180, 0, 540, 88);
const REPEAT_KEY: Zone = Zone(24, 100, 352, 188);
const SHUFFLE_KEY: Zone = Zone(368, 100, 696, 188);

/// `one` at `elapsed` seconds, told to the player state and to the modes as the window does.
fn tell_modes(rig: &mut Rig, modes: &mut ModesScreen, set: (Repeat, Shuffle), elapsed: u64) {
    let at = START + MS(1000 * elapsed);
    let now = NowPlaying {
        mode: PlayMode::Play,
        volume: Some(35),
        tracks: 12,
        index: Some(2),
        track: Some(song("one", Some("one"))),
        elapsed: Duration::from_secs(elapsed),
        repeat: Some(set.0),
        shuffle: Some(set.1),
        ..Default::default()
    };
    let update = UiUpdate::NowPlaying(now);
    modes.apply(&rig.ui, &update);
    rig.model.apply(&update, at);
    rig.step(None, at);
}

fn with_modes() -> (Rig, ModesScreen) {
    let mut rig = Rig::new();
    let mut modes = ModesScreen::new(Lang::En, Rc::new(Unsent));
    let connected = ConnectionState::Connected {
        version: "9.1.2".into(),
    };
    modes.apply(&rig.ui, &UiUpdate::Connection(connected));
    tell_modes(&mut rig, &mut modes, (Repeat::Off, Shuffle::Off), 1);
    assert!(rig.ui.get_pill().shown);
    (rig, modes)
}

/// LMS pushes its whole status while it plays: the pill told again as it was is not drawn.
#[test]
fn a_status_with_the_same_modes_draws_the_times_alone() {
    let (mut rig, mut modes) = with_modes();
    for second in 2..6 {
        let areas = damage(|| {
            tell_modes(&mut rig, &mut modes, (Repeat::Off, Shuffle::Off), second);
        });
        assert!(touch(&areas, ELAPSED), "second {second}");
        within(&areas, &[ELAPSED, PLAIN_BAR]);
    }
}

#[test]
fn a_mode_that_changes_draws_the_pill_alone() {
    let (mut rig, mut modes) = with_modes();
    let steps = [
        (Repeat::One, Shuffle::Off),
        (Repeat::One, Shuffle::Tracks),
        (Repeat::All, Shuffle::Albums),
    ];
    for set in steps {
        let areas = damage(|| tell_modes(&mut rig, &mut modes, set, 1));
        assert!(touch(&areas, PILL), "{set:?}");
        within(&areas, &[PILL]);
    }
}

#[test]
fn a_mode_that_changes_draws_its_own_key_of_the_queue_alone() {
    let (mut rig, mut modes) = with_modes();
    rig.ui.set_queue_data(crate::QueueData {
        state: crate::QueueState::Ready,
        ..Default::default()
    });
    rig.rest_on(Page::Queue, START + MS(1000));
    let steps = [
        ((Repeat::One, Shuffle::Off), REPEAT_KEY),
        ((Repeat::One, Shuffle::Tracks), SHUFFLE_KEY),
        ((Repeat::One, Shuffle::Albums), SHUFFLE_KEY),
        ((Repeat::All, Shuffle::Albums), REPEAT_KEY),
    ];
    for (set, key) in steps {
        let areas = damage(|| tell_modes(&mut rig, &mut modes, set, 1));
        assert!(touch(&areas, key), "{set:?}");
        within(&areas, &[key]);
    }
}
