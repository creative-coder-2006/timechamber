use super::*;

const HERE: [u8; 4] = [10, 64, 0, 3];
const THERE: [u8; 4] = [104, 20, 23, 154];

/// An IPv4 frame between the machine's `port` and `far_port` of `far`.
fn frame(
    protocol: u8,
    ours: bool,
    port: u16,
    far: [u8; 4],
    far_port: u16,
    flags: u8,
    words: usize,
) -> Vec<u8> {
    let (source, target, from, to) = if ours {
        (HERE, far, port, far_port)
    } else {
        (far, HERE, far_port, port)
    };
    let head = if protocol == TCP { 20 } else { 8 };
    let mut frame = vec![0; 14 + 20 + head + words];
    frame[12..14].copy_from_slice(&[8, 0]);
    frame[14] = 0x45;
    frame[16..18].copy_from_slice(&u16::try_from(20 + head + words).unwrap().to_be_bytes());
    frame[23] = protocol;
    frame[26..30].copy_from_slice(&source);
    frame[30..34].copy_from_slice(&target);
    frame[34..36].copy_from_slice(&from.to_be_bytes());
    frame[36..38].copy_from_slice(&to.to_be_bytes());
    if protocol == TCP {
        frame[46] = 5 << 4;
        frame[47] = flags;
    }
    frame
}

struct Line {
    talks: Talks,
    now: Instant,
}

impl Line {
    fn new() -> Self {
        Self {
            talks: Talks::default(),
            now: Instant::now(),
        }
    }
    fn tcp(&mut self, ours: bool, port: u16, far_port: u16, flags: u8, words: usize) {
        let frame = frame(TCP, ours, port, THERE, far_port, flags, words);
        self.talks
            .hear(Said::read(&frame, frame.len(), ours).unwrap(), self.now);
    }
    fn after(&mut self, span: Duration) -> bool {
        self.now += span;
        self.talks.waits(self.now)
    }
}

#[test]
fn a_question_is_waited_for_until_its_answer_has_come() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, SYN, 0);
    assert!(line.after(Duration::from_millis(900)), "for the connection");
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK, 0);
    line.tcp(true, 40000, 443, ACK, 300);
    assert!(line.after(Duration::from_secs(5)), "for a slow answer");
    line.tcp(false, 40000, 443, ACK, 0);
    assert!(
        line.after(Duration::from_millis(500)),
        "that the question arrived is no answer"
    );
    line.tcp(false, 40000, 443, ACK, 1400);
    assert!(line.after(MORE / 2), "for the rest of the answer");
    assert!(!line.after(MORE), "the answer has ended");
}

#[test]
fn a_connection_kept_open_for_news_does_not_hold_time_up_for_ever() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, ACK, 100);
    assert!(line.after(PATIENCE / 2));
    assert!(!line.after(PATIENCE));
}

#[test]
fn whoever_calls_the_machine_is_not_waited_for() {
    let mut line = Line::new();
    line.tcp(false, 5000, 48592, SYN, 0);
    line.tcp(true, 5000, 48592, SYN | ACK, 0);
    line.tcp(false, 5000, 48592, ACK, 200);
    line.tcp(true, 5000, 48592, ACK, 9000);
    assert!(!line.after(Duration::from_millis(1)));
    // The same, of a connection that was open before anyone looked.
    let mut line = Line::new();
    line.tcp(true, 5000, 48592, ACK, 9000);
    assert!(!line.after(Duration::from_millis(1)));
}

#[test]
fn what_is_closed_or_refused_is_over() {
    for (ours, flags) in [(true, FIN | ACK), (false, RST | ACK), (true, RST)] {
        let mut line = Line::new();
        line.tcp(true, 40000, 80, SYN, 0);
        line.tcp(ours, 40000, 80, flags, 0);
        assert!(!line.after(Duration::from_millis(1)), "{ours} {flags}");
    }
}

#[test]
fn a_name_is_waited_for_and_a_call_to_everybody_is_not() {
    let now = Instant::now();
    let mut talks = Talks::default();
    let asks = frame(UDP, true, 42656, [8, 8, 8, 8], 53, 0, 40);
    talks.hear(Said::read(&asks, asks.len(), true).unwrap(), now);
    assert!(talks.waits(now + Duration::from_secs(1)));
    let answers = frame(UDP, false, 42656, [8, 8, 8, 8], 53, 0, 90);
    talks.hear(
        Said::read(&answers, answers.len(), false).unwrap(),
        now + Duration::from_secs(1),
    );
    assert!(!talks.waits(now + Duration::from_secs(1) + MORE));
    let everybody = frame(UDP, true, 40000, [224, 0, 0, 251], 5353, 0, 40);
    assert_eq!(Said::read(&everybody, everybody.len(), true), None);
}

#[test]
fn a_frame_cut_short_is_no_harm() {
    let whole = frame(TCP, true, 40000, THERE, 443, ACK, 50);
    for end in 0..whole.len().min(48) {
        assert_eq!(Said::read(&whole[..end], whole.len(), true), None, "{end}");
    }
    // Only the beginning is ever read: that it carries something is known from the length it says.
    assert!(Said::read(&whole[..54], whole.len(), true).unwrap().words);
}

#[test]
fn a_whole_call_lasts_until_somebody_hangs_up() {
    let mut line = Line::new();
    let long = Duration::from_secs(100);
    line.tcp(true, 40000, 443, SYN, 0);
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK, 900);
    line.tcp(false, 40000, 443, ACK, 230);
    line.now += Duration::from_secs(4);
    assert!(
        !line.talks.waits_so(line.now, long, false),
        "a ticket looks like the answer"
    );
    assert!(
        line.talks.waits_so(line.now, long, true),
        "but nobody has hung up"
    );
    line.tcp(false, 40000, 443, ACK, 1400);
    line.now += Duration::from_secs(1);
    assert!(line.talks.waits_so(line.now, long, true));
    line.tcp(true, 40000, 443, ACK | FIN, 0);
    assert!(
        !line.talks.waits_so(line.now, long, true),
        "the call is over"
    );
}

#[test]
fn a_longer_patience_outlasts_the_usual_one() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, SYN, 0);
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK, 300);
    line.now += Duration::from_secs(60);
    assert!(!line.talks.waits_so(line.now, PATIENCE, false));
    assert!(
        line.talks
            .waits_so(line.now, Duration::from_secs(100), false)
    );
    line.now += Duration::from_secs(41);
    assert!(
        !line
            .talks
            .waits_so(line.now, Duration::from_secs(100), false)
    );
}
