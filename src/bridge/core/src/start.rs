//! Way out of a firmware that never reaches the USB host, which could then not ask it to
//! restart in the bootloader: opening the enclosure would be the only one left.

/// Under the time the update tool gives the bridge to come back, at one watchdog timeout each.
pub const MAX_FAILED: u32 = 5;

/// How many runs in a row have ended in a panic or a hang before USB was configured, this last
/// one included. `before` is the count that run started with, zeroed once USB was configured.
/// A missing host is not a failure: that run does not end.
pub fn failed_starts(before: u32, last_run_failed: bool) -> u32 {
    if last_run_failed {
        before.saturating_add(1)
    } else {
        0
    }
}

pub fn gives_up(failed: u32) -> bool {
    failed >= MAX_FAILED
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bridge from power-on: each run says whether it configured USB before it failed.
    /// Returns the run that goes to the bootloader instead, counted from 1.
    fn gives_up_at(configured: &[bool]) -> Option<usize> {
        let mut scratch = failed_starts(0xDEAD_BEEF, false);
        for (run, configured) in configured.iter().enumerate() {
            if gives_up(scratch) {
                return Some(run + 1);
            }
            if *configured {
                scratch = 0;
            }
            scratch = failed_starts(scratch, true);
        }
        None
    }

    #[test]
    fn five_failures_in_a_row_give_up() {
        assert_eq!(gives_up_at(&[false; 5]), None);
        assert_eq!(gives_up_at(&[false; 6]), Some(6));
    }

    #[test]
    fn a_run_that_reached_the_host_starts_the_count_again() {
        assert_eq!(gives_up_at(&[true; 50]), None);
        let mut runs = [false; 12];
        runs[4] = true;
        assert_eq!(gives_up_at(&runs), Some(10));
    }

    #[test]
    fn a_power_up_ignores_what_the_register_holds() {
        assert_eq!(failed_starts(u32::MAX, false), 0);
    }

    #[test]
    fn the_count_does_not_wrap() {
        assert_eq!(failed_starts(u32::MAX, true), u32::MAX);
    }
}
