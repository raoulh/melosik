//! The ICY demuxer against a whole-buffer model, over random chunkings and hostile bodies.
//! Every random choice comes from a fixed-seed generator, so a failure replays.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use melosik_net::icy::{Icy, MAX_BLOCK, Piece, header_metaint};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

type Demuxed = (Vec<u8>, Vec<Vec<u8>>);

/// What a reader that has the whole body at once must find.
fn model(metaint: usize, body: &[u8]) -> Demuxed {
    let (mut audio, mut meta) = (Vec::new(), Vec::new());
    if metaint == 0 {
        return (body.to_vec(), meta);
    }
    let mut at = 0;
    while at < body.len() {
        let end = (at + metaint).min(body.len());
        audio.extend_from_slice(&body[at..end]);
        at = end;
        if at >= body.len() {
            break;
        }
        let len = usize::from(body[at]) * 16;
        at += 1;
        if at + len > body.len() {
            break;
        }
        if len > 0 {
            meta.push(body[at..at + len].to_vec());
        }
        at += len;
    }
    (audio, meta)
}

/// Feeds `body` cut at the sizes `cuts` gives (cycled), with the pieces' order kept.
fn run(metaint: u32, body: &[u8], mut cuts: impl FnMut() -> usize) -> Demuxed {
    let mut icy = Icy::new(metaint);
    let (mut audio, mut meta) = (Vec::new(), Vec::new());
    let mut rest = body;
    while !rest.is_empty() {
        let n = cuts().max(1).min(rest.len());
        let (head, tail) = rest.split_at(n);
        rest = tail;
        let mut input = head;
        while let Some(piece) = icy.next(&mut input) {
            match piece {
                Piece::Audio(a) => {
                    assert!(!a.is_empty(), "an empty audio piece");
                    audio.extend_from_slice(a);
                }
                Piece::Meta(m) => {
                    assert!(!m.is_empty() && m.len() <= MAX_BLOCK, "meta of {}", m.len());
                    meta.push(m);
                }
            }
        }
        assert!(input.is_empty(), "input left unread");
    }
    (audio, meta)
}

fn block(text: &[u8]) -> Vec<u8> {
    let units = text.len().div_ceil(16);
    let mut out = vec![units as u8];
    out.extend_from_slice(text);
    out.resize(1 + units * 16, 0);
    out
}

/// A well-formed body: `blocks` give the text after each `metaint` audio bytes.
fn stream(metaint: usize, tail: usize, blocks: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    let (mut body, mut audio) = (Vec::new(), Vec::new());
    for (i, b) in blocks.iter().enumerate() {
        let a: Vec<u8> = (0..metaint).map(|j| (i * 7 + j) as u8).collect();
        audio.extend_from_slice(&a);
        body.extend_from_slice(&a);
        if b.is_empty() {
            body.push(0);
        } else {
            body.extend_from_slice(&block(b));
        }
    }
    let t: Vec<u8> = (0..tail).map(|j| (j * 3) as u8).collect();
    audio.extend_from_slice(&t);
    body.extend_from_slice(&t);
    (body, audio)
}

#[test]
fn every_chunking_gives_the_same_audio_and_titles() {
    let mut rng = Lcg(0x5eed_0001);
    for _ in 0..300 {
        let metaint = 1 + rng.below(70);
        let n = rng.below(6);
        let blocks: Vec<Vec<u8>> = (0..n)
            .map(|_| {
                if rng.below(3) == 0 {
                    Vec::new()
                } else {
                    let len = 1 + rng.below(100);
                    (0..len).map(|_| b'a' + rng.below(26) as u8).collect()
                }
            })
            .collect();
        let (body, audio) = stream(metaint, rng.below(metaint + 1), &blocks);
        let titles: Vec<Vec<u8>> = blocks
            .iter()
            .filter(|b| !b.is_empty())
            .map(|b| block(b)[1..].to_vec())
            .collect();

        let want = (audio, titles);
        assert_eq!(model(metaint, &body), want);
        assert_eq!(run(metaint as u32, &body, || body.len()), want, "whole");
        assert_eq!(run(metaint as u32, &body, || 1), want, "byte by byte");
        for _ in 0..5 {
            let max = 1 + rng.below(2 * metaint + 40);
            let mut cut = Lcg(rng.next());
            assert_eq!(
                run(metaint as u32, &body, || 1 + cut.below(max)),
                want,
                "metaint {metaint}, cuts up to {max}"
            );
        }
    }
}

#[test]
fn a_cut_on_every_possible_byte_changes_nothing() {
    let blocks = [b"StreamTitle='A - B';".to_vec(), Vec::new(), vec![b'x'; 40]];
    let (body, audio) = stream(9, 4, &blocks);
    let want = run(9, &body, || body.len());
    assert_eq!(want.0, audio);
    assert_eq!(want.1.len(), 2);
    for at in 0..=body.len() {
        let mut sizes = [at, body.len()].into_iter();
        assert_eq!(
            run(9, &body, || sizes.next().unwrap_or(1)),
            want,
            "cut at {at}"
        );
    }
}

#[test]
fn hostile_bodies_never_panic_and_follow_the_model() {
    let mut rng = Lcg(0xbad_c0de);
    for round in 0..600 {
        let metaint = match round % 4 {
            0 => 1,
            1 => 1 + rng.below(8),
            2 => 1 + rng.below(300),
            _ => rng.below(5000),
        };
        let n = rng.below(9000);
        let mut body = rng.bytes(n);
        if round % 5 == 0 {
            body.iter_mut().for_each(|b| *b = 0xff);
        }
        let want = model(metaint, &body);
        let mut cut = Lcg(rng.next());
        let got = run(metaint as u32, &body, || 1 + cut.below(700));
        assert_eq!(got, want, "round {round}, metaint {metaint}");
    }
}

#[test]
fn every_input_byte_is_either_audio_or_framing() {
    let mut rng = Lcg(0xc0ffee);
    for _ in 0..200 {
        let metaint = 1 + rng.below(40);
        let n = rng.below(3000);
        let body = rng.bytes(n);
        let (audio, meta) = run(metaint as u32, &body, || 1 + rng.below(50));
        let framed: usize = meta.iter().map(|m| 1 + m.len()).sum();
        assert!(audio.len() + framed <= body.len());
    }
}

#[test]
fn a_length_byte_of_ff_gives_the_largest_block() {
    let text: Vec<u8> = (0..MAX_BLOCK).map(|i| (i % 251) as u8 | 1).collect();
    let mut body = vec![1, 2, 3, 0xff];
    body.extend_from_slice(&text);
    body.push(9);
    for cut in [1, 2, 7, 4079, 4080, 4081, 5000] {
        let (audio, meta) = run(3, &body, || cut);
        assert_eq!(audio, [1, 2, 3, 9], "cut {cut}");
        assert_eq!(meta, std::slice::from_ref(&text), "cut {cut}");
    }
}

#[test]
fn a_block_cut_by_the_end_of_the_body_is_never_reported() {
    let mut body = vec![1, 2, 0xff];
    body.extend_from_slice(&[b'z'; MAX_BLOCK - 1]);
    let (audio, meta) = run(2, &body, || 100);
    assert_eq!(audio, [1, 2]);
    assert!(meta.is_empty());
}

#[test]
fn titles_are_forwarded_byte_for_byte() {
    let titles: [&[u8]; 5] = [
        b"StreamTitle='It''s; a \"quote\"';StreamUrl='';",
        b"StreamTitle='\xff\xfe broken \xc3';",
        b"StreamTitle='no end quote",
        b"\0\0\0 leading nul",
        "StreamTitle='caf\u{e9} \u{1f3b5}';".as_bytes(),
    ];
    for t in titles {
        let (body, audio) = stream(5, 0, &[t.to_vec()]);
        let (got, meta) = run(5, &body, || 3);
        assert_eq!(got, audio);
        assert_eq!(
            meta,
            [block(t)[1..].to_vec()],
            "{}",
            String::from_utf8_lossy(t)
        );
    }
}

#[test]
fn no_interval_passes_every_byte_whatever_it_looks_like() {
    let mut rng = Lcg(77);
    for _ in 0..50 {
        let n = rng.below(5000);
        let mut body = rng.bytes(n);
        body.extend_from_slice(&block(b"StreamTitle='x';"));
        let (audio, meta) = run(0, &body, || 1 + rng.below(300));
        assert_eq!(audio, body);
        assert!(meta.is_empty());
    }
}

#[test]
fn an_interval_larger_than_the_body_never_reaches_a_block() {
    let body = vec![0xab; 4000];
    for metaint in [4001, 1 << 20, u32::MAX - 1, u32::MAX] {
        let (audio, meta) = run(metaint, &body, || 999);
        assert_eq!(audio, body, "{metaint}");
        assert!(meta.is_empty());
    }
}

#[test]
fn headers_with_the_interval_in_any_form() {
    let h = |s: &str| header_metaint(s.as_bytes());
    assert_eq!(
        h("HTTP/1.0 200 OK\r\nicy-metaint:16000\r\n\r\n"),
        Some(16000)
    );
    assert_eq!(
        h("HTTP/1.0 200 OK\r\nICY-MetaInt :  8192 \r\n\r\n"),
        Some(8192)
    );
    assert_eq!(h("icy-metaint: 0\r\n"), Some(0));
    assert_eq!(h("icy-metaint: 4294967295\r\n"), Some(u32::MAX));
    assert_eq!(h("a: b\r\nicy-metaint: 1\r\nicy-metaint: 2\r\n"), Some(2));
    assert_eq!(h("icy-metaint: 9\r\nicy-metaint: nope\r\n"), Some(9));
}

#[test]
fn headers_with_a_bad_interval_give_none_or_the_next_good_one() {
    let h = |s: &str| header_metaint(s.as_bytes());
    for bad in [
        "",
        "abc",
        "-1",
        "4294967296",
        "99999999999999999999",
        "1.5",
        "0x10",
        "1 2",
    ] {
        assert_eq!(h(&format!("icy-metaint: {bad}\r\n")), None, "{bad:?}");
    }
    assert_eq!(h("icy-metaint: nope\r\nicy-metaint: 7\r\n"), Some(7));
    assert_eq!(h("x-icy-metaint: 7\r\nicy-metaint-2: 8\r\n"), None);
    assert_eq!(h("icy-metaint 7\r\n"), None);
    assert_eq!(h(""), None);
}

#[test]
fn hostile_headers_never_panic() {
    let mut rng = Lcg(31337);
    for _ in 0..200 {
        let n = rng.below(20_000);
        let mut raw = rng.bytes(n);
        if rng.below(2) == 0 {
            raw.extend_from_slice(b"\r\nicy-metaint: 5\r\n");
        }
        let _ = header_metaint(&raw);
    }
    assert_eq!(header_metaint(b"icy-metaint: \xff5\r\n"), None);
    assert_eq!(header_metaint(b"icy-metaint: 5\xff\r\n"), None);
    let huge = format!("{}icy-metaint: 3\r\n", "x: y\r\n".repeat(100_000));
    assert_eq!(header_metaint(huge.as_bytes()), Some(3));
}
