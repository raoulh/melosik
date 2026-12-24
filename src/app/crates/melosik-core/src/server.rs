//! The LMS server the player and the controller share, and the messages of its page.

use std::net::Ipv4Addr;
use std::time::Instant;

use crate::ServerAddress;

/// The server to use. One value for the player and the controller, so that they never follow
/// two different ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerTarget {
    /// `None` searches the network.
    pub address: Option<ServerAddress>,
    /// Where the server answered when it was chosen: joined first, without a new search or a
    /// name lookup.
    pub answered: Option<Ipv4Addr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedServer {
    /// Empty when the server did not give it.
    pub name: String,
    pub address: ServerAddress,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerCommand {
    /// Lists the servers of the network; a player without a server searches at once too.
    Search,
    /// Tries a server, or the automatic search with `None`. The one in use is left only once
    /// the new one has answered. `attempt` comes back with the outcome.
    Choose {
        attempt: u32,
        server: Option<ServerAddress>,
    },
    /// Gives up the attempt under way.
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerOutcome {
    /// The name of the server, or its address when it gave none.
    Connected(String),
    NotAnswering,
    /// The automatic search found nothing.
    NotFound,
}

/// The next search of a player that found no server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextSearch {
    Running,
    At(Instant),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerView {
    /// `None` is the automatic search.
    pub chosen: Option<ServerAddress>,
    pub joined: Option<ListedServer>,
    pub found: Vec<ListedServer>,
    /// The list is being filled.
    pub searching: bool,
    /// Set while the player has no server and found none.
    pub missing: Option<NextSearch>,
    pub outcome: Option<(u32, ServerOutcome)>,
}
