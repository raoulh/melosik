//! Boundaries of the decisions taken by the client and the status decoder: each assertion pins
//! one side of a condition that the unit tests cross only on one side.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use melosik_core::{AlarmSpec, CoverRef, LmsAction, Mac, MenuCommand};
use melosik_lms::client::{Reply, RpcError};
use melosik_lms::{Client, Transport, TransportError, now_playing_from_status};
use serde_json::{Value, json};

const MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x01]);

struct Answering {
    result: Value,
    sent: RefCell<Vec<Value>>,
}

impl Answering {
    fn new(result: Value) -> Self {
        Self {
            result,
            sent: RefCell::default(),
        }
    }
}

impl Transport for Answering {
    async fn post(&self, _path: &str, body: Vec<u8>) -> Result<Vec<u8>, TransportError> {
        let request: Value = serde_json::from_slice(&body).unwrap();
        let reply = json!({"id": request["id"], "result": self.result});
        self.sent.borrow_mut().push(request);
        Ok(reply.to_string().into_bytes())
    }

    async fn get(&self, _path: &str, _limit: usize) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Empty)
    }
}

fn block<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    match f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("the fake transport answers at once"),
    }
}

fn browse(paged: bool) -> LmsAction {
    LmsAction::Menu {
        command: MenuCommand {
            cmd: vec!["albums".into()],
            paged,
            ..Default::default()
        },
        input: None,
        start: 0,
        count: 10,
    }
}

fn page_result() -> Value {
    json!({"count": 1, "item_loop": [{"text": "Album"}]})
}

#[test]
fn a_paged_command_returns_a_menu_page() {
    let client = Client::new(Answering::new(page_result()), MAC);
    let Reply::Menu(page) = block(client.perform(&browse(true))).unwrap() else {
        panic!("a paged command must come back as a menu");
    };
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].text, "Album");
}

#[test]
fn an_unpaged_command_is_only_acknowledged() {
    let client = Client::new(Answering::new(page_result()), MAC);
    assert_eq!(block(client.perform(&browse(false))).unwrap(), Reply::Done);
}

fn alarm_on(days: Vec<u8>) -> LmsAction {
    LmsAction::AlarmAdd(AlarmSpec {
        days,
        ..Default::default()
    })
}

#[test]
fn saturday_is_a_valid_alarm_day_and_eight_is_not() {
    let client = Client::new(Answering::new(json!({"id": "a1"})), MAC);
    assert_eq!(
        block(client.perform(&alarm_on(vec![0, 6]))).unwrap(),
        Reply::AlarmId("a1".into())
    );
    let sent = client.transport().sent.borrow();
    assert!(
        sent[0]["params"][1]
            .as_array()
            .unwrap()
            .contains(&json!("dow:0,6"))
    );
    drop(sent);
    for days in [vec![7], vec![0, 7], vec![255]] {
        assert!(matches!(
            block(client.perform(&alarm_on(days))),
            Err(RpcError::InvalidAlarm)
        ));
    }
    assert_eq!(client.transport().sent.borrow().len(), 1);
}

fn cover_of(item: Value) -> Option<CoverRef> {
    let result = json!({"playlist_loop": [item]});
    now_playing_from_status(&result)
        .unwrap()
        .track
        .unwrap()
        .cover
}

#[test]
fn artwork_id_is_used_only_when_the_track_has_artwork() {
    let url = "http://radio.example/logo.png";
    assert_eq!(
        cover_of(json!({"coverart": 0, "coverid": "abc", "artwork_url": url})),
        Some(CoverRef::Remote(url.into()))
    );
    assert_eq!(
        cover_of(json!({"coverart": 1, "coverid": "abc", "artwork_url": url})),
        Some(CoverRef::Artwork("abc".into()))
    );
    assert_eq!(cover_of(json!({"coverid": "abc"})), None);
}

#[test]
fn track_id_stands_in_for_the_cover_only_when_the_track_has_artwork() {
    assert_eq!(
        cover_of(json!({"coverart": 1, "id": "77"})),
        Some(CoverRef::Artwork("77".into()))
    );
    assert_eq!(cover_of(json!({"id": "77"})), None);
    assert_eq!(cover_of(json!({"coverart": 0, "id": "77"})), None);
}

fn title_at(result: Value) -> String {
    now_playing_from_status(&result)
        .unwrap()
        .track
        .unwrap()
        .title
}

#[test]
fn the_current_track_is_the_one_at_the_current_index() {
    let list = json!([
        {"playlist index": 0, "title": "zero"},
        {"playlist index": 1, "title": "one"},
        {"playlist index": 2, "title": "two"},
    ]);
    for (index, title) in [(0, "zero"), (1, "one"), (2, "two")] {
        let result = json!({"playlist_cur_index": index, "playlist_loop": list});
        assert_eq!(title_at(result), title);
    }
}

#[test]
fn without_a_current_index_the_first_listed_track_is_taken() {
    let list = json!([{"title": "first"}, {"title": "second"}]);
    assert_eq!(title_at(json!({"playlist_loop": list})), "first");
    let numbered = json!([{"playlist index": 4, "title": "four"}, {"title": "other"}]);
    assert_eq!(title_at(json!({"playlist_loop": numbered})), "four");
}

#[test]
fn an_index_missing_from_the_list_falls_back_to_the_first_track() {
    let list =
        json!([{"playlist index": 5, "title": "five"}, {"playlist index": 6, "title": "six"}]);
    let result = json!({"playlist_cur_index": 9, "playlist_loop": list});
    assert_eq!(title_at(result), "five");
}
