//! What the alarm file holds besides the alarms is read entry by entry: one that cannot be read
//! must not cost the alarms saved beside it.

use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer, IgnoredAny};

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry<T> {
    Read(T),
    Unread(IgnoredAny),
}

impl<T> Entry<T> {
    fn read(self) -> Option<T> {
        match self {
            Self::Read(value) => Some(value),
            Self::Unread(_) => {
                tracing::warn!("alarm file: an entry that cannot be read is dropped");
                None
            }
        }
    }
}

pub(super) fn one<'de, D, T>(from: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(Entry::deserialize(from)?.read())
}

pub(super) fn list<'de, D, T>(from: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let entries: Option<Vec<Entry<T>>> = one(from)?;
    let entries = entries.into_iter().flatten();
    Ok(entries.filter_map(Entry::read).collect())
}
