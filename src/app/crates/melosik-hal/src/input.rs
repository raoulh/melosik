use std::io;
use std::pin::Pin;

use futures_core::Stream;
use melosik_core::HalEvent;

pub type EventStream = Pin<Box<dyn Stream<Item = io::Result<HalEvent>> + Send>>;

pub trait InputSource: Send {
    fn events(self: Box<Self>) -> EventStream;
}
