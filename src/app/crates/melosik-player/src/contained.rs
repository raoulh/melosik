//! Keeps a panic of the decoders, of the rate conversion and of the equalizer inside the track
//! that caused it: they work on whatever the server sends, on the thread that also plays the
//! alarm.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};

/// A third-party state whose panics are errors. After one, the state may be half updated: it is
/// dropped at once and never called again, which is what makes `AssertUnwindSafe` hold.
pub(crate) struct Contained<T> {
    what: String,
    state: Option<T>,
}

impl<T> Contained<T> {
    pub fn new(what: impl Into<String>, state: T) -> Self {
        Self {
            what: what.into(),
            state: Some(state),
        }
    }

    pub fn run<R>(&mut self, f: impl FnOnce(&mut T) -> Result<R, String>) -> Result<R, String> {
        let Some(state) = self.state.as_mut() else {
            return Err(format!("{} already discarded", self.what));
        };
        contain(&self.what, || f(state)).unwrap_or_else(|e| {
            self.discard();
            Err(e)
        })
    }

    /// A panic already took the state: every further `run` is an error that says nothing new.
    pub fn discarded(&self) -> bool {
        self.state.is_none()
    }

    fn discard(&mut self) {
        let state = self.state.take();
        if let Err(e) = contain(&self.what, || drop(state)) {
            tracing::warn!("{e}, while being dropped");
        }
    }
}

impl<T> Drop for Contained<T> {
    fn drop(&mut self) {
        self.discard();
    }
}

/// `Err` only for a panic of `f`: what it had borrowed must be reset, or tolerate a partial
/// change, before it is used again.
pub(crate) fn contain<R>(what: &str, f: impl FnOnce() -> R) -> Result<R, String> {
    panic::catch_unwind(AssertUnwindSafe(f)).map_err(|cause| panicked(what, cause.as_ref()))
}

fn panicked(what: &str, cause: &(dyn Any + Send)) -> String {
    let text = cause
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| cause.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message");
    format!("{what} panicked: {text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bomb(&'static str);

    impl Drop for Bomb {
        fn drop(&mut self) {
            if self.0 == "armed" {
                panic!("dropped");
            }
        }
    }

    #[test]
    fn a_state_that_panicked_is_dropped_and_never_called_again() {
        let held = std::sync::Arc::new(());
        let mut c = Contained::new("stage", held.clone());
        assert_eq!(c.run(|_| Ok(1)), Ok(1));
        assert_eq!(c.run(|_| Err::<(), _>("plain".into())), Err("plain".into()));
        assert_eq!(c.run(|_| Ok(1)), Ok(1), "an error is not a panic");
        assert!(!c.discarded());
        let n = 3;
        assert_eq!(
            c.run(|_| -> Result<(), String> { panic!("boom {n}") }),
            Err("stage panicked: boom 3".into())
        );
        assert_eq!(std::sync::Arc::strong_count(&held), 1);
        assert!(c.discarded());
        assert_eq!(c.run(|_| Ok(1)), Err("stage already discarded".into()));
    }

    #[test]
    fn a_panic_while_dropping_goes_no_further() {
        drop(Contained::new("stage", Bomb("armed")));
        let mut c = Contained::new("stage", Bomb("armed"));
        assert_eq!(
            c.run(|_| -> Result<(), String> { panic!("boom") }),
            Err("stage panicked: boom".into())
        );
    }

    #[test]
    fn a_panic_without_a_text_is_still_an_error() {
        assert_eq!(
            contain("stage", || panic::panic_any(1)),
            Err::<(), _>("stage panicked: no message".into())
        );
    }
}
