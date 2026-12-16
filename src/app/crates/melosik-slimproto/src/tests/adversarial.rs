use super::*;

const AUDE: &[u8] = b"\x00\x06aude\x01\x00";

fn frame(op: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u16::try_from(4 + body.len()).unwrap();
    let mut f = len.to_be_bytes().to_vec();
    f.extend_from_slice(op);
    f.extend_from_slice(body);
    f
}

/// Deterministic pseudo-random numbers; the seed is the only input.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }
}

/// Every outcome of the stream, errors included, in order.
fn drain(d: &mut Decoder, out: &mut Vec<String>) {
    loop {
        match d.next_message() {
            Ok(None) => return,
            Ok(Some(m)) => out.push(format!("{m:?}")),
            Err(e) => out.push(format!("err {e:?}")),
        }
    }
}

fn mixed_stream() -> Vec<u8> {
    let mut s = Vec::new();
    s.extend_from_slice(STRM_START);
    s.extend_from_slice(&frame(b"grfe", &[0xAA; 40]));
    s.extend_from_slice(AUDG_50);
    s.extend_from_slice(&frame(b"strm", &[b's'; 8]));
    s.extend_from_slice(AUDE);
    s.extend_from_slice(&[0x00, 0x02, b'x', b'y']);
    s.extend_from_slice(&frame(b"vers", b"9.0.2"));
    s
}

fn one_shot(stream: &[u8]) -> Vec<String> {
    let mut d = Decoder::new();
    d.push(stream);
    let mut out = Vec::new();
    drain(&mut d, &mut out);
    assert_eq!(d.pending(), 0);
    out
}

#[test]
fn codec_result_is_the_same_whatever_the_split_point() {
    let stream = mixed_stream();
    let want = one_shot(&stream);
    assert_eq!(want.len(), 7);
    for cut in 0..=stream.len() {
        let mut d = Decoder::new();
        let mut got = Vec::new();
        d.push(&stream[..cut]);
        drain(&mut d, &mut got);
        d.push(&stream[cut..]);
        drain(&mut d, &mut got);
        assert_eq!(got, want, "cut at {cut}");
        assert_eq!(d.pending(), 0);
    }
}

#[test]
fn codec_result_is_the_same_for_random_chunk_sizes() {
    let stream = mixed_stream();
    let want = one_shot(&stream);
    let mut rng = Lcg(0x5EED);
    for _ in 0..200 {
        let mut d = Decoder::new();
        let mut got = Vec::new();
        let mut at = 0;
        while at < stream.len() {
            let n = 1 + rng.next() as usize % 37;
            let end = (at + n).min(stream.len());
            d.push(&stream[at..end]);
            drain(&mut d, &mut got);
            at = end;
        }
        assert_eq!(got, want);
    }
}

#[test]
fn codec_waits_for_the_last_byte_of_a_frame() {
    let mut d = Decoder::new();
    d.push(&AUDE[..AUDE.len() - 1]);
    assert_eq!(d.next_message(), Ok(None));
    assert_eq!(d.pending(), AUDE.len() - 1);
    d.push(&AUDE[AUDE.len() - 1..]);
    assert!(matches!(
        d.next_message(),
        Ok(Some(ServerMessage::Aude { .. }))
    ));
    assert_eq!(d.pending(), 0);
}

#[test]
fn codec_frame_limit_is_exact() {
    let body = vec![0u8; MAX_FRAME - 4];
    let at_limit = frame(b"grfe", &body);
    assert_eq!(at_limit.len(), MAX_FRAME + 2);
    let mut d = Decoder::new();
    d.push(&at_limit);
    d.push(AUDE);
    assert_eq!(
        d.next_message(),
        Ok(Some(ServerMessage::Unknown {
            opcode: *b"grfe",
            len: MAX_FRAME - 4
        }))
    );
    assert!(matches!(
        d.next_message(),
        Ok(Some(ServerMessage::Aude { .. }))
    ));

    let over = frame(b"grfe", &vec![0u8; MAX_FRAME - 3]);
    let mut d = Decoder::new();
    d.push(&over);
    d.push(AUDE);
    assert_eq!(
        d.next_message(),
        Err(ProtocolError::TooLong { len: MAX_FRAME + 1 })
    );
    assert!(matches!(
        d.next_message(),
        Ok(Some(ServerMessage::Aude { .. }))
    ));
    assert_eq!(d.pending(), 0);
}

#[test]
fn codec_garbage_length_field_is_consumed_whole_and_the_stream_carries_on() {
    let mut d = Decoder::new();
    d.push(&[0xFF, 0xFF, b'g', b'r', b'f', b'e']);
    for _ in 0..10 {
        d.push(&[0x55; 1000]);
        assert_eq!(d.next_message(), Ok(None));
    }
    assert_eq!(d.pending(), 6 + 10_000);
    d.push(&vec![0x55; 0xFFFF - 4 - 10_000]);
    d.push(AUDE);
    assert_eq!(
        d.next_message(),
        Err(ProtocolError::TooLong { len: 0xFFFF })
    );
    assert_eq!(d.pending(), AUDE.len());
    assert!(matches!(
        d.next_message(),
        Ok(Some(ServerMessage::Aude { .. }))
    ));
}

#[test]
fn codec_frames_shorter_than_an_opcode_are_reported_and_skipped() {
    for len in 0u16..4 {
        let mut d = Decoder::new();
        d.push(&len.to_be_bytes());
        d.push(&vec![b'a'; usize::from(len)]);
        d.push(AUDE);
        assert_eq!(
            d.next_message(),
            Err(ProtocolError::NoOpcode {
                len: usize::from(len)
            })
        );
        assert!(matches!(
            d.next_message(),
            Ok(Some(ServerMessage::Aude { .. }))
        ));
    }
}

#[test]
fn codec_fixed_part_is_enforced_to_the_byte_for_every_opcode() {
    let min = [
        (*b"strm", 24),
        (*b"audg", 18),
        (*b"aude", 2),
        (*b"setd", 1),
        (*b"serv", 4),
        (*b"cont", 5),
    ];
    for (op, n) in min {
        let name = String::from_utf8_lossy(&op).into_owned();
        let mut d = Decoder::new();
        d.push(&frame(&op, &vec![0; n - 1]));
        d.push(&frame(&op, &vec![0; n]));
        assert_eq!(
            d.next_message(),
            Err(ProtocolError::Truncated {
                opcode: name.clone(),
                len: 4 + n - 1
            }),
            "{name} one byte short"
        );
        assert!(
            matches!(d.next_message(), Ok(Some(m)) if !matches!(m, ServerMessage::Unknown { .. })),
            "{name} at its minimum"
        );
        assert_eq!(d.next_message(), Ok(None));
    }
}

#[test]
fn codec_unknown_frame_hides_nothing_inside_its_payload() {
    let mut inner = Vec::new();
    inner.extend_from_slice(AUDE);
    inner.extend_from_slice(AUDG_50);
    let mut d = Decoder::new();
    d.push(&frame(b"visu", &inner));
    d.push(&frame(b"vers", b"1"));
    assert_eq!(
        d.next_message(),
        Ok(Some(ServerMessage::Unknown {
            opcode: *b"visu",
            len: inner.len()
        }))
    );
    assert_eq!(d.next_message(), Ok(Some(ServerMessage::Vers("1".into()))));
    assert_eq!(d.next_message(), Ok(None));
}

#[test]
fn codec_random_bytes_never_panic_and_every_call_makes_progress() {
    let mut rng = Lcg(0xBAD5EED);
    let mut d = Decoder::new();
    for _ in 0..3000 {
        let n = 1 + rng.next() as usize % 64;
        let chunk: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
        d.push(&chunk);
        loop {
            let before = d.pending();
            match d.next_message() {
                Ok(None) => break,
                Ok(Some(_)) | Err(_) => assert!(d.pending() < before),
            }
        }
        assert!(d.pending() <= 2 + 0xFFFF);
    }
}

#[test]
fn codec_client_frame_waits_for_its_whole_payload() {
    let mut full = b"STAT".to_vec();
    full.extend_from_slice(&3u32.to_be_bytes());
    full.extend_from_slice(b"abc");
    for cut in 0..full.len() {
        let mut part = full[..cut].to_vec();
        assert_eq!(split_client(&mut part), None, "cut at {cut}");
        assert_eq!(part.len(), cut, "nothing consumed");
    }
    let mut exact = full.clone();
    exact.extend_from_slice(b"NEXT");
    assert_eq!(split_client(&mut exact), Some((*b"STAT", b"abc".to_vec())));
    assert_eq!(exact, b"NEXT");

    let mut empty = b"BYE!\x00\x00\x00\x00".to_vec();
    assert_eq!(split_client(&mut empty), Some((*b"BYE!", Vec::new())));
    assert!(empty.is_empty());
}

#[test]
fn codec_a_lone_empty_frame_is_reported_at_once() {
    for (bytes, len) in [(&[0u8, 0][..], 0), (&[0, 3, 1, 2, 3][..], 3)] {
        let mut d = Decoder::new();
        d.push(bytes);
        assert_eq!(d.next_message(), Err(ProtocolError::NoOpcode { len }));
        assert_eq!(d.next_message(), Ok(None));
    }
}

#[test]
fn codec_stat_keeps_voltage_and_error_code_apart() {
    let stat = Stat {
        event: *b"STMu",
        voltage: 0x1234,
        error_code: 0x0506,
        elapsed_ms: 0x0102_0304,
        ..Stat::default()
    };
    let mut buf = Vec::new();
    encode(&ClientMessage::Stat(stat.clone()), &mut buf);
    let (_, payload) = split_client(&mut buf).unwrap();
    assert_eq!(parse_stat(&payload), Some(stat));
}
