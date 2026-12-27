use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use melosik_core::{
    CurrentWifi, ForgetError, ForgetFailed, Host, JoinError, JoinState, Level, Mac, NetworkCommand,
    NetworkView, Password, Security, Ssid, Watch, Wired,
};
use tokio::select;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until};
use tracing::field::{Field, Visit};
use tracing::span;

use super::fake::Fake;
use super::{COMMAND_QUEUE, Client, Event, follow_host, run};

const HOME: &str = "Home";
const CABIN: &str = "Cabin";
const HOME_KEY: &str = "home sweet home";
const CABIN_KEY: &str = "in the woods";
const JOINED: JoinState = JoinState::Joined { saved: true };
const JOINED_UNSAVED: JoinState = JoinState::Joined { saved: false };

fn ssid(name: impl Into<Vec<u8>>) -> Ssid {
    Ssid::new(name).unwrap()
}

fn join(name: impl Into<Vec<u8>>, password: Option<&str>) -> NetworkCommand {
    NetworkCommand::Join {
        ssid: ssid(name),
        password: password.map(|p| Password::new(p.to_owned()).unwrap()),
    }
}

/// Lives through some time, handling what comes.
async fn pass(client: &mut Client<Fake>, seconds: u64) {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        select! {
            biased;
            wake = client.wait() => client.handle(wake).await,
            () = sleep_until(end) => return,
        }
    }
}

/// `HOME` in use and `CABIN` in range, with the screen of the networks open.
async fn at_home() -> (Fake, Client<Fake>) {
    let fake = Fake::started();
    fake.access_point(HOME, -65, Some(HOME_KEY));
    fake.access_point(CABIN, -50, Some(CABIN_KEY));
    fake.saved(HOME, Some(HOME_KEY));
    let mut client = Client::new(fake.clone());
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 1).await;
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    (fake, client)
}

fn state(client: &Client<Fake>) -> Option<JoinState> {
    client.view().join.as_ref().map(|j| j.state)
}

/// Back on `HOME`, everything as before, on disk too, without writing the file.
fn assert_as_before(fake: &Fake) {
    assert_only_home(fake);
    assert_eq!(fake.count("SAVE_CONFIG"), 0);
}

fn assert_only_home(fake: &Fake) {
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    assert_eq!(fake.names(), [HOME]);
    assert_eq!(fake.saved_names(), [HOME]);
    assert!(fake.state().networks.iter().all(|n| !n.disabled));
}

#[tokio::test(start_paused = true)]
async fn a_search_shows_each_network_once_with_its_level() {
    let (fake, mut client) = at_home().await;
    fake.access_point(HOME, -80, Some(HOME_KEY));
    fake.access_point("Café", -75, None);
    fake.access_point(b"\xff\xfe".to_vec(), -90, None);
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 1).await;

    let view = client.view();
    assert!(view.ready && !view.searching);
    let rows: Vec<_> = view.networks.iter().flatten().collect();
    let rows: Vec<_> = rows
        .iter()
        .map(|r| (r.ssid.as_bytes(), r.level, r.security, r.known))
        .collect();
    assert_eq!(
        rows,
        [
            (&b"Cabin"[..], Level::Good, Security::Password, false),
            (b"Home", Level::Fair, Security::Password, true),
            ("Café".as_bytes(), Level::Weak, Security::Open, false),
            (b"\xff\xfe", Level::Weak, Security::Open, false),
        ]
    );
    assert_eq!(
        view.current,
        Some(CurrentWifi {
            ssid: ssid(HOME),
            level: Some(Level::Fair),
            address: "192.168.1.20".parse().ok(),
            mac: "02:00:00:00:00:02".parse().ok(),
        })
    );
    // A stronger known network in range is no reason to leave the one in use.
    fake.saved(CABIN, Some(CABIN_KEY));
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 60).await;
    assert_eq!(fake.joined().as_deref(), Some(HOME));
}

#[tokio::test(start_paused = true)]
async fn a_search_without_an_end_is_ended() {
    let (fake, mut client) = at_home().await;
    fake.state().mute = true;
    fake.access_point("New", -40, None);
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 5).await;
    assert!(client.view().searching);
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 6).await;
    assert!(!client.view().searching);
    assert_eq!(client.view().networks.as_ref().map(Vec::len), Some(3));
}

#[tokio::test(start_paused = true)]
async fn without_a_screen_the_service_is_left_alone() {
    let (fake, mut client) = at_home().await;
    client.command(NetworkCommand::Watch(Watch::State)).await;
    assert_eq!(client.view().networks, None);
    let searches = fake.count("SCAN");
    pass(&mut client, 120).await;
    client.command(NetworkCommand::Search).await;
    fake.send(Event::ScanDone);
    pass(&mut client, 1).await;
    assert_eq!(fake.count("SCAN"), searches);
    assert_eq!(fake.count("BSS"), 1);
    assert_eq!(client.view().networks, None);

    client.command(NetworkCommand::Watch(Watch::Nothing)).await;
    let commands = fake.state().commands.len();
    pass(&mut client, 3600).await;
    assert_eq!(fake.state().commands.len(), commands);
}

#[tokio::test(start_paused = true)]
async fn joining_keeps_the_other_networks_and_saves_once_joined() {
    let (fake, mut client) = at_home().await;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    assert_eq!(state(&client), Some(JoinState::Connecting));
    assert_eq!(fake.saved_names(), [HOME]);
    pass(&mut client, 1).await;

    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.joined().as_deref(), Some(CABIN));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
    assert!(fake.state().saved.iter().all(|n| !n.disabled));
    let current = client.view().current.as_ref();
    assert_eq!(current.map(|c| &c.ssid), Some(&ssid(CABIN)));

    // Back to the first one, which needs no password anymore.
    client.command(join(HOME, None)).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    assert_eq!(fake.count("ADD_NETWORK"), 1);
    assert!(fake.state().saved.iter().all(|n| !n.disabled));

    // The one in use has nothing to join.
    let selected = fake.count("SELECT_NETWORK");
    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("SELECT_NETWORK"), selected);
    client.command(NetworkCommand::Cancel).await;
    assert_eq!(state(&client), None);
    assert_eq!(fake.joined().as_deref(), Some(HOME));
}

#[tokio::test(start_paused = true)]
async fn hostile_names_and_passwords_go_through_whole() {
    let names: [&[u8]; 5] = [
        b"a\" b\\ c",
        "Café du \u{1f600}".as_bytes(),
        b"x\nSET update_config 0",
        b"\xff\x00\xfe",
        b"  ",
    ];
    let passwords = [
        "q\"u\"o\"t\"e\"",
        "back\\slash\\\"",
        "  spaces  ",
        "accentué€",
        "1 2 psk \"x\"",
    ];
    for (name, password) in names.into_iter().zip(passwords) {
        let (fake, mut client) = at_home().await;
        fake.access_point(name, -40, Some(password));
        client.command(NetworkCommand::Search).await;
        pass(&mut client, 1).await;
        client.command(join(name, Some(password))).await;
        pass(&mut client, 1).await;
        assert_eq!(state(&client), Some(JOINED), "{password}");
        let state = fake.state();
        let added = state.saved.last().unwrap();
        assert_eq!(added.ssid, name);
        assert_eq!(added.psk.as_deref(), Some(password.as_bytes()));
        assert!(state.commands.iter().all(|c| !c.starts_with("SET ")));
    }
}

#[tokio::test(start_paused = true)]
async fn what_the_config_file_cannot_hold_is_refused_before_anything_is_sent() {
    let (fake, mut client) = at_home().await;
    let sent = fake.state().commands.len();
    client.command(join(CABIN, Some("12345\" #6789"))).await;
    assert_eq!(state(&client), Some(JoinState::Failed(JoinError::Refused)));
    assert_eq!(fake.state().commands.len(), sent);
}

#[tokio::test(start_paused = true)]
async fn a_wrong_password_gives_the_network_of_before_back() {
    let (fake, mut client) = at_home().await;
    client.command(join(CABIN, Some("in the wood"))).await;
    pass(&mut client, 1).await;
    let error = JoinError::WrongPassword;
    assert_eq!(state(&client), Some(JoinState::Failed(error)));
    assert_as_before(&fake);
    let known = |c: &Client<Fake>| {
        let rows = c.view().networks.iter().flatten();
        rows.filter(|r| r.known).count()
    };
    assert_eq!(known(&client), 1);

    // The number of the failed one is given again: what is left of it ends nothing.
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(known(&client), 2);
}

#[tokio::test(start_paused = true)]
async fn a_new_password_replaces_the_one_of_a_known_network() {
    let (fake, mut client) = at_home().await;
    client.command(join(HOME, Some("not this one"))).await;
    pass(&mut client, 1).await;
    assert_as_before(&fake);

    fake.remove_access_point(HOME);
    fake.access_point(HOME, -65, Some("a new password"));
    client.command(join(HOME, Some("a new password"))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME]);
    let state = fake.state();
    assert_eq!(state.saved[0].psk.as_deref(), Some(&b"a new password"[..]));
}

#[tokio::test(start_paused = true)]
async fn a_network_out_of_range_is_told() {
    let (fake, mut client) = at_home().await;
    fake.remove_access_point(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    fake.send(Event::NetworkNotFound);
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JoinState::Connecting));
    fake.send(Event::NetworkNotFound);
    pass(&mut client, 1).await;
    let not_found = Some(JoinState::Failed(JoinError::NotFound));
    assert_eq!(state(&client), not_found);
    assert_as_before(&fake);
    fake.send(Event::NetworkNotFound);
    pass(&mut client, 1).await;

    // Seen missing once, then nothing more.
    fake.access_point(CABIN, -50, Some(CABIN_KEY));
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 1).await;
    fake.remove_access_point(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 31).await;
    assert_eq!(state(&client), not_found);
    assert_as_before(&fake);
}

#[tokio::test(start_paused = true)]
async fn a_join_without_an_answer_ends() {
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    let searches = fake.count("SCAN");
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 29).await;
    assert_eq!(state(&client), Some(JoinState::Connecting));
    // A search would put off the join.
    assert_eq!(fake.count("SCAN"), searches);
    pass(&mut client, 2).await;
    assert_eq!(state(&client), Some(JoinState::Failed(JoinError::NoAnswer)));
    assert_as_before(&fake);
}

#[tokio::test(start_paused = true)]
async fn one_join_runs_at_a_time_and_a_cancel_ends_it() {
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    client.command(join("Other", None)).await;
    let ssids = client.view().join.as_ref().map(|j| j.ssid.clone());
    assert_eq!(ssids, Some(ssid(CABIN)));
    assert_eq!(fake.names(), [HOME, CABIN]);
    client.command(NetworkCommand::Cancel).await;
    assert_eq!(state(&client), None);
    pass(&mut client, 1).await;
    assert_as_before(&fake);
}

#[tokio::test(start_paused = true)]
async fn a_known_network_that_fails_is_kept_as_it_was() {
    let (fake, mut client) = at_home().await;
    let cabin = fake.saved(CABIN, Some("an old password"));
    for disabled in [true, false] {
        fake.state().networks[1].disabled = disabled;
        client.command(join(CABIN, None)).await;
        pass(&mut client, 1).await;
        let error = JoinError::WrongPassword;
        assert_eq!(state(&client), Some(JoinState::Failed(error)));
        assert_eq!(fake.joined().as_deref(), Some(HOME));
        let state = fake.state();
        assert_eq!(state.networks[1].id, cabin);
        assert_eq!(state.networks[1].disabled, disabled);
        assert!(!state.networks[0].disabled);
    }
}

#[tokio::test(start_paused = true)]
async fn without_a_network_before_the_service_chooses_again() {
    let fake = Fake::started();
    fake.saved(HOME, Some(HOME_KEY));
    fake.access_point(CABIN, -50, Some(CABIN_KEY));
    let mut client = Client::new(fake.clone());
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 1).await;
    client.command(join(CABIN, Some("not this one"))).await;
    fake.access_point(HOME, -65, Some(HOME_KEY));
    pass(&mut client, 1).await;
    assert_as_before(&fake);
}

#[tokio::test(start_paused = true)]
async fn a_join_the_service_refuses_changes_nothing() {
    let steps = [
        "ADD_NETWORK",
        "SET_NETWORK 1 ssid",
        "SET_NETWORK 1 psk",
        "SET_NETWORK 1 key_mgmt",
        "SELECT_NETWORK 1",
    ];
    for step in steps {
        let (fake, mut client) = at_home().await;
        fake.state().refuse = Some(step);
        client.command(join(CABIN, Some(CABIN_KEY))).await;
        let refused = Some(JoinState::Failed(JoinError::Refused));
        assert_eq!(state(&client), refused, "{step}");
        assert_as_before(&fake);
    }
    // What the search says of the network and what is asked do not agree.
    let (fake, mut client) = at_home().await;
    fake.access_point("Café", -50, None);
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 1).await;
    for command in [join(CABIN, None), join("Café", Some(CABIN_KEY))] {
        client.command(command).await;
        assert_eq!(state(&client), Some(JoinState::Failed(JoinError::Refused)));
    }
    assert_eq!(fake.count("ADD_NETWORK"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_network_left_without_a_name_is_not_saved() {
    let (fake, mut client) = at_home().await;
    // The service did what was asked, but its answer was lost.
    fake.saved("", None);
    let mut left = fake.state().networks.clone();
    left[1].disabled = true;
    fake.state().networks = left.clone();
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);

    fake.state().networks.extend(left.pop());
    client.command(NetworkCommand::Forget(ssid(CABIN))).await;
    assert_eq!(fake.saved_names(), [HOME]);
}

#[tokio::test(start_paused = true)]
async fn a_service_cut_at_any_step_starts_again_from_the_file_of_before() {
    let steps = [
        "ADD_NETWORK",
        "SET_NETWORK 1 psk",
        "SELECT_NETWORK 1",
        "ENABLE_NETWORK 0",
        "SAVE_CONFIG",
    ];
    for step in steps {
        let (fake, mut client) = at_home().await;
        let saved = fake.state().saved.clone();
        fake.state().stop_at = Some(step);
        client.command(join(CABIN, Some(CABIN_KEY))).await;
        pass(&mut client, 1).await;
        assert!(!client.view().ready, "{step}");
        assert_eq!(fake.state().saved, saved, "{step}");

        // The service comes back from that file, and the join is over.
        fake.start();
        pass(&mut client, 3).await;
        assert!(client.view().ready, "{step}");
        assert!(matches!(state(&client), Some(JoinState::Failed(_))));
        assert_as_before(&fake);
    }
}

/// The write of the file is the business of the service: a cut during it is not seen here.
#[tokio::test(start_paused = true)]
async fn a_power_cut_before_the_file_is_written_loses_only_the_join() {
    for step in ["ADD_NETWORK", "SELECT_NETWORK 1", "SAVE_CONFIG"] {
        let (fake, mut client) = at_home().await;
        fake.state().stop_at = Some(step);
        client.command(join(CABIN, Some(CABIN_KEY))).await;
        pass(&mut client, 1).await;
        drop(client);
        fake.start();
        let mut client = Client::new(fake.clone());
        client.start().await;
        client.command(NetworkCommand::Watch(Watch::State)).await;
        pass(&mut client, 1).await;
        assert_eq!(state(&client), None, "{step}");
        assert!(client.view().current.is_some(), "{step}");
        assert_as_before(&fake);
        assert_eq!(fake.count("RECONFIGURE"), 0, "{step}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_join_that_is_not_saved_is_told_and_can_be_saved_again() {
    let (fake, mut client) = at_home().await;
    fake.state().refuse = Some("SAVE_CONFIG");
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    assert_eq!(fake.joined().as_deref(), Some(CABIN));
    assert_eq!(fake.saved_names(), [HOME]);
    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));

    fake.state().refuse = None;
    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
    assert_eq!(fake.count("SELECT_NETWORK"), 1);
    let saves = fake.count("SAVE_CONFIG");
    client.command(join(CABIN, None)).await;
    assert_eq!(fake.count("SAVE_CONFIG"), saves);
}

#[tokio::test(start_paused = true)]
async fn a_join_not_saved_before_the_app_starts_again_is_saved_when_asked() {
    let (fake, mut client) = at_home().await;
    fake.state().refuse = Some("SAVE_CONFIG");
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    fake.state().refuse = None;

    let mut client = Client::new(fake.clone());
    client.start().await;
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 1).await;
    assert_eq!(fake.saved_names(), [HOME]);
    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
    assert_eq!(fake.count("RECONFIGURE"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_forget_whose_answer_is_lost_is_saved_when_asked_again() {
    let (fake, mut client) = at_home().await;
    client.command(join(HOME, None)).await;
    assert_eq!(fake.count("SAVE_CONFIG"), 1, "nothing left to save");
    fake.state().lose_reply = Some("REMOVE_NETWORK");
    client.command(NetworkCommand::Forget(ssid(HOME))).await;
    let failed = client.view().forget_failed.as_ref();
    assert_eq!(failed.map(|f| f.error), Some(ForgetError::Unavailable));
    assert!(fake.names().is_empty());
    assert_eq!(fake.saved_names(), [HOME]);

    fake.state().lose_reply = None;
    client.command(NetworkCommand::Forget(ssid(HOME))).await;
    assert_eq!(client.view().forget_failed, None);
    assert!(fake.saved_names().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_network_the_service_does_not_remove_is_not_forgotten() {
    let unavailable = Some(ForgetFailed {
        ssid: ssid(HOME),
        error: ForgetError::Unavailable,
    });
    let forget = || NetworkCommand::Forget(ssid(HOME));
    let (fake, mut client) = at_home().await;
    fake.saved(CABIN, Some(CABIN_KEY));
    fake.state().refuse = Some("REMOVE_NETWORK");
    client.command(forget()).await;
    assert_eq!(client.view().forget_failed, unavailable);
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
    assert_eq!(fake.count("SAVE_CONFIG"), 0);
    assert_eq!(fake.count("REASSOCIATE"), 0);
    fake.state().refuse = None;
    client.command(forget()).await;
    assert_eq!(client.view().forget_failed, None);
    assert_eq!(fake.saved_names(), [CABIN]);

    // Only the entry in use goes: the service still has to look for another network.
    let (fake, mut client) = at_home().await;
    fake.saved(CABIN, Some(CABIN_KEY));
    fake.saved(HOME, Some("an old password"));
    fake.state().refuse = Some("REMOVE_NETWORK 2");
    client.command(forget()).await;
    assert_eq!(client.view().forget_failed, unavailable);
    assert_eq!(fake.names(), [CABIN, HOME]);
    assert_eq!(fake.joined().as_deref(), Some(CABIN));
    assert_eq!(fake.saved_names(), [HOME, CABIN, HOME]);
    fake.state().refuse = None;
    client.command(forget()).await;
    assert_eq!(client.view().forget_failed, None);
    assert_eq!(fake.saved_names(), [CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_network_not_forgotten_for_good_is_told() {
    let failed = |error| {
        Some(ForgetFailed {
            ssid: ssid(HOME),
            error,
        })
    };
    let forget = || NetworkCommand::Forget(ssid(HOME));
    let (fake, mut client) = at_home().await;
    fake.state().refuse = Some("SAVE_CONFIG");
    client.command(forget()).await;
    let not_saved = failed(ForgetError::NotSaved);
    assert_eq!(client.view().forget_failed, not_saved);
    assert!(fake.names().is_empty());
    assert_eq!(fake.saved_names(), [HOME]);
    pass(&mut client, 60).await;
    assert_eq!(client.view().forget_failed, not_saved, "kept to be read");
    fake.state().refuse = None;
    client.command(forget()).await;
    assert_eq!(client.view().forget_failed, None);
    assert!(fake.saved_names().is_empty());

    // Asked while the service is not there.
    for dismiss in [
        NetworkCommand::Cancel,
        join(CABIN, Some(CABIN_KEY)),
        NetworkCommand::Watch(Watch::Nothing),
    ] {
        let (fake, mut client) = at_home().await;
        fake.stop();
        client.command(forget()).await;
        let unavailable = failed(ForgetError::Unavailable);
        assert_eq!(client.view().forget_failed, unavailable);
        client.command(dismiss).await;
        assert_eq!(client.view().forget_failed, None);
        fake.start();
        assert_eq!(fake.names(), [HOME]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_name_that_nothing_shows_is_not_added() {
    let (fake, mut client) = at_home().await;
    let not_found = Some(JoinState::Failed(JoinError::NotFound));
    for command in [join("Other", None), join("Other", Some(CABIN_KEY))] {
        client.command(command).await;
        assert_eq!(state(&client), not_found);
    }
    // In the list when it was shown, gone when it is pressed.
    fake.remove_access_point(CABIN);
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 1).await;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    assert_eq!(state(&client), not_found);
    assert_eq!(fake.count("ADD_NETWORK"), 0);
    assert_as_before(&fake);

    // A known one can be given another password from out of range.
    fake.saved(CABIN, Some("an old password"));
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    assert_eq!(state(&client), Some(JoinState::Connecting));
    assert_eq!(fake.count("ADD_NETWORK"), 1);
}

#[tokio::test(start_paused = true)]
async fn the_network_of_before_is_known_even_if_the_link_was_down() {
    for renumbered in [false, true] {
        let fake = Fake::started();
        fake.access_point("Shed", -40, None);
        fake.access_point(HOME, -65, Some(HOME_KEY));
        fake.access_point(CABIN, -50, Some(CABIN_KEY));
        fake.saved("Shed", None);
        fake.saved(HOME, Some(HOME_KEY));
        let mut client = Client::new(fake.clone());
        client.command(NetworkCommand::Watch(Watch::Networks)).await;
        pass(&mut client, 1).await;
        client.command(join(HOME, None)).await;
        pass(&mut client, 1).await;
        assert_eq!(fake.joined().as_deref(), Some(HOME));

        {
            let mut state = fake.state();
            state.current = None;
            state.completed = false;
            if renumbered {
                state.networks[0].id = 1;
                state.networks[1].id = 0;
            }
        }
        client.command(join(CABIN, Some("in the wood"))).await;
        pass(&mut client, 1).await;
        let wrong = Some(JoinState::Failed(JoinError::WrongPassword));
        assert_eq!(state(&client), wrong);
        assert_eq!(fake.joined().as_deref(), Some(HOME), "not the strongest");
    }
}

#[tokio::test(start_paused = true)]
async fn the_address_of_the_network_before_is_not_shown() {
    let shown = |client: &Client<Fake>| {
        let current = client.view().current.clone().unwrap();
        (current.ssid, current.address.map(|a| a.to_string()))
    };
    let on = |name: &str, address: Option<&str>| (ssid(name), address.map(str::to_owned));
    let (fake, mut client) = at_home().await;
    assert_eq!(shown(&client), on(HOME, Some("192.168.1.20")));
    fake.state().late_dhcp = true;

    // The new network gives another address.
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(shown(&client), on(CABIN, None));
    fake.state().address = Some("10.0.0.7");
    pass(&mut client, 6).await;
    assert_eq!(shown(&client), on(CABIN, Some("10.0.0.7")));

    // It gives the same one, after a time without any.
    client.command(join(HOME, None)).await;
    fake.state().address = None;
    pass(&mut client, 6).await;
    assert_eq!(shown(&client), on(HOME, None));
    fake.state().address = Some("10.0.0.7");
    pass(&mut client, 6).await;
    assert_eq!(shown(&client), on(HOME, Some("10.0.0.7")));

    // It gives the same one too fast to be seen without any, and through two networks.
    client.command(join(CABIN, None)).await;
    pass(&mut client, 5).await;
    client.command(join(HOME, None)).await;
    pass(&mut client, 9).await;
    assert_eq!(shown(&client), on(HOME, None));
    pass(&mut client, 6).await;
    assert_eq!(shown(&client), on(HOME, Some("10.0.0.7")));
}

#[tokio::test(start_paused = true)]
async fn an_address_is_still_the_right_one_after_a_time_without_a_screen() {
    async fn reopened(client: &mut Client<Fake>, away: u64) -> Option<(Ssid, Option<String>)> {
        client.command(NetworkCommand::Watch(Watch::Nothing)).await;
        pass(client, away).await;
        client.command(NetworkCommand::Watch(Watch::State)).await;
        pass(client, 1).await;
        let current = client.view().current.clone()?;
        Some((current.ssid, current.address.map(|a| a.to_string())))
    }
    let on = |name: &str, address: Option<&str>| Some((ssid(name), address.map(str::to_owned)));
    let (fake, mut client) = at_home().await;
    fake.state().late_dhcp = true;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(reopened(&mut client, 1).await, on(CABIN, None));
    // Past the delay, the new network gives the same one.
    let same = on(CABIN, Some("192.168.1.20"));
    assert_eq!(reopened(&mut client, 10).await, same);

    fake.state().address = Some("10.0.0.7");
    // It may be the one of a network seen by nobody.
    let other = on(CABIN, Some("10.0.0.7"));
    assert_eq!(reopened(&mut client, 1).await, on(CABIN, None));
    assert_eq!(reopened(&mut client, 10).await, other);

    // The service goes to another network by itself, and the DHCP client has not followed yet.
    fake.state().current = Some(0);
    assert_eq!(reopened(&mut client, 60).await, on(HOME, None));
    fake.state().address = Some("192.168.1.20");
    let home = on(HOME, Some("192.168.1.20"));
    assert_eq!(reopened(&mut client, 1).await, home);

    fake.state().current = None;
    fake.state().completed = false;
    assert_eq!(reopened(&mut client, 1).await, None);
}

#[tokio::test(start_paused = true)]
async fn an_address_read_late_is_not_taken_for_the_one_of_the_new_network() {
    let address = |client: &Client<Fake>| client.view().current.as_ref().unwrap().address;
    let watch = |watch| NetworkCommand::Watch(watch);
    let (fake, _) = at_home().await;
    fake.saved(CABIN, Some(CABIN_KEY));
    fake.state().address = None;
    let mut client = Client::new(fake.clone());
    client.command(watch(Watch::State)).await;
    pass(&mut client, 1).await;
    assert_eq!(address(&client), None);

    // The address of `HOME` comes once nobody looks, and stays on `CABIN` for a while.
    client.command(watch(Watch::Nothing)).await;
    fake.state().address = Some("192.168.1.20");
    fake.state().current = Some(1);
    client.command(watch(Watch::State)).await;
    pass(&mut client, 1).await;
    assert_eq!(address(&client), None);
    fake.state().address = Some("10.0.0.7");
    pass(&mut client, 6).await;
    assert_eq!(address(&client), "10.0.0.7".parse().ok());
}

#[tokio::test(start_paused = true)]
async fn the_address_of_a_network_left_again_before_the_screen_opens_is_not_shown() {
    let address = |client: &Client<Fake>| client.view().current.as_ref().unwrap().address;
    let watch = |watch| NetworkCommand::Watch(watch);
    let (fake, mut client) = at_home().await;
    // To `CABIN` and back with nobody looking: the interface still has the address of `CABIN`.
    client.command(watch(Watch::Nothing)).await;
    fake.state().address = Some("10.0.0.7");
    client.command(watch(Watch::State)).await;
    pass(&mut client, 1).await;
    assert_eq!(address(&client), None);
    fake.state().address = Some("192.168.1.20");
    pass(&mut client, 6).await;
    assert_eq!(address(&client), "192.168.1.20".parse().ok());

    // To `CABIN` with a screen, which closes before its address comes, and back.
    fake.state().late_dhcp = true;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    client.command(watch(Watch::Nothing)).await;
    fake.state().address = Some("10.0.0.7");
    fake.state().current = Some(0);
    client.command(watch(Watch::State)).await;
    pass(&mut client, 1).await;
    assert_eq!(address(&client), None);
}

#[tokio::test(start_paused = true)]
async fn an_address_held_back_before_the_screen_closed_does_not_let_the_next_one_through() {
    let address = |client: &Client<Fake>| client.view().current.as_ref().unwrap().address;
    let watch = |watch| NetworkCommand::Watch(watch);
    let (fake, mut client) = at_home().await;
    client.command(watch(Watch::Nothing)).await;
    fake.state().address = Some("10.0.0.7");
    client.command(watch(Watch::State)).await;
    pass(&mut client, 1).await;
    assert_eq!(address(&client), None);

    client.command(watch(Watch::Nothing)).await;
    pass(&mut client, 12).await;
    fake.state().address = Some("192.168.1.20");
    client.command(watch(Watch::State)).await;
    pass(&mut client, 1).await;
    assert_eq!(address(&client), None);
    pass(&mut client, 15).await;
    assert_eq!(address(&client), "192.168.1.20".parse().ok());
}

/// A join of `CABIN` cut by a silent service, which then refuses to read its file and all that
/// starts with `refuse`.
async fn cut_and_not_read_again(
    password: Option<&str>,
    refuse: &'static str,
) -> (Fake, Client<Fake>) {
    assert!("RECONFIGURE".starts_with(refuse));
    let (fake, mut client) = at_home().await;
    if password.is_none() {
        fake.saved(CABIN, Some("an old password"));
        let mut state = fake.state();
        state.networks[1].disabled = true;
        state.saved[1].disabled = true;
    }
    fake.silence(CABIN);
    client.command(join(CABIN, password)).await;
    fake.state().refuse = Some(refuse);
    fake.state().hung = true;
    client.command(NetworkCommand::Cancel).await;
    pass(&mut client, 70).await;
    fake.state().hung = false;
    pass(&mut client, 3).await;
    assert_eq!(fake.count("RECONFIGURE"), 1);
    (fake, client)
}

/// The same, and the service also refuses to remove `CABIN`, which it goes on trying to join.
async fn cut_and_not_removed() -> (Fake, Client<Fake>) {
    let (fake, client) = cut_and_not_read_again(Some(CABIN_KEY), "RE").await;
    assert_eq!(fake.names(), [HOME, CABIN]);
    assert_eq!(fake.count("REMOVE_NETWORK 1"), 1);
    (fake, client)
}

#[tokio::test(start_paused = true)]
async fn a_network_added_by_a_cut_join_is_not_saved_later() {
    let (fake, mut client) = cut_and_not_read_again(Some(CABIN_KEY), "RECONFIGURE").await;
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    assert_eq!(fake.names(), [HOME]);
    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("SAVE_CONFIG"), 1);
    assert_eq!(fake.saved_names(), [HOME]);
}

#[tokio::test(start_paused = true)]
async fn a_network_disabled_before_a_cut_join_is_disabled_again() {
    let (fake, mut client) = cut_and_not_read_again(None, "RECONFIGURE").await;
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    client.command(join(HOME, None)).await;
    assert_eq!(fake.count("SAVE_CONFIG"), 1);
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
    let saved = fake
        .state()
        .saved
        .iter()
        .map(|n| n.disabled)
        .collect::<Vec<_>>();
    assert_eq!(saved, [false, true]);
}

#[tokio::test(start_paused = true)]
async fn the_file_is_not_written_while_the_network_of_a_cut_join_cannot_be_removed() {
    let (fake, mut client) = cut_and_not_removed().await;
    client.command(join(HOME, None)).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    // Once per request, and not in between.
    pass(&mut client, 60).await;
    assert_eq!(fake.count("REMOVE_NETWORK 1"), 2);
    assert_eq!(fake.count("SAVE_CONFIG"), 0);
    assert_eq!(fake.saved_names(), [HOME]);

    fake.state().refuse = None;
    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_only_home(&fake);
    assert_eq!(fake.count("SAVE_CONFIG"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_network_that_could_not_be_removed_and_is_gone_does_not_block_a_save() {
    let (fake, mut client) = cut_and_not_removed().await;
    client.command(join(HOME, None)).await;
    pass(&mut client, 1).await;
    fake.state().networks.pop();
    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_only_home(&fake);
    assert_eq!(fake.count("REMOVE_NETWORK"), 2);
}

#[tokio::test(start_paused = true)]
async fn a_network_joined_after_one_that_could_not_be_removed_is_saved_without_it() {
    let (fake, mut client) = cut_and_not_removed().await;
    fake.access_point("Shed", -40, None);
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 1).await;
    client.command(join("Shed", None)).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    assert_eq!(fake.saved_names(), [HOME]);

    fake.state().refuse = None;
    client.command(join("Shed", None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, "Shed"]);
    assert_eq!(fake.joined().as_deref(), Some("Shed"));
}

#[tokio::test(start_paused = true)]
async fn a_network_that_could_not_be_removed_is_saved_once_the_user_joins_it() {
    let (fake, mut client) = cut_and_not_removed().await;
    fake.remove_access_point(CABIN);
    fake.access_point(CABIN, -50, Some(CABIN_KEY));
    client.command(join(CABIN, None)).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
    assert_eq!(fake.count("REMOVE_NETWORK"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_network_that_could_not_be_removed_is_not_cut_while_in_use() {
    let (fake, mut client) = cut_and_not_removed().await;
    fake.complete();
    fake.state().refuse = None;
    client
        .command(NetworkCommand::Forget(ssid("Nowhere")))
        .await;
    let failed = client.view().forget_failed.as_ref();
    assert_eq!(failed.map(|f| f.error), Some(ForgetError::NotSaved));
    assert_eq!(fake.joined().as_deref(), Some(CABIN));
    assert_eq!(fake.count("SAVE_CONFIG"), 0);

    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("REMOVE_NETWORK"), 1);
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_failed_join_whose_network_cannot_be_removed_is_not_saved() {
    let (fake, mut client) = at_home().await;
    // Nothing else is left to save.
    client.command(join(HOME, None)).await;
    assert_eq!(fake.count("SAVE_CONFIG"), 1);
    fake.state().refuse = Some("REMOVE_NETWORK");
    client.command(join(CABIN, Some("not this one"))).await;
    pass(&mut client, 1).await;
    let wrong = JoinState::Failed(JoinError::WrongPassword);
    assert_eq!(state(&client), Some(wrong));
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    client.command(NetworkCommand::Forget(ssid(HOME))).await;
    let failed = client.view().forget_failed.as_ref();
    assert_eq!(failed.map(|f| f.error), Some(ForgetError::Unavailable));
    assert_eq!(fake.count("SAVE_CONFIG"), 1);

    // The service goes to it by itself, and the user then asks for it.
    {
        let mut state = fake.state();
        state.networks[1].disabled = false;
        state.current = Some(1);
    }
    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_network_left_by_a_failed_join_is_written_once_the_user_asks_for_it() {
    let (fake, mut client) = at_home().await;
    // Nothing else is left to save.
    client.command(join(HOME, None)).await;
    fake.state().refuse = Some("REMOVE_NETWORK");
    client.command(join(CABIN, Some("not this one"))).await;
    pass(&mut client, 1).await;
    {
        let mut state = fake.state();
        state.networks[1].disabled = false;
        state.current = Some(1);
    }
    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("SAVE_CONFIG"), 2);
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_new_password_kept_by_a_join_cut_before_its_save_is_written_later() {
    let (fake, mut client) = at_home().await;
    // Nothing else is left to save.
    client.command(join(HOME, None)).await;
    fake.remove_access_point(HOME);
    fake.access_point(HOME, -65, Some("a new password"));
    fake.state().lose_reply = Some("REMOVE_NETWORK");
    client.command(join(HOME, Some("a new password"))).await;
    pass(&mut client, 1).await;
    {
        let mut state = fake.state();
        state.lose_reply = None;
        state.hung = true;
    }
    pass(&mut client, 40).await;
    fake.state().hung = false;
    pass(&mut client, 3).await;
    assert_eq!(fake.count("SAVE_CONFIG"), 1);

    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("SAVE_CONFIG"), 2);
    let state = fake.state();
    assert_eq!(state.saved[0].psk.as_deref(), Some(&b"a new password"[..]));
}

#[tokio::test(start_paused = true)]
async fn a_known_network_that_could_not_be_disabled_again_is_not_saved_as_enabled() {
    let fake = Fake::started();
    fake.access_point(CABIN, -50, Some(CABIN_KEY));
    fake.access_point("Shed", -60, None);
    fake.silence(CABIN);
    fake.saved(CABIN, Some(CABIN_KEY));
    {
        let mut state = fake.state();
        state.networks[0].disabled = true;
        state.saved[0].disabled = true;
        state.current = None;
    }
    let mut client = Client::new(fake.clone());
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 1).await;
    client.command(join(CABIN, None)).await;
    fake.state().refuse = Some("DISABLE_NETWORK");
    client.command(NetworkCommand::Cancel).await;
    assert_eq!(fake.count("DISABLE_NETWORK 0"), 1);

    client.command(join("Shed", None)).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    assert_eq!(fake.count("DISABLE_NETWORK 0"), 2);
    assert_eq!(fake.count("SAVE_CONFIG"), 0);

    fake.state().refuse = None;
    client.command(join("Shed", None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("REMOVE_NETWORK"), 0);
    assert_eq!(fake.saved_names(), [CABIN, "Shed"]);
    let state = fake.state();
    let saved: Vec<_> = state.saved.iter().map(|n| n.disabled).collect();
    assert_eq!(saved, [true, false]);
}

/// `HOME` joined with a new password from the network in use, its old entry removed, and the
/// service silent before it has written its file.
async fn cut_before_the_save(from: &str) -> (Fake, Client<Fake>) {
    let (fake, mut client) = at_home().await;
    if from == CABIN {
        client.command(join(CABIN, Some(CABIN_KEY))).await;
        pass(&mut client, 1).await;
        assert_eq!(state(&client), Some(JOINED));
    }
    fake.remove_access_point(HOME);
    fake.access_point(HOME, -65, Some("a new password"));
    let before = fake.state().saved.clone();
    fake.state().lose_reply = Some("SAVE_CONFIG");
    client.command(join(HOME, Some("a new password"))).await;
    pass(&mut client, 1).await;
    {
        let mut state = fake.state();
        state.saved = before;
        state.lose_reply = None;
        state.hung = true;
    }
    assert_eq!(fake.joined().as_deref(), Some(HOME));
    assert_eq!(fake.names().iter().filter(|n| *n == HOME).count(), 1);
    pass(&mut client, 40).await;
    let failed = JoinState::Failed(JoinError::NoAnswer);
    assert_eq!(state(&client), Some(failed));
    (fake, client)
}

#[tokio::test(start_paused = true)]
async fn the_network_in_use_is_not_removed_once_its_old_entry_is_gone() {
    for silence in [0, 60] {
        let (fake, mut client) = cut_before_the_save(HOME).await;
        pass(&mut client, silence).await;
        fake.state().refuse = Some("RECONFIGURE");
        fake.state().hung = false;
        pass(&mut client, 3).await;
        assert_eq!(fake.count("RECONFIGURE"), usize::from(silence > 0));
        assert_only_home(&fake);

        client.command(join(HOME, None)).await;
        assert_eq!(state(&client), Some(JOINED));
        assert_only_home(&fake);
        let state = fake.state();
        assert_eq!(state.saved[0].psk.as_deref(), Some(&b"a new password"[..]));
    }
}

#[tokio::test(start_paused = true)]
async fn a_network_whose_old_entry_is_gone_stays_enabled_when_another_is_put_back() {
    for silence in [0, 60] {
        let (fake, mut client) = cut_before_the_save(CABIN).await;
        fake.state().refuse = Some("RECONFIGURE");
        fake.state().hung = false;
        if silence > 0 {
            // `CABIN` is selected again, which disables `HOME`, but no answer ever tells it.
            fake.state().lose_reply = Some("SELECT_NETWORK");
            pass(&mut client, silence / 2).await;
            assert!(fake.state().networks[1].disabled);
            pass(&mut client, silence / 2).await;
            fake.state().lose_reply = None;
        }
        pass(&mut client, 3).await;
        assert_eq!(fake.count("RECONFIGURE"), usize::from(silence > 0));
        assert_eq!(fake.names(), [CABIN, HOME]);
        assert_eq!(fake.joined().as_deref(), Some(CABIN));
        assert!(fake.state().networks.iter().all(|n| !n.disabled));
        client.command(join(CABIN, None)).await;
        assert_eq!(state(&client), Some(JOINED));
        assert_eq!(fake.saved_names(), [CABIN, HOME]);
    }
}

/// A nameless entry left by a lost answer, and the app knows of no join to undo.
async fn with_a_nameless_entry() -> (Fake, Client<Fake>) {
    let (fake, mut client) = at_home().await;
    fake.state().lose_reply = Some("ADD_NETWORK");
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    fake.state().lose_reply = None;
    assert_eq!(fake.state().networks.len(), 2);
    (fake, client)
}

#[tokio::test(start_paused = true)]
async fn a_nameless_entry_is_not_saved() {
    let forget = NetworkCommand::Forget(ssid("Nowhere"));
    for command in [join(HOME, None), forget] {
        let (fake, mut client) = with_a_nameless_entry().await;
        client.command(command).await;
        assert_eq!(client.view().forget_failed, None);
        assert_eq!(fake.count("SAVE_CONFIG"), 1);
        assert_only_home(&fake);
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_network_is_saved_without_the_nameless_entry() {
    let (fake, mut client) = with_a_nameless_entry().await;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.names(), [HOME, CABIN]);
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_new_network_is_not_saved_with_a_nameless_entry_that_cannot_be_removed() {
    let (fake, mut client) = with_a_nameless_entry().await;
    fake.state().refuse = Some("REMOVE_NETWORK");
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    assert_eq!(fake.joined().as_deref(), Some(CABIN));
    assert_eq!(fake.count("SAVE_CONFIG"), 0);
    assert_eq!(fake.saved_names(), [HOME]);

    fake.state().refuse = None;
    client.command(join(CABIN, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_nameless_network_enabled_before_a_join_is_kept() {
    let (fake, mut client) = at_home().await;
    fake.saved("", None);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, "", CABIN]);
    assert!(fake.state().saved.iter().all(|n| !n.disabled));
}

#[tokio::test(start_paused = true)]
async fn the_file_is_not_written_while_a_nameless_entry_cannot_be_removed() {
    let (fake, mut client) = with_a_nameless_entry().await;
    fake.state().refuse = Some("REMOVE_NETWORK");
    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED_UNSAVED));
    client
        .command(NetworkCommand::Forget(ssid("Nowhere")))
        .await;
    let failed = client.view().forget_failed.as_ref();
    assert_eq!(failed.map(|f| f.error), Some(ForgetError::NotSaved));
    assert_eq!(fake.count("SAVE_CONFIG"), 0);
    assert_eq!(fake.saved_names(), [HOME]);

    // The answer to a removal is lost in the middle of the same work.
    fake.state().refuse = None;
    fake.state().lose_reply = Some("REMOVE_NETWORK");
    client.command(join(HOME, None)).await;
    assert_eq!(fake.count("SAVE_CONFIG"), 0);
    fake.state().lose_reply = None;
    client.command(join(HOME, None)).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.count("SAVE_CONFIG"), 1);
    assert_eq!(fake.saved_names(), [HOME]);
}

#[tokio::test(start_paused = true)]
async fn the_network_to_put_back_is_an_enabled_one_of_its_name() {
    let fake = Fake::started();
    fake.access_point(HOME, -65, Some(HOME_KEY));
    fake.access_point(CABIN, -50, Some(CABIN_KEY));
    fake.saved(HOME, Some("an old password"));
    fake.saved(HOME, Some(HOME_KEY));
    fake.state().current = Some(1);
    fake.state().completed = true;
    let mut client = Client::new(fake.clone());
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 1).await;
    {
        let mut state = fake.state();
        state.current = None;
        state.completed = false;
        // A service that has restarted numbers its networks again.
        state.networks[0].disabled = true;
        state.networks[0].id = 5;
        state.networks[1].id = 6;
    }
    client.command(join(CABIN, Some("in the wood"))).await;
    pass(&mut client, 1).await;
    assert_eq!(fake.count("SELECT_NETWORK 6"), 1);
    assert_eq!(fake.count("SELECT_NETWORK 5"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_join_and_a_forget_that_work_send_the_same_commands() {
    let (fake, mut client) = at_home().await;
    let changes = |fake: &Fake| {
        let state = fake.state();
        let commands = state.commands.iter();
        let read = ["STATUS", "LIST_NETWORKS", "SIGNAL_POLL", "SCAN"];
        let changes = commands.filter(|c| !read.iter().any(|r| c.starts_with(r)));
        changes.cloned().collect::<Vec<_>>()
    };
    fake.state().commands.clear();
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 1).await;
    let joined = [
        "ADD_NETWORK",
        "SET_NETWORK 1 ssid 436162696e",
        "SET_NETWORK 1 psk \"in the woods\"",
        "SET_NETWORK 1 key_mgmt WPA-PSK",
        "SELECT_NETWORK 1",
        "ENABLE_NETWORK 0 no-connect",
        "SAVE_CONFIG",
    ];
    assert_eq!(changes(&fake), joined);
    fake.state().commands.clear();
    client.command(NetworkCommand::Forget(ssid(CABIN))).await;
    assert_eq!(
        changes(&fake),
        ["REMOVE_NETWORK 1", "SAVE_CONFIG", "REASSOCIATE"]
    );
}

#[tokio::test(start_paused = true)]
async fn networks_left_disabled_by_a_long_silence_are_read_again_once() {
    for known in [false, true] {
        let (fake, mut client) = at_home().await;
        if known {
            fake.saved(CABIN, Some(CABIN_KEY));
            let mut state = fake.state();
            state.networks[1].disabled = true;
            state.saved[1].disabled = true;
        }
        let saved = fake.state().saved.clone();
        fake.silence(CABIN);
        let password = (!known).then_some(CABIN_KEY);
        client.command(join(CABIN, password)).await;
        fake.state().hung = true;
        client.command(NetworkCommand::Cancel).await;
        pass(&mut client, 70).await;
        assert_eq!(fake.joined(), None);
        fake.state().hung = false;
        pass(&mut client, 3).await;
        assert_eq!(fake.joined().as_deref(), Some(HOME));
        assert_eq!(fake.state().networks, saved);
        assert_eq!(fake.count("RECONFIGURE"), 1);

        // What a join did not disable is not a reason to cut the link.
        fake.saved("Shed", None);
        fake.state().networks.last_mut().unwrap().disabled = true;
        fake.state().hung = true;
        pass(&mut client, 70).await;
        fake.state().hung = false;
        pass(&mut client, 10).await;
        assert!(client.view().ready);
        assert_eq!(fake.count("RECONFIGURE"), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn networks_left_disabled_are_enabled_if_the_file_cannot_be_read_again() {
    let disabled = |fake: &Fake| {
        let state = fake.state();
        let networks = state.networks.iter();
        networks.map(|n| n.disabled).collect::<Vec<_>>()
    };
    for restarted in [false, true] {
        let (fake, mut client) = at_home().await;
        // One that the join did not disable, or that it left without a name.
        fake.saved("Shed", None);
        {
            let mut state = fake.state();
            let shed = state.networks.last_mut().unwrap();
            shed.disabled = true;
            if restarted {
                shed.ssid.clear();
            }
        }
        fake.remove_access_point(CABIN);
        client.command(join(CABIN, Some(CABIN_KEY))).await;
        assert_eq!(disabled(&fake), [true, true, false]);
        fake.state().refuse = Some("RECONFIGURE");
        if restarted {
            client = Client::new(fake.clone());
            client.start().await;
            client.command(NetworkCommand::Watch(Watch::State)).await;
        } else {
            fake.state().hung = true;
            client.command(NetworkCommand::Cancel).await;
            pass(&mut client, 70).await;
            fake.state().hung = false;
        }
        pass(&mut client, 3).await;
        // Only a join the app still knows of can be told from the rest and removed.
        let left: &[bool] = if restarted {
            &[false, true, false]
        } else {
            &[false, true]
        };
        assert_eq!(disabled(&fake), left);
        assert_eq!(fake.joined().as_deref(), Some(HOME));

        // Once, even if the service is lost and found again.
        fake.state().hung = true;
        pass(&mut client, 70).await;
        fake.state().hung = false;
        pass(&mut client, 70).await;
        assert!(client.view().ready);
        assert_eq!(fake.count("RECONFIGURE"), 1);

        // The service still holds what its file does not.
        client.command(join(HOME, None)).await;
        assert_eq!(fake.count("SAVE_CONFIG"), 1);
        let saved: &[&str] = if restarted {
            &[HOME, CABIN]
        } else {
            &[HOME, "Shed"]
        };
        assert_eq!(fake.saved_names(), saved);
    }
}

#[tokio::test(start_paused = true)]
async fn a_first_contact_that_fails_does_not_leave_networks_disabled() {
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    fake.state().hung = true;
    let mut client = Client::new(fake.clone());
    client.start().await;
    fake.state().hung = false;
    client.command(NetworkCommand::Watch(Watch::State)).await;
    pass(&mut client, 3).await;
    assert_as_before(&fake);
    assert_eq!(fake.count("RECONFIGURE"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_network_put_aside_by_the_service_is_not_out_of_range() {
    let no_answer = Some(JoinState::Failed(JoinError::NoAnswer));
    for lost in [false, true] {
        for searches in [1, 5] {
            let (fake, mut client) = at_home().await;
            fake.silence(CABIN);
            client.command(join(CABIN, Some(CABIN_KEY))).await;
            pass(&mut client, 1).await;
            // Another network put aside says nothing of this one.
            fake.send(Event::Held { id: 7 });
            fake.state().mute = lost;
            fake.hold(CABIN);
            fake.state().mute = false;
            for _ in 0..searches {
                fake.send(Event::NetworkNotFound);
                pass(&mut client, 1).await;
            }
            assert_eq!(state(&client), Some(JoinState::Connecting));
            pass(&mut client, 31).await;
            assert_eq!(state(&client), no_answer, "{lost} {searches}");
            assert_as_before(&fake);
        }
    }
    // Nothing can be said of a service that does not answer at the end.
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    fake.send(Event::NetworkNotFound);
    pass(&mut client, 29).await;
    fake.state().hung = true;
    pass(&mut client, 2).await;
    assert_eq!(state(&client), no_answer);
    assert!(!client.view().ready);
}

#[tokio::test(start_paused = true)]
async fn a_slow_connection_is_waited_for() {
    let (fake, mut client) = at_home().await;
    fake.state().slow = true;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 20).await;
    assert_eq!(state(&client), Some(JoinState::Connecting));
    assert_eq!(fake.saved_names(), [HOME]);
    fake.complete();
    pass(&mut client, 1).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);
}

#[tokio::test(start_paused = true)]
async fn a_service_that_starts_late_or_restarts_is_read_again() {
    let fake = Fake::default();
    fake.access_point(HOME, -65, Some(HOME_KEY));
    let mut client = Client::new(fake.clone());
    client.start().await;
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 10).await;
    assert!(!client.view().ready);
    client.command(join(HOME, Some(HOME_KEY))).await;
    let unavailable = Some(JoinState::Failed(JoinError::Unavailable));
    assert_eq!(state(&client), unavailable);
    client.command(NetworkCommand::Cancel).await;

    fake.start();
    fake.saved(HOME, Some(HOME_KEY));
    pass(&mut client, 3).await;
    assert!(client.view().ready);
    assert!(client.view().current.is_some());
    assert!(client.view().networks.is_some());

    // It says goodbye, or not.
    for goodbye in [true, false] {
        if goodbye {
            fake.send(Event::Terminating);
            pass(&mut client, 1).await;
        }
        fake.stop();
        pass(&mut client, 3).await;
        assert!(!client.view().ready);
        assert_eq!(client.view().current, None);
        fake.start();
        pass(&mut client, 3).await;
        assert!(client.view().ready);
        assert!(client.view().current.is_some());
    }
}

#[tokio::test(start_paused = true)]
async fn a_service_gone_during_a_failed_join_is_put_back_later() {
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    fake.state().stop_at = Some("REMOVE_NETWORK");
    client.command(NetworkCommand::Watch(Watch::Nothing)).await;
    client.command(NetworkCommand::Cancel).await;
    fake.start();
    pass(&mut client, 5).await;
    assert_as_before(&fake);

    // A service that never comes back is not waited for all the time.
    client.command(NetworkCommand::Watch(Watch::Networks)).await;
    pass(&mut client, 1).await;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    client.command(NetworkCommand::Watch(Watch::Nothing)).await;
    fake.stop();
    pass(&mut client, 120).await;
    fake.start();
    let sent = fake.state().commands.len();
    pass(&mut client, 3600).await;
    assert_eq!(fake.state().commands.len(), sent);
}

#[tokio::test(start_paused = true)]
async fn lost_events_only_delay_the_state() {
    let (fake, mut client) = at_home().await;
    fake.state().mute = true;
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    pass(&mut client, 3).await;
    assert_eq!(state(&client), Some(JOINED));
    assert_eq!(fake.saved_names(), [HOME, CABIN]);

    {
        let mut state = fake.state();
        state.current = None;
        state.completed = false;
    }
    pass(&mut client, 6).await;
    assert_eq!(client.view().current, None);
}

#[tokio::test(start_paused = true)]
async fn forgetting_removes_every_entry_and_joins_another_network() {
    let (fake, mut client) = at_home().await;
    fake.saved(CABIN, Some(CABIN_KEY));
    fake.saved(HOME, Some("an old password"));
    client.command(join(HOME, None)).await;
    pass(&mut client, 1).await;
    client.command(NetworkCommand::Forget(ssid(HOME))).await;
    assert_eq!(state(&client), None);
    pass(&mut client, 1).await;
    assert_eq!(fake.saved_names(), [CABIN]);
    assert_eq!(fake.joined().as_deref(), Some(CABIN));
    let current = client.view().current.as_ref();
    assert_eq!(current.map(|c| &c.ssid), Some(&ssid(CABIN)));

    let saves = fake.count("SAVE_CONFIG");
    client.command(NetworkCommand::Forget(ssid("Other"))).await;
    assert_eq!(fake.count("SAVE_CONFIG"), saves);
}

#[tokio::test(start_paused = true)]
async fn forgetting_during_a_join_ends_it_first() {
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    client.command(NetworkCommand::Forget(ssid(CABIN))).await;
    pass(&mut client, 1).await;
    assert_eq!(state(&client), None);
    assert_only_home(&fake);
}

#[tokio::test(start_paused = true)]
async fn a_join_cut_by_a_stop_of_the_app_is_dropped_at_the_next_start() {
    let (fake, mut client) = at_home().await;
    fake.silence(CABIN);
    client.command(join(CABIN, Some(CABIN_KEY))).await;
    drop(client);
    assert_eq!(fake.joined(), None);
    let mut client = Client::new(fake.clone());
    client.start().await;
    assert_as_before(&fake);
    // Nothing else is reloaded: it drops the connection.
    client.start().await;
    assert_eq!(fake.count("RECONFIGURE"), 1);
    // The service holds what its file does.
    client.command(join(HOME, None)).await;
    assert_as_before(&fake);
}

#[tokio::test(start_paused = true)]
async fn a_long_list_of_networks_is_read_whole_and_bounded() {
    let (fake, mut client) = at_home().await;
    for i in 0..600 {
        fake.saved(format!("A name of thirty-two bytes {i:05}"), None);
    }
    client.command(NetworkCommand::Watch(Watch::State)).await;
    let before = fake.count("LIST_NETWORKS LAST_ID=");
    pass(&mut client, 5).await;
    let pages = fake.count("LIST_NETWORKS LAST_ID=") - before;
    assert!((1..=4).contains(&pages), "{pages}");
}

#[tokio::test(start_paused = true)]
async fn a_crowd_of_access_points_is_bounded() {
    let (fake, mut client) = at_home().await;
    for i in 0..1000 {
        fake.access_point(format!("Crowd {i}"), -40, None);
    }
    let pages = fake.count("BSS");
    client.command(NetworkCommand::Search).await;
    pass(&mut client, 1).await;
    assert_eq!(fake.count("BSS") - pages, 128);
    assert_eq!(client.view().networks.as_ref().map(Vec::len), Some(64));
}

thread_local! {
    static LOG: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Keeps all that each thread logs. Global, because a scoped subscriber misses the messages
/// that a test without one has reached first.
struct Log;

impl Visit for Log {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        LOG.with_borrow_mut(|log| log.push_str(&format!("{field}={value:?}\n")));
    }
}

impl tracing::Subscriber for Log {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut Log);
    }
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

#[tokio::test(start_paused = true)]
async fn neither_a_password_nor_a_name_is_ever_logged() {
    tracing::subscriber::set_global_default(Log).unwrap();
    tracing::callsite::rebuild_interest_cache();
    let (fake, mut client) = at_home().await;
    for refuse in [
        None,
        Some("SET_NETWORK 1 psk"),
        Some("SET_NETWORK 1 ssid"),
        Some("SELECT_NETWORK"),
    ] {
        fake.state().refuse = refuse;
        let command = join(CABIN, Some("in the wood"));
        assert!(!format!("{command:?}").contains("wood"));
        client.command(command).await;
        assert!(!format!("{:?}", client.view()).contains("wood"));
        pass(&mut client, 1).await;
    }
    let log = LOG.take();
    assert!(log.contains("WrongPassword") && log.contains("SET_NETWORK"));
    for secret in ["wood", "Cabin", "436162696e", "Home"] {
        assert!(!log.contains(secret), "{log}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_screens_get_a_state_only_when_it_changes() {
    let fake = Fake::started();
    fake.access_point(HOME, -65, Some(HOME_KEY));
    let views: Arc<Mutex<Vec<NetworkView>>> = Arc::default();
    let cable = Arc::new(Mutex::new((Wired::NoCable, 0)));
    let (commands, queue) = mpsc::channel(8);
    let (posted, plug) = (views.clone(), cable.clone());
    let service = tokio::spawn(run(
        Some(Client::new(fake.clone())),
        Some(move || {
            let mut cable = plug.lock().unwrap();
            cable.1 += 1;
            cable.0
        }),
        queue,
        move |view| posted.lock().unwrap().push(view),
    ));
    let last = || views.lock().unwrap().last().cloned().unwrap();
    sleep(Duration::from_secs(60)).await;
    assert_eq!(cable.lock().unwrap().1, 1);
    assert_eq!(last().wired, Some(Wired::NoCable));

    commands
        .send(NetworkCommand::Watch(Watch::Networks))
        .await
        .unwrap();
    sleep(Duration::from_secs(1)).await;
    commands.send(join(HOME, Some(HOME_KEY))).await.unwrap();
    sleep(Duration::from_secs(1)).await;
    let wifi = last().wifi.unwrap();
    assert_eq!(wifi.join.map(|j| j.state), Some(JOINED));
    let connected = Wired::Connected {
        address: "10.0.0.5".parse().ok(),
        mac: None,
    };
    cable.lock().unwrap().0 = connected;
    sleep(Duration::from_secs(3)).await;
    assert_eq!(last().wired, Some(connected));

    let count = views.lock().unwrap().len();
    commands
        .send(NetworkCommand::Watch(Watch::State))
        .await
        .unwrap();
    sleep(Duration::from_secs(60)).await;
    assert_eq!(views.lock().unwrap().len(), count + 1);
    drop(commands);
    service.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_desktop_without_wifi_answers_no_command() {
    let views: Arc<Mutex<Vec<NetworkView>>> = Arc::default();
    let posted = views.clone();
    let (commands, queue) = mpsc::channel(8);
    let service = tokio::spawn(run(
        None::<Client<Fake>>,
        None::<fn() -> Wired>,
        queue,
        move |view| posted.lock().unwrap().push(view),
    ));
    let watch = NetworkCommand::Watch(Watch::Networks);
    for command in [watch, NetworkCommand::Search, join(HOME, None)] {
        commands.send(command).await.unwrap();
    }
    sleep(Duration::from_secs(10)).await;
    drop(commands);
    service.await.unwrap();
    assert_eq!(*views.lock().unwrap(), [NetworkView::default()]);
}

#[tokio::test(start_paused = true)]
async fn a_computer_is_read_again_only_while_a_screen_watches() {
    let host = |last: u8| Host {
        address: [192, 0, 2, last].into(),
        mac: Some(Mac([2, 0, 0, 0, 0, last])),
    };
    let now = Arc::new(Mutex::new((None, 0)));
    let views: Arc<Mutex<Vec<NetworkView>>> = Arc::default();
    let (commands, queue) = mpsc::channel(COMMAND_QUEUE);
    let (reads, posted) = (now.clone(), views.clone());
    let read = move || {
        let mut now = reads.lock().unwrap();
        now.1 += 1;
        now.0
    };
    let service = tokio::spawn(follow_host(read, queue, move |view| {
        posted.lock().unwrap().push(view)
    }));
    let hosts = || -> Vec<_> { views.lock().unwrap().iter().map(|v| v.host).collect() };
    sleep(Duration::from_secs(60)).await;
    assert_eq!((hosts(), now.lock().unwrap().1), (vec![None], 1));

    now.lock().unwrap().0 = Some(host(20));
    let watch = |watch| commands.send(NetworkCommand::Watch(watch));
    watch(Watch::State).await.unwrap();
    commands.send(NetworkCommand::Search).await.unwrap();
    sleep(Duration::from_millis(10)).await;
    assert_eq!(hosts(), [None, Some(host(20))], "at once");
    now.lock().unwrap().0 = Some(host(21));
    sleep(Duration::from_secs(3)).await;
    assert_eq!(hosts(), [None, Some(host(20)), Some(host(21))]);

    watch(Watch::Nothing).await.unwrap();
    now.lock().unwrap().0 = None;
    let count = now.lock().unwrap().1;
    sleep(Duration::from_secs(60)).await;
    assert_eq!((hosts().len(), now.lock().unwrap().1), (3, count));
    drop(commands);
    service.await.unwrap();
}
