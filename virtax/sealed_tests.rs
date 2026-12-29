use super::*;

const ALERT: u8 = 21;
const CIPHER: u8 = 20;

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

/// Two that talk over a connection.
struct Line {
    sealed: Sealed,
    web: bool,
    /// How far the machine and the other side have got.
    at: [u32; 2],
}

impl Line {
    fn new(web: bool) -> Self {
        Self {
            sealed: Sealed::Open,
            web,
            at: [u32::MAX - 700, 5],
        }
    }

    /// One says `bytes` in one piece: whether they count.
    fn says(&mut self, ours: bool, bytes: &[u8]) -> bool {
        let piece = Piece {
            ours,
            bytes,
            length: bytes.len(),
            from: self.at[usize::from(!ours)],
            heard: self.at[usize::from(ours)],
        };
        let at = &mut self.at[usize::from(!ours)];
        *at = at.wrapping_add(bytes.len() as u32);
        self.sealed.counts(&piece, true, self.web, Instant::now())
    }

    /// The machine's records of these kinds and lengths, one by one.
    fn we(&mut self, records: &[(u8, usize)]) {
        for (kind, length) in records {
            assert!(self.says(true, &record(*kind, *length)), "it is a question");
        }
    }

    fn they(&mut self, kind: u8, length: usize) -> bool {
        self.says(false, &record(kind, length))
    }

    /// A connection as TLS 1.3 begins it, up to the machine's first question.
    fn asked(web: bool) -> Self {
        let mut line = Self::new(web);
        assert!(line.says(true, &hello()));
        for (kind, length) in [(HANDSHAKE, 122), (CIPHER, 1), (DATA, 2010), (DATA, 53)] {
            assert!(line.they(kind, length), "it answers the hello");
        }
        line.we(&[(CIPHER, 1), (DATA, 53), (DATA, 200)]);
        line
    }

    /// The same with the older TLS 1.2, which hands out its tickets before.
    fn asked_older(web: bool) -> Self {
        let mut line = Self::new(web);
        assert!(line.says(true, &hello()));
        for length in [90, 3000, 300, 4] {
            assert!(line.they(HANDSHAKE, length));
        }
        line.we(&[(HANDSHAKE, 37), (CIPHER, 1), (HANDSHAKE, 40)]);
        for (kind, length) in [(HANDSHAKE, 220), (CIPHER, 1), (HANDSHAKE, 40)] {
            assert!(line.they(kind, length));
        }
        line.we(&[(DATA, 200)]);
        line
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
fn a_server_may_want_another_hello() {
    let mut line = Line::new(true);
    assert!(line.says(true, &hello()));
    assert!(line.they(HANDSHAKE, 88));
    assert!(line.they(CIPHER, 1));
    line.we(&[(CIPHER, 1)]);
    assert!(line.says(true, &hello()));
    for (kind, length) in [(HANDSHAKE, 155), (DATA, 36), (DATA, 4507), (DATA, 53)] {
        assert!(line.they(kind, length));
    }
    line.we(&[(DATA, 53), (DATA, 200)]);
    let said = [174, 57, 26, 16401].map(|length| line.they(DATA, length));
    assert_eq!(said, [false, false, false, true]);
}

#[test]
fn only_what_is_shorter_than_any_hello_shows_the_older_tls() {
    for (length, older) in [(99, true), (100, false)] {
        let mut line = Line::new(true);
        assert!(line.says(true, &hello()));
        assert!(line.they(HANDSHAKE, 122));
        line.we(&[(HANDSHAKE, length), (DATA, 53), (DATA, 200)]);
        assert_eq!(line.they(DATA, 298), older, "it would be a ticket");
    }
}

#[test]
fn a_question_may_be_asked_with_the_hello() {
    let mut line = Line::new(true);
    assert!(line.says(true, &hello()));
    line.we(&[(CIPHER, 1), (DATA, 300)]);
    for (kind, length) in [(HANDSHAKE, 128), (CIPHER, 1), (DATA, 40), (DATA, 53)] {
        assert!(line.they(kind, length));
    }
    line.we(&[(DATA, 21), (DATA, 53)]);
    let said = [477, 57, 1386].map(|length| line.they(DATA, length));
    assert_eq!(said, [false, false, true]);
}

#[test]
fn whoever_asked_nothing_yet_has_its_answer_with_the_tickets() {
    let mut line = Line::new(true);
    assert!(line.says(true, &hello()));
    assert!(line.they(HANDSHAKE, 122));
    assert!(line.they(DATA, 2010));
    line.we(&[(CIPHER, 1), (DATA, 53)]);
    assert!(
        line.they(DATA, 282),
        "that the line stands was all it asked"
    );
    line.we(&[(DATA, 200)]);
    let said = [282, 57, 899].map(|length| line.they(DATA, length));
    assert_eq!(said, [false, false, true], "the other ticket comes late");
}

#[test]
fn where_something_is_missing_whatever_is_said_counts() {
    // A piece of theirs is lost, and comes later.
    let mut line = Line::asked(true);
    let lost = line.at[1];
    line.at[1] = lost.wrapping_add(303);
    assert!(line.they(DATA, 298));
    assert!(line.they(DATA, 57));
    line.at[1] = lost;
    assert!(line.they(DATA, 298));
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
        assert_eq!(line.they(DATA, 57), !known);
    }
    // The same on the machine's side.
    let mut line = Line::asked(true);
    line.at[0] = line.at[0].wrapping_add(9);
    line.we(&[(DATA, 100)]);
    assert!(line.they(DATA, 57));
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
        line.we(&[(DATA, 53), (DATA, 200)]);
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
    assert!(sealed.counts(&piece, false, false, Instant::now()));
    assert!(matches!(sealed, Sealed::Open));
}

/// Which records are answers, worked out from all that were said after the machine's question.
fn book(web: bool, older: bool, records: &[usize]) -> Vec<bool> {
    let short = |length: usize| web && length < 80;
    let ticket = |length: usize| length >= 64 && length <= 1500 && !short(length);
    let tickets = match records {
        _ if older => 0,
        [one, other, ..] if ticket(*one) && ticket(*other) && one.abs_diff(*other) <= 16 => 2,
        [one, ..] if ticket(*one) => 1,
        _ => 0,
    };
    let first = (tickets..records.len()).find(|at| !short(records[*at]));
    (0..records.len())
        .map(|at| {
            first.is_some_and(|first| at == first || (at > first && !(web && records[at] < 44)))
        })
        .collect()
}

#[test]
fn whatever_is_said_the_answers_are_those_in_the_book() {
    const LENGTHS: [usize; 14] = [
        26, 43, 44, 63, 64, 79, 80, 174, 190, 191, 298, 1500, 1501, 16401,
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
                    sealed.counts(&piece, true, web, Instant::now())
                })
                .collect();
            assert_eq!(
                said,
                book(web, older, &records),
                "{web} {older} {records:?}"
            );
        }
    }
    assert!(count > 600_000);
}

/// Datagrams between a machine and the web.
struct Datagrams(Sealed, Instant);

impl Datagrams {
    fn new() -> Self {
        Self(Sealed::Open, Instant::now())
    }

    /// One of `length` bytes that begins with `first`, `at` so many milliseconds.
    fn says(&mut self, ours: bool, first: u8, length: usize, at: u64) -> bool {
        let piece = Piece {
            ours,
            bytes: &[first],
            length,
            from: 0,
            heard: 0,
        };
        let now = self.1 + Duration::from_millis(at);
        self.0.counts(&piece, false, true, now)
    }

    /// The handshake, up to the machine's last word of it.
    fn begun() -> Self {
        let mut line = Self::new();
        assert!(line.says(true, 0xc3, 1250, 0));
        assert!(!line.says(false, 0xc1, 43, 9), "it only confirms");
        assert!(line.says(false, 0xe2, 1232, 11));
        assert!(line.says(true, 0xe5, 80, 12));
        line
    }
}

#[test]
fn over_quic_what_is_short_only_confirms() {
    let mut line = Datagrams::begun();
    for (ours, length, counts) in [
        (true, 33, false),
        (true, 55, false),
        (true, 56, true),
        (false, 55, false),
        (false, 23, false),
    ] {
        assert_eq!(line.says(ours, 0x4f, length, 900), counts, "{length}");
    }
}

#[test]
fn over_quic_a_server_s_first_words_are_no_answer() {
    // As www.facebook.com said it, and then its answer.
    let mut line = Datagrams::begun();
    assert!(line.says(true, 0x41, 330, 13));
    assert!(!line.says(false, 0x55, 112, 20));
    assert!(
        !line.says(false, 0xe2, 1232, 21),
        "some of the handshake again"
    );
    assert!(!line.says(false, 0x55, 272, 47));
    assert!(!line.says(false, 0x55, 1232, 69));
    assert!(line.says(false, 0x55, 80, 70));
    assert!(line.says(false, 0x55, 1232, 300));
    assert!(!line.says(false, 0x55, 41, 300));
    // As much as that is no housekeeping any more, however soon it comes.
    let mut line = Datagrams::begun();
    assert!(line.says(true, 0x41, 330, 13));
    assert!(!line.says(false, 0x55, 55, 14), "and this is not even that");
    assert!(!line.says(false, 0x55, 1250, 14));
    assert!(!line.says(false, 0x55, 1250, 14));
    assert!(line.says(false, 0x55, 56, 14));
}

#[test]
fn over_quic_whoever_asked_nothing_yet_has_its_answer() {
    let mut line = Datagrams::begun();
    assert!(line.says(false, 0x55, 112, 20), "that the line stands");
    assert!(line.says(true, 0x41, 330, 30));
    assert!(!line.says(false, 0x55, 272, 31));
    assert!(line.says(true, 0x41, 330, 5000));
    assert!(line.says(false, 0x55, 272, 5001));
}

#[test]
fn over_quic_nothing_is_held_against_a_line_whose_beginning_nobody_heard() {
    let mut line = Datagrams::new();
    assert!(line.says(true, 0x41, 330, 0));
    assert!(line.says(false, 0x55, 1232, 5));
    assert!(!line.says(false, 0x55, 30, 6));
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
    assert!(sealed.counts(&piece, false, false, Instant::now()));
    assert!(
        sealed.counts(&piece, true, true, Instant::now()),
        "nor one on a connection"
    );
}

#[test]
fn the_numbers_are_those_that_were_chosen() {
    assert_eq!((HANDSHAKE, DATA, HEAD), (22, 23, 5), "TLS's own");
    assert_eq!((QUIC, LONG), (64, 128), "QUIC's own");
    assert_eq!((HELLO, TICKET, ALIKE), (100, 64..=1500, 16));
    assert_eq!((SHORT, SHORTER, CONFIRMS), (80, 44, 56));
    assert_eq!((HOUSEKEEPING, MOST), (Duration::from_millis(50), 2500));
}
