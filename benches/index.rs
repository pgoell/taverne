//! How fast the index answers on a generated data folder of 1000 cards and
//! 1500 chats. Run with `cargo bench --bench index`.

use std::fmt::Write as _;
use std::fs;
use std::time::{Duration, Instant};

use taverne::format::card::Card;
use taverne::store::characters::Characters;
use taverne::store::data_dir::{DataDir, Kind};
use taverne::store::index::Index;

const CARDS: usize = 1000;
const CHATS: usize = 1500;
const MESSAGES: usize = 60;
const RUNS: usize = 30;

/// How many words the generated text draws from. Word `r` of them comes up
/// in proportion to `1 / r`, which is Zipf's law for natural text, so the
/// most common word turns up in most messages, as "the" does.
const VOCABULARY: usize = 5000;

/// A fixed sequence of numbers, so every run builds the same folder, and the
/// words it draws.
struct Draw {
    state: u64,
    words: Vec<String>,
    weights: Vec<f64>,
}

impl Draw {
    fn new() -> Self {
        let mut total = 0.0;
        let weights = (1..=VOCABULARY)
            .map(|rank| {
                total += 1.0 / f64::from(u32::try_from(rank).unwrap_or(u32::MAX));
                total
            })
            .collect();
        Self {
            state: 17,
            words: (0..VOCABULARY).map(word).collect(),
            weights,
        }
    }

    fn next(&mut self, below: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.state >> 33).unwrap_or_default() % below
    }

    fn word(&mut self) -> &str {
        let total = self.weights[VOCABULARY - 1];
        let at =
            f64::from(u32::try_from(self.next(1 << 24)).unwrap_or_default()) / f64::from(1 << 24);
        let rank = self.weights.partition_point(|&weight| weight < at * total);
        &self.words[rank.min(VOCABULARY - 1)]
    }

    fn sentence(&mut self) -> String {
        let length = 8 + self.next(24);
        (0..length)
            .map(|_| self.word().to_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The word of rank `rank`, counted from 0: syllables spelled from its digits,
/// so that no two ranks share a word.
fn word(rank: usize) -> String {
    const SYLLABLES: [&str; 16] = [
        "ka", "lo", "mi", "ne", "ru", "sa", "to", "vi", "be", "da", "fe", "go", "hu", "ji", "po",
        "ze",
    ];
    let mut left = rank;
    let mut spelled = String::new();
    loop {
        spelled.push_str(SYLLABLES[left % 16]);
        left /= 16;
        if left == 0 {
            return spelled;
        }
    }
}

fn main() {
    let root = std::env::temp_dir().join(format!("taverne-bench-{}", std::process::id()));
    drop(fs::remove_dir_all(&root));
    fs::create_dir_all(&root).expect("a bench folder");
    let data = DataDir::open(&root).expect("the data folder");
    fill(&data);

    let started = Instant::now();
    let index = Index::open(data.clone()).expect("the index");
    println!("build from nothing: {:?}", started.elapsed());

    let started = Instant::now();
    drop(index);
    let index = Index::open(data).expect("the index");
    println!("open when warm: {:?}", started.elapsed());

    report("character list", || {
        assert_eq!(index.characters().expect("the list").len(), CARDS);
    });
    report("chats of one card", || {
        index.chats("Character 7").expect("the chats");
    });
    for (label, rank) in [
        ("search, the most common word", 0),
        ("search, the 10th word", 9),
        ("search, the 100th word", 99),
        ("search, the 1000th word", 999),
    ] {
        report(label, || {
            index.search(&word(rank), 50).expect("a search");
        });
    }
    let pair = format!("{} {}", word(9), word(99));
    report("search, the 10th and 100th words", || {
        index.search(&pair, 50).expect("a search");
    });
    report("search, no match", || {
        index.search("absent", 50).expect("a search");
    });
    drop(fs::remove_dir_all(&root));
}

fn fill(data: &DataDir) {
    let characters = Characters::new(data.clone());
    let mut draw = Draw::new();
    for turn in 0..CARDS {
        let card = Card {
            name: format!("Character {turn}"),
            description: draw.sentence(),
            tags: vec![draw.word().to_owned()],
            ..Card::default()
        };
        characters.create(&card, None).expect("a card");
    }
    for turn in 0..CHATS {
        let card = format!("Character {}", turn % CARDS);
        let mut text =
            format!(r#"{{"user_name":"User","character_name":"{card}","chat_metadata":{{}}}}"#);
        for message in 0..MESSAGES {
            let user = message % 2 == 1;
            let name = if user { "User" } else { card.as_str() };
            let mes = draw.sentence();
            write!(
                text,
                "\n{{\"name\":\"{name}\",\"is_user\":{user},\"send_date\":1767603900000,\"mes\":\"{mes}\"}}"
            )
            .expect("written");
        }
        let path = data
            .file(Kind::Chats, &[&card, &format!("chat {turn}.jsonl")])
            .expect("a chat path");
        fs::write(path, text).expect("a chat");
    }
}

fn report(label: &str, mut run: impl FnMut()) {
    let mut took: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            run();
            started.elapsed()
        })
        .collect();
    took.sort();
    println!(
        "{label}: median {:?}, slowest {:?} over {RUNS} runs",
        took[RUNS / 2],
        took[RUNS - 1]
    );
}
