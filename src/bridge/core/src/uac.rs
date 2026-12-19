//! USB Audio Class 1.0 descriptors and class requests for a stereo speaker.
//!
//! Descriptor payloads exclude bLength and bDescriptorType, which the USB stack adds.
//! Topology: input terminal 1 (USB streaming) -> feature unit 2 (master mute and volume)
//! -> output terminal 3 (speaker).

use crate::format::{RATES, SampleFormat, rate_from_bytes, rate_to_bytes};
use crate::volume;

pub const CLASS_AUDIO: u8 = 0x01;
pub const SUBCLASS_AUDIOCONTROL: u8 = 0x01;
pub const SUBCLASS_AUDIOSTREAMING: u8 = 0x02;
pub const CS_INTERFACE: u8 = 0x24;
pub const CS_ENDPOINT: u8 = 0x25;

const INPUT_TERMINAL_ID: u8 = 1;
const FEATURE_UNIT_ID: u8 = 2;
const OUTPUT_TERMINAL_ID: u8 = 3;

/// Feedback refreshed every 2^1 ms, the fastest UAC1 allows.
pub const FEEDBACK_REFRESH: u8 = 1;
/// 10.14 feedback on full speed is three bytes.
pub const FEEDBACK_PACKET_SIZE: u16 = 3;

pub const fn ac_header(streaming_interface: u8) -> [u8; 7] {
    let total = AC_TOTAL_LENGTH;
    [
        0x01,
        0x00,
        0x01,
        total as u8,
        (total >> 8) as u8,
        1,
        streaming_interface,
    ]
}

pub const INPUT_TERMINAL: [u8; 10] = [
    0x02,
    INPUT_TERMINAL_ID,
    0x01,
    0x01, // USB streaming
    0x00,
    2, // channels
    0x03,
    0x00, // left front, right front
    0x00,
    0x00,
];

pub const FEATURE_UNIT: [u8; 8] = [
    0x06,
    FEATURE_UNIT_ID,
    INPUT_TERMINAL_ID,
    1,    // bControlSize
    0x03, // master: mute, volume
    0x00, // left
    0x00, // right
    0x00,
];

pub const OUTPUT_TERMINAL: [u8; 7] = [
    0x03,
    OUTPUT_TERMINAL_ID,
    0x01,
    0x03, // speaker
    0x00,
    FEATURE_UNIT_ID,
    0x00,
];

/// Sum of the class-specific AudioControl descriptors, header included.
pub const AC_TOTAL_LENGTH: u16 =
    (7 + 2 + INPUT_TERMINAL.len() + 2 + FEATURE_UNIT.len() + 2 + OUTPUT_TERMINAL.len() + 2) as u16;

pub const AS_GENERAL: [u8; 5] = [0x01, INPUT_TERMINAL_ID, 1, 0x01, 0x00];

pub const FORMAT_TYPE_LEN: usize = 6 + 3 * RATES.len();

pub const fn format_type(fmt: SampleFormat) -> [u8; FORMAT_TYPE_LEN] {
    let mut d = [0u8; FORMAT_TYPE_LEN];
    d[0] = 0x02; // FORMAT_TYPE
    d[1] = 0x01; // type I
    d[2] = 2;
    d[3] = fmt.subslot_size();
    d[4] = fmt.bit_resolution();
    d[5] = RATES.len() as u8;
    let mut i = 0;
    while i < RATES.len() {
        let b = rate_to_bytes(RATES[i]);
        d[6 + 3 * i] = b[0];
        d[7 + 3 * i] = b[1];
        d[8 + 3 * i] = b[2];
        i += 1;
    }
    d
}

/// Class-specific isochronous endpoint: sampling frequency control, no lock delay.
pub const AS_ENDPOINT: [u8; 5] = [0x01, 0x01, 0x00, 0x00, 0x00];

const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const GET_MIN: u8 = 0x82;
const GET_MAX: u8 = 0x83;
const GET_RES: u8 = 0x84;
const MUTE_CONTROL: u8 = 0x01;
const VOLUME_CONTROL: u8 = 0x02;
const SAMPLING_FREQ_CONTROL: u8 = 0x01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipient {
    Interface,
    Endpoint,
}

/// A class-specific control request, already filtered on its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub recipient: Recipient,
    pub request: u8,
    pub value: u16,
    pub index: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Volume(i16),
    Mute(bool),
    Rate(u32),
}

/// Feature unit and sampling frequency state as the host sees it.
#[derive(Clone, Debug)]
pub struct Controls {
    control_interface: u8,
    data_endpoint: u8,
    pub volume: i16,
    pub mute: bool,
    pub rate: u32,
}

impl Controls {
    pub fn new(control_interface: u8, data_endpoint: u8, rate: u32) -> Controls {
        Controls {
            control_interface,
            data_endpoint,
            volume: volume::DEFAULT,
            mute: false,
            rate,
        }
    }

    fn is_feature_unit(&self, s: &Setup) -> bool {
        s.recipient == Recipient::Interface
            && s.index == (u16::from(FEATURE_UNIT_ID) << 8) | u16::from(self.control_interface)
            && (s.value & 0xff) == 0
    }

    fn is_rate(&self, s: &Setup) -> bool {
        s.recipient == Recipient::Endpoint
            && s.index == u16::from(self.data_endpoint)
            && s.value >> 8 == u16::from(SAMPLING_FREQ_CONTROL)
    }

    /// Host-to-device request. `None` rejects it with a stall.
    pub fn control_out(&mut self, s: &Setup, data: &[u8]) -> Option<Option<Change>> {
        if s.request != SET_CUR {
            return None;
        }
        if self.is_rate(s) {
            let rate = rate_from_bytes(data).filter(|r| RATES.contains(r))?;
            let changed = rate != self.rate;
            self.rate = rate;
            return Some(changed.then_some(Change::Rate(rate)));
        }
        if !self.is_feature_unit(s) {
            return None;
        }
        match (s.value >> 8) as u8 {
            MUTE_CONTROL => {
                let mute = *data.first()? != 0;
                let changed = mute != self.mute;
                self.mute = mute;
                Some(changed.then_some(Change::Mute(mute)))
            }
            VOLUME_CONTROL => {
                let raw = data.get(..2)?;
                let v = volume::clamp(i16::from_le_bytes([raw[0], raw[1]]));
                let changed = v != self.volume;
                self.volume = v;
                Some(changed.then_some(Change::Volume(v)))
            }
            _ => None,
        }
    }

    /// Device-to-host request: fills `buf` and returns the length, `None` stalls.
    pub fn control_in(&self, s: &Setup, buf: &mut [u8]) -> Option<usize> {
        if self.is_rate(s) {
            if s.request != GET_CUR {
                return None;
            }
            return put(buf, &rate_to_bytes(self.rate));
        }
        if !self.is_feature_unit(s) {
            return None;
        }
        match ((s.value >> 8) as u8, s.request) {
            (MUTE_CONTROL, GET_CUR) => put(buf, &[u8::from(self.mute)]),
            (VOLUME_CONTROL, GET_CUR) => put(buf, &self.volume.to_le_bytes()),
            (VOLUME_CONTROL, GET_MIN) => put(buf, &volume::MIN.to_le_bytes()),
            (VOLUME_CONTROL, GET_MAX) => put(buf, &volume::MAX.to_le_bytes()),
            (VOLUME_CONTROL, GET_RES) => put(buf, &volume::RES.to_le_bytes()),
            _ => None,
        }
    }
}

fn put(buf: &mut [u8], data: &[u8]) -> Option<usize> {
    let dst = buf.get_mut(..data.len())?;
    dst.copy_from_slice(data);
    Some(data.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AC_IF: u8 = 0;
    const EP: u8 = 0x01;

    fn fu(request: u8, control: u8) -> Setup {
        Setup {
            recipient: Recipient::Interface,
            request,
            value: u16::from(control) << 8,
            index: (u16::from(FEATURE_UNIT_ID) << 8) | u16::from(AC_IF),
        }
    }

    fn ep(request: u8, addr: u8) -> Setup {
        Setup {
            recipient: Recipient::Endpoint,
            request,
            value: 0x0100,
            index: u16::from(addr),
        }
    }

    fn controls() -> Controls {
        Controls::new(AC_IF, EP, 48_000)
    }

    #[test]
    fn ac_total_length_matches_descriptors() {
        assert_eq!(AC_TOTAL_LENGTH, 9 + 12 + 10 + 9);
        let h = ac_header(1);
        assert_eq!(u16::from_le_bytes([h[3], h[4]]), AC_TOTAL_LENGTH);
        assert_eq!(h[6], 1);
    }

    #[test]
    fn format_type_lists_both_rates() {
        let d = format_type(SampleFormat::S24);
        assert_eq!(d.len() + 2, 14);
        assert_eq!(&d[..6], &[0x02, 0x01, 2, 3, 24, 2]);
        assert_eq!(&d[6..9], &[0x44, 0xac, 0x00]);
        assert_eq!(&d[9..12], &[0x80, 0xbb, 0x00]);
        assert_eq!(&format_type(SampleFormat::S16)[3..5], &[2, 16]);
    }

    #[test]
    fn volume_set_get_and_range() {
        let mut c = controls();
        let mut buf = [0u8; 4];
        assert_eq!(
            c.control_in(&fu(GET_CUR, VOLUME_CONTROL), &mut buf),
            Some(2)
        );
        assert_eq!(i16::from_le_bytes([buf[0], buf[1]]), volume::DEFAULT);
        for (req, want) in [
            (GET_MIN, volume::MIN),
            (GET_MAX, volume::MAX),
            (GET_RES, volume::RES),
        ] {
            assert_eq!(c.control_in(&fu(req, VOLUME_CONTROL), &mut buf), Some(2));
            assert_eq!(i16::from_le_bytes([buf[0], buf[1]]), want);
        }
        let v = (-12i16 * 256).to_le_bytes();
        assert_eq!(
            c.control_out(&fu(SET_CUR, VOLUME_CONTROL), &v),
            Some(Some(Change::Volume(-3072)))
        );
        assert_eq!(c.control_out(&fu(SET_CUR, VOLUME_CONTROL), &v), Some(None));
        let loud = 6i16.wrapping_mul(256).to_le_bytes();
        assert_eq!(
            c.control_out(&fu(SET_CUR, VOLUME_CONTROL), &loud),
            Some(Some(Change::Volume(0)))
        );
        assert_eq!(c.control_out(&fu(SET_CUR, VOLUME_CONTROL), &[1]), None);
    }

    #[test]
    fn mute_set_get() {
        let mut c = controls();
        let mut buf = [0u8; 1];
        assert_eq!(
            c.control_out(&fu(SET_CUR, MUTE_CONTROL), &[1]),
            Some(Some(Change::Mute(true)))
        );
        assert_eq!(c.control_in(&fu(GET_CUR, MUTE_CONTROL), &mut buf), Some(1));
        assert_eq!(buf[0], 1);
        assert_eq!(c.control_out(&fu(SET_CUR, MUTE_CONTROL), &[1]), Some(None));
        assert_eq!(c.control_out(&fu(SET_CUR, MUTE_CONTROL), &[]), None);
        assert_eq!(c.control_in(&fu(GET_MIN, MUTE_CONTROL), &mut buf), None);
    }

    #[test]
    fn rate_only_on_the_data_endpoint_and_advertised_rates() {
        let mut c = controls();
        let mut buf = [0u8; 3];
        assert_eq!(
            c.control_out(&ep(SET_CUR, 0x01), &rate_to_bytes(44_100)),
            Some(Some(Change::Rate(44_100)))
        );
        assert_eq!(c.control_in(&ep(GET_CUR, 0x01), &mut buf), Some(3));
        assert_eq!(rate_from_bytes(&buf), Some(44_100));
        assert_eq!(
            c.control_out(&ep(SET_CUR, 0x01), &rate_to_bytes(44_100)),
            Some(None)
        );
        assert_eq!(
            c.control_out(&ep(SET_CUR, 0x01), &rate_to_bytes(96_000)),
            None
        );
        for other in [0x02, 0x81, 0x0101] {
            let mut req = ep(SET_CUR, 0);
            req.index = other;
            assert_eq!(c.control_out(&req, &rate_to_bytes(48_000)), None);
        }
        assert_eq!(c.control_in(&ep(GET_MAX, 0x01), &mut buf), None);
        assert_eq!(c.rate, 44_100);
    }

    #[test]
    fn foreign_requests_are_rejected() {
        let mut c = controls();
        let mut buf = [0u8; 2];
        let mut other_unit = fu(SET_CUR, VOLUME_CONTROL);
        other_unit.index = (5 << 8) | u16::from(AC_IF);
        assert_eq!(c.control_out(&other_unit, &[0, 0]), None);
        let mut channel = fu(GET_CUR, VOLUME_CONTROL);
        channel.value |= 1;
        assert_eq!(c.control_in(&channel, &mut buf), None);
        assert_eq!(c.control_out(&fu(GET_CUR, VOLUME_CONTROL), &[0, 0]), None);
        assert_eq!(c.control_out(&fu(SET_CUR, 0x03), &[0]), None);
        assert_eq!(
            c.control_in(&fu(GET_CUR, VOLUME_CONTROL), &mut [0u8; 1]),
            None
        );
    }
}
