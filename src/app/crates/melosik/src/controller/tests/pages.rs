//! The pages of the lists beside the orders: what waits for what, and who is answered.

use tokio::task::JoinHandle;

use super::*;

struct Bed {
    lms: Lms,
    posted: Posted,
    commands: mpsc::Sender<ToLms>,
    left: watch::Sender<Dropped>,
    state: watch::Sender<LmsState>,
    session: JoinHandle<Option<Ticket>>,
}

impl Bed {
    async fn ask(&self, asked: ToLms) {
        self.commands.send(asked).await.unwrap();
        settle().await;
    }

    fn leave(&self, lane: Lane, seq: u64) {
        self.left.send_replace(Dropped::from([(lane, seq)]));
    }

    /// LMS answers nothing more.
    fn freeze(&self) {
        self.lms.gate.forget_permits(Semaphore::MAX_PERMITS);
    }

    fn answered(&self) -> Vec<(Lane, u64, bool)> {
        answered(&self.posted)
    }

    /// What LMS got, the readings of the player aside.
    fn sent(&self) -> Vec<String> {
        let sent = self.lms.sent.borrow();
        let sent = sent.iter().map(|c| c.join(" "));
        sent.filter(|c| !c.starts_with("status -")).collect()
    }

    fn got(&self, command: &str) -> bool {
        self.sent().iter().any(|c| c.starts_with(command))
    }

    /// The session ends; gives the order it leaves behind.
    async fn end(self) -> Option<Ticket> {
        drop(self.state);
        self.session.await.unwrap()
    }
}

/// Joined to an LMS whose player plays.
async fn joined(then: impl AsyncFnOnce(Bed)) {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, posted, (_turns, commands)) = commanded(dir.path(), Shown::default());
    let (left, dropped) = watch::channel(Dropped::default());
    screen.commands = screen.commands.dropping(dropped);
    let (state, rx) = watch::channel(LmsState::default());
    let lms = Lms::at(50);
    let rpc = Client::new(lms.clone(), MAC);
    let run = async {
        let session = tokio::task::spawn_local(async move {
            session(rpc, rx, &mut screen).await;
            screen.commands.abandon(&screen.post)
        });
        state.send_replace(connected(None));
        settle().await;
        let bed = Bed {
            lms,
            posted,
            commands,
            left,
            state,
            session,
        };
        then(bed).await;
    };
    LocalSet::new().run_until(run).await;
}

fn root() -> LmsAction {
    LmsAction::RootMenu { start: 0, count: 1 }
}

fn queue() -> LmsAction {
    LmsAction::QueuePage { start: 0, count: 1 }
}

fn found() -> LmsAction {
    LmsAction::Found {
        category: SearchCategory::Artists,
        words: "jazz".into(),
    }
}

fn radios() -> LmsAction {
    LmsAction::Menu {
        command: MenuCommand {
            cmd: vec!["radios".into()],
            paged: true,
            ..MenuCommand::default()
        },
        input: None,
        start: 0,
        count: 1,
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_lms_never_gives_holds_no_key() {
    for (lane, action, command) in [
        (Lane::Browse, root(), "menu"),
        (Lane::Browse, radios(), "radios"),
        (Lane::Browse, found(), "artists"),
        (Lane::Pick, radios(), "radios"),
        (Lane::Queue, queue(), "status 0"),
    ] {
        joined(async |b| {
            b.lms.hold(command);
            b.ask(page(lane, 1, action)).await;
            assert!(b.got(command), "{command}");
            b.ask(ask(1, LmsAction::Next)).await;
            b.ask(ask(2, LmsAction::Pause)).await;
            b.ask(ToLms::Toggle(tokio::time::Instant::now())).await;
            assert_eq!(b.sent()[1..], ["playlist index +1", "pause 1", "play"]);
            let keys = [1, 2, 0].map(|seq| (Lane::Transport, seq, true));
            assert_eq!(b.answered(), keys, "{command}");

            b.lms.release();
            settle().await;
            assert_eq!(b.answered()[3..], [(lane, 1, true)]);
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_left_gives_its_place_at_once_and_is_not_answered() {
    joined(async |b| {
        b.lms.hold("radios");
        b.ask(page(Lane::Browse, 1, radios())).await;
        b.leave(Lane::Browse, 1);
        b.ask(page(Lane::Browse, 2, root())).await;
        assert!(b.got("menu"));
        assert_eq!(b.answered(), [(Lane::Browse, 2, true)]);
        b.lms.release();
        settle().await;
        assert_eq!(b.answered().len(), 1);

        // Its answer comes with the news that it was left: the session takes either one first,
        // at random.
        for seq in 3..20 {
            b.lms.hold("radios");
            b.ask(page(Lane::Browse, seq, radios())).await;
            b.leave(Lane::Browse, seq);
            b.lms.release();
            settle().await;
            assert_eq!(b.answered().len(), 1, "{seq}");
        }
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_screen_has_one_page_out_and_holds_no_other_screen() {
    joined(async |b| {
        b.lms.hold("radios");
        b.ask(page(Lane::Browse, 1, radios())).await;
        b.ask(page(Lane::Pick, 1, root())).await;
        assert_eq!(b.answered(), [(Lane::Pick, 1, true)]);

        b.ask(page(Lane::Browse, 2, radios())).await;
        assert_eq!(b.answered()[1..], [(Lane::Browse, 1, false)]);
        assert_eq!(b.lms.commands("radios").len(), 2, "without waiting");
        b.lms.release();
        settle().await;
        assert_eq!(b.answered()[2..], [(Lane::Browse, 2, true)]);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_page_leaves_after_the_answer_to_the_order_before_it() {
    joined(async |b| {
        b.lms.hold("playlist");
        b.ask(page(Lane::Queue, 1, LmsAction::QueueRemove(0))).await;
        b.ask(page(Lane::Queue, 2, queue())).await;
        b.ask(page(Lane::Browse, 1, root())).await;
        assert_eq!(b.sent(), ["playlist delete 0"]);
        b.lms.release();
        settle().await;
        assert!(b.got("status 0") && b.got("menu"));
        assert_eq!(b.answered().len(), 3);
        assert_eq!(b.answered()[0].1, 1, "the order first");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_connection_lost_answers_once_what_is_out_and_what_waits() {
    joined(async |b| {
        b.freeze();
        b.ask(page(Lane::Browse, 1, root())).await;
        b.ask(page(Lane::Queue, 1, queue())).await;
        b.ask(ask(1, LmsAction::Next)).await;
        b.ask(page(Lane::Pick, 1, radios())).await;
        assert_eq!(b.answered(), []);
        assert!(!b.got("radios"), "behind the order");

        b.state.send_replace(retrying());
        settle().await;
        assert_eq!(b.answered(), [(Lane::Pick, 1, false)]);

        // The queue is left as the session ends.
        b.leave(Lane::Queue, 1);
        let posted = b.posted.clone();
        assert_eq!(b.end().await, Some(transport(1)));
        let rest = [(Lane::Browse, 1, false), (Lane::Transport, 1, false)];
        assert_eq!(answered(&posted)[1..], rest);
    })
    .await;
}
