//! When a machine's time may be skipped, and how far. Knows nothing of KVM, so that it can be tested by itself.

/// What was seen of a machine while its processors were held still. Every time is in cycles of its own counter.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub now: u64,
    /// The end of the span that the machine was given to live.
    pub end: u64,
    /// When each processor's timer goes off; 0 for one that is not set.
    pub armed: &'a [u64],
    /// Whether every processor sleeps with no interrupt on its way to it.
    pub asleep: bool,
    /// Whether a disk still owes the machine an answer.
    pub disk_owes: bool,
    /// Whether somebody outside does.
    pub outside_owes: bool,
}

impl Seen<'_> {
    /// The time that the machine may be taken to at once: its next timer, or the end of its span if that comes first.
    /// Nothing for a machine that works, that waits for somebody, or that has a timer which is due already.
    pub fn leap(&self) -> Option<u64> {
        if !self.asleep || self.disk_owes || self.outside_owes {
            return None;
        }
        let next = self
            .armed
            .iter()
            .copied()
            .filter(|at| *at != 0)
            .min()
            .map_or(self.end, |at| at.min(self.end));
        (next > self.now).then_some(next)
    }
}

/// `nanos` nanoseconds in cycles of a counter that makes `khz` thousand of them a second.
pub fn cycles(nanos: u64, khz: u64) -> u64 {
    u64::try_from(u128::from(nanos) * u128::from(khz) / 1_000_000).unwrap_or(u64::MAX)
}

/// `cycles` cycles of a counter that makes `khz` thousand of them a second, in nanoseconds.
pub fn nanos(cycles: u64, khz: u64) -> u64 {
    u64::try_from(u128::from(cycles) * 1_000_000 / u128::from(khz.max(1))).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Seen<'static> = Seen {
        now: 1000,
        end: 9000,
        armed: &[0, 5000, 3000],
        asleep: true,
        disk_owes: false,
        outside_owes: false,
    };

    #[test]
    fn a_sleeping_machine_is_taken_to_its_next_timer() {
        assert_eq!(QUIET.leap(), Some(3000));
    }

    #[test]
    fn it_is_never_taken_past_the_end_of_its_span() {
        assert_eq!(Seen { end: 2000, ..QUIET }.leap(), Some(2000));
        assert_eq!(
            Seen {
                armed: &[0, 0],
                ..QUIET
            }
            .leap(),
            Some(9000),
            "no timer is set"
        );
        assert_eq!(Seen { end: 1000, ..QUIET }.leap(), None, "the span is over");
    }

    #[test]
    fn a_machine_that_works_or_waits_for_somebody_is_left_alone() {
        assert_eq!(
            Seen {
                asleep: false,
                ..QUIET
            }
            .leap(),
            None,
            "a processor works"
        );
        assert_eq!(
            Seen {
                disk_owes: true,
                ..QUIET
            }
            .leap(),
            None,
            "a disk owes an answer"
        );
        assert_eq!(
            Seen {
                outside_owes: true,
                ..QUIET
            }
            .leap(),
            None,
            "somebody outside owes an answer"
        );
    }

    #[test]
    fn a_timer_that_is_due_already_wakes_the_machine_by_itself() {
        assert_eq!(
            Seen {
                armed: &[900, 5000],
                ..QUIET
            }
            .leap(),
            None
        );
        assert_eq!(
            Seen {
                armed: &[1000],
                ..QUIET
            }
            .leap(),
            None
        );
    }

    /// Numbers that look random and are the same in every run.
    fn dice(mut state: u64) -> impl FnMut(u64) -> u64 {
        move |sides| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % sides
        }
    }

    #[test]
    fn no_timer_is_ever_passed_over_and_time_never_goes_back() {
        let mut roll = dice(0x5eed);
        for _ in 0..200_000 {
            let now = roll(1 << 40);
            let armed: Vec<u64> = (0..1 + roll(8))
                .map(|_| if roll(3) == 0 { 0 } else { roll(1 << 41) })
                .collect();
            let seen = Seen {
                now,
                end: now + roll(1 << 40),
                armed: &armed,
                asleep: roll(8) != 0,
                disk_owes: roll(8) == 0,
                outside_owes: roll(8) == 0,
            };
            let Some(to) = seen.leap() else { continue };
            assert!(to > now && to <= seen.end, "{seen:?} went to {to}");
            assert!(
                armed.iter().all(|at| *at == 0 || *at >= to),
                "{seen:?} went to {to}, past a timer"
            );
            assert!(
                seen.asleep && !seen.disk_owes && !seen.outside_owes,
                "{seen:?} went to {to}"
            );
        }
    }

    #[test]
    fn a_span_of_years_fits() {
        const YEAR: u64 = 365 * 86_400 * 1_000_000_000;
        for khz in [1_000_000, 2_445_404, 5_800_000] {
            let there = cycles(YEAR, khz);
            assert_eq!(there / khz / 1000, 365 * 86_400, "at {khz} kHz");
            assert!(YEAR - nanos(there, khz) <= 1);
        }
        assert_eq!(
            cycles(u64::MAX, 5_000_000),
            u64::MAX,
            "too long a span is the longest, not a short one"
        );
    }
}
