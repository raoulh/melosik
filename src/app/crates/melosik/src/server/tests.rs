use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::*;
use crate::alarm::server_news;
use crate::tests::config;

const MAC: Mac = Mac([2, 0, 0, 0, 0, 1]);
const OLD: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 1);
const NEW: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 2);

/// One question to the network, answered by the test.
enum Asked {
    List(oneshot::Sender<Vec<ListedServer>>),
    Probe(ServerAddress, oneshot::Sender<Option<Ipv4Addr>>),
    Name(Ipv4Addr, oneshot::Sender<Option<String>>),
}

struct Fake(UnboundedSender<Asked>);

impl Fake {
    fn ask<T: Send + 'static>(&self, asked: impl FnOnce(oneshot::Sender<T>) -> Asked) -> Answer<T> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(asked(tx));
        Box::pin(async move {
            match rx.await {
                Ok(answer) => answer,
                Err(_) => pending().await,
            }
        })
    }
}

impl Network for Fake {
    fn list(&self) -> Answer<Vec<ListedServer>> {
        self.ask(Asked::List)
    }

    fn probe(&self, server: &ServerAddress) -> Answer<Option<Ipv4Addr>> {
        let server = server.clone();
        self.ask(|tx| Asked::Probe(server, tx))
    }

    fn name(&self, ip: Ipv4Addr) -> Answer<Option<String>> {
        self.ask(|tx| Asked::Name(ip, tx))
    }
}

struct Bench {
    commands: mpsc::Sender<ServerCommand>,
    asked: UnboundedReceiver<Asked>,
    target: watch::Receiver<ServerTarget>,
    joined: watch::Sender<Option<Ipv4Addr>>,
    search_again: watch::Receiver<()>,
    next_search: watch::Sender<Option<NextSearch>>,
    alarm: TellAlarm,
    posts: UnboundedReceiver<ServerView>,
    task: JoinHandle<()>,
}

fn start(target: ServerTarget, joined: Option<Ipv4Addr>, locked: bool) -> Bench {
    let (commands, commands_rx) = mpsc::channel(SERVER_QUEUE);
    let (ask, asked) = unbounded_channel();
    let (target, target_rx) = watch::channel(target);
    let (joined, joined_rx) = watch::channel(joined);
    let (search_again, again_rx) = watch::channel(());
    let (next_search, next_rx) = watch::channel(None);
    let (post, posts) = unbounded_channel();
    let (alarm, _) = server_news();
    let links = Links {
        target,
        joined: joined_rx,
        search_again,
        next_search: next_rx,
        alarm: alarm.clone(),
        locked,
        http_port: 9000,
    };
    let task = tokio::spawn(run(commands_rx, Fake(ask), links, move |u| {
        if let UiUpdate::Server(view) = u {
            let _ = post.send(view);
        }
    }));
    Bench {
        commands,
        asked,
        target: target_rx,
        joined,
        search_again: again_rx,
        next_search,
        alarm,
        posts,
        task,
    }
}

impl Bench {
    async fn send(&self, command: ServerCommand) {
        self.commands.send(command).await.unwrap();
    }

    async fn choose(&self, attempt: u32, server: Option<ServerAddress>) {
        self.send(ServerCommand::Choose { attempt, server }).await;
    }

    async fn view(&mut self) -> ServerView {
        soon(self.posts.recv()).await
    }

    async fn list(&mut self) -> oneshot::Sender<Vec<ListedServer>> {
        match soon(self.asked.recv()).await {
            Asked::List(tx) => tx,
            _ => panic!("no list asked"),
        }
    }

    async fn probe(&mut self, of: &ServerAddress) -> oneshot::Sender<Option<Ipv4Addr>> {
        match soon(self.asked.recv()).await {
            Asked::Probe(server, tx) => {
                assert_eq!(server, *of);
                tx
            }
            _ => panic!("no probe asked"),
        }
    }

    async fn name(&mut self, of: Ipv4Addr) -> oneshot::Sender<Option<String>> {
        match soon(self.asked.recv()).await {
            Asked::Name(ip, tx) => {
                assert_eq!(ip, of);
                tx
            }
            _ => panic!("no name asked"),
        }
    }

    /// Lets the task take everything it was sent.
    async fn settle(&self) {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }
}

/// Fails instead of hanging when the task has nothing to say.
async fn soon<T>(next: impl Future<Output = Option<T>>) -> T {
    let next = timeout(Duration::from_secs(20), next).await;
    next.expect("nothing came").unwrap()
}

fn address(host: &str, port: u16) -> ServerAddress {
    ServerAddress {
        host: host.into(),
        port,
    }
}

fn at(ip: Ipv4Addr, port: u16, name: &str) -> ListedServer {
    ListedServer {
        name: name.into(),
        address: address(&ip.to_string(), port),
    }
}

fn outcome(view: &ServerView) -> Option<(u32, ServerOutcome)> {
    view.outcome.clone()
}

#[tokio::test]
async fn a_search_lists_the_servers_and_wakes_the_player() {
    let mut b = start(ServerTarget::default(), None, false);
    assert_eq!(b.view().await, ServerView::default());
    b.next_search.send_replace(Some(NextSearch::Running));
    assert_eq!(b.view().await.missing, Some(NextSearch::Running));
    b.search_again.borrow_and_update();
    b.send(ServerCommand::Search).await;
    let view = b.view().await;
    assert!(view.searching && view.found.is_empty());
    assert!(b.search_again.has_changed().unwrap());
    let answer = b.list().await;
    // A second touch does not start a second list.
    b.send(ServerCommand::Search).await;
    b.settle().await;
    assert!(b.asked.try_recv().is_err());
    answer.send(vec![at(OLD, 9000, "Attic")]).unwrap();
    let view = b.view().await;
    assert!(!view.searching);
    assert_eq!(view.found, [at(OLD, 9000, "Attic")]);
    drop(b.commands);
    b.task.await.unwrap();
}

#[tokio::test]
async fn the_name_of_the_server_the_player_found_is_asked_once() {
    let mut b = start(ServerTarget::default(), None, false);
    b.view().await;
    b.joined.send_replace(Some(OLD));
    let answer = b.name(OLD).await;
    assert_eq!(b.view().await.joined, Some(at(OLD, 9000, "")));
    answer.send(Some("Attic".into())).unwrap();
    assert_eq!(b.view().await.joined, Some(at(OLD, 9000, "Attic")));
    b.joined.send_replace(None);
    assert_eq!(b.view().await.joined, None);
    b.joined.send_replace(Some(OLD));
    assert_eq!(b.view().await.joined, Some(at(OLD, 9000, "Attic")));
    assert!(b.asked.try_recv().is_err());
}

#[tokio::test]
async fn a_late_join_of_the_old_server_does_not_show_it_again() {
    let mut b = start(ServerTarget::default(), None, false);
    b.view().await;
    let new = at(NEW, 9000, "Cellar");
    b.choose(7, Some(new.address.clone())).await;
    b.probe(&new.address).await.send(Some(NEW)).unwrap();
    b.name(NEW).await.send(Some("Cellar".into())).unwrap();
    assert_eq!(b.view().await.joined, Some(new.clone()));
    b.joined.send_replace(Some(OLD));
    b.settle().await;
    b.joined.send_replace(Some(NEW));
    b.settle().await;
    assert!(b.posts.try_recv().is_err(), "nothing new to show");
    // Moved by the server itself.
    b.joined.send_replace(Some(OLD));
    b.name(OLD).await.send(None).unwrap();
    assert_eq!(b.view().await.joined.unwrap().name, "");
}

#[tokio::test]
async fn the_server_joined_in_place_of_the_one_found_is_shown() {
    let mut b = start(ServerTarget::default(), None, false);
    b.view().await;
    b.choose(8, None).await;
    let found = at(NEW, 9000, "Cellar");
    b.list().await.send(vec![found.clone()]).unwrap();
    assert_eq!(b.view().await.joined, Some(found));
    b.joined.send_replace(Some(OLD));
    b.name(OLD).await.send(Some("Attic".into())).unwrap();
    b.settle().await;
    let mut last = b.view().await;
    while let Ok(view) = b.posts.try_recv() {
        last = view;
    }
    assert_eq!(last.joined, Some(at(OLD, 9000, "Attic")));
}

#[tokio::test]
async fn a_server_is_left_only_once_the_new_one_has_answered() {
    let mut b = start(ServerTarget::default(), Some(OLD), false);
    b.name(OLD).await.send(Some("Attic".into())).unwrap();
    b.view().await;
    b.view().await;
    let new = address("nas.lan", 9001);
    b.choose(7, Some(new.clone())).await;
    let answer = b.probe(&new).await;
    assert_eq!(*b.target.borrow(), ServerTarget::default());
    answer.send(Some(NEW)).unwrap();
    let view = b.view().await;
    let connected = ServerOutcome::Connected("nas.lan:9001".into());
    assert_eq!(outcome(&view), Some((7, connected)));
    assert_eq!(view.chosen, Some(new.clone()));
    // The player still holds the old one: it is not shown under the new address.
    assert_eq!(
        view.joined,
        Some(ListedServer {
            name: String::new(),
            address: new.clone()
        })
    );
    let target = ServerTarget {
        address: Some(new),
        answered: Some(NEW),
    };
    assert_eq!(*b.target.borrow(), target);
    b.name(NEW).await.send(Some("Cellar".into())).unwrap();
    assert_eq!(b.view().await.joined.unwrap().name, "Cellar");
    b.joined.send_replace(None);
    b.joined.send_replace(Some(NEW));
    b.settle().await;
    assert!(b.posts.try_recv().is_err(), "nothing new to show");
}

#[tokio::test]
async fn a_server_chosen_while_none_was_found_ends_the_countdown_with_its_outcome() {
    let mut b = start(ServerTarget::default(), None, false);
    b.view().await;
    let next = Some(NextSearch::At(std::time::Instant::now()));
    b.next_search.send_replace(next);
    assert_eq!(b.view().await.missing, next);
    let new = address("nas.lan", 9000);
    b.choose(1, Some(new.clone())).await;
    b.probe(&new).await.send(Some(NEW)).unwrap();
    let view = b.view().await;
    let connected = ServerOutcome::Connected("nas.lan:9000".into());
    assert_eq!(outcome(&view), Some((1, connected)));
    assert_eq!(view.missing, None);
    // The player takes the choice, then loses the server: what it says counts again.
    b.next_search.send_replace(None);
    b.settle().await;
    b.next_search.send_replace(Some(NextSearch::Running));
    assert_eq!(b.view().await.missing, Some(NextSearch::Running));
}

#[tokio::test]
async fn the_same_server_chosen_again_wakes_the_player_that_lost_it() {
    let new = address("10.0.0.2", 9000);
    let target = ServerTarget {
        address: Some(new.clone()),
        answered: Some(NEW),
    };
    for (joined, wakes) in [(None, true), (Some(NEW), false)] {
        let mut b = start(target.clone(), joined, false);
        if joined.is_some() {
            b.name(NEW).await.send(Some("Cellar".into())).unwrap();
        }
        b.settle().await;
        b.choose(1, Some(new.clone())).await;
        let answer = b.probe(&new).await;
        b.name(NEW).await.send(Some("Cellar".into())).unwrap();
        answer.send(Some(NEW)).unwrap();
        b.settle().await;
        assert_eq!(*b.target.borrow(), target);
        assert_eq!(b.search_again.has_changed().unwrap(), wakes, "{joined:?}");
    }
}

/// A new LMS at the address in use is taken by choosing it again, which moves nothing else.
#[tokio::test]
async fn each_server_chosen_is_a_choice_even_the_one_in_use() {
    let new = address("10.0.0.2", 9000);
    let mut b = start(ServerTarget::default(), None, false);
    b.settle().await;
    for (attempt, answers, choices) in [(1, false, 0), (2, true, 1), (3, true, 2)] {
        b.choose(attempt, Some(new.clone())).await;
        let answer = b.probe(&new).await;
        b.name(NEW).await.send(Some("Cellar".into())).unwrap();
        answer.send(answers.then_some(NEW)).unwrap();
        b.settle().await;
        assert_eq!(b.alarm.choice(), choices, "attempt {attempt}");
    }
    // The automatic search chooses no server in particular.
    b.choose(4, None).await;
    b.list().await.send(vec![at(OLD, 9000, "")]).unwrap();
    b.settle().await;
    assert_eq!(b.target.borrow().answered, Some(OLD));
    assert_eq!(b.alarm.choice(), 2);
}

#[tokio::test]
async fn a_server_that_does_not_answer_or_is_given_up_changes_nothing() {
    let mut b = start(ServerTarget::default(), None, false);
    b.view().await;
    let new = address("10.0.0.2", 9000);
    b.choose(1, Some(new.clone())).await;
    let answer = b.probe(&new).await;
    b.name(NEW).await;
    answer.send(None).unwrap();
    let view = b.view().await;
    assert_eq!(outcome(&view), Some((1, ServerOutcome::NotAnswering)));
    b.choose(2, Some(new.clone())).await;
    let answer = b.probe(&new).await;
    b.name(NEW).await;
    b.send(ServerCommand::Cancel).await;
    b.settle().await;
    let _ = answer.send(Some(NEW));
    b.settle().await;
    assert!(b.posts.try_recv().is_err());
    assert!(!b.target.has_changed().unwrap());
}

#[tokio::test]
async fn a_listed_server_is_tried_under_its_name() {
    let mut b = start(ServerTarget::default(), None, false);
    b.send(ServerCommand::Search).await;
    b.list().await.send(vec![at(NEW, 9000, "Cellar")]).unwrap();
    while b.view().await.found.is_empty() {}
    let new = address("10.0.0.2", 9000);
    b.choose(1, Some(new.clone())).await;
    b.probe(&new).await.send(Some(NEW)).unwrap();
    b.name(NEW).await;
    loop {
        if let Some(out) = b.view().await.outcome {
            assert_eq!(out, (1, ServerOutcome::Connected("Cellar".into())));
            break;
        }
    }
}

#[tokio::test]
async fn the_automatic_search_keeps_the_server_in_use_when_it_answers() {
    let fixed = ServerTarget {
        address: Some(address("10.0.0.2", 9000)),
        answered: None,
    };
    let mut b = start(fixed, Some(NEW), false);
    b.name(NEW).await;
    b.view().await;
    b.choose(1, None).await;
    let both = vec![at(OLD, 9000, "Attic"), at(NEW, 9000, "Cellar")];
    b.list().await.send(both.clone()).unwrap();
    let view = b.view().await;
    let connected = ServerOutcome::Connected("Cellar".into());
    assert_eq!(outcome(&view), Some((1, connected)));
    assert_eq!((view.chosen, view.found), (None, both));
    let target = b.target.borrow().clone();
    assert_eq!((target.address, target.answered), (None, Some(NEW)));
}

#[tokio::test]
async fn the_automatic_search_takes_the_first_server_or_keeps_the_choice() {
    let kept = ServerTarget {
        address: Some(address("10.0.0.9", 9000)),
        answered: None,
    };
    let mut b = start(kept.clone(), None, false);
    b.view().await;
    b.choose(1, None).await;
    b.list().await.send(Vec::new()).unwrap();
    let view = b.view().await;
    assert_eq!(outcome(&view), Some((1, ServerOutcome::NotFound)));
    assert_eq!(*b.target.borrow(), kept);
    b.choose(2, None).await;
    b.list().await.send(vec![at(OLD, 9000, "")]).unwrap();
    let view = b.view().await;
    let connected = ServerOutcome::Connected("10.0.0.1".into());
    assert_eq!(outcome(&view), Some((2, connected)));
    assert_eq!(b.target.borrow().answered, Some(OLD));
}

#[tokio::test]
async fn a_server_set_at_start_up_is_never_changed() {
    let config = config("version = 1\n[server]\nhost = \"10.0.0.9\"\nhttp_port = 9002\n");
    let store = Store::open(&config);
    let fixed = first_target(&config, &store);
    assert_eq!(fixed.address, Some(address("10.0.0.9", 9002)));
    assert_eq!(http_port(&fixed, 9000), 9002);
    assert_eq!(http_port(&ServerTarget::default(), 9000), 9000);
    let mut b = start(fixed, None, true);
    b.view().await;
    b.choose(1, None).await;
    b.settle().await;
    assert!(b.asked.try_recv().is_err() && b.posts.try_recv().is_err());
}

/// A server that answers the discovery with `name`, and `reply` to one HTTP request.
async fn server(name: &'static str, reply: &'static str) -> (Lan, u16) {
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let port = udp.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut buf = [0u8; 64];
        while let Ok((_, from)) = udp.recv_from(&mut buf).await {
            let mut answer = b"ENAME".to_vec();
            answer.push(name.len() as u8);
            answer.extend(name.as_bytes());
            answer.extend(b"JSON\x049000");
            udp.send_to(&answer, from).await.unwrap();
        }
    });
    let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http_port = http.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = http.accept().await {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf).await;
            let length = reply.len();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
            let _ = stream.write_all(format!("{head}{reply}").as_bytes()).await;
        }
    });
    let lan = Lan {
        broadcast: (Ipv4Addr::LOCALHOST, port).into(),
        port,
        resolver: |host, port| match host {
            "nas.lan" => Ok(vec![
                (std::net::Ipv6Addr::LOCALHOST, port).into(),
                (Ipv4Addr::LOCALHOST, port).into(),
            ]),
            _ => Err(std::io::ErrorKind::NotFound.into()),
        },
        timeout: Duration::from_secs(5),
        ..Lan::new(MAC)
    };
    (lan, http_port)
}

const VERSION: &str = r#"{"id":1,"result":{"_version":"9.1.2"}}"#;

#[tokio::test]
async fn the_network_lists_names_and_probes_a_server() {
    let (lan, port) = server("Attic", VERSION).await;
    let local = Ipv4Addr::LOCALHOST;
    assert_eq!(lan.list().await, [at(local, 9000, "Attic")]);
    assert_eq!(lan.name(local).await.as_deref(), Some("Attic"));
    assert_eq!(lan.probe(&address("127.0.0.1", port)).await, Some(local));
    assert_eq!(lan.probe(&address("nas.lan", port)).await, Some(local));
    assert_eq!(lan.probe(&address("other.lan", port)).await, None);
}

#[tokio::test]
async fn what_is_not_an_lms_server_is_refused_and_a_name_can_be_missing() {
    let (mut lan, port) = server("", "<html>").await;
    assert_eq!(lan.probe(&address("127.0.0.1", port)).await, None);
    assert_eq!(lan.name(Ipv4Addr::LOCALHOST).await, None);
    // A broadcast that cannot be sent is an empty list.
    lan.broadcast = "[::1]:0".parse().unwrap();
    assert_eq!(lan.list().await, []);
}

#[test]
fn an_address_without_a_name_server_goes_through_the_system() {
    let found = (Lan::new(MAC).resolver)("127.0.0.1", 9000).unwrap();
    assert_eq!(found, [(Ipv4Addr::LOCALHOST, 9000).into()]);
}

#[tokio::test]
async fn a_name_server_that_hangs_holds_one_thread() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    static HUNG: Barrier = Barrier::new(2);
    let lan = Lan {
        resolver: |_, port| {
            ASKED.fetch_add(1, Ordering::SeqCst);
            HUNG.wait();
            Ok(vec![(Ipv4Addr::LOCALHOST, port).into()])
        },
        timeout: Duration::from_millis(50),
        ..Lan::new(MAC)
    };
    let nas = address("nas.lan", 9000);
    assert_eq!(lan.probe(&nas).await, None);
    assert_eq!(lan.probe(&nas).await, None);
    let release = tokio::task::spawn_blocking(|| HUNG.wait());
    release.await.unwrap();
    assert_eq!(ASKED.load(Ordering::SeqCst), 1);
}
