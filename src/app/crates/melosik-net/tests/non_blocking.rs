//! A call that blocks its thread would hang the test binary, so the call runs on its own
//! thread and the test only waits for it with an upper bound.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use melosik_core::Mac;
use melosik_lms::Client;
use melosik_net::HyperTransport;
use tokio::net::TcpListener;

#[test]
fn a_pending_call_leaves_the_runtime_free_to_run_other_work() {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap_or_else(|e| panic!("runtime: {e}"));
        let ticks = runtime.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .unwrap_or_else(|e| panic!("bind: {e}"));
            let port = listener.local_addr().map_or(0, |a| a.port());
            let transport = HyperTransport::new("127.0.0.1", port, Duration::from_secs(60));
            let client = Client::new(transport, Mac([2, 0, 0, 0, 0, 1]));
            let mut request = std::pin::pin!(client.now_playing());
            let mut ticks = 0;
            while ticks < 5 {
                tokio::select! {
                    _ = &mut request => break,
                    () = tokio::time::sleep(Duration::from_millis(1)) => ticks += 1,
                }
            }
            drop(listener);
            ticks
        });
        let _ = done.send(ticks);
    });
    // Only a failure waits this long.
    let ticks = finished
        .recv_timeout(Duration::from_secs(20))
        .unwrap_or_else(|_| panic!("the call blocked the thread that runs the other tasks"));
    assert_eq!(ticks, 5, "the silent server never answers");
}
