//! Starts the network service on what the config names.

use std::path::Path;

use melosik_config::Network;
use melosik_core::{NetworkCommand, NetworkView, Watch};
use melosik_linux::wired::WiredInterface;
use melosik_net::wifi::{self, Client, ControlSocket};
use tokio::sync::mpsc;

/// The queue of its commands and the service, or `None` on a computer that manages its network
/// by itself. `class` is where the kernel lists the interfaces.
pub fn service<F: FnMut(NetworkView) + Send>(
    config: &Network,
    class: &Path,
    post: F,
) -> Option<(
    mpsc::Sender<NetworkCommand>,
    impl Future<Output = ()> + Send + use<F>,
)> {
    let wifi = config.wpa_socket.clone().map(ControlSocket::new);
    let wired = config.wired.as_ref();
    let wired = wired.map(|name| WiredInterface::new(class, name));
    if wifi.is_none() && wired.is_none() {
        return None;
    }
    let (sender, commands) = mpsc::channel(wifi::COMMAND_QUEUE);
    let wired = wired.map(|wired| move || wired.read());
    let service = wifi::run(wifi.map(Client::new), wired, commands, post);
    Some((sender, service))
}

/// A screen that died on the network page leaves its search running: its callbacks, and the
/// queue they hold, live as long as the window. Waits for a place, so not on the io thread.
pub fn no_screen(commands: Option<mpsc::Sender<NetworkCommand>>) {
    if let Some(commands) = commands {
        // Refused only by a service that has ended.
        let _ = commands.blocking_send(NetworkCommand::Watch(Watch::Nothing));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use melosik_core::{Wifi, Wired};

    use super::*;

    #[test]
    fn a_config_without_a_network_starts_nothing() {
        assert!(service(&Network::default(), Path::new("/none"), |_| ()).is_none());
    }

    #[test]
    fn a_lost_screen_stops_the_search_even_with_a_full_queue() {
        no_screen(None);
        let (sender, mut commands) = mpsc::channel(1);
        // The window still holds its end.
        let window = sender.clone();
        let search = NetworkCommand::Watch(Watch::Networks);
        window.try_send(search.clone()).unwrap();
        let lost = std::thread::spawn(move || no_screen(Some(sender)));
        assert_eq!(commands.blocking_recv(), Some(search));
        let nothing = NetworkCommand::Watch(Watch::Nothing);
        assert_eq!(commands.blocking_recv(), Some(nothing));
        lost.join().unwrap();
        drop(commands);
        no_screen(Some(window));
    }

    #[tokio::test(start_paused = true)]
    async fn what_the_config_names_is_read() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("cable0")).unwrap();
        let config = Network {
            wpa_socket: Some(folder.path().join("not-started")),
            wired: Some("cable0".to_owned()),
        };
        let views: Arc<Mutex<Vec<NetworkView>>> = Arc::default();
        let posted = views.clone();
        let post = move |view| posted.lock().unwrap().push(view);
        let (commands, service) = service(&config, folder.path(), post).unwrap();
        commands
            .try_send(NetworkCommand::Watch(Watch::State))
            .unwrap();
        drop(commands);
        service.await;
        let expected = NetworkView {
            wired: Some(Wired::NoCable),
            wifi: Some(Wifi::default()),
        };
        assert_eq!(*views.lock().unwrap(), [expected]);
    }
}
