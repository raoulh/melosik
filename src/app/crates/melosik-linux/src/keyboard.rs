use std::io;

use futures_util::stream;
use melosik_core::{ButtonId, HalEvent};
use melosik_hal::{EventStream, InputSource};
use tokio::sync::mpsc;

/// What the window reports, posted from the UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowInput {
    Key { name: String, pressed: bool },
    Wheel { delta: i32 },
}

/// Window keys bound to the controls, on a desktop without the real buttons.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyMap {
    buttons: Vec<(String, ButtonId, bool)>,
    knob: Option<(String, String)>,
}

impl KeyMap {
    pub fn bind_button(&mut self, key: &str, id: ButtonId) {
        self.buttons.push((key.to_owned(), id, false));
    }

    pub fn bind_knob(&mut self, up: &str, down: &str) {
        self.knob = Some((up.to_owned(), down.to_owned()));
    }

    pub fn is_empty(&self) -> bool {
        self.buttons.is_empty() && self.knob.is_none()
    }

    /// Key names are matched without case: the window reports "s" for the key bound as "S".
    /// Window autorepeat repeats a press: a held button gives one press, a held knob key
    /// keeps turning, and the mouse wheel turns the knob.
    pub fn translate(&mut self, input: &WindowInput) -> Option<HalEvent> {
        match input {
            WindowInput::Key { name, pressed } => {
                if let Some((_, id, down)) = self
                    .buttons
                    .iter_mut()
                    .find(|(k, ..)| k.eq_ignore_ascii_case(name))
                {
                    if *down == *pressed {
                        return None;
                    }
                    *down = *pressed;
                    return Some(HalEvent::Button {
                        id: *id,
                        pressed: *pressed,
                    });
                }
                let (up, down) = self.knob.as_ref().filter(|_| *pressed)?;
                if up.eq_ignore_ascii_case(name) {
                    Some(HalEvent::Knob { delta: 1 })
                } else if down.eq_ignore_ascii_case(name) {
                    Some(HalEvent::Knob { delta: -1 })
                } else {
                    None
                }
            }
            WindowInput::Wheel { delta } => {
                (self.knob.is_some() && *delta != 0).then_some(HalEvent::Knob { delta: *delta })
            }
        }
    }
}

/// The UI end: never blocks the UI thread; input is dropped when the queue is full.
#[derive(Clone, Debug)]
pub struct KeyboardSink(mpsc::Sender<WindowInput>);

impl KeyboardSink {
    pub fn post(&self, input: WindowInput) -> bool {
        self.0.try_send(input).is_ok()
    }
}

pub struct KeyboardInput {
    rx: mpsc::Receiver<WindowInput>,
    map: KeyMap,
}

pub fn keyboard(map: KeyMap, capacity: usize) -> (KeyboardSink, KeyboardInput) {
    let (tx, rx) = mpsc::channel(capacity.max(1));
    (KeyboardSink(tx), KeyboardInput { rx, map })
}

impl InputSource for KeyboardInput {
    fn events(self: Box<Self>) -> EventStream {
        Box::pin(stream::unfold(*self, |mut input| async move {
            loop {
                let window = input.rx.recv().await?;
                if let Some(event) = input.map.translate(&window) {
                    return Some((Ok::<_, io::Error>(event), input));
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::StreamExt;

    use super::*;

    fn key(name: &str, pressed: bool) -> WindowInput {
        WindowInput::Key {
            name: name.into(),
            pressed,
        }
    }

    fn map() -> KeyMap {
        let mut map = KeyMap::default();
        map.bind_button("S", ButtonId::Snooze);
        map.bind_button("Space", ButtonId::KnobButton);
        map.bind_knob("Up", "Down");
        map
    }

    #[test]
    fn keys_drive_buttons_and_knob() {
        let mut m = map();
        let snooze = |pressed| {
            Some(HalEvent::Button {
                id: ButtonId::Snooze,
                pressed,
            })
        };
        assert_eq!(m.translate(&key("s", true)), snooze(true));
        assert_eq!(m.translate(&key("S", true)), None, "autorepeat");
        assert_eq!(m.translate(&key("s", false)), snooze(false));
        assert_eq!(m.translate(&key("s", false)), None);
        assert_eq!(
            m.translate(&key("Up", true)),
            Some(HalEvent::Knob { delta: 1 })
        );
        assert_eq!(
            m.translate(&key("Up", true)),
            Some(HalEvent::Knob { delta: 1 })
        );
        assert_eq!(m.translate(&key("Up", false)), None);
        assert_eq!(
            m.translate(&key("down", true)),
            Some(HalEvent::Knob { delta: -1 })
        );
        assert_eq!(m.translate(&key("x", true)), None);
        assert_eq!(
            m.translate(&WindowInput::Wheel { delta: -3 }),
            Some(HalEvent::Knob { delta: -3 })
        );
        assert_eq!(m.translate(&WindowInput::Wheel { delta: 0 }), None);
    }

    #[test]
    fn without_a_knob_the_wheel_does_nothing() {
        let mut m = KeyMap::default();
        assert!(m.is_empty());
        assert_eq!(m.translate(&WindowInput::Wheel { delta: 1 }), None);
        assert_eq!(m.translate(&key("Up", true)), None);
        m.bind_button("P", ButtonId::Standby);
        assert!(!m.is_empty());
        assert_eq!(m.translate(&key("Up", true)), None);
    }

    // Paused time: a stream that never yields fails after a virtual second instead of hanging.
    #[tokio::test(start_paused = true)]
    async fn the_sink_feeds_the_stream_and_never_blocks() {
        let (sink, input) = keyboard(map(), 2);
        let mut events = Box::new(input).events();
        assert!(sink.post(key("x", true)));
        assert!(sink.post(key("Space", true)));
        assert!(!sink.post(key("Space", false)), "queue full: dropped");
        let next = tokio::time::timeout(Duration::from_secs(1), events.next());
        assert_eq!(
            next.await
                .expect("an event within a second")
                .unwrap()
                .unwrap(),
            HalEvent::Button {
                id: ButtonId::KnobButton,
                pressed: true
            }
        );
        drop(sink);
        let end = tokio::time::timeout(Duration::from_secs(1), events.next());
        assert!(end.await.expect("the stream ends").is_none());
        let (_, zero) = keyboard(KeyMap::default(), 0);
        drop(zero);
    }
}
