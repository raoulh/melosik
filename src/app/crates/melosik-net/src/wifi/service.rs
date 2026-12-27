use std::future::pending;
use std::time::Duration;

use melosik_core::{Host, NetworkCommand, NetworkView, Watch, Wired};
use tokio::select;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until};

use super::client::Wake;
use super::{Client, Daemon};

/// Commands come from the taps of one person.
pub const COMMAND_QUEUE: usize = 8;

/// The kernel tells of a cable through netlink only: reading its two files again costs less.
const WIRED_POLL: Duration = Duration::from_secs(2);

/// Keeps the state of the network for the screens until `commands` closes. Without a screen
/// that asks, it neither searches nor reads anything.
pub async fn run<D: Daemon>(
    mut wifi: Option<Client<D>>,
    mut wired: Option<impl FnMut() -> Wired + Send>,
    mut commands: mpsc::Receiver<NetworkCommand>,
    mut post: impl FnMut(NetworkView) + Send,
) {
    let mut shown = NetworkView {
        wired: wired.as_mut().map(|read| read()),
        wifi: wifi.as_ref().map(|wifi| wifi.view().clone()),
        host: None,
    };
    post(shown.clone());
    if let Some(wifi) = &mut wifi {
        wifi.start().await;
    }
    let mut watched = false;
    let mut wired_at = Instant::now();
    loop {
        let mut view = NetworkView {
            wired: shown.wired,
            wifi: wifi.as_ref().map(|wifi| wifi.view().clone()),
            host: None,
        };
        if watched && wired_at <= Instant::now() {
            view.wired = wired.as_mut().map(|read| read());
            wired_at = Instant::now() + WIRED_POLL;
        }
        if view != shown {
            shown = view;
            post(shown.clone());
        }
        select! {
            command = commands.recv() => {
                let Some(command) = command else { return };
                if let NetworkCommand::Watch(watch) = &command {
                    watched = *watch != Watch::Nothing;
                    wired_at = Instant::now();
                }
                if let Some(wifi) = &mut wifi {
                    wifi.command(command).await;
                }
            }
            wake = next(&mut wifi) => {
                if let Some(wifi) = &mut wifi {
                    wifi.handle(wake).await;
                }
            }
            () = sleep_until(wired_at), if watched && wired.is_some() => {}
        }
    }
}

/// The same for a computer that manages its network by itself: `host` tells what it uses.
pub async fn follow_host(
    mut host: impl FnMut() -> Option<Host> + Send,
    mut commands: mpsc::Receiver<NetworkCommand>,
    mut post: impl FnMut(NetworkView) + Send,
) {
    let mut shown = host();
    let view = |host| NetworkView {
        host,
        ..NetworkView::default()
    };
    post(view(shown));
    let mut watched = false;
    loop {
        select! {
            command = commands.recv() => match command {
                Some(NetworkCommand::Watch(watch)) => watched = watch != Watch::Nothing,
                Some(_) => continue,
                None => return,
            },
            () = sleep(WIRED_POLL), if watched => {}
        }
        if watched {
            let now = host();
            if now != shown {
                shown = now;
                post(view(shown));
            }
        }
    }
}

async fn next<D: Daemon>(wifi: &mut Option<Client<D>>) -> Wake {
    match wifi {
        Some(wifi) => wifi.wait().await,
        None => pending().await,
    }
}
