//! What the change of track needs of the model.

use std::time::Duration;

use melosik_core::NowPlaying;

use super::Model;
use crate::transition::{Motion, WaveView};
use crate::waveform::{Bars, Played, Span};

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

    pub(super) fn played(&self, at: Duration) -> Played {
        let track = |now: &NowPlaying| {
            let track = now.track.as_ref()?;
            Some(Played {
                elapsed: self.elapsed(now, track, at),
                total: track.duration?,
            })
        };
        self.now.as_ref().and_then(track).unwrap_or_default()
    }

    pub(crate) fn wave_view(&self, span: Span, at: Duration) -> WaveView {
        self.transition
            .wave(self.current_bars(), self.played(at), span, at)
    }
}
