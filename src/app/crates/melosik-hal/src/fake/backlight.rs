use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use crate::Backlight;

/// Records every level set; `fail` makes the next writes fail.
#[derive(Clone, Debug, Default)]
pub struct FakeBacklight {
    pub max: u32,
    pub fail: bool,
    levels: Arc<Mutex<Vec<u32>>>,
}

impl FakeBacklight {
    pub fn new(max: u32) -> Self {
        Self {
            max,
            ..Self::default()
        }
    }

    /// Levels written so far, shared with the clones handed to the code under test.
    pub fn levels(&self) -> Vec<u32> {
        self.levels
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Backlight for FakeBacklight {
    fn max(&self) -> u32 {
        self.max
    }

    fn set(&mut self, level: u32) -> io::Result<()> {
        if self.fail {
            return Err(io::Error::other("fake backlight failure"));
        }
        self.levels
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(level.min(self.max));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_levels_clamped_to_max() {
        let fake = FakeBacklight::new(100);
        let mut dev: Box<dyn Backlight> = Box::new(fake.clone());
        assert_eq!(dev.max(), 100);
        dev.set(40).unwrap();
        dev.set(400).unwrap();
        assert_eq!(fake.levels(), vec![40, 100]);
        let mut failing = FakeBacklight {
            fail: true,
            ..FakeBacklight::new(1)
        };
        assert!(failing.set(1).is_err());
    }
}
