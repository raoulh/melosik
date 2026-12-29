use super::*;

/// `strm s` as LMS 9 sends it for a FLAC track: autostart '1', format 'f', threshold 255 KB,
/// port 9000, ip 0, then the HTTP request (layout of squeezelite's `struct strm_packet`).
const STRM_START: &[u8] = b"\x00\x51strm\
s1f????\xff0\x000\x00\x00\x00\x00\x00\x00\x00\x23\x28\x00\x00\x00\x00\
GET /stream.mp3?player=02:00:00:00:00:01 HTTP/1.0\r\n\r\n";

/// `audg` at LMS volume 50: old gains, adjust 1, preamp 255, new gains (16.16).
const AUDG_50: &[u8] = b"\x00\x16audg\
\x00\x00\x00\x80\x00\x00\x00\x80\x01\xff\x00\x00\x0c\x6f\x00\x00\x0c\x6f";

#[test]
fn decodes_captured_strm_start_field_by_field() {
    let mut d = Decoder::new();
    d.push(STRM_START);
    let Some(ServerMessage::Strm(s)) = d.next_message().unwrap() else {
        panic!("not a strm")
    };
    assert_eq!(s.command, StrmCommand::Start);
    assert_eq!((s.autostart, s.format), (b'1', b'f'));
    assert_eq!(s.pcm_sample_size, b'?');
    assert_eq!(s.threshold_kb, 255);
    assert_eq!(s.server_port, 9000);
    assert_eq!(s.server_ip, Ipv4Addr::UNSPECIFIED);
    assert!(s.header.starts_with(b"GET /stream.mp3"));
    assert_eq!(d.next_message().unwrap(), None);
    assert_eq!(d.pending(), 0);
}

#[test]
fn server_frames_round_trip_byte_for_byte() {
    for frame in [STRM_START, AUDG_50] {
        let mut d = Decoder::new();
        d.push(frame);
        let msg = d.next_message().unwrap().unwrap();
        let mut out = Vec::new();
        encode_server(&msg, &mut out).unwrap();
        assert_eq!(out, frame);
    }
}

#[test]
fn decodes_audg_gains() {
    let mut d = Decoder::new();
    d.push(AUDG_50);
    assert_eq!(
        d.next_message().unwrap(),
        Some(ServerMessage::Audg(Audg {
            old_gain: [128, 128],
            adjust: true,
            preamp: 255,
            gain: [0xc6f, 0xc6f],
            sequence: None,
        }))
    );
}

#[test]
fn an_audg_carries_the_number_of_its_command() {
    let mut frame = AUDG_50.to_vec();
    frame[1] += 4;
    frame.extend([0, 0, 1, 7]);
    let mut d = Decoder::new();
    d.push(&frame);
    let Some(ServerMessage::Audg(audg)) = d.next_message().unwrap() else {
        panic!("not an audg");
    };
    assert_eq!(audg.sequence, Some(0x107));
    let mut again = Vec::new();
    encode_server(&ServerMessage::Audg(audg), &mut again).unwrap();
    assert_eq!(again, frame);

    // LMS puts the name of another controller there: where the number is depends on it.
    frame[1] += 6;
    frame.extend([0; 6]);
    d.push(&frame);
    let Some(ServerMessage::Audg(audg)) = d.next_message().unwrap() else {
        panic!("not an audg");
    };
    assert_eq!(audg.sequence, None);
}

#[test]
fn every_server_message_round_trips() {
    let msgs = [
        ServerMessage::Strm(Strm::command(StrmCommand::Status, 1234)),
        ServerMessage::Strm(Strm::command(StrmCommand::Other(b'z'), 0)),
        ServerMessage::Aude {
            spdif: true,
            dac: false,
        },
        ServerMessage::Setd {
            id: 0,
            data: b"Kitchen\0".to_vec(),
        },
        ServerMessage::Serv {
            ip: Ipv4Addr::new(10, 0, 0, 2),
            sync_group: b"abc".to_vec(),
        },
        ServerMessage::Cont {
            metaint: 8192,
            loop_count: 1,
        },
        ServerMessage::Vers("9.0.2".into()),
        ServerMessage::Unknown {
            opcode: *b"grfe",
            len: 3,
        },
    ];
    for cmd in [
        StrmCommand::Start,
        StrmCommand::Pause,
        StrmCommand::Unpause,
        StrmCommand::Stop,
        StrmCommand::Flush,
        StrmCommand::Skip,
    ] {
        let mut out = Vec::new();
        encode_server(&ServerMessage::Strm(Strm::command(cmd, 7)), &mut out).unwrap();
        let mut d = Decoder::new();
        d.push(&out);
        let Some(ServerMessage::Strm(s)) = d.next_message().unwrap() else {
            panic!()
        };
        assert_eq!(s.command, cmd);
    }
    let mut stream = Vec::new();
    for m in &msgs {
        encode_server(m, &mut stream).unwrap();
    }
    let mut d = Decoder::new();
    // One byte at a time: frames split across reads are reassembled.
    let mut got = Vec::new();
    for b in &stream {
        d.push(std::slice::from_ref(b));
        while let Some(m) = d.next_message().unwrap() {
            got.push(m);
        }
    }
    assert_eq!(got, msgs);
}

#[test]
fn server_frame_too_long_for_its_length_field_is_refused() {
    let mut out = vec![9];
    let huge = ServerMessage::Unknown {
        opcode: *b"visu",
        len: usize::from(u16::MAX),
    };
    assert_eq!(
        encode_server(&huge, &mut out),
        Err(ProtocolError::TooLong {
            len: usize::from(u16::MAX) + 4
        })
    );
    assert_eq!(out, [9]);
    let fits = ServerMessage::Unknown {
        opcode: *b"visu",
        len: usize::from(u16::MAX) - 4,
    };
    encode_server(&fits, &mut out).unwrap();
    assert_eq!(out[1..3], [0xff, 0xff]);
}

#[test]
fn unknown_message_is_skipped_and_the_next_one_decoded() {
    let mut d = Decoder::new();
    d.push(b"\x00\x07visu\x01\x02\x03");
    d.push(b"\x00\x06aude\x01\x01");
    assert_eq!(
        d.next_message().unwrap(),
        Some(ServerMessage::Unknown {
            opcode: *b"visu",
            len: 3
        })
    );
    assert_eq!(
        d.next_message().unwrap(),
        Some(ServerMessage::Aude {
            spdif: true,
            dac: true
        })
    );
}

#[test]
fn truncated_message_is_an_error_and_the_stream_carries_on() {
    let mut d = Decoder::new();
    d.push(b"\x00\x08strm\x73\x31\x66\x3f");
    d.push(b"\x00\x02ab");
    for short in ["audg", "aude", "setd", "serv", "cont"] {
        d.push(&[0, 4]);
        d.push(short.as_bytes());
    }
    d.push(b"\x00\x09vers9.0.2");
    let err = d.next_message().unwrap_err();
    assert_eq!(
        err,
        ProtocolError::Truncated {
            opcode: "strm".into(),
            len: 8
        }
    );
    assert!(err.to_string().contains("strm"));
    assert_eq!(d.next_message(), Err(ProtocolError::NoOpcode { len: 2 }));
    for _ in 0..5 {
        assert!(matches!(
            d.next_message(),
            Err(ProtocolError::Truncated { .. })
        ));
    }
    assert_eq!(
        d.next_message().unwrap(),
        Some(ServerMessage::Vers("9.0.2".into()))
    );
}

#[test]
fn oversized_frame_is_dropped_whole() {
    let mut d = Decoder::new();
    let len = MAX_FRAME + 1;
    d.push(&u16::try_from(len).unwrap().to_be_bytes());
    d.push(&vec![b'x'; len]);
    d.push(b"\x00\x06aude\x00\x01");
    assert_eq!(d.next_message(), Err(ProtocolError::TooLong { len }));
    assert_eq!(
        d.next_message().unwrap(),
        Some(ServerMessage::Aude {
            spdif: false,
            dac: true
        })
    );
}

#[test]
fn incomplete_frame_waits_for_more_bytes() {
    let mut d = Decoder::new();
    assert_eq!(d.next_message().unwrap(), None);
    d.push(&[0]);
    assert_eq!(d.next_message().unwrap(), None);
    d.push(&[6, b'a']);
    assert_eq!(d.next_message().unwrap(), None);
    assert_eq!(d.pending(), 3);
}

#[test]
fn helo_matches_squeezelite_layout() {
    let msg = ClientMessage::Helo(Helo {
        device_id: DEVICE_SQUEEZEPLAY,
        revision: 0,
        mac: Mac([0x02, 0, 0, 0, 0, 0x01]),
        reconnect: true,
        bytes_received: 0x1_0000_0002,
        capabilities: "Model=melosik,flc".into(),
    });
    let mut out = Vec::new();
    encode(&msg, &mut out);
    let mut want = b"HELO\x00\x00\x00\x35\x0c\x00\x02\x00\x00\x00\x00\x01".to_vec();
    want.extend_from_slice(&[0; 16]);
    want.extend_from_slice(b"\x40\x00\x00\x00\x00\x01\x00\x00\x00\x02\x00\x00");
    want.extend_from_slice(b"Model=melosik,flc");
    assert_eq!(out, want);
    let mut buf = out.clone();
    let (op, payload) = split_client(&mut buf).unwrap();
    assert_eq!(&op, b"HELO");
    assert_eq!(payload.len(), 36 + 17);
    assert!(buf.is_empty());
}

#[test]
fn stat_is_61_bytes_and_reads_back() {
    let stat = Stat {
        event: *b"STMt",
        crlf: 0,
        stream_buffer_size: 2 << 20,
        stream_buffer_fullness: 1000,
        bytes_received: 0x2_0000_0003,
        jiffies: 123_456,
        output_buffer_size: 3_528_000,
        output_buffer_fullness: 4096,
        elapsed_seconds: 12,
        voltage: 0,
        elapsed_ms: 12_345,
        server_timestamp: 0xdead_beef,
        error_code: 0,
    };
    let mut out = Vec::new();
    encode(&ClientMessage::Stat(stat.clone()), &mut out);
    assert_eq!(out.len(), 61);
    assert_eq!(&out[..8], b"STAT\x00\x00\x00\x35");
    assert_eq!(&out[8..12], b"STMt");
    // signal_strength is always 0xffff: there is no Wi-Fi reading to report.
    assert_eq!(&out[31..33], b"\xff\xff");
    let mut buf = out;
    let (_, payload) = split_client(&mut buf).unwrap();
    assert_eq!(parse_stat(&payload), Some(stat));
    assert_eq!(parse_stat(&payload[1..]), None);
}

#[test]
fn small_client_messages() {
    let cases: [(ClientMessage, &[u8]); 4] = [
        (ClientMessage::Dsco(0), b"DSCO\x00\x00\x00\x01\x00"),
        (
            ClientMessage::Setd {
                id: 0,
                data: b"Den\0".to_vec(),
            },
            b"SETD\x00\x00\x00\x05\x00Den\x00",
        ),
        (
            ClientMessage::Resp(b"HTTP/1.0 200 OK\r\n\r\n".to_vec()),
            b"RESP\x00\x00\x00\x13HTTP/1.0 200 OK\r\n\r\n",
        ),
        (ClientMessage::Meta(b"x".to_vec()), b"META\x00\x00\x00\x01x"),
    ];
    for (msg, want) in cases {
        let mut out = Vec::new();
        encode(&msg, &mut out);
        assert_eq!(out, want, "{msg:?}");
    }
    let mut partial = b"STAT\x00\x00\x00\x35\x00".to_vec();
    assert_eq!(split_client(&mut partial), None);
    assert_eq!(split_client(&mut b"STA".to_vec()), None);
}

mod adversarial;
