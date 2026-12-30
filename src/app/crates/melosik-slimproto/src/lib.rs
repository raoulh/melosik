//! SlimProto messages and their binary encoding, without input or output.
//!
//! Wire layouts follow squeezelite's `slimproto.h` and `slimproto.c` at commit
//! b02a9ac77794c9914fa2b70caa98010e9f23cc2d
//! (<https://github.com/ralph-irving/squeezelite/blob/b02a9ac77794c9914fa2b70caa98010e9f23cc2d/slimproto.h>),
//! the player that LMS's `Slim/Networking/Slimproto.pm` is tested against.
//! Server frames: 2-byte big-endian length, 4-byte opcode, payload. Player frames: 4-byte
//! opcode, 4-byte big-endian payload length, payload. Every integer is big-endian.

use std::net::Ipv4Addr;

use melosik_core::Mac;

/// LMS never sends a larger frame; squeezelite drops the connection above it.
pub const MAX_FRAME: usize = 4096;
/// `deviceid` of a SqueezePlay-class player, the one LMS gives the full player UI.
pub const DEVICE_SQUEEZEPLAY: u8 = 12;
/// Unity gain of `audg`, 16.16 fixed point.
pub const GAIN_UNITY: u32 = 0x1_0000;

const STRM_FIXED: usize = 24;
const AUDG_FIXED: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrmCommand {
    Start,
    Pause,
    Unpause,
    Stop,
    Status,
    Flush,
    Skip,
    Other(u8),
}

impl StrmCommand {
    fn from_byte(b: u8) -> Self {
        match b {
            b's' => Self::Start,
            b'p' => Self::Pause,
            b'u' => Self::Unpause,
            b'q' => Self::Stop,
            b't' => Self::Status,
            b'f' => Self::Flush,
            b'a' => Self::Skip,
            other => Self::Other(other),
        }
    }

    #[cfg(test)]
    fn byte(self) -> u8 {
        match self {
            Self::Start => b's',
            Self::Pause => b'p',
            Self::Unpause => b'u',
            Self::Stop => b'q',
            Self::Status => b't',
            Self::Flush => b'f',
            Self::Skip => b'a',
            Self::Other(b) => b,
        }
    }
}

/// `strm`: the fields are kept as sent (ASCII digits and letters), the player interprets them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strm {
    pub command: StrmCommand,
    pub autostart: u8,
    pub format: u8,
    pub pcm_sample_size: u8,
    pub pcm_sample_rate: u8,
    pub pcm_channels: u8,
    pub pcm_endianness: u8,
    pub threshold_kb: u8,
    pub spdif_enable: u8,
    pub transition_period: u8,
    pub transition_type: u8,
    pub flags: u8,
    pub output_threshold: u8,
    pub slaves: u8,
    /// Interval in ms for `p` and `a`, jiffies for `u`, server timestamp for `t`.
    pub replay_gain: u32,
    pub server_port: u16,
    /// 0.0.0.0 means the address of the SlimProto server.
    pub server_ip: Ipv4Addr,
    /// HTTP request to send as is to the stream server.
    pub header: Vec<u8>,
}

impl Strm {
    /// A command without stream parameters, as LMS sends `t`, `q`, `p`, `u` or `f`.
    pub fn command(command: StrmCommand, replay_gain: u32) -> Self {
        Self {
            command,
            autostart: b'0',
            format: b'm',
            pcm_sample_size: b'?',
            pcm_sample_rate: b'?',
            pcm_channels: b'?',
            pcm_endianness: b'?',
            threshold_kb: 0,
            spdif_enable: b'0',
            transition_period: 0,
            transition_type: b'0',
            flags: 0,
            output_threshold: 0,
            slaves: 0,
            replay_gain,
            server_port: 0,
            server_ip: Ipv4Addr::UNSPECIFIED,
            header: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Audg {
    pub old_gain: [u32; 2],
    /// False: digital volume fixed at unity (the server leaves volume to the device).
    pub adjust: bool,
    pub preamp: u8,
    /// Left and right gains, 16.16 fixed point.
    pub gain: [u32; 2],
    /// Number of the last volume command LMS took from this device. None when LMS sends none, or
    /// when it answers another controller, whose own number follows then.
    pub sequence: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerMessage {
    Strm(Strm),
    Audg(Audg),
    Aude {
        spdif: bool,
        dac: bool,
    },
    Setd {
        id: u8,
        data: Vec<u8>,
    },
    Serv {
        ip: Ipv4Addr,
        sync_group: Vec<u8>,
    },
    Cont {
        metaint: u32,
        loop_count: u8,
    },
    Vers(String),
    /// Opcodes the player does not handle (`grfe`, `visu`, …): skipped whole.
    Unknown {
        opcode: [u8; 4],
        len: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Helo {
    pub device_id: u8,
    pub revision: u8,
    pub mac: Mac,
    pub reconnect: bool,
    pub bytes_received: u64,
    /// Comma-separated capabilities: `Model=…,ModelName=…,MaxSampleRate=…,flc,mp3,pcm`.
    pub capabilities: String,
}

/// `STAT` event and the player state the server reads from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stat {
    pub event: [u8; 4],
    pub crlf: u8,
    pub stream_buffer_size: u32,
    pub stream_buffer_fullness: u32,
    pub bytes_received: u64,
    pub jiffies: u32,
    pub output_buffer_size: u32,
    pub output_buffer_fullness: u32,
    pub elapsed_seconds: u32,
    pub voltage: u16,
    pub elapsed_ms: u32,
    pub server_timestamp: u32,
    pub error_code: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientMessage {
    Helo(Helo),
    Stat(Stat),
    /// HTTP response headers of the stream.
    Resp(Vec<u8>),
    /// Shoutcast metadata.
    Meta(Vec<u8>),
    Setd {
        id: u8,
        data: Vec<u8>,
    },
    /// Stream closed; the byte is the reason, 0 for a normal end.
    Dsco(u8),
}

impl ClientMessage {
    pub fn opcode(&self) -> [u8; 4] {
        *match self {
            Self::Helo(_) => b"HELO",
            Self::Stat(_) => b"STAT",
            Self::Resp(_) => b"RESP",
            Self::Meta(_) => b"META",
            Self::Setd { .. } => b"SETD",
            Self::Dsco(_) => b"DSCO",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    #[error("frame of {len} bytes shorter than its opcode")]
    NoOpcode { len: usize },
    #[error("{opcode} frame truncated: {len} bytes")]
    Truncated { opcode: String, len: usize },
    #[error("frame of {len} bytes above the {MAX_FRAME}-byte limit, skipped")]
    TooLong { len: usize },
}

/// Appends a player frame to `out`.
pub fn encode(msg: &ClientMessage, out: &mut Vec<u8>) {
    out.extend_from_slice(&msg.opcode());
    let len_at = out.len();
    out.extend_from_slice(&[0; 4]);
    match msg {
        ClientMessage::Helo(h) => {
            out.push(h.device_id);
            out.push(h.revision);
            out.extend_from_slice(&h.mac.0);
            out.extend_from_slice(&[0; 16]);
            out.extend_from_slice(&(if h.reconnect { 0x4000u16 } else { 0 }).to_be_bytes());
            put_u64_split(out, h.bytes_received);
            out.extend_from_slice(&[0; 2]);
            out.extend_from_slice(h.capabilities.as_bytes());
        }
        ClientMessage::Stat(s) => {
            out.extend_from_slice(&s.event);
            out.extend_from_slice(&[s.crlf, 0, 0]);
            out.extend_from_slice(&s.stream_buffer_size.to_be_bytes());
            out.extend_from_slice(&s.stream_buffer_fullness.to_be_bytes());
            put_u64_split(out, s.bytes_received);
            out.extend_from_slice(&0xffffu16.to_be_bytes());
            out.extend_from_slice(&s.jiffies.to_be_bytes());
            out.extend_from_slice(&s.output_buffer_size.to_be_bytes());
            out.extend_from_slice(&s.output_buffer_fullness.to_be_bytes());
            out.extend_from_slice(&s.elapsed_seconds.to_be_bytes());
            out.extend_from_slice(&s.voltage.to_be_bytes());
            out.extend_from_slice(&s.elapsed_ms.to_be_bytes());
            out.extend_from_slice(&s.server_timestamp.to_be_bytes());
            out.extend_from_slice(&s.error_code.to_be_bytes());
        }
        ClientMessage::Resp(b) | ClientMessage::Meta(b) => out.extend_from_slice(b),
        ClientMessage::Setd { id, data } => {
            out.push(*id);
            out.extend_from_slice(data);
        }
        ClientMessage::Dsco(reason) => out.push(*reason),
    }
    let len = u32::try_from(out.len() - len_at - 4).unwrap_or(u32::MAX);
    out[len_at..len_at + 4].copy_from_slice(&len.to_be_bytes());
}

/// Appends a server frame to `out`; a body too long for the 16-bit length is refused.
#[cfg(test)]
pub(crate) fn encode_server(msg: &ServerMessage, out: &mut Vec<u8>) -> Result<(), ProtocolError> {
    let start = out.len();
    out.extend_from_slice(&[0; 2]);
    match msg {
        ServerMessage::Strm(s) => {
            out.extend_from_slice(b"strm");
            out.extend_from_slice(&[
                s.command.byte(),
                s.autostart,
                s.format,
                s.pcm_sample_size,
                s.pcm_sample_rate,
                s.pcm_channels,
                s.pcm_endianness,
                s.threshold_kb,
                s.spdif_enable,
                s.transition_period,
                s.transition_type,
                s.flags,
                s.output_threshold,
                s.slaves,
            ]);
            out.extend_from_slice(&s.replay_gain.to_be_bytes());
            out.extend_from_slice(&s.server_port.to_be_bytes());
            out.extend_from_slice(&s.server_ip.octets());
            out.extend_from_slice(&s.header);
        }
        ServerMessage::Audg(a) => {
            out.extend_from_slice(b"audg");
            out.extend_from_slice(&a.old_gain[0].to_be_bytes());
            out.extend_from_slice(&a.old_gain[1].to_be_bytes());
            out.extend_from_slice(&[u8::from(a.adjust), a.preamp]);
            out.extend_from_slice(&a.gain[0].to_be_bytes());
            out.extend_from_slice(&a.gain[1].to_be_bytes());
            if let Some(sequence) = a.sequence {
                out.extend_from_slice(&sequence.to_be_bytes());
            }
        }
        ServerMessage::Aude { spdif, dac } => {
            out.extend_from_slice(b"aude");
            out.extend_from_slice(&[u8::from(*spdif), u8::from(*dac)]);
        }
        ServerMessage::Setd { id, data } => {
            out.extend_from_slice(b"setd");
            out.push(*id);
            out.extend_from_slice(data);
        }
        ServerMessage::Serv { ip, sync_group } => {
            out.extend_from_slice(b"serv");
            out.extend_from_slice(&ip.octets());
            out.extend_from_slice(sync_group);
        }
        ServerMessage::Cont {
            metaint,
            loop_count,
        } => {
            out.extend_from_slice(b"cont");
            out.extend_from_slice(&metaint.to_be_bytes());
            out.push(*loop_count);
        }
        ServerMessage::Vers(v) => {
            out.extend_from_slice(b"vers");
            out.extend_from_slice(v.as_bytes());
        }
        ServerMessage::Unknown { opcode, len } => {
            out.extend_from_slice(opcode);
            out.resize(out.len() + len, 0);
        }
    }
    let len = out.len() - start - 2;
    let Ok(len16) = u16::try_from(len) else {
        out.truncate(start);
        return Err(ProtocolError::TooLong { len });
    };
    out[start..start + 2].copy_from_slice(&len16.to_be_bytes());
    Ok(())
}

fn put_u64_split(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&((v >> 32) as u32).to_be_bytes());
    out.extend_from_slice(&(v as u32).to_be_bytes());
}

fn be_u32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Splits the server byte stream into messages. A bad frame is consumed and reported as an
/// error; the next call carries on with the following frame.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Bytes waiting for the rest of their frame; at most one frame of 65537 bytes.
    pub fn pending(&self) -> usize {
        self.buf.len()
    }

    pub fn next_message(&mut self) -> Result<Option<ServerMessage>, ProtocolError> {
        if self.buf.len() < 2 {
            return Ok(None);
        }
        let len = usize::from(u16::from_be_bytes([self.buf[0], self.buf[1]]));
        if self.buf.len() < 2 + len {
            return Ok(None);
        }
        let frame: Vec<u8> = self.buf.drain(..2 + len).skip(2).collect();
        if len > MAX_FRAME {
            return Err(ProtocolError::TooLong { len });
        }
        parse_server(&frame).map(Some)
    }
}

fn parse_server(frame: &[u8]) -> Result<ServerMessage, ProtocolError> {
    let Some((op, body)) = frame.split_first_chunk::<4>() else {
        return Err(ProtocolError::NoOpcode { len: frame.len() });
    };
    let need = |n: usize| {
        if body.len() < n {
            Err(ProtocolError::Truncated {
                opcode: String::from_utf8_lossy(op).into_owned(),
                len: frame.len(),
            })
        } else {
            Ok(())
        }
    };
    Ok(match op {
        b"strm" => {
            need(STRM_FIXED)?;
            ServerMessage::Strm(Strm {
                command: StrmCommand::from_byte(body[0]),
                autostart: body[1],
                format: body[2],
                pcm_sample_size: body[3],
                pcm_sample_rate: body[4],
                pcm_channels: body[5],
                pcm_endianness: body[6],
                threshold_kb: body[7],
                spdif_enable: body[8],
                transition_period: body[9],
                transition_type: body[10],
                flags: body[11],
                output_threshold: body[12],
                slaves: body[13],
                replay_gain: be_u32(body, 14),
                server_port: u16::from_be_bytes([body[18], body[19]]),
                server_ip: Ipv4Addr::new(body[20], body[21], body[22], body[23]),
                header: body[STRM_FIXED..].to_vec(),
            })
        }
        b"audg" => {
            need(AUDG_FIXED)?;
            ServerMessage::Audg(Audg {
                old_gain: [be_u32(body, 0), be_u32(body, 4)],
                adjust: body[8] != 0,
                preamp: body[9],
                gain: [be_u32(body, 10), be_u32(body, 14)],
                sequence: (body.len() == AUDG_FIXED + 4).then(|| be_u32(body, AUDG_FIXED)),
            })
        }
        b"aude" => {
            need(2)?;
            ServerMessage::Aude {
                spdif: body[0] != 0,
                dac: body[1] != 0,
            }
        }
        b"setd" => {
            need(1)?;
            ServerMessage::Setd {
                id: body[0],
                data: body[1..].to_vec(),
            }
        }
        b"serv" => {
            need(4)?;
            ServerMessage::Serv {
                ip: Ipv4Addr::new(body[0], body[1], body[2], body[3]),
                sync_group: body[4..].to_vec(),
            }
        }
        b"cont" => {
            need(5)?;
            ServerMessage::Cont {
                metaint: be_u32(body, 0),
                loop_count: body[4],
            }
        }
        b"vers" => ServerMessage::Vers(String::from_utf8_lossy(body).into_owned()),
        _ => ServerMessage::Unknown {
            opcode: *op,
            len: body.len(),
        },
    })
}

/// Splits a player byte stream into `(opcode, payload)`.
#[cfg(test)]
pub(crate) fn split_client(buf: &mut Vec<u8>) -> Option<([u8; 4], Vec<u8>)> {
    if buf.len() < 8 {
        return None;
    }
    let len = be_u32(buf, 4) as usize;
    if buf.len() < 8 + len {
        return None;
    }
    let frame: Vec<u8> = buf.drain(..8 + len).collect();
    let op = [frame[0], frame[1], frame[2], frame[3]];
    Some((op, frame[8..].to_vec()))
}

/// Reads back the fields of a `STAT` payload.
#[cfg(test)]
pub(crate) fn parse_stat(p: &[u8]) -> Option<Stat> {
    if p.len() != 53 {
        return None;
    }
    let u16_at = |at: usize| u16::from_be_bytes([p[at], p[at + 1]]);
    Some(Stat {
        event: [p[0], p[1], p[2], p[3]],
        crlf: p[4],
        stream_buffer_size: be_u32(p, 7),
        stream_buffer_fullness: be_u32(p, 11),
        bytes_received: (u64::from(be_u32(p, 15)) << 32) | u64::from(be_u32(p, 19)),
        jiffies: be_u32(p, 25),
        output_buffer_size: be_u32(p, 29),
        output_buffer_fullness: be_u32(p, 33),
        elapsed_seconds: be_u32(p, 37),
        voltage: u16_at(41),
        elapsed_ms: be_u32(p, 43),
        server_timestamp: be_u32(p, 47),
        error_code: u16_at(51),
    })
}

#[cfg(test)]
mod tests;
