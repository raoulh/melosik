use std::time::Duration;

use melosik::{Hardware, Panicked, serve};
use tokio::sync::watch;
use tokio::task::JoinSet;

fn unread() -> watch::Sender<Option<f32>> {
    watch::channel(None).0
}

// The virtual clock jumps only once every task is idle, so the timeout fires exactly when
// `serve` has nothing left to do and still did not return.
async fn stays_pending(tasks: JoinSet<()>) -> bool {
    tokio::time::timeout(
        Duration::from_secs(3600),
        serve(Hardware::default(), unread(), tasks),
    )
    .await
    .is_err()
}

async fn ends(tasks: JoinSet<()>) -> Panicked {
    tokio::time::timeout(
        Duration::from_secs(3600),
        serve(Hardware::default(), unread(), tasks),
    )
    .await
    .unwrap_or_else(|_| panic!("serve is still running with every task idle"))
}

#[tokio::test(start_paused = true)]
async fn a_headless_app_without_tasks_stays_up() {
    assert!(stays_pending(JoinSet::new()).await);
}

#[tokio::test(start_paused = true)]
async fn tasks_that_end_normally_do_not_end_serve() {
    let mut tasks = JoinSet::new();
    for _ in 0..8 {
        tasks.spawn(async {});
    }
    assert!(stays_pending(tasks).await);
}

#[tokio::test(start_paused = true)]
async fn a_panicking_task_is_reported_by_serve() {
    let mut tasks = JoinSet::new();
    tasks.spawn(async { panic!("io bug") });
    let panicked = ends(tasks).await;
    assert!(panicked.0.contains("panicked"), "{panicked:?}");
}

#[tokio::test(start_paused = true)]
async fn a_panic_after_quiet_tasks_still_ends_serve() {
    let mut tasks = JoinSet::new();
    tasks.spawn(async {});
    tasks.spawn(async {
        tokio::time::sleep(Duration::from_secs(30)).await;
        panic!("late io bug");
    });
    let panicked = ends(tasks).await;
    assert!(panicked.0.contains("late io bug"), "{panicked:?}");
}
