//! The loudness of a track over its length, as the Now Playing screen draws it.

use std::sync::Arc;
use std::time::Duration;

use crate::Track;

/// Levels evenly spread over the whole track: 0 is silence, 255 the loudest part. A clone
/// shares them, so that an update can cross threads and be kept at no cost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waveform(Arc<[u8; Waveform::LEVELS]>);

impl Waveform {
    pub const LEVELS: usize = 256;

    pub fn new(levels: [u8; Self::LEVELS]) -> Self {
        Self(Arc::new(levels))
    }

    pub fn levels(&self) -> &[u8; Self::LEVELS] {
        &self.0
    }
}

/// The track some levels are of. Its LMS id would not do: another server, or the same one after
/// a rescan, gives it to another track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveformKey {
    pub url: String,
    pub duration: Duration,
}

impl WaveformKey {
    /// None for a track without a length, which has no place to draw levels at.
    pub fn of(track: &Track) -> Option<Self> {
        let duration = track.duration.filter(|d| !d.is_zero())?;
        let url = track.url.clone()?;
        Some(Self { url, duration })
    }

    /// Whether [`WaveformKey::of`] gives this key, without building it.
    pub fn is_of(&self, track: &Track) -> bool {
        track.url.as_ref() == Some(&self.url) && track.duration == Some(self.duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_shares_the_levels() {
        let mut levels = [0; Waveform::LEVELS];
        levels[255] = 255;
        let wave = Waveform::new(levels);
        let copy = wave.clone();
        assert!(std::ptr::eq(wave.levels(), copy.levels()));
        assert_eq!(copy.levels()[255], 255);
        assert_ne!(copy, Waveform::new([0; Waveform::LEVELS]));
    }

    #[test]
    fn a_key_is_of_the_tracks_with_its_url_and_length() {
        let track = |url: Option<&str>, secs: Option<u64>| Track {
            id: Some(7),
            url: url.map(Into::into),
            duration: secs.map(Duration::from_secs),
            ..Track::default()
        };
        let one = track(Some("file:///a.flac"), Some(240));
        let key = WaveformKey::of(&one).unwrap();
        assert!(key.is_of(&one));
        for other in [
            track(Some("file:///b.flac"), Some(240)),
            track(Some("file:///a.flac"), Some(241)),
            track(Some("file:///a.flac"), None),
            track(None, Some(240)),
        ] {
            assert!(!key.is_of(&other), "{other:?}");
        }
        for none in [
            track(None, Some(240)),
            track(Some("file:///a.flac"), None),
            track(Some("file:///a.flac"), Some(0)),
        ] {
            assert_eq!(WaveformKey::of(&none), None, "{none:?}");
        }
    }
}
