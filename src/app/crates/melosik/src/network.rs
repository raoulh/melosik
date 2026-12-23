//! Starts the network service on what the config names.

use std::path::Path;

use melosik_config::Network;
use melosik_core::{NetworkCommand, NetworkView};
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use melosik_core::{Watch, Wifi, Wired};

    use super::*;

    #[test]
    fn a_config_without_a_network_starts_nothing() {
        assert!(service(&Network::default(), Path::new("/none"), |_| ()).is_none());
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
