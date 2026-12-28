//! HID descriptor and report of the front panel.
//!
//! Linux turns each usage into an evdev code. A single application collection keeps the name
//! of the input device to the USB manufacturer and product strings, with no suffix.

pub const USAGE_PLAY_PAUSE: u8 = 0xcd; // KEY_PLAYPAUSE
pub const USAGE_SLEEP: u8 = 0x32; // KEY_SLEEP
pub const USAGE_POWER: u8 = 0x30; // KEY_POWER
pub const USAGE_DIAL: u8 = 0x37; // REL_DIAL

pub const KEY_PUSH: u8 = 1 << 0;
pub const KEY_SNOOZE: u8 = 1 << 1;
pub const KEY_STANDBY: u8 = 1 << 2;

/// The key bits, then the signed steps of the dial.
pub const REPORT_LEN: usize = 2;
pub type Report = [u8; REPORT_LEN];

/// A turn sums its steps in one report while the host waits, so a slow poll loses none.
pub const POLL_MS: u8 = 8;

/// Largest step count one report holds, the logical maximum of the dial.
const DIAL_MAX: i16 = 127;

pub const REPORT_DESCRIPTOR: [u8; 41] = [
    0x05,
    0x0c, // usage page: consumer
    0x09,
    0x01, // usage: consumer control
    0xa1,
    0x01, // collection: application
    0x15,
    0x00, // logical minimum 0
    0x25,
    0x01, // logical maximum 1
    0x75,
    0x01, // report size 1
    0x95,
    0x03, // report count 3
    0x09,
    USAGE_PLAY_PAUSE,
    0x09,
    USAGE_SLEEP,
    0x09,
    USAGE_POWER,
    0x81,
    0x02, // input: data, variable, absolute
    0x95,
    0x05, // report count 5
    0x81,
    0x03, // input: constant
    0x05,
    0x01, // usage page: generic desktop
    0x09,
    USAGE_DIAL,
    0x15,
    0x81, // logical minimum -127
    0x25,
    0x7f, // logical maximum 127
    0x75,
    0x08, // report size 8
    0x95,
    0x01, // report count 1
    0x81,
    0x06, // input: data, variable, relative
    0xc0, // end collection
];

/// Builds a report and leaves in `steps` what does not fit in it.
pub fn report(keys: u8, steps: &mut i16) -> Report {
    let dial = (*steps).clamp(-DIAL_MAX, DIAL_MAX);
    *steps -= dial;
    [keys, dial as i8 as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Field {
        bit: usize,
        page: u8,
        usage: u8,
        min: i8,
        max: i8,
        flags: u8,
    }

    /// Reads the one-byte short items of the descriptor, as the host does.
    fn fields() -> (Vec<Field>, usize, usize) {
        let (mut page, mut min, mut max, mut size, mut count) = (0, 0, 0, 0, 0);
        let (mut usages, mut out, mut bit) = (Vec::new(), Vec::new(), 0);
        let (mut depth, mut collections) = (0, 0);
        let mut items = REPORT_DESCRIPTOR.iter().copied();
        while let Some(item) = items.next() {
            if item == 0xc0 {
                depth -= 1;
                continue;
            }
            let value = items.next().unwrap();
            match item {
                0x05 => page = value,
                0x09 => usages.push(value),
                0x15 => min = value as i8,
                0x25 => max = value as i8,
                0x75 => size = usize::from(value),
                0x95 => count = usize::from(value),
                0xa1 => {
                    assert_eq!((page, usages.as_slice(), value), (0x0c, &[0x01][..], 1));
                    usages.clear();
                    collections += 1;
                    depth += 1;
                }
                0x81 => {
                    for (i, &usage) in usages.iter().enumerate() {
                        out.push(Field {
                            bit: bit + i * size,
                            page,
                            usage,
                            min,
                            max,
                            flags: value,
                        });
                    }
                    usages.clear();
                    bit += size * count;
                }
                other => panic!("unexpected item {other:#04x}"),
            }
        }
        assert_eq!(depth, 0);
        (out, bit, collections)
    }

    #[test]
    fn descriptor_describes_the_report() {
        let (fields, bits, collections) = fields();
        assert_eq!(bits, REPORT_LEN * 8);
        assert_eq!(collections, 1);
        let key = |mask: u8, usage| Field {
            bit: mask.trailing_zeros() as usize,
            page: 0x0c,
            usage,
            min: 0,
            max: 1,
            flags: 0x02,
        };
        assert_eq!(
            fields,
            [
                key(KEY_PUSH, USAGE_PLAY_PAUSE),
                key(KEY_SNOOZE, USAGE_SLEEP),
                key(KEY_STANDBY, USAGE_POWER),
                Field {
                    bit: 8,
                    page: 0x01,
                    usage: USAGE_DIAL,
                    min: -127,
                    max: 127,
                    flags: 0x06,
                },
            ]
        );
    }

    #[test]
    fn report_carries_what_fits() {
        let mut steps = -3;
        assert_eq!(report(KEY_SNOOZE, &mut steps), [2, 0xfd]);
        assert_eq!(steps, 0);
        let mut steps = 130;
        assert_eq!(report(0, &mut steps), [0, 127]);
        assert_eq!(report(0, &mut steps), [0, 3]);
        let mut steps = -130;
        assert_eq!(report(0, &mut steps), [0, 0x81]);
        assert_eq!(steps, -3);
    }
}
