//! What the change of track needs of the model.

use std::time::Duration;

use super::Model;
use crate::transition::{Motion, WaveView};
use crate::waveform::{self, Bars};

impl Model {
    /// Without it every change of track is immediate.
    pub fn set_motion(&mut self, motion: Motion) {
        self.transition.set_motion(motion);
    }

    /// The decoded cover of the current track is ready, or gone.
    pub fn set_has_cover(&mut self, has_cover: bool) {
        self.transition.has_cover = has_cover;
    }

    /// The bars of the current track; `None` leaves the plain progress bar. Levels are matched
    /// with the track here, not when they come: they can precede their track or outlive it.
    pub(crate) fn current_bars(&self) -> Option<&Bars> {
        let track = self.track().filter(|_| self.settings.waveform)?;
        track.duration.filter(|total| !total.is_zero())?;
        self.waveform.as_ref().filter(|bars| bars.key.is_of(track))
    }

    pub(super) fn bars_played(&self, at: Duration) -> i32 {
        let Some(now) = &self.now else { return 0 };
        let Some(track) = &now.track else { return 0 };
        track
            .duration
            .filter(|total| !total.is_zero())
            .map_or(0, |total| {
                waveform::played(self.elapsed(now, track, at), total)
            })
    }

    pub(crate) fn wave_view(&self, at: Duration) -> WaveView {
        self.transition
            .wave(self.current_bars(), self.bars_played(at), at)
    }
}
