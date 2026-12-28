//! The Brightness page with and without a light sensor, under a finger, and with a knob.

use melosik_core::{Language, LightView, SettingsView, UiUpdate};

use super::{Art, Scene, model, scene, settings::lit};
use crate::text::Lang;
use crate::view::Slider;
use crate::{BrightnessData, LevelData, Page};

fn page(name: &'static str, language: Language, follow: Option<bool>, knob: bool) -> Scene {
    let mut view = lit(language);
    view.light = view.light.map(|light| LightView { follow, ..light });
    let updates = [UiUpdate::Settings(SettingsView { knob, ..view })];
    let mut model = model(Lang::En, &updates, true);
    model.light_open();
    scene(name, Page::Brightness, model, Some(Art::Warm))
}

fn held(mut scene: Scene, slider: Slider, at_width: f32) -> Scene {
    scene.model.light_press(slider, at_width);
    scene
}

fn long(scene: Scene) -> Scene {
    let level = |label: &str, percent| LevelData {
        label: label.into(),
        value: "100%".into(),
        percent,
    };
    Scene {
        brightness_text: Some(BrightnessData {
            title: "Screen brightness".into(),
            day: level("In a rather bright room", 100),
            night: level("In a rather dark room", 20),
            follow: "Follow the light of the room".into(),
            follow_sub: "Uses the sensor of the room light".into(),
            hint: "The knob moves the slider that is circled here.".into(),
            ..scene.model.brightness_view()
        }),
        ..scene
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Language::{English, French};
    let night =
        |name, language, knob| held(page(name, language, Some(false), knob), Slider::Night, 0.12);
    let mut second = held(
        page("brightness-second", English, Some(false), true),
        Slider::Night,
        0.15,
    );
    second.model.light_release();
    vec![
        page("brightness", English, Some(false), true),
        page("brightness-fr", French, Some(false), true),
        page("brightness-follow", English, Some(true), true),
        page("brightness-follow-fr", French, Some(true), true),
        page("brightness-no-sensor", English, None, true),
        page("brightness-no-sensor-fr", French, None, true),
        page("brightness-no-knob", English, Some(false), false),
        night("brightness-preview", English, true),
        night("brightness-preview-fr", French, true),
        second,
        long(page("brightness-30", English, Some(true), true)),
    ]
}
