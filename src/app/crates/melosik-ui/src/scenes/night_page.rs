//! The Night page in each of its modes, by day and by night, and its time sheet.

use melosik_core::{Language, NightMode, NightNow, NightSource, NightView, SettingsView, UiUpdate};

use super::{Art, Scene, model, scene, settings::posted};
use crate::text::Lang;
use crate::{NightPageData, Page};

fn page(
    name: &'static str,
    language: Language,
    mode: NightMode,
    room_offered: bool,
    night: bool,
) -> Scene {
    let view = posted(language);
    let said_by = match mode {
        NightMode::Hours => NightSource::Hours,
        NightMode::Room => NightSource::Room,
        NightMode::Always | NightMode::Never => NightSource::Mode,
    };
    let updates = [
        UiUpdate::Settings(SettingsView {
            night: NightView {
                mode,
                room_offered,
                ..view.night
            },
            ..view
        }),
        UiUpdate::Night(NightNow { night, said_by }),
    ];
    let mut model = model(Lang::En, &updates, true);
    model.night_open();
    scene(name, Page::Night, model, Some(Art::Warm))
}

fn sheet(name: &'static str, language: Language, end: bool) -> Scene {
    let mut scene = page(name, language, NightMode::Hours, true, false);
    scene.model.night_sheet_open(end);
    scene
}

fn long(scene: Scene) -> Scene {
    Scene {
        night_page_text: Some(NightPageData {
            title: "Night display".into(),
            status: "The night is on for now".into(),
            detail: "The screen goes on with the day theme".into(),
            hours: "Between the set hours".into(),
            room: "When the whole room is dark".into(),
            always: "At any hour".into(),
            never: "Never at all".into(),
            theme: "Night display theme".into(),
            theme_sub: "Softly dimmed white".into(),
            tip: "Night shows after 10 minutes without a touch.".into(),
            sheet_title: "The night comes to its end at".into(),
            done: "Finished".into(),
            ..scene.model.night_page_view()
        }),
        ..scene
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Language::{English, French};
    use NightMode::{Always, Hours, Never, Room};
    vec![
        page("night-page", English, Hours, true, false),
        page("night-page-fr", French, Hours, true, false),
        page("night-page-night", English, Hours, true, true),
        page("night-page-night-fr", French, Hours, true, true),
        page("night-page-no-sensor", English, Hours, false, false),
        page("night-page-no-sensor-fr", French, Hours, false, false),
        page("night-page-dark", English, Room, true, true),
        page("night-page-dark-fr", French, Room, true, true),
        page("night-page-lit", English, Room, true, false),
        page("night-page-lit-fr", French, Room, true, false),
        page("night-page-always", English, Always, true, true),
        page("night-page-always-fr", French, Always, true, true),
        page("night-page-never", English, Never, true, false),
        page("night-page-never-fr", French, Never, true, false),
        sheet("night-sheet", English, false),
        sheet("night-sheet-fr", French, false),
        sheet("night-sheet-end", English, true),
        sheet("night-sheet-end-fr", French, true),
        long(page("night-page-30", English, Hours, true, true)),
        long(sheet("night-sheet-30", English, true)),
    ]
}
