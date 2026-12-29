use super::*;

/// Every machine there is, as far as the rule can tell two apart: up to three processors, each timer not set, due long
/// ago, due now, a moment later or far off, and every answer to each of the four questions.
fn every_machine(mut look: impl FnMut(Seen<'_>)) -> usize {
    const NOW: u64 = 1000;
    const TIMERS: [u64; 7] = [0, 1, NOW - 1, NOW, NOW + 1, NOW + 500, u64::MAX];
    let mut count = 0;
    for processors in 1..=3u32 {
        for timers in 0..TIMERS.len().pow(processors) {
            let armed: Vec<u64> = (0..processors)
                .map(|at| TIMERS[timers / TIMERS.len().pow(at) % TIMERS.len()])
                .collect();
            for answers in 0..16u8 {
                let says = |at: u8| answers >> at & 1 != 0;
                look(Seen {
                    now: NOW,
                    armed: &armed,
                    asleep: says(0),
                    hidden_timer: says(1),
                    device_owes: says(2),
                    outside_owes: says(3),
                });
                count += 1;
            }
        }
    }
    count
}

#[test]
fn a_machine_rests_only_if_nothing_at_all_keeps_it() {
    let count = every_machine(|seen| {
        let set = || seen.armed.iter().filter(|at| **at != 0);
        let nothing_keeps_it =
            seen.asleep && !seen.hidden_timer && !seen.device_owes && !seen.outside_owes;
        let due = set().any(|at| *at <= seen.now);
        match seen.rests_until() {
            Some(until) => {
                assert!(nothing_keeps_it && !due, "{seen:?} is said to rest");
                assert!(set().all(|at| *at >= until), "{seen:?} rests past a timer");
                assert!(
                    until == u64::MAX || set().any(|at| *at == until),
                    "{seen:?} rests until something that is not"
                );
            }
            None => assert!(!nothing_keeps_it || due, "{seen:?} is said not to rest"),
        }
    });
    assert_eq!(count, 16 * (7 + 49 + 343));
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

#[test]
fn a_counter_of_any_speed_is_no_harm() {
    assert_eq!(nanos(5, 1), 5_000_000, "the slowest there is");
    assert_eq!(
        nanos(5, 0),
        5_000_000,
        "one that says nothing is taken for that"
    );
    assert_eq!(
        nanos(u64::MAX, 1),
        u64::MAX,
        "too long a time is the longest"
    );
    assert_eq!(cycles(5_000_000, 1), 5);
}
