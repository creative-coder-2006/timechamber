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
        frame[48] = 200;
    }
    frame
}

/// A line on which connections go as they should: every packet has the right numbers.
struct Line {
    talks: Talks,
    now: Instant,
    /// How far the machine and the other side have got.
    at: [u32; 2],
}

impl Line {
    fn new() -> Self {
        Self {
            talks: Talks::default(),
            now: Instant::now(),
            at: [u32::MAX - 100, 5],
        }
    }

    /// A packet between two ports, that hears all that was said so far.
    fn tcp(&mut self, ours: bool, port: u16, far_port: u16, flags: u8, words: usize) {
        self.tcp_that_heard(
            ours,
            port,
            far_port,
            flags,
            words,
            self.at[usize::from(ours)],
        );
    }

    fn tcp_that_heard(
        &mut self,
        ours: bool,
        port: u16,
        far_port: u16,
        flags: u8,
        words: usize,
        heard: u32,
    ) {
        let mut frame = frame(TCP, ours, port, THERE, far_port, flags, words);
        let at = &mut self.at[usize::from(!ours)];
        frame[38..42].copy_from_slice(&at.to_be_bytes());
        frame[42..46].copy_from_slice(&heard.to_be_bytes());
        let ends = u32::from(flags & SYN != 0) + u32::from(flags & FIN != 0);
        *at = at.wrapping_add(words as u32 + ends);
        self.hears(&frame, ours);
    }

    /// A packet with these bytes in it, to or from `far_port` out there.
    fn carries(&mut self, protocol: u8, ours: bool, far_port: u16, bytes: &[u8]) {
        let flags = ACK | PSH;
        let mut frame = frame(protocol, ours, 40000, THERE, far_port, flags, bytes.len());
        let head = frame.len() - bytes.len();
        frame[head..].copy_from_slice(bytes);
        if protocol == TCP {
            frame[38..42].copy_from_slice(&self.at[usize::from(!ours)].to_be_bytes());
            frame[42..46].copy_from_slice(&self.at[usize::from(ours)].to_be_bytes());
            let at = &mut self.at[usize::from(!ours)];
            *at = at.wrapping_add(bytes.len() as u32);
        }
        let said = Said::read(&frame, frame.len(), ours).unwrap();
        assert_eq!(said.carried(&frame), bytes);
        assert_eq!(said.carried(&frame[..head + 1]), &bytes[..1]);
        assert!(said.carried(&frame[..20]).is_empty());
        self.talks.hear(said, bytes, self.now);
    }

    fn hears(&mut self, frame: &[u8], ours: bool) {
        self.talks
            .hear(Said::read(frame, frame.len(), ours).unwrap(), &[], self.now);
    }

    fn after(&mut self, span: Duration) -> bool {
        self.now += span;
        self.talks.waits(self.now, PATIENCE, false)
    }
}

const fn ms(number: u64) -> Duration {
    Duration::from_millis(number)
}

#[test]
fn a_question_is_waited_for_until_its_answer_has_come() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, SYN, 0);
    assert!(line.after(ms(9)), "for the connection");
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK, 0);
    line.tcp(true, 40000, 443, ACK, 300);
    line.now += ms(10);
    line.tcp(false, 40000, 443, ACK, 0);
    assert!(
        line.after(Duration::from_secs(5)),
        "that the question arrived is no answer"
    );
    line.tcp(false, 40000, 443, ACK | PSH, 1400);
    assert!(
        line.after(MORE),
        "for the rest of the answer, which has as far to go"
    );
    assert!(line.after(ms(17)));
    assert!(!line.after(ms(1)), "the answer has ended");
}

#[test]
fn whoever_does_not_answer_at_all_is_waited_for_no_longer_at_every_try() {
    let mut line = Line::new();
    let first = line.now;
    let tries = |line: &mut Line, at: u64| {
        line.now = first + ms(at);
        line.at[0] = 7;
        line.tcp(true, 40000, 443, SYN, 0);
    };
    // As Linux does it: every second, and then half as often each time.
    for at in [0, 1020, 2050, 3070, 4100, 5120] {
        tries(&mut line, at);
        assert!(line.after(ms(1019)), "{at}");
    }
    line.now = first;
    assert!(line.after(PATIENCE - ms(1)));
    assert!(!line.after(ms(1)), "eight seconds after the first");
    for at in [7140, 11300, 19300, 35400] {
        tries(&mut line, at);
        assert!(line.after(FAR - ms(1)), "there and back, {at}");
        assert!(!line.after(ms(1)), "{at}");
    }
    // One that gets through after all is like any other.
    tries(&mut line, 67000);
    line.now += ms(90);
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK, 300);
    assert!(line.after(PATIENCE - ms(1)));
    assert!(!line.after(ms(1)));
    // And a new connection from the same port is a new question.
    line.at[0] = 5000;
    line.tcp(true, 40000, 443, SYN, 0);
    assert!(line.after(PATIENCE - ms(1)));
    assert!(!line.after(ms(1)));
}

#[test]
fn what_is_said_once_more_is_no_answer() {
    // A server that has not heard yet that the end of its handshake came sends it again, while the question is on its way.
    let mut line = Line::new();
    line.tcp(true, 40000, 443, SYN, 0);
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK | PSH, 500);
    line.tcp(false, 40000, 443, ACK | PSH, 162);
    line.tcp(true, 40000, 443, ACK | PSH, 2208);
    line.now += ms(200);
    line.at[1] -= 162;
    line.tcp(false, 40000, 443, ACK | PSH, 162);
    assert!(line.after(PATIENCE - ms(201)));
    line.tcp(false, 40000, 443, ACK | PSH, 371);
    assert!(line.after(MORE - ms(1)));
    assert!(!line.after(ms(1)));
}

#[test]
fn whoever_is_far_away_needs_longer_for_the_next_part() {
    for (way, longest) in [(0, 0), (1, 2), (150, 300), (700, 1400), (3000, 2000)] {
        let mut line = Line::new();
        line.tcp(true, 40000, 443, SYN, 0);
        line.now += ms(way);
        line.tcp(false, 40000, 443, SYN | ACK, 0);
        line.tcp(true, 40000, 443, ACK, 300);
        // A server that thinks for long is not farther away for that.
        line.now += ms(5000);
        line.tcp(false, 40000, 443, ACK | PSH, 9000);
        assert!(line.after(MORE + ms(longest) - ms(1)), "{way}");
        assert!(!line.after(ms(1)), "{way}");
    }
}

#[test]
fn whoever_has_more_to_say_is_waited_for() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, ACK | PSH, 300);
    line.tcp(false, 40000, 443, ACK, 1448);
    line.tcp(false, 40000, 443, ACK, 1448);
    assert!(line.after(Duration::from_secs(5)), "it said so");
    line.tcp(false, 40000, 443, ACK | PSH, 700);
    assert!(line.after(MORE - ms(1)));
    assert!(!line.after(ms(1)), "that was all");
    // A piece that was lost comes last. That it is not the end of the answer means nothing, since the end is there.
    let mut line = Line::new();
    line.tcp(true, 40000, 443, ACK | PSH, 300);
    let lost = line.at[1];
    line.at[1] = lost.wrapping_add(1448);
    line.tcp(false, 40000, 443, ACK | PSH, 700);
    let end = line.at[1];
    line.tcp_that_heard(true, 40000, 443, ACK, 0, lost);
    assert!(line.after(Duration::from_secs(5)), "a piece is missing");
    line.at[1] = lost;
    line.tcp(false, 40000, 443, ACK, 1448);
    line.at[1] = end;
    line.tcp(true, 40000, 443, ACK, 0);
    assert!(line.after(MORE - ms(1)));
    assert!(!line.after(ms(1)), "all of it is there");
}

/// The heads of TLS records of this kind and these lengths, with nothing in them that means anything.
fn records(kind: u8, lengths: &[u8]) -> Vec<u8> {
    let one = |length: &u8| {
        [
            &[kind, 3, 3, 0, *length],
            &vec![1; usize::from(*length)][..],
        ]
        .concat()
    };
    lengths.iter().flat_map(one).collect()
}

#[test]
fn what_a_server_seals_before_it_answers_is_not_the_answer() {
    // The web's servers set up HTTP/2 first. Others may answer in few words.
    for (far_port, short, answers) in [(443, 57, false), (993, 57, true), (443, 90, true)] {
        let mut line = Line::new();
        line.carries(TCP, true, far_port, &records(22, &[200]));
        line.carries(TCP, false, far_port, &records(22, &[122]));
        line.carries(TCP, true, far_port, &records(23, &[53, 200]));
        line.carries(TCP, false, far_port, &records(23, &[250, 250]));
        assert!(line.after(Duration::from_secs(3)), "tickets");
        line.carries(TCP, false, far_port, &records(23, &[short]));
        assert_eq!(!line.after(MORE), answers, "{far_port} {short}");
        assert_eq!(!line.after(Duration::from_secs(2)), answers);
        line.carries(TCP, false, far_port, &records(23, &[250]));
        assert!(line.after(MORE - ms(1)), "the answer");
        assert!(!line.after(ms(1)));
    }
}

#[test]
fn a_browser_s_housekeeping_after_the_answer_is_not_waited_for_like_a_question() {
    // Chrome says "go on" once the answer has come: 30 bytes. Nobody answers that, but a question of 51 is one.
    for (length, asks) in [(30, false), (34, false), (51, true)] {
        let mut line = Line::new();
        // Its hello offers a cipher first that is none.
        let mut hello = records(22, &[200]);
        (hello[47], hello[48]) = (0x0a, 0x0a);
        line.carries(TCP, true, 443, &hello);
        line.carries(TCP, false, 443, &records(22, &[122]));
        line.carries(TCP, true, 443, &records(23, &[53, 87, 200]));
        line.carries(TCP, false, 443, &records(23, &[250, 57, 26, 250]));
        assert!(line.after(ms(5)));
        line.carries(TCP, true, 443, &records(23, &[length]));
        let sent = line.now;
        assert!(line.after(ms(3)), "whether it came is not known yet");
        line.tcp(false, 40000, 443, ACK, 0);
        assert!(line.after(MORE - ms(4)), "for a while in any case");
        // The way there and back was nothing at first, and is not known better since.
        assert_eq!(line.after(ms(1)), asks, "{length}");
        line.now = sent;
        assert_eq!(line.after(PATIENCE - ms(1)), asks);
        assert!(!line.after(ms(1)));
    }
}

#[test]
fn what_only_confirms_over_quic_is_neither_a_question_nor_an_answer() {
    let datagram = |first: u8, length: usize| [vec![first], vec![0; length - 1]].concat();
    let mut line = Line::new();
    for far_port in [443, 4433] {
        // One that is answered at once: the way there and back is short.
        line.carries(UDP, true, far_port, &datagram(0x41, 300));
        line.carries(UDP, false, far_port, &datagram(0x41, 900));
    }
    line.carries(UDP, true, 443, &datagram(0x41, 300));
    line.carries(UDP, false, 443, &datagram(0x41, 40));
    assert!(line.after(Duration::from_secs(3)), "it was only heard");
    line.carries(UDP, false, 443, &datagram(0x41, 900));
    line.carries(UDP, true, 443, &datagram(0x41, 40));
    assert!(line.after(MORE - ms(1)));
    assert!(!line.after(ms(1)), "that the answer came is no question");
    // The same to another port, where nothing is known of what is said.
    line.carries(UDP, true, 4433, &datagram(0x41, 40));
    assert!(line.after(Duration::from_secs(3)));
    line.carries(UDP, false, 4433, &datagram(0x41, 40));
    assert!(line.after(MORE - ms(1)));
    assert!(!line.after(ms(1)));
}

#[test]
fn a_connection_kept_open_for_news_does_not_hold_time_up_for_ever() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, ACK, 100);
    assert!(line.after(PATIENCE / 2));
    assert!(!line.after(PATIENCE));
}

#[test]
fn whoever_calls_the_machine_is_not_waited_for_once_all_has_reached_it() {
    let mut line = Line::new();
    line.tcp(false, 5000, 48592, SYN, 0);
    assert!(!line.after(ms(1)), "the machine has to say something");
    line.tcp(true, 5000, 48592, SYN | ACK, 0);
    assert!(
        line.after(2 * MORE),
        "or the caller is taken for gone before it is connected"
    );
    line.tcp(false, 5000, 48592, ACK | PSH, 200);
    assert!(!line.after(ms(1)));
    let before = line.at[0];
    line.tcp(true, 5000, 48592, ACK, 9000);
    line.tcp(true, 5000, 48592, ACK, 9000);
    assert!(line.after(2 * MORE), "or all is sent again and again");
    line.tcp_that_heard(false, 5000, 48592, ACK, 0, before.wrapping_add(9000));
    assert!(line.after(ms(1)), "the second half has not come yet");
    line.tcp(false, 5000, 48592, ACK, 0);
    assert!(!line.after(ms(1)));
    // The same, of a connection that was open before anyone looked.
    let mut line = Line::new();
    line.tcp(true, 5000, 48592, ACK, 9000);
    line.tcp(false, 5000, 48592, ACK, 0);
    assert!(!line.after(ms(1)));
}

#[test]
fn whoever_vanishes_with_something_on_its_way_to_it_is_given_up() {
    let mut line = Line::new();
    line.tcp(false, 5000, 48592, SYN, 0);
    line.tcp(true, 5000, 48592, SYN | ACK, 0);
    line.tcp(false, 5000, 48592, ACK | PSH, 200);
    line.tcp(true, 5000, 48592, ACK, 9000);
    assert!(line.after(PATIENCE - ms(1)));
    assert!(!line.after(ms(1)));
}

#[test]
fn whoever_takes_no_more_is_waited_for() {
    let mut line = Line::new();
    line.tcp(true, 5000, 48592, ACK, 9000);
    let mut takes = frame(TCP, false, 5000, THERE, 48592, ACK, 0);
    takes[42..46].copy_from_slice(&line.at[0].to_be_bytes());
    takes[48] = 0;
    line.hears(&takes, false);
    assert!(line.after(PATIENCE - ms(1)), "its room is full");
    takes[49] = 1;
    line.hears(&takes, false);
    assert!(!line.after(ms(1)), "there is room again");
}

#[test]
fn whether_somebody_is_still_there_is_a_question() {
    let mut line = Line::new();
    line.tcp(true, 5000, 48592, ACK, 100);
    line.tcp(false, 5000, 48592, ACK, 0);
    assert!(!line.after(ms(1)));
    // As Linux asks it: a packet without anything, one before what comes next.
    let next = line.at[0];
    line.at[0] = next.wrapping_sub(1);
    line.tcp(true, 5000, 48592, ACK, 0);
    line.at[0] = next;
    assert!(line.after(2 * MORE));
    line.tcp(false, 5000, 48592, ACK, 0);
    assert!(!line.after(ms(1)), "it is");
    line.tcp(true, 5000, 48592, ACK, 0);
    assert!(!line.after(ms(1)), "that something was heard is none");
    // On a line that nobody has heard before, the answer to the first one tells what the next ones are.
    let mut line = Line::new();
    for asked in [false, true, true] {
        let next = line.at[0];
        line.at[0] = next.wrapping_sub(1);
        line.tcp(true, 40000, 443, ACK, 0);
        line.at[0] = next;
        assert_eq!(line.after(2 * MORE), asked);
        line.tcp(false, 40000, 443, ACK, 0);
        assert!(!line.after(ms(1)));
    }
}

#[test]
fn what_is_closed_or_refused_is_over() {
    // Nobody hangs up on a question that is open, unless to say that it was all.
    for (ours, flags) in [(false, RST | ACK), (true, RST), (false, FIN | ACK)] {
        let mut line = Line::new();
        line.tcp(true, 40000, 80, SYN, 0);
        line.tcp(ours, 40000, 80, flags, 0);
        assert!(!line.after(ms(1)), "{ours} {flags}");
    }
    let mut line = Line::new();
    line.tcp(true, 40000, 80, ACK, 10);
    line.tcp(false, 40000, 80, ACK | PSH, 10);
    line.tcp(true, 40000, 80, FIN | ACK, 0);
    assert!(!line.after(ms(1)), "it has its answer and hangs up");
}

#[test]
fn whoever_hangs_up_after_a_question_waits_for_the_answer() {
    let mut line = Line::new();
    line.tcp(true, 40000, 80, ACK, 10);
    line.tcp(true, 40000, 80, FIN | ACK, 0);
    line.tcp(false, 40000, 80, ACK, 0);
    assert!(line.after(Duration::from_secs(5)));
    line.tcp(false, 40000, 80, ACK, 1400);
    assert!(
        line.after(Duration::from_secs(5)),
        "the other side has not hung up: more is to come"
    );
    line.tcp(false, 40000, 80, FIN | ACK, 100);
    assert!(!line.after(ms(1)), "that was all");
    // The question and the end in one packet, after an answer; and nobody left who could answer it.
    for (ended, waits) in [(false, true), (true, false)] {
        let mut line = Line::new();
        line.tcp(true, 40000, 80, ACK, 10);
        line.tcp(false, 40000, 80, if ended { FIN | ACK } else { ACK }, 10);
        line.tcp(true, 40000, 80, FIN | ACK, 24);
        assert_eq!(line.after(ms(1)), waits);
    }
}

#[test]
fn whoever_asks_for_several_names_at_once_waits_for_each() {
    let mut line = Line::new();
    let name = |line: &mut Line, ours| line.carries(UDP, ours, 53, &[7; 40]);
    name(&mut line, true);
    name(&mut line, true);
    assert!(line.after(ms(100)));
    name(&mut line, false);
    assert!(line.after(PATIENCE - ms(101)), "one of them is still open");
    name(&mut line, false);
    assert!(!line.after(Duration::ZERO));
    // One that comes after all is nobody's: the next one is waited for no less.
    name(&mut line, false);
    name(&mut line, true);
    assert!(line.after(PATIENCE - ms(1)));
    assert!(!line.after(ms(1)), "nobody answers");
    // The machine is asked for names itself.
    let mut line = Line::new();
    line.hears(&frame(UDP, false, 53, THERE, 40000, 0, 40), false);
    line.hears(&frame(UDP, true, 53, THERE, 40000, 0, 40), true);
    assert!(!line.after(ms(1)));
}

#[test]
fn a_name_is_waited_for_and_a_call_to_everybody_is_not() {
    let now = Instant::now();
    let mut talks = Talks::default();
    let asks = frame(UDP, true, 42656, [8, 8, 8, 8], 53, 0, 40);
    talks.hear(Said::read(&asks, asks.len(), true).unwrap(), &[], now);
    assert!(talks.waits(now + ms(100), PATIENCE, false));
    let answers = frame(UDP, false, 42656, [8, 8, 8, 8], 53, 0, 90);
    let then = now + ms(100);
    talks.hear(
        Said::read(&answers, answers.len(), false).unwrap(),
        &[],
        then,
    );
    assert!(!talks.waits(then, PATIENCE, false), "it has no parts");
    // One that says it is shorter than its own head carries nothing.
    let mut short = asks.clone();
    short[17] = 27;
    let short = Said::read(&short, short.len(), true).unwrap();
    assert_eq!((short.words, short.carries), (false, 0));
    let everybody = frame(UDP, true, 40000, [224, 0, 0, 251], 5353, 0, 40);
    assert_eq!(Said::read(&everybody, everybody.len(), true), None);
}

/// A ping of the machine's, or what comes back.
fn ping(ours: bool, number: u16) -> Vec<u8> {
    let mut frame = frame(ICMP, ours, 0, THERE, 0, 0, 56);
    frame[34] = if ours { 8 } else { 0 };
    frame[36..40].copy_from_slice(&[7, 7, 7, 7]);
    frame[38..40].copy_from_slice(&number.to_be_bytes());
    frame
}

#[test]
fn a_ping_is_waited_for_until_it_is_back() {
    let mut far = [0; 16];
    far[..4].copy_from_slice(&THERE);
    let with = With {
        protocol: 1,
        port: 5,
        far,
        far_port: 0,
    };
    for ours in [true, false] {
        let said = Said::read(&ping(ours, 5), 90, ours).unwrap();
        assert_eq!((said.with, said.ours, said.words), (with, ours, true));
        assert_eq!(
            (said.flags, said.from, said.to, said.heard, said.full),
            (0, 0, 0, 0, false)
        );
        assert_eq!(
            (said.carries, said.at),
            (0, 0),
            "what it carries is no matter"
        );
    }
    let mut line = Line::new();
    line.hears(&ping(true, 5), true);
    assert!(line.after(MORE));
    line.hears(&ping(false, 6), false);
    assert!(line.after(MORE), "that was another one's");
    line.hears(&ping(false, 5), false);
    assert!(!line.after(Duration::ZERO), "and nothing comes after it");
    line.hears(&ping(true, 5), true);
    assert!(line.after(PATIENCE - ms(1)));
    assert!(!line.after(ms(1)), "nobody is there");
    // Somebody else's ping and the answer to it, and whatever else is said that way.
    for (kind, ours) in [(8, false), (0, true), (3, false), (3, true), (11, false)] {
        let mut other = ping(ours, 5);
        other[34] = kind;
        assert_eq!(Said::read(&other, other.len(), ours), None, "{kind} {ours}");
    }
}

/// Which card has the address `target`: the question of whoever is at `source`, or the answer.
fn card(answers: bool, source: [u8; 4], target: [u8; 4]) -> Vec<u8> {
    let mut frame = vec![0; 60];
    frame[12..14].copy_from_slice(&[8, 6]);
    frame[14..22].copy_from_slice(&[0, 1, 8, 0, 6, 4, 0, if answers { 2 } else { 1 }]);
    frame[28..32].copy_from_slice(&source);
    frame[38..42].copy_from_slice(&target);
    frame
}

#[test]
fn a_card_is_waited_for_until_somebody_has_it() {
    let near = [10, 64, 0, 9];
    let mut far = [0; 16];
    far[..4].copy_from_slice(&near);
    let with = With {
        protocol: 0,
        port: 0,
        far,
        far_port: 0,
    };
    assert_eq!(
        Said::read(&card(false, HERE, near), 60, true).unwrap().with,
        with
    );
    assert_eq!(
        Said::read(&card(true, near, HERE), 60, false).unwrap().with,
        with
    );
    let mut line = Line::new();
    line.hears(&card(false, HERE, near), true);
    assert!(line.after(ms(100)));
    line.hears(&card(true, [10, 64, 0, 1], HERE), false);
    assert!(line.after(ms(100)), "that was another one's");
    line.hears(&card(true, near, HERE), false);
    assert!(!line.after(Duration::ZERO));
    line.hears(&card(false, HERE, near), true);
    assert!(line.after(NEAR - ms(1)));
    assert!(
        !line.after(ms(1)),
        "nobody has it: whoever has says so at once"
    );
    // Whether anybody has an address that the machine would like, what its own is, and what others ask and are told.
    for (answers, source, target, ours) in [
        (false, [0; 4], near, true),
        (false, HERE, HERE, true),
        (false, near, HERE, false),
        (true, HERE, near, true),
    ] {
        let other = card(answers, source, target);
        assert_eq!(
            Said::read(&other, 60, ours),
            None,
            "{answers} {source:?} {target:?}"
        );
    }
}

#[test]
fn a_frame_cut_short_is_no_harm() {
    let whole = frame(TCP, true, 40000, THERE, 443, ACK, 50);
    for end in 0..whole.len().min(50) {
        assert_eq!(Said::read(&whole[..end], whole.len(), true), None, "{end}");
    }
    // Only the beginning is ever read: that it carries something is known from the length it says.
    assert!(Said::read(&whole[..54], whole.len(), true).unwrap().words);
    for (whole, ours) in [
        (ping(true, 5), true),
        (card(false, HERE, THERE), true),
        (six(17, [7; 16], 9), true),
    ] {
        let least =
            (0..whole.len()).find(|end| Said::read(&whole[..*end], whole.len(), ours).is_some());
        assert_eq!(
            least,
            Some(if whole[13] == 6 {
                42
            } else if whole[12] == 0x86 {
                58
            } else {
                40
            })
        );
    }
}

#[test]
fn a_piece_of_a_packet_says_nothing_but_the_first() {
    let mut piece = frame(UDP, true, 40000, THERE, 443, 0, 1400);
    for (first, second, says) in [
        (0x20, 0, true),
        (0x40, 0, true),
        (0, 185, false),
        (0x20, 185, false),
        (0x1f, 0, false),
    ] {
        (piece[20], piece[21]) = (first, second);
        assert_eq!(
            Said::read(&piece, piece.len(), true).is_some(),
            says,
            "{first} {second}"
        );
    }
}

#[test]
fn a_whole_call_lasts_until_somebody_hangs_up() {
    for ours in [true, false] {
        let mut line = Line::new();
        let long = Duration::from_secs(100);
        line.tcp(true, 40000, 443, SYN, 0);
        line.tcp(false, 40000, 443, SYN | ACK, 0);
        line.tcp(true, 40000, 443, ACK, 900);
        line.tcp(false, 40000, 443, ACK | PSH, 230);
        line.now += Duration::from_secs(4);
        assert!(
            !line.talks.waits(line.now, long, false),
            "a ticket looks like the answer"
        );
        assert!(
            line.talks.waits(line.now, long, true),
            "but nobody has hung up"
        );
        line.tcp(false, 40000, 443, ACK | PSH, 1400);
        line.now += Duration::from_secs(1);
        assert!(line.talks.waits(line.now, long, true));
        line.tcp(ours, 40000, 443, ACK | FIN, 0);
        if ours {
            assert!(!line.talks.waits(line.now, long, true), "the call is over");
        }
        line.tcp(!ours, 40000, 443, ACK | FIN, 0);
        assert!(!line.talks.waits(line.now, long, true), "the call is over");
    }
}

#[test]
fn a_longer_patience_outlasts_the_usual_one() {
    let mut line = Line::new();
    line.tcp(true, 40000, 443, SYN, 0);
    line.tcp(false, 40000, 443, SYN | ACK, 0);
    line.tcp(true, 40000, 443, ACK, 300);
    line.now += Duration::from_secs(60);
    assert!(!line.talks.waits(line.now, PATIENCE, false));
    assert!(line.talks.waits(line.now, Duration::from_secs(100), false));
    line.now += Duration::from_secs(41);
    assert!(!line.talks.waits(line.now, Duration::from_secs(100), false));
    // The next part of an answer is expected for no longer than usual, and for a quarter of a shorter one.
    line.tcp(false, 40000, 443, ACK | PSH, 1400);
    for (patience, part) in [(100_000, 2000), (8000, 2000), (3000, 750), (1000, 250)] {
        let waits = |after| line.talks.waits(line.now + after, ms(patience), false);
        assert_eq!([ms(part) - ms(1), ms(part)].map(waits), [true, false]);
    }
}

/// One thing said in a conversation: when, by whom, and what.
#[derive(Clone, Copy, Debug)]
struct Told {
    at: Duration,
    ours: bool,
    flags: u8,
    words: bool,
    /// Whether it only asks if anybody is still there; whether it says its last words once more; whether something is missing
    /// before it; whether its sender has heard all that was said to it; and whether it takes no more.
    probe: bool,
    again: bool,
    gap: bool,
    all: bool,
    full: bool,
    /// Whether it has more to say than its words.
    more: bool,
}

/// The rule once more, worked out anew from all that was ever said, where the code above carries along what it needs.
struct Book<'a> {
    with: With,
    /// What was said since the conversation began, and the numbers of each packet.
    told: &'a [(Told, Said)],
}

impl Book<'_> {
    fn position(&self, what: impl Fn(&Told) -> bool) -> Option<usize> {
        self.told.iter().position(|one| what(&one.0))
    }

    fn last(&self, what: impl Fn(&Told) -> bool) -> Option<usize> {
        self.told.iter().rposition(|one| what(&one.0))
    }

    /// When one side hung up.
    fn end(&self, ours: bool) -> Option<usize> {
        self.position(|one| one.ours == ours && one.flags & FIN != 0)
    }

    /// Whether packet `at` answers something, and whether that is all of the answer: not if the other side has more to say, by
    /// the furthest of its words so far, nor once the machine has hung up, since then the other side does so too at the end.
    fn answers(&self, at: usize) -> Option<bool> {
        let (told, _) = self.told[at];
        let furthest = |n: &usize| {
            let (told, said) = self.told[*n];
            !told.ours && told.words && Some(i64::from(said.to)) == self.spoken(false, n + 1)
        };
        let more = (0..=at)
            .rfind(furthest)
            .is_some_and(|n| self.told[n].0.more);
        let hung_up = self.end(true).is_some_and(|end| end < at);
        let new = self.with.protocol != TCP || self.is_new(at) || self.under_way(false, at);
        (new && !told.ours && (told.words || told.flags & SYN != 0)).then_some(!more && !hung_up)
    }

    fn names(&self) -> bool {
        self.with.protocol == UDP && self.with.far_port == 53
    }

    /// The question that is still open, or the last part of an answer that is not all of it. Of several names that were
    /// asked for the last one, as long as there are fewer answers.
    fn open(&self) -> Option<usize> {
        // Of the tries to open a connection only the first one asks: `latest` leaves none but the same one behind it.
        let opens = |one: &Told| one.flags & (SYN | ACK) == SYN && one.at == self.told[0].0.at;
        let asks = |one: &Told| one.ours && (one.words || opens(one));
        if self.names() {
            let count = |open: usize, one: &(Told, Said)| match one.0.ours {
                true => open + usize::from(one.0.words),
                false => open.saturating_sub(usize::from(one.0.words)),
            };
            let open = self.told.iter().fold(0, count) > 0;
            return self.last(asks).filter(|_| open);
        }
        let last = (0..self.told.len())
            .rfind(|at| asks(&self.told[*at].0) || self.answers(*at).is_some())?;
        let open = self.end(false).is_none() && self.answers(last) != Some(true);
        open.then_some(last)
    }

    /// Up to where one side had spoken after `n` packets, as far as anybody could know: by its own packets or by what the
    /// other one had heard.
    fn spoken(&self, ours: bool, n: usize) -> Option<i64> {
        let to = |(told, said): &(Told, Said)| match told.ours == ours {
            true => Some(i64::from(said.to)),
            false => (told.flags & ACK != 0).then_some(i64::from(said.heard)),
        };
        self.told[..n].iter().filter_map(to).max()
    }

    /// Whether packet `at` is one by which its side says something new, or asks whether anybody is there.
    fn is_new(&self, at: usize) -> bool {
        let (told, said) = self.told[at];
        if self.with.protocol != TCP {
            return told.words;
        }
        self.spoken(told.ours, at)
            .map_or(said.to != said.from, |before| i64::from(said.to) > before)
    }

    fn asks_who_is_there(&self, at: usize) -> bool {
        let (told, said) = self.told[at];
        !told.words && self.spoken(told.ours, at) == Some(i64::from(said.from) + 1)
    }

    /// Whether something is missing before packet `at`.
    fn after_a_gap(&self, at: usize) -> bool {
        let (told, said) = self.told[at];
        self.spoken(told.ours, at)
            .is_some_and(|before| i64::from(said.from) > before)
    }

    /// Whether packet `at` says that all has come that the other side had said by then.
    fn heard_all(&self, at: usize) -> bool {
        let (told, said) = self.told[at];
        told.flags & ACK != 0 && Some(i64::from(said.heard)) >= self.spoken(!told.ours, at)
    }

    /// Whether, of what one side had said after `n` packets, something is on its way or no word of it has come: of the
    /// machine's, all that is new since the other side last had all; of the other side's, only what is known to be missing.
    fn under_way(&self, ours: bool, n: usize) -> bool {
        let had_all = (0..n).rfind(|at| self.told[*at].0.ours != ours && self.heard_all(*at));
        (had_all.map_or(0, |at| at + 1)..n)
            .filter(|at| self.told[*at].0.ours == ours)
            .any(|at| {
                if ours {
                    self.is_new(at) || self.asks_who_is_there(at)
                } else {
                    self.after_a_gap(at)
                }
            })
    }

    /// The way there and back: the least time from the last new thing that the machine said to word of it.
    fn way(&self) -> Duration {
        let word = |at: &usize| {
            !self.told[*at].0.ours
                && if self.with.protocol == TCP {
                    !self.under_way(true, at + 1)
                } else {
                    self.told[*at].0.words
                }
        };
        (0..self.told.len())
            .filter(word)
            .filter_map(|at| {
                let sent = (0..at).rfind(|sent| self.told[*sent].0.ours && self.is_new(*sent))?;
                (!(sent..at).any(|other| word(&other)))
                    .then(|| self.told[at].0.at - self.told[sent].0.at)
            })
            .min()
            .map_or(Duration::ZERO, |least| least.min(Duration::from_secs(1)))
    }

    fn own(&self) -> bool {
        match self.last(|one| one.flags & SYN != 0) {
            Some(at) => self.told[at].0.ours == (self.told[at].0.flags & ACK == 0),
            None => match self.with.protocol {
                TCP => !(self.with.port < 32768 && self.with.far_port >= 32768),
                UDP => self.told[0].0.ours || self.with.port >= 32768,
                _ => true,
            },
        }
    }

    /// Whether it has ended with the last thing that was said.
    fn over(&self) -> bool {
        let n = self.told.len();
        let last = self.told[n - 1].0;
        let hangs_up = last.ours && last.flags & FIN != 0;
        last.flags & RST != 0
            || (self.end(true).is_some()
                && self.open().is_none()
                && (hangs_up || !self.under_way(false, n)))
    }

    fn waits(&self, now: Duration, patience: Duration, whole: bool) -> bool {
        let n = self.told.len();
        if n == 0 {
            return false;
        }
        let within = |at: Option<usize>, span| at.is_some_and(|at| now - self.told[at].0.at < span);
        let tcp = self.with.protocol == TCP;
        let parts = (0..n)
            .rfind(|at| self.answers(*at) == Some(true))
            .filter(|_| self.end(false).is_none() && !self.names())
            .filter(|_| matches!(self.with.protocol, TCP | UDP));
        let asks = if self.with.protocol == CARD {
            ms(500)
        } else {
            patience
        };
        let full = self
            .last(|one| !one.ours)
            .is_some_and(|at| self.told[at].0.full);
        let line = tcp
            && (full
                || (whole && self.own())
                || self.under_way(true, n)
                || self.under_way(false, n));
        let word = match self.spoken(false, n) {
            None => ms(1000),
            Some(_) => patience,
        };
        (self.own()
            && (within(self.open(), asks)
                || within(parts, ms(2000).min(patience / 4) + self.way() * 2)))
            || (line && within(Some(n - 1), word))
    }
}

/// The part of all that was `told` that belongs to the conversation that is still going on: none once it has ended.
fn latest(with: With, told: &[(Told, Said)], patience: Duration) -> &[(Told, Said)] {
    let (mut from, mut to) = (0, 0);
    let mut over = false;
    for (at, (one, _)) in told.iter().enumerate() {
        let silent = at > 0 && one.at - told[at - 1].0.at >= FORGOTTEN.max(patience);
        // The same try to open it once more is no new one, as long as there was no other word between them.
        let same = |other: &(Told, Said)| other.0.ours && other.0.flags == SYN;
        let again = !over && one.ours && one.probe && told[from..at].iter().all(same);
        let opens = one.flags & (SYN | ACK) == SYN && !(at > from && again);
        if silent || opens || (over && (one.flags & SYN != 0 || (one.ours && one.words))) {
            (from, over) = (at, false);
        }
        if over {
            continue;
        }
        to = at + 1;
        over = Book {
            with,
            told: &told[from..to],
        }
        .over();
    }
    if over { &[] } else { &told[from..to] }
}

/// What each side may say.
fn packets(protocol: u8) -> Vec<Told> {
    let one = Told {
        at: Duration::ZERO,
        ours: true,
        flags: 0,
        words: false,
        probe: false,
        again: false,
        gap: false,
        all: true,
        full: false,
        more: false,
    };
    let mut every = Vec::new();
    for ours in [true, false] {
        if protocol != TCP {
            every.push(Told {
                ours,
                words: true,
                ..one
            });
            // Only a datagram may carry nothing.
            if protocol == UDP {
                every.push(Told { ours, ..one });
            }
            continue;
        }
        for (flags, probe) in [(SYN, false), (SYN, true), (RST, false)] {
            every.push(Told {
                ours,
                flags,
                probe,
                ..one
            });
        }
        for all in [true, false] {
            for (flags, words) in [
                (SYN | ACK, false),
                (ACK, false),
                (ACK, true),
                (FIN | ACK, false),
                (FIN | ACK, true),
            ] {
                every.push(Told {
                    ours,
                    flags,
                    words,
                    all,
                    ..one
                });
            }
        }
        every.push(Told {
            ours,
            flags: ACK,
            probe: true,
            ..one
        });
    }
    if protocol == TCP {
        every.push(Told {
            ours: false,
            flags: ACK,
            full: true,
            ..one
        });
        every.push(Told {
            ours: false,
            flags: ACK,
            words: true,
            again: true,
            ..one
        });
        for (gap, more) in [(true, false), (false, true), (true, true)] {
            for flags in [ACK, FIN | ACK] {
                every.push(Told {
                    ours: false,
                    flags,
                    words: true,
                    gap,
                    more,
                    ..one
                });
            }
        }
    }
    every
}

/// Everything that can be said in a few packets, with silences of every kind between them.
fn every_talk(protocol: u8, length: u32, silences: &[Duration], mut look: impl FnMut(&[Told])) {
    let packets = packets(protocol);
    let kinds = packets.len() * silences.len();
    for number in 0..kinds.pow(length) {
        let mut at = Duration::ZERO;
        let told: Vec<Told> = (0..length)
            .map(|place| {
                let kind = number / kinds.pow(place) % kinds;
                at += silences[kind / packets.len()];
                Told {
                    at,
                    ..packets[kind % packets.len()]
                }
            })
            .collect();
        look(&told);
    }
}

/// The packets as they would be on the line: with the numbers that belong to what was said before.
fn numbered(with: With, told: &[Told]) -> Vec<(Told, Said)> {
    let mut next = [1000u32, 5000];
    told.iter()
        .map(|one| {
            let (speaks, listens) = (usize::from(one.ours), usize::from(!one.ours));
            let more = u32::from(one.words) * 10
                + u32::from(one.flags & SYN != 0)
                + u32::from(one.flags & FIN != 0);
            let before = u32::from(one.probe) + u32::from(one.again) * 10;
            let from = next[speaks] - before + u32::from(one.gap) * 5;
            let said = Said {
                with,
                ours: one.ours,
                words: one.words,
                carries: usize::from(one.words) * 10,
                at: 0,
                more: one.more,
                flags: one.flags,
                from,
                to: from + more,
                heard: next[listens] - u32::from(!one.all),
                full: one.full,
            };
            next[speaks] = next[speaks].max(from + more);
            (*one, said)
        })
        .collect()
}

#[test]
fn whatever_is_said_the_rule_is_the_one_in_the_book() {
    let short = ms(1);
    let start = Instant::now();
    let mut count = 0u64;
    let mut waited = 0u64;
    let every = [
        (TCP, 40000, 443),
        (TCP, 5000, 48592),
        (UDP, 40000, 9),
        (UDP, 40000, 53),
        (UDP, 53, 40000),
        (ICMP, 5, 0),
        (CARD, 0, 0),
    ];
    for (protocol, port, far_port) in every {
        let with = With {
            protocol,
            port,
            far: [7; 16],
            far_port,
        };
        let mut compare = |told: &[Told]| {
            let told = numbered(with, told);
            let end = told.last().map_or(Duration::ZERO, |one| one.0.at);
            let book = Book {
                with,
                told: latest(with, &told, PATIENCE),
            };
            let part = MORE + book.way() * 2;
            for whole in [false, true] {
                let mut talks = Talks::default();
                for (one, said) in &told {
                    talks.waits(start + one.at, PATIENCE, whole);
                    talks.hear(*said, &[], start + one.at);
                }
                for later in [
                    Duration::ZERO,
                    FAR - short,
                    FAR,
                    part - short,
                    part,
                    NEAR - short,
                    NEAR,
                    PATIENCE - short,
                    PATIENCE,
                ] {
                    let waits = talks.waits(start + end + later, PATIENCE, whole);
                    assert_eq!(
                        waits,
                        book.waits(end + later, PATIENCE, whole),
                        "{:#?} at {port} and {far_port}, {later:?} after it, whole: {whole}, {} of it",
                        told.iter()
                            .map(|(told, said)| format!(
                                "{told:?}: {} to {}, heard {}",
                                said.from, said.to, said.heard
                            ))
                            .collect::<Vec<_>>(),
                        book.told.len()
                    );
                    count += 1;
                    waited += u64::from(waits);
                }
            }
        };
        let all = [short, MORE, PATIENCE, FORGOTTEN];
        every_talk(protocol, 1, &all, &mut compare);
        every_talk(protocol, 2, &all, &mut compare);
        every_talk(
            protocol,
            3,
            &all[..if protocol == TCP { 2 } else { 4 }],
            &mut compare,
        );
        every_talk(
            protocol,
            4,
            &all[..if protocol == TCP { 1 } else { 4 }],
            &mut compare,
        );
    }
    println!("{count} looks, {waited} of them at something to wait for");
    assert!(count > 10_000_000 && waited > 5_000_000);
}

#[test]
fn what_goes_between_two_machines_counts_the_same_however_it_is_cut() {
    let far = THERE;
    let weigh = |flags: u8, words: usize, ours: bool| {
        let frame = frame(TCP, ours, 40000, THERE, 443, flags, words);
        // Only the beginning of a frame is ever at hand.
        let (whom, weight) = weight(&frame[..frame.len().min(128)], frame.len(), ours).unwrap();
        assert_eq!(whom, far, "whom it goes to, or comes from");
        weight
    };
    let whole = weigh(ACK, 60_000, true);
    for piece in [1, 1448, 1460, 8948, 59_999] {
        let pieces: u64 = (0..60_000usize)
            .step_by(piece)
            .map(|at| weigh(ACK, piece.min(60_000 - at), false))
            .sum();
        assert_eq!(pieces, whole, "in pieces of {piece}");
    }
    assert_eq!(weigh(SYN, 0, true), EMPTY);
    assert_eq!(weigh(ACK, 0, false), EMPTY);
    assert!(
        whole < EMPTY,
        "no number of bytes looks like a packet without any"
    );
    let name = frame(UDP, true, 42656, THERE, 53, 0, 40);
    assert_eq!(
        weight(&name, name.len(), true),
        Some((far, 48)),
        "with its own header"
    );
    let mut other = frame(TCP, true, 40000, THERE, 443, ACK, 5);
    other[12..14].copy_from_slice(&[8, 6]);
    assert_eq!(
        weight(&other, other.len(), true),
        None,
        "no packet with addresses"
    );
    let mut later_piece = frame(TCP, true, 40000, THERE, 443, ACK, 100);
    later_piece[20..22].copy_from_slice(&[0, 9]);
    assert_eq!(
        weight(&later_piece, later_piece.len(), true),
        Some((far, 120)),
        "has no header of its own"
    );
}

#[test]
fn the_numbers_are_those_that_were_chosen() {
    assert_eq!(PATIENCE, Duration::from_secs(8));
    assert_eq!((MORE, NEAR, PARTS), (ms(2000), ms(500), 4));
    assert_eq!(
        (FAR, FORGOTTEN),
        (Duration::from_secs(1), Duration::from_secs(120))
    );
    assert_eq!(EMPTY, 0x100_0000_0000);
    assert_eq!((FIN, SYN, RST, PSH, ACK), (1, 2, 4, 8, 16), "TCP's own");
    assert_eq!((ICMP, TCP, UDP), (1, 6, 17), "IP's");
}

/// A frame byte by byte, as it was on a tap: the first packet of a connection to port 443, with 20 bytes of options.
const HELLO: [u8; 74] = [
    2, 0, 10, 64, 0, 1, 2, 0, 10, 64, 0, 3, 8, 0, 0x45, 0, 0, 60, 0x1c, 0x46, 0x40, 0, 64, 6, 0, 0,
    10, 64, 0, 3, 104, 20, 23, 154, 0x9c, 0x40, 1, 187, 1, 2, 3, 4, 5, 6, 7, 8, 0xa0, 2, 0xfa,
    0xf0, 0, 0, 0, 0, 2, 4, 5, 0xb4, 4, 2, 8, 10, 0, 0, 0, 1, 0, 0, 0, 0, 1, 3, 3, 7,
];

#[test]
fn a_real_packet_is_read_as_what_it_is() {
    let said = Said::read(&HELLO, HELLO.len(), true).unwrap();
    let mut far = [0; 16];
    far[..4].copy_from_slice(&[104, 20, 23, 154]);
    let with = With {
        protocol: 6,
        port: 40000,
        far,
        far_port: 443,
    };
    let hello = Said {
        with,
        ours: true,
        words: false,
        carries: 0,
        at: 74,
        more: false,
        flags: 2,
        from: 0x0102_0304,
        to: 0x0102_0305,
        heard: 0x0506_0708,
        full: false,
    };
    assert_eq!(said, hello, "options are no words");
    assert_eq!(
        weight(&HELLO, HELLO.len(), true),
        Some(([104, 20, 23, 154], EMPTY))
    );
    // One byte behind the options.
    let mut more = HELLO.to_vec();
    more.push(9);
    more[17] = 61;
    let one = Said::read(&more, more.len(), true).unwrap();
    assert!(one.words && one.more);
    assert_eq!(one.to, 0x0102_0306, "the byte and the beginning");
    let mut last = more.clone();
    last[47] = ACK | PSH;
    let last = Said::read(&last, last.len(), true).unwrap();
    assert!(last.words && !last.more, "it says that this was all");
    assert_eq!(weight(&more, more.len(), true).unwrap().1, 1);
    let mut both = more.clone();
    both[47] = SYN | FIN;
    assert_eq!(
        Said::read(&both, both.len(), true).unwrap().to,
        0x0102_0307,
        "and the end"
    );
    // Padding behind a short packet is none of it.
    let mut padded = HELLO.to_vec();
    padded.push(0);
    assert!(!Said::read(&padded, padded.len(), true).unwrap().words);
    // One that is put together from many may be too long to say its length: then the frame's counts.
    let mut long = HELLO.to_vec();
    long[17] = 0;
    assert!(Said::read(&long, 74 + 90_000, true).unwrap().words);
    assert_eq!(
        Said::read(&long, 74 + 90_000, true).unwrap().to,
        0x0102_0305 + 90_000
    );
    assert!(!Said::read(&long, 74, true).unwrap().words);
    assert_eq!(weight(&long, 74 + 90_000, true).unwrap().1, 90_000);
    // One whose length makes no sense carries nothing, rather than more than there is.
    let mut short = HELLO.to_vec();
    short[17] = 30;
    assert_eq!(weight(&short, 74, true).unwrap().1, EMPTY);
    assert_eq!(Said::read(&short, 74, true).unwrap().to, 0x0102_0305);
    // A piece of a packet says so in two bytes, and has no header of its own unless it is the first and only one.
    for (at, byte, whole) in [
        (20, 0x40, true),
        (20, 0x20, false),
        (20, 1, false),
        (21, 1, false),
    ] {
        let mut piece = more.clone();
        (piece[20], piece[21]) = (0, 0);
        piece[at] = byte;
        let carries = weight(&piece, piece.len(), true).unwrap().1;
        assert_eq!(carries, if whole { 1 } else { 41 }, "byte {at} is {byte}");
    }
    // That there is no room is said in two bytes too, and means nothing where a connection begins or ends.
    for (flags, room, full) in [
        (ACK, [0, 0], true),
        (ACK, [0, 1], false),
        (ACK, [1, 0], false),
        (SYN, [0, 0], false),
        (RST, [0, 0], false),
        (FIN | ACK, [0, 0], false),
    ] {
        let mut packet = HELLO.to_vec();
        packet[47] = flags;
        packet[48..50].copy_from_slice(&room);
        assert_eq!(
            Said::read(&packet, 74, false).unwrap().full,
            full,
            "{flags} {room:?}"
        );
    }
}

/// The same for an IPv6 packet: a question for a name, or whatever else is asked for.
fn six(protocol: u8, target: [u8; 16], carries: usize) -> Vec<u8> {
    let head = if protocol == 6 { 20 } else { 8 };
    let mut frame = vec![0; 14 + 40 + head + carries];
    frame[12..14].copy_from_slice(&[0x86, 0xdd]);
    frame[14] = 0x60;
    frame[18..20].copy_from_slice(&u16::try_from(head + carries).unwrap().to_be_bytes());
    frame[20] = protocol;
    frame[22..38].copy_from_slice(&[0xfd, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    frame[38..54].copy_from_slice(&target);
    frame[54..58].copy_from_slice(&[0xa6, 0xa0, 0, 53]);
    if protocol == 6 {
        frame[66..69].copy_from_slice(&[5 << 4, 16, 1]);
    }
    frame
}

#[test]
fn the_newer_kind_of_address_is_read_too() {
    let there = [
        0x20, 1, 0x48, 0x60, 0x48, 0x60, 0, 0, 0, 0, 0, 0, 0, 0, 0x88, 0x88,
    ];
    for (protocol, carries) in [(17, 0), (17, 1), (17, 1200), (6, 0), (6, 1), (6, 1400)] {
        let frame = six(protocol, there, carries);
        let ours = Said::read(&frame, frame.len(), true).unwrap();
        let with = With {
            protocol,
            port: 42656,
            far: there,
            far_port: 53,
        };
        let words = carries > 0;
        let (flags, to) = if protocol == 6 {
            (16, carries as u32)
        } else {
            (0, 0)
        };
        assert_eq!(
            ours,
            Said {
                with,
                ours: true,
                flags,
                words,
                carries,
                at: if protocol == 6 { 74 } else { 62 },
                more: words && protocol == 6,
                from: 0,
                to,
                heard: 0,
                full: false,
            },
            "{protocol} with {carries}"
        );
        let theirs = Said::read(&frame, frame.len(), false).unwrap();
        assert_eq!((theirs.with.port, theirs.with.far_port), (53, 42656));
        assert_eq!(theirs.with.far[..4], [0xfd, 1, 2, 3], "whoever sent it");
        // Padding is none of it, and one without a length has that of its frame.
        assert_eq!(
            Said::read(&frame, frame.len() + 9, true).unwrap().words,
            words
        );
        let mut long = frame.clone();
        (long[18], long[19]) = (0, 0);
        assert_eq!(Said::read(&long, frame.len(), true).unwrap().words, words);
        assert!(Said::read(&long, 90_000, true).unwrap().words);
    }
    let everybody = six(
        17,
        [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xfb],
        40,
    );
    assert_eq!(Said::read(&everybody, everybody.len(), true), None);
    for protocol in [58, 1] {
        let neither = six(protocol, there, 40);
        assert_eq!(
            Said::read(&neither, neither.len(), true),
            None,
            "neither a connection nor a datagram"
        );
    }
    // An address that begins like that of everybody in the older kind is one like any other here.
    assert!(Said::read(&six(17, [0xfd; 16], 40), 102, true).is_some());
    assert!(Said::read(&frame(UDP, true, 40000, [223, 1, 1, 1], 9, 0, 1), 43, true).is_some());
}

#[test]
fn who_began_a_connection_is_told_by_its_ports_if_nobody_heard_it_begin() {
    for (port, far_port, own) in [
        (32767, 32768, false),
        (32768, 32768, true),
        (32767, 32767, true),
        (780, 2049, true),
        (5432, 60000, false),
        (60000, 443, true),
    ] {
        let mut line = Line::new();
        line.tcp(true, port, far_port, ACK, 100);
        line.tcp(false, port, far_port, ACK, 0);
        assert_eq!(line.after(ms(1)), own, "{port} {far_port}");
    }
    // A datagram needs no beginning: whoever says something first began it.
    for (port, ours, own) in [
        (53, true, true),
        (53, false, false),
        (32767, false, false),
        (32768, false, true),
    ] {
        let mut line = Line::new();
        for ours in [ours, true, false] {
            line.hears(&frame(UDP, ours, port, THERE, 9, 0, 9), ours);
        }
        assert_eq!(line.after(ms(1)), own, "{port} {ours}");
    }
}
