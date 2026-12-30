use super::Counts::{Fully, Hardly, Not};
use super::*;

const ALERT: u8 = 21;

/// A record. What is in it looks like the head of another one all over.
fn record(kind: u8, length: usize) -> Vec<u8> {
    let [high, low] = u16::try_from(length).unwrap().to_be_bytes();
    let mut all = vec![kind, 3, 3, high, low];
    all.extend([DATA, 3, 3, 0, 9].iter().cycle().take(length));
    all
}

fn hello() -> Vec<u8> {
    let mut hello = record(HANDSHAKE, 512);
    (hello[2], hello[5]) = (1, 1);
    hello
}

/// Chrome's, which offers a cipher first that is none.
fn chrome() -> Vec<u8> {
    let mut hello = hello();
    hello[43] = 32;
    (hello[78], hello[79]) = (0x4a, 0x4a);
    hello
}

/// Two that talk over a connection.
#[derive(Clone, Copy)]
struct Line {
    sealed: Sealed,
    web: bool,
    /// How far the machine and the other side have got.
    at: [u32; 2],
    now: Instant,
}

impl Line {
    fn new(web: bool) -> Self {
        Self {
            sealed: Sealed::Open,
            web,
            at: [u32::MAX - 700, 5],
            now: Instant::now(),
        }
    }

    /// One says `bytes` in one piece: whether they count in full.
    fn says(&mut self, ours: bool, bytes: &[u8]) -> bool {
        self.counts(ours, bytes) == Fully
    }

    fn counts(&mut self, ours: bool, bytes: &[u8]) -> Counts {
        let piece = Piece {
            ours,
            bytes,
            length: bytes.len(),
            from: self.at[usize::from(!ours)],
            heard: self.at[usize::from(ours)],
        };
        let at = &mut self.at[usize::from(!ours)];
        *at = at.wrapping_add(bytes.len() as u32);
        self.sealed.counts(&piece, true, self.web, self.now)
    }

    /// The machine's records of these kinds and lengths, one by one: what each counts for.
    fn we(&mut self, records: &[(u8, usize)]) -> Vec<Counts> {
        let counts = |(kind, length): &(u8, usize)| self.counts(true, &record(*kind, *length));
        records.iter().map(counts).collect()
    }

    fn they(&mut self, kind: u8, length: usize) -> bool {
        self.says(false, &record(kind, length))
    }

    /// The handshake of TLS 1.3, and its end.
    fn stands(web: bool) -> Self {
        Self::stands_after(&hello(), web)
    }

    fn stands_after(hello: &[u8], web: bool) -> Self {
        let mut line = Self::new(web);
        assert!(line.says(true, hello));
        for (kind, length) in [(HANDSHAKE, 122), (CIPHER, 1), (DATA, 2010), (DATA, 53)] {
            assert!(line.they(kind, length), "it answers the hello");
        }
        let end = if web { Hardly } else { Fully };
        assert_eq!(line.we(&[(CIPHER, 1), (DATA, 53)]), [end; 2]);
        line
    }

    /// The same up to the machine's first question.
    fn asked(web: bool) -> Self {
        let mut line = Self::stands(web);
        assert_eq!(line.we(&[(DATA, 200)]), [Fully]);
        line
    }

    /// With the older TLS 1.2, which hands out its tickets before the handshake is over.
    fn stands_older(web: bool) -> Self {
        Self::stands_older_after(&hello(), web)
    }

    fn stands_older_after(hello: &[u8], web: bool) -> Self {
        let mut line = Self::new(web);
        assert!(line.says(true, hello));
        for length in [90, 3000, 300, 4] {
            assert!(line.they(HANDSHAKE, length));
        }
        let end = [(HANDSHAKE, 37), (CIPHER, 1), (HANDSHAKE, 40)];
        assert_eq!(line.we(&end), [Fully; 3]);
        for (kind, length) in [(HANDSHAKE, 220), (CIPHER, 1), (HANDSHAKE, 40)] {
            assert!(line.they(kind, length));
        }
        line
    }

    fn asked_older(web: bool) -> Self {
        let mut line = Self::stands_older(web);
        assert_eq!(line.we(&[(DATA, 200)]), [Fully]);
        line
    }

    /// What records of these lengths would count for if the machine said one of them now.
    fn would(self, lengths: &[usize]) -> Vec<Counts> {
        let one = |length: &usize| Line { ..self }.counts(true, &record(DATA, *length));
        lengths.iter().map(one).collect()
    }
}

#[test]
fn a_browser_is_known_by_its_hello() {
    assert!(is_chrome(&chrome()) && !is_chrome(&hello()));
    for (at, new, still) in [
        (78, 0x5a, false),
        (79, 0xaa, false),
        (77, 0x4a, true),
        (43, 31, false),
        (43, 33, false),
    ] {
        let mut other = chrome();
        other[at] = new;
        assert_eq!(is_chrome(&other), still, "{at}");
    }
    for (cipher, is_one) in [(0x0a, true), (0xfa, true), (0x13, false), (0x4b, false)] {
        let mut other = chrome();
        (other[78], other[79]) = (cipher, cipher);
        assert_eq!(is_chrome(&other), is_one, "{cipher}");
    }
    assert!(is_chrome(&chrome()[..80]));
    for end in [79, 44, 43, 5, 0] {
        assert!(!is_chrome(&chrome()[..end]), "{end}");
    }
}

#[test]
fn a_browser_s_housekeeping_is_hardly_a_question() {
    // The settings confirmed, "go on" or "stop", how urgent something is, and a ping: and what is a byte longer or shorter.
    let house = [26, 30, 31, 34, 25, 27, 29, 32, 33, 35, 44];
    let is_house = [&[Hardly; 4][..], &[Fully; 7]].concat();
    for begins in [87, 93, 149] {
        let mut line = Line::stands_after(&chrome(), true);
        assert_eq!(line.would(&house), [Fully; 11], "it has to begin first");
        assert_eq!(line.we(&[(DATA, begins)]), [Fully]);
        assert_eq!(line.would(&house), is_house);
        assert_eq!(line.we(&[(DATA, 455)]), [Fully]);
        assert!(!line.they(DATA, 57) && line.they(DATA, 1395), "the answer");
        assert_eq!(line.would(&house), is_house);
    }
    // Over the older HTTP it asks at once.
    let mut line = Line::stands_after(&chrome(), true);
    assert_eq!(line.we(&[(DATA, 150), (DATA, 87)]), [Fully; 2]);
    assert_eq!(line.would(&house), [Fully; 11]);
    // Nobody knows how others keep house: a call by Go has 34 bytes.
    let mut line = Line::stands(true);
    assert_eq!(line.we(&[(DATA, 87)]), [Fully]);
    assert_eq!(line.would(&house), [Fully; 11]);
    // The older TLS adds more to every record.
    let mut line = Line::stands_older_after(&chrome(), true);
    assert_eq!(line.we(&[(DATA, 94)]), [Fully]);
    assert_eq!(line.would(&[33, 37, 38, 41]), [Hardly; 4]);
    assert_eq!(line.would(&[26, 30, 31, 34, 32, 40, 7, 51]), [Fully; 8]);
}

#[test]
fn a_line_that_only_stands_asks_nothing() {
    // Chrome opens some before it needs them. The older TLS waits for the server's end of the handshake, and elsewhere
    // than on the web the server may be the first to speak.
    let end = [(CIPHER, 1), (DATA, 53)];
    for (web, older, counts) in [(true, false, Hardly), (false, false, Fully)] {
        let line = if older {
            Line::stands_older(web)
        } else {
            Line::stands(web)
        };
        let mut again = Line::new(web);
        assert!(again.says(true, &hello()) && again.they(HANDSHAKE, 122));
        assert_eq!(again.we(&end), [counts; 2]);
        let both = [record(CIPHER, 1), record(DATA, 53)].concat();
        let mut again = Line::new(web);
        assert!(again.says(true, &hello()) && again.they(HANDSHAKE, 122));
        assert_eq!(again.counts(true, &both), counts);
        assert_eq!(line.would(&[53]), [Fully], "the next one may ask");
    }
}

#[test]
fn a_browser_that_only_begins_has_all_it_wanted_with_the_settings() {
    for older in [false, true] {
        let (begun, others) = if older {
            let begun = Line::stands_older_after(&chrome(), true);
            (begun, Line::stands_older(true))
        } else {
            (Line::stands_after(&chrome(), true), Line::stands(true))
        };
        let begins = if older { 94 } else { 87 };
        let mut line = begun;
        assert_eq!(line.we(&[(DATA, begins)]), [Fully]);
        if !older {
            assert!(!line.they(DATA, 282) && !line.they(DATA, 282));
        }
        assert!(!Line { ..line }.they(DATA, 75), "too long to be sure");
        assert!(line.they(DATA, 56) && line.they(DATA, 26));
        // Not so whoever has asked something along with it, or has begun in another way, or is not known.
        for (mut line, asked) in [
            (begun, &[(DATA, begins), (DATA, 455)][..]),
            (begun, &[(DATA, 200)]),
            (others, &[(DATA, begins)]),
        ] {
            line.we(asked);
            assert!(!line.they(DATA, 56) && !line.they(DATA, 26));
        }
        // Nor once it has confirmed the settings and asks.
        line.we(&[(DATA, 26 + begins - 87), (DATA, 455)]);
        assert!(!line.they(DATA, 26) && line.they(DATA, 300));
    }
}

#[test]
fn of_several_records_the_one_that_asks_counts() {
    let mut line = Line::stands_after(&chrome(), true);
    line.we(&[(DATA, 87), (DATA, 455)]);
    assert!(!line.they(DATA, 57) && line.they(DATA, 1395));
    let (house, question) = (record(DATA, 30), record(DATA, 200));
    for one in [
        [&house[..], &question].concat(),
        [&question[..], &house].concat(),
    ] {
        assert_eq!(Line { ..line }.counts(true, &one), Fully);
    }
    let both = [&house[..], &house].concat();
    assert_eq!(line.counts(true, &both), Hardly);
    // Cut in the middle, its rest is what its beginning was; and while its head is not complete, nobody knows.
    for (whole, counts) in [(&house, Hardly), (&question, Fully)] {
        assert_eq!(line.counts(true, &whole[..12]), counts);
        assert_eq!(line.counts(true, &whole[12..]), counts);
        for head in [1, 4] {
            assert_eq!(line.counts(true, &whole[..head]), Fully);
            assert_eq!(line.counts(true, &whole[head..]), counts);
        }
    }
}

#[test]
fn after_the_settings_only_answers_are_that_long() {
    // An answer that says no more than that all is well, as those who count visitors get it.
    for (settings, older, short, long) in [
        (66, false, 43, 44),
        (73, false, 43, 44),
        (74, false, 79, 80),
        (64, true, 50, 51),
    ] {
        let mut line = if older {
            Line::asked_older(true)
        } else {
            Line::asked(true)
        };
        assert!(older || !line.they(DATA, 174), "a ticket");
        assert!(!line.they(DATA, settings));
        assert!(!Line { ..line }.they(DATA, short), "{settings}");
        assert!(line.they(DATA, long), "{settings}");
        assert!(!line.they(DATA, if older { 50 } else { 43 }));
    }
}

#[test]
fn tickets_are_known_however_late_they_come() {
    // A server that has other things to do hands them out when it gets to it.
    let began = Line::asked(true);
    for later in [0, 700, 90_000] {
        let mut line = Line {
            now: began.now + Duration::from_millis(later),
            ..began
        };
        assert!(!line.they(DATA, 521), "{later}");
        assert!(!line.they(DATA, 521), "a second one like it");
        assert!(line.they(DATA, 521), "but there is no third");
    }
}

/// What real websites say once the handshake is over: how long each record is, and which one is the first of the answer.
const WEBSITES: [(&str, usize, &[usize]); 25] = [
    ("archive.org", 2, &[298, 298, 4834]),
    ("aws.amazon.com", 3, &[174, 57, 26, 16401, 641, 16401]),
    ("bitbucket.org", 2, &[477, 72, 4154, 16401, 5815]),
    ("boxd.sh", 3, &[179, 50, 39, 1117, 16401]),
    ("cloud.google.com", 3, &[581, 57, 26, 1395, 847]),
    ("duckduckgo.com", 3, &[282, 282, 57, 2269, 16401]),
    ("en.wikipedia.org", 3, &[282, 282, 53, 1497]),
    ("europa.eu", 0, &[4262, 16401, 12773]),
    ("example.com", 3, &[477, 57, 26, 186, 603]),
    ("github.com", 3, &[74, 74, 59, 5746, 16401]),
    ("nodejs.org", 3, &[477, 57, 26, 275]),
    ("pypi.org", 1, &[66, 1395, 1395]),
    ("react.dev", 3, &[56, 30, 26, 307, 3009]),
    ("slack.com", 2, &[174, 66, 2293, 16401]),
    ("vercel.com", 2, &[56, 39, 3575, 375]),
    ("wordpress.com", 4, &[266, 266, 63, 26, 1386, 1386]),
    ("www.allegro.pl", 1, &[59, 168]),
    ("www.facebook.com", 3, &[174, 75, 39, 3531, 1517]),
    ("www.gnu.org", 2, &[74, 74, 1087, 3501]),
    ("www.ibm.com", 4, &[282, 298, 56, 26, 1085]),
    ("www.rakuten.co.jp", 4, &[298, 298, 56, 26, 132]),
    ("www.theguardian.com", 1, &[66, 134]),
    ("www.twitch.tv", 1, &[66, 112, 1395]),
    ("www.yahoo.com", 3, &[282, 282, 66, 899]),
    ("x.com", 3, &[493, 57, 26, 170, 1386]),
];

#[test]
fn what_real_websites_say_before_they_answer_is_no_answer() {
    for (whom, first, records) in WEBSITES {
        let mut line = Line::asked(true);
        for (at, length) in records.iter().enumerate() {
            assert_eq!(line.they(DATA, *length), at >= first, "{whom}: {at}");
        }
        // The same however it is cut: the answer is there with the last byte of its first head. Less than a head says nothing.
        let all: Vec<u8> = records.iter().flat_map(|one| record(DATA, *one)).collect();
        let before: usize = records[..first].iter().map(|one| one + HEAD).sum();
        for cut in [1, 2, 4, 5, 6, 64, 1000, 1448, 9000, 70_000] {
            let mut line = Line::asked(true);
            for (at, piece) in all.chunks(cut).enumerate() {
                let end = at * cut + piece.len();
                let counts = line.says(false, piece);
                if cut >= HEAD || end <= before + HEAD {
                    assert_eq!(counts, end >= before + HEAD, "{whom}: {at} of {cut}");
                }
            }
        }
    }
}

#[test]
fn once_it_has_answered_only_confirmations_are_no_answer() {
    let mut line = Line::asked(true);
    for (length, counts) in [
        (298, false),
        (298, false),
        (56, false),
        (43, false),
        (300, true),
        (43, false),
        (44, true),
        (26, false),
        (298, true),
        (298, true),
    ] {
        assert_eq!(line.they(DATA, length), counts, "{length}");
    }
    // An answer that says nothing any more: the end of the line, sealed and in the open.
    assert!(!line.they(DATA, 19));
    assert!(line.they(ALERT, 2));
}

#[test]
fn elsewhere_than_on_the_web_short_answers_are_answers() {
    for (records, first) in [
        (&[250, 250, 40][..], 2),
        (&[250, 63][..], 1),
        (&[74, 74, 23][..], 2),
        (&[63, 250][..], 0),
        (&[250, 300][..], 1),
    ] {
        let mut line = Line::asked(false);
        for (at, length) in records.iter().enumerate() {
            assert_eq!(line.they(DATA, *length), at >= first, "{records:?} {at}");
        }
    }
}

#[test]
fn the_older_tls_has_no_tickets_left_to_hand_out() {
    for web in [true, false] {
        let mut line = Line::asked_older(web);
        assert!(line.they(DATA, 298));
        let mut line = Line::asked_older(web);
        assert_eq!(line.they(DATA, 57), !web, "HTTP/2 there is set up as well");
        assert!(line.they(DATA, 298));
    }
}

#[test]
fn with_the_older_tls_a_question_may_be_asked_before_the_handshake_is_over() {
    // The server's end of it, with a ticket for the next time, is no answer. An alert is.
    let mut line = Line::new(true);
    assert!(line.says(true, &chrome()));
    for length in [90, 3000, 300, 4] {
        assert!(line.they(HANDSHAKE, length));
    }
    let said = [(HANDSHAKE, 70), (CIPHER, 1), (HANDSHAKE, 40)];
    assert_eq!(line.we(&said), [Fully; 3]);
    for asks in [false, true] {
        let mut line = line;
        if asks {
            assert_eq!(line.we(&[(DATA, 94), (DATA, 577)]), [Fully; 2]);
        }
        for (kind, length) in [(HANDSHAKE, 202), (CIPHER, 1), (HANDSHAKE, 40)] {
            assert_eq!(line.they(kind, length), !asks, "{kind}");
        }
        assert!(line.they(ALERT, 26));
    }
}

#[test]
fn a_server_may_want_another_hello() {
    let mut line = Line::new(true);
    assert!(line.says(true, &hello()));
    assert!(line.they(HANDSHAKE, 88));
    assert!(line.they(CIPHER, 1));
    assert_eq!(line.we(&[(CIPHER, 1)]), [Hardly]);
    assert!(line.says(true, &hello()));
    for (kind, length) in [(HANDSHAKE, 155), (DATA, 36), (DATA, 4507), (DATA, 53)] {
        assert!(line.they(kind, length));
    }
    assert_eq!(line.we(&[(DATA, 53), (DATA, 200)]), [Hardly, Fully]);
    let said = [174, 57, 26, 16401].map(|length| line.they(DATA, length));
    assert_eq!(said, [false, false, false, true]);
}

#[test]
fn only_what_is_shorter_than_any_hello_shows_the_older_tls() {
    for (length, older) in [(99, true), (100, false)] {
        let mut line = Line::new(true);
        assert!(line.says(true, &hello()));
        assert!(line.they(HANDSHAKE, 122));
        let end = if older { Fully } else { Hardly };
        let said = [(HANDSHAKE, length), (DATA, 53), (DATA, 200)];
        assert_eq!(line.we(&said), [Fully, end, Fully]);
        assert_eq!(line.they(DATA, 298), older, "it would be a ticket");
    }
}

#[test]
fn a_question_may_be_asked_with_the_hello() {
    let mut line = Line::new(true);
    assert!(line.says(true, &hello()));
    assert_eq!(line.we(&[(CIPHER, 1), (DATA, 300)]), [Hardly, Fully]);
    for (kind, length) in [(HANDSHAKE, 128), (CIPHER, 1), (DATA, 40), (DATA, 53)] {
        assert!(line.they(kind, length));
    }
    assert_eq!(line.we(&[(DATA, 21), (DATA, 53)]), [Hardly, Fully]);
    let said = [477, 57, 1386].map(|length| line.they(DATA, length));
    assert_eq!(said, [false, false, true]);
}

#[test]
fn whoever_asked_nothing_yet_has_its_answer_with_the_tickets() {
    let mut line = Line::new(true);
    assert!(line.says(true, &hello()));
    assert!(line.they(HANDSHAKE, 122));
    assert!(line.they(DATA, 2010));
    assert_eq!(line.we(&[(CIPHER, 1), (DATA, 53)]), [Hardly; 2]);
    assert!(
        line.they(DATA, 282),
        "that the line stands was all it asked"
    );
    assert_eq!(line.we(&[(DATA, 200)]), [Fully]);
    let said = [282, 57, 899].map(|length| line.they(DATA, length));
    assert_eq!(said, [false, false, true], "the other ticket comes late");
}

#[test]
fn where_something_is_missing_whatever_is_said_counts_up_to_the_next_head() {
    // A piece of theirs is lost, and what follows is the middle of a record. The lost piece comes later.
    let mut line = Line::asked(true);
    let lost = line.at[1];
    line.at[1] = lost.wrapping_add(1000);
    assert!(line.says(false, &[7; 298]), "nobody knows what this is");
    assert!(!line.they(DATA, 57) && line.they(DATA, 899));
    let end = line.at[1];
    line.at[1] = lost;
    assert!(line.says(false, &[7; 1000]), "and it is an answer's");
    line.at[1] = end;
    assert!(!line.they(DATA, 26));
    // Only what is like a head is one.
    for (head, is_one) in [
        ([20, 3, 3, 0, 57], true),
        ([23, 3, 3, 72, 0], true),
        ([19, 3, 3, 0, 57], false),
        ([24, 3, 3, 0, 57], false),
        ([23, 2, 3, 0, 57], false),
        ([23, 3, 2, 0, 57], false),
        ([23, 3, 3, 72, 1], false),
    ] {
        assert_eq!(is_head(&head), is_one, "{head:?}");
        assert!(!is_head(&head[..4]));
    }
    // Nothing is missing before the rest of one, whatever that looks like.
    let mut line = Line::asked(true);
    assert!(!line.says(false, &[DATA, 3, 3]));
    let rest = [&[DATA, 3, 3, 0, 57][..], &[7; 57]].concat();
    assert!(line.says(false, &rest), "a record of 5891 bytes");
    // One that is said again is what it was.
    let mut line = Line::asked(true);
    let before = line.at[1];
    assert!(!line.they(DATA, 298));
    line.at[1] = before;
    assert!(!line.they(DATA, 298));
    assert!(!line.they(DATA, 298), "the second ticket");
    assert!(!line.they(DATA, 57));
    let before = line.at[1];
    assert!(line.they(DATA, 899));
    line.at[1] = before;
    assert!(line.they(DATA, 899));
    // A frame of which only the beginning is at hand: that is enough as long as no record begins in the rest.
    for (records, known) in [(1, true), (2, false)] {
        let mut line = Line::asked(true);
        let end = line.at[1].wrapping_add(records * 303);
        assert!(!line.says(false, &record(DATA, 298)[..100]));
        line.at[1] = end;
        let next = [&[DATA, 3, 3, 0, 57][..], &[7; 57]].concat();
        assert_eq!(line.says(false, &next[usize::from(!known)..]), !known);
    }
    // The same on the machine's side, where a question is one in any case.
    let mut line = Line::stands_after(&chrome(), true);
    assert_eq!(line.we(&[(DATA, 87)]), [Fully]);
    line.at[0] = line.at[0].wrapping_add(9);
    assert_eq!(line.counts(true, &[7; 30]), Fully);
    assert_eq!(line.we(&[(DATA, 30), (DATA, 100)]), [Hardly, Fully]);
}

#[test]
fn what_is_not_sealed_counts_whatever_it_is() {
    let hello = hello();
    let mut others: Vec<Vec<u8>> = vec![b"GET / HTTP/1.1\r\n\r\n".to_vec(), Vec::new()];
    for at in [0, 1, 5] {
        let mut other = hello.clone();
        other[at] ^= 8;
        others.push(other);
    }
    for first in others {
        let mut line = Line::new(true);
        assert!(line.says(true, &first));
        assert_eq!(line.we(&[(DATA, 53), (DATA, 200)]), [Fully; 2]);
        assert!(line.they(DATA, 57), "{:?}", &first[..first.len().min(6)]);
    }
    // Whoever calls the machine may seal what it says: that is no question of the machine's.
    let mut line = Line::new(true);
    assert!(line.says(false, &hello));
    assert!(matches!(line.sealed, Sealed::Open));
    // Nor is a datagram that looks like a hello the beginning of a connection.
    let piece = Piece {
        ours: true,
        bytes: &hello,
        length: hello.len(),
        from: 0,
        heard: 0,
    };
    let mut sealed = Sealed::Open;
    let counts = sealed.counts(&piece, false, false, Instant::now());
    assert_eq!(counts, Fully);
    assert!(matches!(sealed, Sealed::Open));
}

/// Which records are answers, worked out from all that were said after the machine's question.
fn book(web: bool, older: bool, records: &[usize]) -> Vec<bool> {
    let ticket = |length: usize| (64..=1500).contains(&length) && !(web && length < 80);
    let tickets = match records {
        _ if older => 0,
        [one, other, ..] if ticket(*one) && ticket(*other) && one.abs_diff(*other) <= 16 => 2,
        [one, ..] if ticket(*one) => 1,
        _ => 0,
    };
    // The settings, or the first answer: whichever comes first is followed by no more housekeeping of any length.
    let turn = (tickets..records.len()).find(|at| records[*at] < 74 || records[*at] >= 80 || !web);
    let short = if older { 51 } else { 44 };
    (0..records.len())
        .map(|at| match turn {
            Some(turn) if at == turn => !(web && records[at] < 74),
            Some(turn) if at > turn => !(web && records[at] < short),
            _ => false,
        })
        .collect()
}

#[test]
fn whatever_is_said_the_answers_are_those_in_the_book() {
    const LENGTHS: [usize; 18] = [
        26, 43, 44, 50, 51, 63, 64, 73, 74, 79, 80, 174, 190, 191, 298, 1500, 1501, 16401,
    ];
    let mut count = 0;
    for (web, older) in [(true, false), (false, false), (true, true), (false, true)] {
        let begun = if older {
            Line::asked_older(web)
        } else {
            Line::asked(web)
        };
        for number in 0..LENGTHS.len().pow(4) {
            let records: Vec<_> = (0..4)
                .map(|place| LENGTHS[number / LENGTHS.len().pow(place) % LENGTHS.len()])
                .collect();
            let mut sealed = begun.sealed;
            let mut from = begun.at[1];
            let said: Vec<_> = records
                .iter()
                .map(|length| {
                    let [high, low] = u16::try_from(*length).unwrap().to_be_bytes();
                    let piece = Piece {
                        ours: false,
                        bytes: &[DATA, 3, 3, high, low],
                        length: HEAD + length,
                        from,
                        heard: 0,
                    };
                    from = from.wrapping_add(piece.length as u32);
                    count += 1;
                    sealed.counts(&piece, true, web, begun.now) == Fully
                })
                .collect();
            assert_eq!(
                said,
                book(web, older, &records),
                "{web} {older} {records:?}"
            );
        }
    }
    assert!(count > 1_600_000);
}

/// Two that talk by datagrams, and when they began.
#[derive(Clone, Copy)]
struct Datagrams(Sealed, Instant);

/// What a datagram begins with: the first words, a question sent early, the end of the handshake, and all that follows.
const HELLO_THERE: u8 = 0xc3;
const SENT_EARLY: u8 = 0xd2;
const SHAKES: u8 = 0xe5;
const STANDS: u8 = 0x4a;

impl Datagrams {
    fn new() -> Self {
        Self(Sealed::Open, Instant::now())
    }

    /// One of `length` bytes that begins with `first`, `at` so many milliseconds.
    fn counts(&mut self, ours: bool, first: u8, length: usize, at: u64) -> Counts {
        self.version(ours, &[first, 0, 0, 0, 1], length, at)
    }

    fn version(&mut self, ours: bool, bytes: &[u8], length: usize, at: u64) -> Counts {
        let piece = Piece {
            ours,
            bytes,
            length,
            from: 0,
            heard: 0,
        };
        let now = self.1 + Duration::from_millis(at);
        self.0.counts(&piece, false, true, now)
    }

    fn says(&mut self, ours: bool, first: u8, length: usize, at: u64) -> bool {
        self.counts(ours, first, length, at) == Fully
    }

    /// The handshake of a program that nobody knows, up to the machine's last word of it.
    fn begun() -> Self {
        let mut line = Self::new();
        assert!(line.says(true, HELLO_THERE, 1200, 0));
        assert!(!line.says(false, HELLO_THERE, 43, 9), "it only confirms");
        assert!(line.says(false, SHAKES, 1232, 11));
        assert!(line.says(true, SHAKES, 80, 12));
        line
    }

    /// The same of Chrome's.
    fn chrome() -> Self {
        let mut line = Self::new();
        assert_eq!(line.counts(true, HELLO_THERE, 1250, 0), Hardly);
        assert_eq!(line.counts(true, HELLO_THERE, 1250, 0), Hardly);
        assert_eq!(line.counts(false, HELLO_THERE, 40, 1), Not);
        assert_eq!(line.counts(false, HELLO_THERE, 1250, 2), Fully);
        assert_eq!(line.counts(true, HELLO_THERE, 1250, 3), Hardly);
        assert_eq!(line.counts(true, SHAKES, 37, 7), Not);
        assert_eq!(line.counts(false, SHAKES, 1250, 12), Fully);
        assert_eq!(line.counts(true, SHAKES, 83, 20), Hardly);
        line
    }
}

#[test]
fn over_quic_what_is_short_only_confirms() {
    // The server spoke at 11 ms. What comes long after that confirms nothing.
    for (ours, length, at, counts) in [
        (true, 33, 12, Not),
        (true, 46, 12, Not),
        (true, 47, 12, Hardly),
        (true, 55, 60, Hardly),
        (true, 56, 12, Fully),
        (true, 46, 61, Not),
        (true, 47, 61, Fully),
        (false, 48, 900, Not),
        (false, 23, 900, Not),
    ] {
        let mut line = Datagrams::begun();
        let said = line.counts(ours, STANDS, length, at);
        assert_eq!(said, counts, "{length} at {at}");
    }
    let mut line = Datagrams::begun();
    assert_eq!(line.counts(false, STANDS, 25, 900), Not);
    assert_eq!(line.counts(true, STANDS, 50, 949), Hardly);
    assert_eq!(line.counts(true, STANDS, 50, 950), Fully);
}

#[test]
fn over_quic_a_server_s_first_words_are_no_answer() {
    // It was heard after 9 ms, and the machine ended the handshake at 12: so by 21 it can have said all that belongs to it,
    // and by 521 it has, even if it had other things to do.
    let mut line = Datagrams::begun();
    assert!(line.says(true, STANDS, 330, 13));
    assert!(!line.says(false, STANDS, 80, 13), "said before that");
    assert!(
        !line.says(false, SHAKES, 1232, 21),
        "some of the handshake again"
    );
    assert!(!line.says(false, STANDS, 144, 22));
    assert!(!line.says(false, STANDS, 272, 520));
    assert!(line.says(false, STANDS, 49, 521), "nothing found");
    assert!(line.says(false, STANDS, 1232, 800));
    assert!(!line.says(false, STANDS, 48, 800));
    // As much as that is no housekeeping any more, however soon it comes.
    let mut line = Datagrams::begun();
    assert!(line.says(true, STANDS, 330, 13));
    assert!(
        !line.says(false, STANDS, 48, 14),
        "and this is not even that"
    );
    assert!(!line.says(false, STANDS, 1250, 14));
    assert!(!line.says(false, STANDS, 1250, 14));
    assert!(line.says(false, STANDS, 49, 14));
    // If the machine ends the handshake once more, the server may do so too. What only confirms ends nothing.
    for (first, length, until) in [
        (SHAKES, 56, 549),
        (SHAKES, 55, 521),
        (HELLO_THERE, 1200, 521),
        (SENT_EARLY, 200, 521),
    ] {
        let mut line = Datagrams::begun();
        assert!(line.says(true, STANDS, 330, 13));
        line.counts(true, first, length, 40);
        let said = line.says(false, STANDS, 120, 548);
        assert_eq!(said, until < 548, "{first} {length}");
        assert!(line.says(false, STANDS, 120, 549));
    }
}

#[test]
fn over_quic_whoever_asked_nothing_yet_has_its_answer() {
    let mut line = Datagrams::begun();
    assert!(line.says(false, STANDS, 112, 20), "that the line stands");
    assert!(line.says(true, STANDS, 330, 21));
    assert!(!line.says(false, STANDS, 272, 22));
    assert!(line.says(true, STANDS, 330, 5000));
    assert!(line.says(false, STANDS, 272, 5001));
}

#[test]
fn over_quic_nothing_is_held_against_a_line_whose_beginning_nobody_heard() {
    let mut line = Datagrams::new();
    assert!(line.says(true, STANDS, 330, 0));
    assert!(line.says(false, STANDS, 1232, 5));
    assert!(!line.says(false, STANDS, 30, 6));
    assert!(line.says(true, STANDS, 72, 7), "nor is it Chrome's");
}

#[test]
fn over_quic_a_browser_sets_up_the_line_before_it_asks() {
    // It opens some before it needs them.
    let mut line = Datagrams::chrome();
    assert_eq!(line.counts(true, STANDS, 72, 20), Hardly);
    assert_eq!(line.counts(true, STANDS, 229, 20), Hardly);
    assert_eq!(line.counts(false, STANDS, 940, 21), Fully, "all it wanted");
    // Its first question is longer than that, and later ones need not be.
    let asked = [
        (STANDS, 230),
        (STANDS, 424),
        (SHAKES, 521),
        (SENT_EARLY, 271),
    ];
    for (first, length) in asked {
        let mut line = Datagrams::chrome();
        assert_eq!(line.counts(true, first, length, 20), Fully);
        assert_eq!(line.counts(true, STANDS, 72, 20), Fully);
        assert_eq!(line.counts(true, SENT_EARLY, 72, 20), Fully);
        assert_eq!(line.counts(true, SHAKES, 78, 20), Hardly, "still not said");
        assert_eq!(line.counts(true, HELLO_THERE, 1250, 20), Hardly);
        assert_eq!(line.counts(false, SHAKES, 1250, 21), Not);
        let said = [948, 139, 485, 1246].map(|length| line.counts(false, STANDS, length, 21));
        assert_eq!(said, [Not, Not, Not, Fully], "{first} {length}");
    }
}

#[test]
fn over_quic_a_question_may_be_sent_before_the_line_stands() {
    let mut line = Datagrams::new();
    let said = [
        (HELLO_THERE, 1250),
        (SENT_EARLY, 77),
        (SENT_EARLY, 692),
        (HELLO_THERE, 1250),
    ];
    let said = said.map(|(first, length)| line.counts(true, first, length, 0));
    assert_eq!(said, [Hardly, Hardly, Fully, Hardly]);
    for (first, length) in [(HELLO_THERE, 1250), (SHAKES, 598), (STANDS, 652)] {
        assert_eq!(line.counts(false, first, length, 9), Not, "{length}");
    }
    // It took 9 ms there and back. Until that long after the machine has ended the handshake, and half a second more, this
    // may be anything.
    assert_eq!(line.counts(false, STANDS, 373, 40), Not);
    assert_eq!(line.counts(true, SHAKES, 78, 41), Hardly);
    assert_eq!(line.counts(false, STANDS, 120, 549), Not);
    assert_eq!(line.counts(false, STANDS, 120, 550), Fully);
    // Nobody knows what others set up, so theirs is a question, whatever its length.
    let mut line = Datagrams::new();
    assert_eq!(line.counts(true, HELLO_THERE, 1200, 0), Fully);
    assert_eq!(line.counts(true, SENT_EARLY, 77, 0), Fully);
    assert_eq!(line.counts(false, SHAKES, 598, 9), Not);
}

#[test]
fn over_quic_whoever_begins_otherwise_is_no_browser_that_is_known() {
    let hello = [HELLO_THERE, 0, 0, 0, 1];
    for (bytes, length) in [
        (&hello[..], 1249),
        (&hello, 1251),
        (&hello[..4], 1250),
        (&[HELLO_THERE, 0, 0, 0, 2], 1250),
        (&[SHAKES, 0, 0, 0, 1], 1250),
        (&[STANDS, 0, 0, 0, 1], 1250),
    ] {
        let mut line = Datagrams::new();
        assert_eq!(line.version(true, bytes, length, 0), Fully);
        assert_eq!(line.counts(true, SHAKES, 83, 20), Fully, "{bytes:?}");
        assert_eq!(line.counts(true, STANDS, 72, 20), Fully);
        assert_eq!(line.counts(true, HELLO_THERE, 1200, 20), Fully);
        // One that only ends the handshake has asked nothing else.
        if bytes[0] != STANDS {
            let mut line = Datagrams::new();
            assert_eq!(line.version(true, bytes, length, 0), Fully);
            assert_eq!(line.counts(true, SHAKES, 300, 20), Fully);
            assert_eq!(line.counts(false, SHAKES, 1200, 21), Fully);
        }
    }
}

#[test]
fn datagrams_of_another_kind_count_whatever_they_are() {
    for first in [0x00, 0x04, 0x16, 0x3f] {
        let mut line = Datagrams::new();
        assert!(line.says(true, first, 40, 0), "{first}");
        assert!(line.says(false, first, 30, 1), "{first}");
        assert!(matches!(line.0, Sealed::Open));
    }
    // One like QUIC's that does not go to the web.
    let piece = Piece {
        ours: true,
        bytes: &[0xc3],
        length: 40,
        from: 0,
        heard: 0,
    };
    let mut sealed = Sealed::Open;
    let counts = sealed.counts(&piece, false, false, Instant::now());
    assert_eq!(counts, Fully);
    let counts = sealed.counts(&piece, true, true, Instant::now());
    assert_eq!(counts, Fully, "nor one on a connection");
}

#[test]
fn the_numbers_are_those_that_were_chosen() {
    assert_eq!(
        (CIPHER, HANDSHAKE, DATA, HEAD),
        (20, 22, 23, 5),
        "TLS's own"
    );
    assert_eq!((QUIC, LONG, KIND), (64, 128, 48), "QUIC's own");
    assert_eq!((FIRST, EARLY, ENDS), (0, 16, 32));
    assert_eq!((HELLO, TICKET, ALIKE), (100, 64..=1500, 16));
    assert_eq!((SHORT, SETTINGS, SHORTER, OLDER), (80, 74, 44, 7));
    assert_eq!((BEGINS, HOUSE), (150, [26, 30, 31, 34]));
    assert_eq!((KINDS, SINCE, RECORD), (20..=23, [3, 3], 18432));
    assert_eq!((CONFIRMS, NO_QUESTION, NO_ANSWER), (56, 47, 49));
    assert_eq!((CHROME_FIRST, VERSION, ASKS), (1250, [0, 0, 0, 1], 230));
    let ms = Duration::from_millis;
    assert_eq!((HOUSEKEEPING, MOST), (ms(500), 2500));
    assert_eq!(AT_ONCE, ms(50));
}
