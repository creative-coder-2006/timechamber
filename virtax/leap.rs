//! When a machine's time may be skipped, and how far. Knows nothing of KVM, so that it can be tested by itself.

/// What was seen of a machine while its processors were held still. Every time is in cycles of its own counter.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub now: u64,
    /// When each processor's timer goes off; 0 for one that is not set.
    pub armed: &'a [u64],
    /// Whether every processor sleeps with no interrupt on its way to it.
    pub asleep: bool,
    /// Whether the machine counts on a timer that cannot be read to the cycle.
    pub hidden_timer: bool,
    /// Whether a device still owes the machine an answer, holds something that it gave it to send or that came for it, or
    /// has answered something that it has not taken notice of yet.
    pub device_owes: bool,
    /// Whether somebody outside owes it an answer.
    pub outside_owes: bool,
}

impl Seen<'_> {
    /// Until when the machine rests, whatever happens: its next timer, or `u64::MAX` if none is set. Nothing for a machine
    /// that works, that waits for somebody, or that has a timer which is due already.
    pub fn rests_until(&self) -> Option<u64> {
        if !self.asleep || self.hidden_timer || self.device_owes || self.outside_owes {
            return None;
        }
        let next = self
            .armed
            .iter()
            .copied()
            .filter(|at| *at != 0)
            .min()
            .unwrap_or(u64::MAX);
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
#[path = "leap_tests.rs"]
mod tests;
