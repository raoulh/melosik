use alsa::Round;
use alsa::mixer::{MilliBel, Mixer, Selem, SelemChannelId, SelemId};
use melosik_core::Gain;

use super::{Volume, gain_millibel, gain_raw};

struct HwMixer {
    mixer: Mixer,
    id: SelemId,
}

pub(super) fn attach(ctl: &str, name: &str, index: u32) -> Result<Box<dyn Volume>, String> {
    super::pcm::hush();
    let mixer = Mixer::new(ctl, false).map_err(|e| e.to_string())?;
    let id = SelemId::new(name, index);
    if !mixer
        .find_selem(&id)
        .is_some_and(|s| s.has_playback_volume())
    {
        return Err("no playback volume control with this name".into());
    }
    Ok(Box::new(HwMixer { mixer, id }))
}

impl Volume for HwMixer {
    fn set(&mut self, gain: Gain) -> Result<(), String> {
        // Takes in the changes made by others (amixer, a replugged card) since the last set.
        self.mixer.handle_events().map_err(|e| e.to_string())?;
        let s = self.mixer.find_selem(&self.id).ok_or("control is gone")?;
        let mono = [(SelemChannelId::mono(), gain.left.max(gain.right))];
        let stereo = [
            (SelemChannelId::FrontLeft, gain.left),
            (SelemChannelId::FrontRight, gain.right),
        ];
        let channels: &[_] = if s.is_playback_mono() { &mono } else { &stereo };
        for &(ch, g) in channels {
            set_channel(&s, ch, g).map_err(|e| e.to_string())?;
        }
        if s.has_playback_switch() {
            let on = i32::from(gain.left.max(gain.right) > 0);
            s.set_playback_switch_all(on).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// In dB when the control publishes a scale, so the player's volume curve stays the one LMS
/// expects; raw steps otherwise.
fn set_channel(s: &Selem, ch: SelemChannelId, g: u32) -> alsa::Result<()> {
    let (min_db, max_db) = s.get_playback_db_range();
    if max_db.0 > min_db.0 {
        let mb = gain_millibel(g).map_or(min_db.0, |m| m.clamp(min_db.0, max_db.0));
        s.set_playback_db(ch, MilliBel(mb), Round::Ceil)
    } else {
        let (min, max) = s.get_playback_volume_range();
        s.set_playback_volume(ch, gain_raw(g, min, max))
    }
}
