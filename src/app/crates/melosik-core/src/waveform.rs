//! The loudness of a track over its length, as the Now Playing screen draws it.

use std::sync::Arc;
use std::time::Duration;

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
}
