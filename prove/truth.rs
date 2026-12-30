// Plays recorded packets through the rule itself, and compares when it waits with what was really asked and answered.
// truth.py puts the rule in front of this, without its tests, and builds both as one program.

/// A conversation: what kind it is, with whom, and the machine's port.
type Key = (u8, [u8; 4], u16);

/// A question: when it was asked, when its answer began, and when the last of that came, in milliseconds.
struct Question {
    asked: f64,
    first: Option<f64>,
    last: f64,
}

struct Packet {
    at: f64,
    said: Said,
    carried: Vec<u8>,
}

/// How long the rule is expected to go on after a part of an answer: two seconds, and what the way there and back adds.
const AFTER: f64 = 2100.;
const LONGEST: f64 = 8000.;

/// Each conversation's packets. In the file each one has its time, whether the machine sent it, its length, and itself.
fn packets(bytes: &[u8]) -> HashMap<Key, Vec<Packet>> {
    let mut all: HashMap<Key, Vec<Packet>> = HashMap::new();
    let mut rest = bytes;
    while rest.len() > 13 {
        let (head, more) = rest.split_at(13);
        let at = f64::from_le_bytes(head[..8].try_into().unwrap());
        let length = u32::from_le_bytes(head[9..].try_into().unwrap()) as usize;
        let (frame, more) = more.split_at(length);
        rest = more;
        if let Some(said) = Said::read(frame, length, head[8] == 1) {
            let key = (said.with.protocol, said.with.far[..4].try_into().unwrap(), said.with.port);
            let carried = said.carried(frame).to_vec();
            all.entry(key).or_default().push(Packet { at, said, carried });
        }
    }
    all.values_mut().for_each(|one| one.sort_by(|a, b| a.at.total_cmp(&b.at)));
    all
}

/// What was really asked: a line for each conversation that could be opened, and one for each question.
fn questions(text: &str) -> HashMap<Key, Vec<Question>> {
    let mut known: HashMap<Key, Vec<Question>> = HashMap::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let far: Vec<u8> = words[1].split('.').map(|part| part.parse().unwrap()).collect();
        let protocol = if words[0] == "tcp" { TCP } else { UDP };
        let asked = known.entry((protocol, far.try_into().unwrap(), words[2].parse().unwrap())).or_default();
        let times: Vec<f64> = words[3..].iter().map(|word| word.parse().unwrap()).collect();
        if let Some(when) = times.first() {
            asked.push(Question { asked: *when, first: times.get(1).copied(), last: times.last().copied().unwrap() });
        }
    }
    known
}

/// Whether nothing else is being answered while a question is open: an answer to one question ends the wait for all others
/// on its line, since nobody outside can see to which one it belongs.
fn alone(questions: &[Question], n: usize) -> bool {
    let first = questions[n].first.unwrap();
    questions.iter().enumerate().all(|(m, other)| {
        m == n || other.first.is_none_or(|began| began >= first || other.last < questions[n].asked - AFTER)
    })
}

/// The last things that were said, with how long before or after the question that was, and how many bytes they were. Over
/// QUIC an L stands behind those that belong to the handshake.
fn before(packets: &[Packet], asked: f64) -> String {
    let said = packets.iter().filter(|packet| packet.said.words || packet.said.flags & (SYN | FIN | RST) != 0);
    let words: Vec<String> = said
        .map(|packet| {
            let who = if packet.said.ours { "we" } else { "they" };
            let long = packet.said.with.protocol == UDP && packet.carried.first().is_some_and(|byte| byte & 0x80 != 0);
            let more = if packet.said.more { "+" } else { "" };
            format!("{:+.0} {who} {}{}{more}", packet.at - asked, packet.said.carries, if long { "L" } else { "" })
        })
        .collect();
    words[words.len().saturating_sub(24)..].join(", ")
}

fn main() {
    let folder = std::env::args().nth(1).unwrap();
    let told = questions(&std::fs::read_to_string(format!("{folder}/questions.txt")).unwrap());
    let heard = packets(&std::fs::read(format!("{folder}/packets.bin")).unwrap());
    let start = heard.values().map(|one| one[0].at).fold(f64::MAX, f64::min);
    let zero = Instant::now() + Duration::from_secs(1000);
    let when = |ms: f64| zero + Duration::from_secs_f64((ms - start) / 1e3);
    let mut said = Vec::new();
    // Of TLS and of QUIC: conversations, questions with an answer within eight seconds, those let go before it came, those
    // that were alone, and those of them that would have been waited for in full.
    let mut counts = [[0u32; 5]; 2];
    let (mut held, mut nothing) = ([0.; 2], [0.; 2]);
    for (key, packets) in &heard {
        let Some(questions) = told.get(key) else { continue };
        let kind = usize::from(key.0 == UDP);
        let name = format!("{} {}.{}.{}.{} from port {}", ["tls", "quic"][kind], key.1[0], key.1[1], key.1[2], key.1[3], key.2);
        counts[kind][0] += 1;
        let answered = |one: &&Question| one.first.is_some_and(|first| first < one.asked + LONGEST);
        counts[kind][1] += questions.iter().filter(answered).count() as u32;
        let mut talks = Talks::default();
        let mut gone = vec![false; questions.len()];
        let mut looked = vec![false; questions.len()];
        let (mut next, mut at) = (0, packets[0].at);
        let end = packets.last().unwrap().at + LONGEST + 1000.;
        while at < end {
            while next < packets.len() && packets[next].at <= at {
                let packet = &packets[next];
                for (n, one) in questions.iter().enumerate() {
                    // Right before its answer: would the rule go on waiting if there were none for almost eight seconds?
                    let comes = !packet.said.ours && one.first.is_some_and(|first| packet.at >= first - 5.);
                    if looked[n] || !comes || packet.at < one.asked {
                        continue;
                    }
                    looked[n] = true;
                    if answered(&one) && alone(questions, n) {
                        let full = talks.waits(when(one.asked + LONGEST - 100.), PATIENCE, false);
                        counts[kind][3] += 1;
                        counts[kind][4] += u32::from(full);
                        if !full {
                            said.push(format!("not in full: {name}, answered after {:.0} ms: {}", one.first.unwrap() - one.asked, before(&packets[..next], one.asked)));
                        }
                    }
                }
                talks.hear(packet.said, &packet.carried, when(packet.at));
                next += 1;
            }
            let waits = talks.waits(when(at), PATIENCE, false);
            let mut needed = false;
            for (n, one) in questions.iter().enumerate() {
                let first = one.first.unwrap_or(f64::MAX);
                let open = at > one.asked + 0.5 && at < first.min(one.asked + LONGEST);
                needed |= open || (at >= first && at < one.last + AFTER);
                if open && first < one.asked + LONGEST && !waits && !gone[n] {
                    gone[n] = true;
                    counts[kind][2] += 1;
                    said.push(format!("let go: {name}, answered after {:.0} ms, let go after {:.0} ms: {}", first - one.asked, at - one.asked, before(&packets[..next], one.asked)));
                }
            }
            let step = packets.get(next).map_or(10., |packet| (packet.at - at).clamp(0.01, 10.));
            if waits {
                held[kind] += step;
                nothing[kind] += if needed { 0. } else { step };
            }
            at += step;
        }
    }
    for line in &said {
        eprintln!("{line}");
    }
    for kind in 0..2 {
        let [conversations, questions, gone, alone, full] = counts[kind];
        println!("{} {conversations} {questions} {gone} {alone} {full} {:.0} {:.0}", ["tls", "quic"][kind], held[kind] / 1e3, nothing[kind] / 1e3);
    }
}
