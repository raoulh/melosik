//! USB feature unit volume, in 1/256 dB as UAC1 defines it.

/// One decibel in UAC1 volume units.
pub const DB: i16 = 256;

/// Range offered to the host: -100 dB to 0 dB in 1 dB steps. Both amps reach lower,
/// but a longer range only adds inaudible steps to the host's mixer.
pub const MIN: i16 = -100 * DB;
pub const MAX: i16 = 0;
pub const RES: i16 = DB;

/// Volume at power-up, before the host restores its mixer: quiet enough for a speaker on
/// a 12.6 V supply.
pub const DEFAULT: i16 = -30 * DB;
const _: () = assert!(MIN < DEFAULT && DEFAULT < MAX);

pub fn clamp(v: i16) -> i16 {
    v.clamp(MIN, MAX)
}

/// Attenuation below 0 dB in half decibels, rounded to nearest.
pub fn attenuation_half_db(v: i16) -> u16 {
    let att = -i32::from(clamp(v));
    ((att + DB as i32 / 4) / (DB as i32 / 2)) as u16
}

/// Attenuation below 0 dB in quarter decibels, rounded to nearest.
pub fn attenuation_quarter_db(v: i16) -> u16 {
    let att = -i32::from(clamp(v));
    ((att + DB as i32 / 8) / (DB as i32 / 4)) as u16
}

/// Attenuation below 0 dB in whole decibels, rounded to nearest.
pub fn attenuation_db(v: i16) -> u16 {
    let att = -i32::from(clamp(v));
    ((att + DB as i32 / 2) / DB as i32) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range() {
        assert_eq!((MAX - MIN) % RES, 0);
        assert_eq!(clamp(i16::MIN), MIN);
        assert_eq!(clamp(i16::MAX), MAX);
    }

    #[test]
    fn attenuation_rounds_to_nearest_step() {
        assert_eq!(attenuation_db(0), 0);
        assert_eq!(attenuation_db(-DB), 1);
        assert_eq!(attenuation_db(-DB - DB / 2 + 1), 1);
        assert_eq!(attenuation_db(-DB - DB / 2), 2);
        assert_eq!(attenuation_db(MIN), 100);
        assert_eq!(attenuation_db(i16::MIN), 100);
        assert_eq!(attenuation_db(5 * DB), 0);
        assert_eq!(attenuation_half_db(0), 0);
        assert_eq!(attenuation_half_db(-DB / 2), 1);
        assert_eq!(attenuation_half_db(-DB), 2);
        assert_eq!(attenuation_half_db(MIN), 200);
        assert_eq!(attenuation_quarter_db(-DB / 4), 1);
        assert_eq!(attenuation_quarter_db(-DB / 8 + 1), 0);
        assert_eq!(attenuation_quarter_db(-DB / 8), 1);
        assert_eq!(attenuation_quarter_db(MIN), 400);
    }
}
