// SPDX-License-Identifier: GPL-3.0-or-later
//! The fuzzer (`docs/fuzzing.md`): random input to the parsers, and random
//! sessions to the scheduler under a clock of the test's own.

mod common;

use std::collections::{HashSet, VecDeque};
use std::num::NonZeroU32;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use airsteel_engine::engine::Happening;
use airsteel_engine::link::{Mark, Step};
use airsteel_engine::program::Program;
use airsteel_engine::protocol::{Request, read_line};
use airsteel_engine::sample::{SampleBank, decode_wav};
use airsteel_engine::score::{Score, Tempo, Tracks};
use airsteel_engine::sequencer::Take;
use airsteel_engine::voice::VOICES;
use common::{Rig, tmp, wav};

const PARSER_SEEDS: u64 = 4_000;
const SCHEDULER_SEEDS: u64 = 150;

/// `SplitMix64`: small, and the same on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

// ---- the parsers ----

const SCORES: [&str; 4] = [
    include_str!("../examples/drums.toml"),
    include_str!("../examples/bass.toml"),
    BASS_808,
    "tempo = 90\nsteps_per_bar = 4\nbeats_per_bar = 3\n[[track]]\n\
     instrument = \"sample\"\nfile = \"a.wav\"\npan = -1\nsteps = \"x..x\"\n",
];

const BASS_808: &str = "tempo = 130\nsteps_per_bar = 8\nswing = 60\n[[track]]\n\
     name = \"808\"\ninstrument = \"synth\"\nwave = \"sine\"\nmono = true\nglide = 0.1\n\
     pitch_drop = 24\npitch_time = 0.05\nswing = 55\ndrive = 9.5\nduck = \"kick\"\nduck_amount = 1\n\
     duck_release = 0.1\nnotes = \"33:3@110~ 36:2 .:2 40~\"\n\
     [[track]]\nname = \"kick\"\ninstrument = \"kick\"\nsteps = \"X.o*3xX*8...\"\n";

const REQUESTS: [&str; 13] = [
    r#"{"v":1,"type":"arm","input":"mic","channels":[1,2],"levels":true}"#,
    r#"{"v":1,"type":"record","bar":5,"bars":4,"count_in":"score","song":"teste"}"#,
    r#"{"v":1,"type":"inputs"}"#,
    r#"{"v":1,"type":"load","score":{"tempo":120,"steps_per_bar":4,"track":[{"instrument":"kick","steps":"x..."},{"instrument":"synth","wave":"sine","notes":"60+64:2@90 . 36","gain":0.5}]}}"#,
    r#"{"v":1,"type":"load","id":7,"score":{"tempo":90,"steps_per_bar":2}}"#,
    r#"{"v":1,"type":"play"}"#,
    r#"{"v":1,"type":"stop"}"#,
    r#"{"v":1,"type":"tempo","bpm":99.5}"#,
    r#"{"v":1,"type":"load","id":7,"mute":[0,63],"score":{"tempo":90,"steps_per_bar":2}}"#,
    r#"{"v":1,"type":"mute","id":7,"tracks":[1,2]}"#,
    r#"{"v":1,"type":"gain","track":3,"gain":1.5}"#,
    r#"{"v":1,"type":"load","score":{"tempo":20,"steps_per_bar":1}}"#,
    r#"{"v":1,"type":"load","id":8,"bar":17,"score":{"tempo":90,"steps_per_bar":2,"track":[{"instrument":"hat","steps":"x."}]}}"#,
];

/// What breaks parsers, and what scores and messages are made of.
const PIECES: [&str; 52] = [
    "0",
    "-1",
    "nan",
    "inf",
    "-inf",
    "1e999",
    "4294967296",
    "18446744073709551616",
    "0.0001",
    "400",
    "x",
    ".",
    ":",
    "+",
    "60+64",
    "36:4096",
    "X",
    "o",
    "*",
    "x*3",
    "*8",
    "*9",
    "@90",
    "@128",
    "~",
    "drive = 50\n",
    "duck = \"kick\"\n",
    "duck = \"808\"\n",
    "duck_release = 0\n",
    "mono = true\n",
    "glide = 0.5\n",
    "pitch_drop = 60\n",
    "swing = 66.6\n",
    "swing = 75\n",
    ":0",
    "\"",
    "\"\"\"",
    "\\u0000",
    "\\",
    "{",
    "}",
    "[",
    "]",
    "[[track]]\n",
    "[track]\n",
    "null",
    "true",
    "é",
    "\u{0}",
    "\n",
    "instrument = \"synth\"\n",
    "steps = \"x\"\n",
];

fn mutate(rng: &mut Rng, text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    for _ in 0..1 + rng.below(6) {
        let at = rng.below(bytes.len() + 1);
        let end = (at + rng.below(12)).min(bytes.len());
        match rng.below(7) {
            0 => {
                bytes.drain(at..end);
            }
            1 => bytes.truncate(at),
            2 if at < bytes.len() => bytes[at] = rng.next() as u8,
            3 => {
                let copy = bytes[at..end].to_vec();
                let to = rng.below(bytes.len() + 1);
                bytes.splice(to..to, copy);
            }
            4 => {
                // Deep nesting: a recursive parser without a limit dies here.
                let many = rng
                    .pick(&["[", "{\"a\":", "a.", "\"", "x"])
                    .repeat(1 << rng.below(14));
                bytes.splice(at..at, many.into_bytes());
            }
            _ => {
                bytes.splice(at..end, rng.pick(&PIECES).bytes());
            }
        }
    }
    bytes
}

/// Whatever the text: a valid score or an error message, and a valid one
/// makes a program that plays.
fn check_score(text: &str) {
    check_parsed(Score::from_toml(text));
}

fn check_parsed(score: Result<Score, String>) {
    match score {
        Err(message) => assert!(!message.trim().is_empty(), "an error with no message"),
        Ok(score) => {
            let mut rig = Rig::new(8_000);
            if let Ok(program) = Program::new(&score, &mut rig.bank) {
                rig.controller.load(program).unwrap();
                rig.controller.play().unwrap();
                rig.run(2_000, 256);
                assert!(rig.out.as_flattened().iter().all(|s| s.abs() <= 1.0));
            }
        }
    }
}

fn check_request(bytes: &[u8]) {
    let mut input = bytes;
    while let Some(line) = read_line(&mut input).unwrap() {
        match line.and_then(|line| Request::parse(&line)) {
            Ok(Request::Load { score, .. }) => check_parsed(Ok(score)),
            Ok(_) => {}
            Err(message) => assert!(!message.trim().is_empty(), "an error with no message"),
        }
    }
}

fn parser_case(seed: u64) {
    let mut rng = Rng(seed);
    match rng.below(5) {
        0 | 1 => {
            let score = rng.pick(&SCORES);
            let bytes = mutate(&mut rng, score);
            check_score(&String::from_utf8_lossy(&bytes));
        }
        2 | 3 => {
            let request = rng.pick(&REQUESTS);
            check_request(&mutate(&mut rng, request));
        }
        _ => {
            let mut file = std::fs::read(tmp().join("fuzz-small.wav")).unwrap();
            for _ in 0..1 + rng.below(4) {
                // Mostly in the header, where the sizes are.
                let at = rng.below(file.len().min(80));
                file[at] = rng.next() as u8;
            }
            file.truncate(rng.below(file.len() * 4).max(1));
            if let Err(message) = decode_wav(&file, 8_000) {
                assert!(!message.trim().is_empty(), "an error with no message");
            }
        }
    }
}

// ---- the scheduler ----

/// One line of a regression file.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    /// The score `made_up` makes from this seed.
    Load(u64),
    Play,
    Stop,
    /// In thousandths of a BPM.
    Tempo(u32),
    /// The place of the only track muted, of this score or of all.
    Mute(Option<u64>, usize),
    /// A track's, in thousandths.
    Gain(Option<u64>, usize, u32),
    /// A take from this bar, so many bars long, or 0 for no end. A click with
    /// so many beats counts in, or the score for 0.
    Record(u64, u32, u32),
    /// This many frames pass, in one callback.
    Run(usize),
}

impl Action {
    fn random(rng: &mut Rng) -> Self {
        match rng.below(20) {
            0..=2 => Self::Load(rng.next() % 100_000),
            3..=4 => Self::Play,
            5 => Self::Stop,
            6 => Self::Tempo(20_000 + rng.below(380_001) as u32),
            7 => {
                let of = [None, Some(rng.next() % 100_000)][rng.below(2)];
                match rng.below(2) {
                    0 => Self::Mute(of, rng.below(64)),
                    _ => Self::Gain(of, rng.below(6), rng.below(2_001) as u32),
                }
            }
            8 => Self::Record(
                rng.below(5) as u64,
                rng.below(4) as u32,
                rng.below(5) as u32,
            ),
            9 => Self::Run(1 + rng.below(40)),
            _ => Self::Run(1 + rng.below(4_000)),
        }
    }

    fn to_line(self) -> String {
        match self {
            Self::Load(seed) => format!("load {seed}"),
            Self::Play => "play".into(),
            Self::Stop => "stop".into(),
            Self::Tempo(milli) => format!("tempo {milli}"),
            Self::Mute(of, track) => format!("mute {track}{}", id_at_the_end(of)),
            Self::Gain(of, track, gain) => format!("gain {track} {gain}{}", id_at_the_end(of)),
            Self::Record(bar, bars, beats) => format!("record {bar} {bars} {beats}"),
            Self::Run(frames) => format!("run {frames}"),
        }
    }

    fn from_line(line: &str) -> Self {
        let mut words = line.split(' ');
        let verb = words.next().unwrap();
        let mut maybe = || words.next().map(|word| word.parse::<u64>().unwrap());
        let mut number = || maybe().unwrap();
        match verb {
            "load" => Self::Load(number()),
            "play" => Self::Play,
            "stop" => Self::Stop,
            "tempo" => Self::Tempo(number() as u32),
            "mute" => {
                let track = number() as usize;
                Self::Mute(maybe(), track)
            }
            "gain" => {
                let (track, gain) = (number() as usize, number() as u32);
                Self::Gain(maybe(), track, gain)
            }
            "record" => Self::Record(number(), number() as u32, number() as u32),
            "run" => Self::Run(number() as usize),
            _ => panic!("what is {line:?}?"),
        }
    }
}

/// Step, pitch, length, intensity, tied, hits.
type ExpectedNote = (u32, u8, u32, f32, bool, u32);

#[derive(Clone)]
struct ExpectedTrack {
    length: u32,
    /// In thousandths of a percent.
    swing: u32,
    notes: Vec<ExpectedNote>,
}

/// What the engine should be playing, kept apart from its own code.
#[derive(Clone)]
struct Expected {
    /// Half of the scores are loaded with one: those of an even seed.
    id: Option<u64>,
    /// And a third with a bar to go on from.
    from: Option<u64>,
    milli_bpm: u32,
    beats: u32,
    steps_per_bar: u32,
    tracks: Vec<ExpectedTrack>,
}

fn id_at_the_end(of: Option<u64>) -> String {
    of.map_or(String::new(), |of| format!(" {of}"))
}

fn id_of(seed: u64) -> Option<u64> {
    seed.is_multiple_of(2).then_some(seed)
}

fn from_of(seed: u64) -> Option<u64> {
    seed.is_multiple_of(3).then_some(seed % 200)
}

/// A random score, as its text and as what the text means.
fn made_up(seed: u64) -> (String, Expected) {
    let mut rng = Rng(seed);
    let steps_per_bar = 1 + rng.below(12) as u32;
    let beats = 1 + rng.below(6) as u32;
    let milli_bpm = 100_000 + rng.below(300_001) as u32;
    let percent = |milli: u32| format!("swing = {}.{:03}\n", milli / 1000, milli % 1000);
    let score_swing = 50_000 + rng.below(25_001) as u32;
    let mut text = format!(
        "tempo = {}.{:03}\nsteps_per_bar = {steps_per_bar}\nbeats_per_bar = {beats}\n{}",
        milli_bpm / 1000,
        milli_bpm % 1000,
        percent(score_swing)
    );
    let mut tracks = Vec::new();
    let count = rng.below(6);
    for index in 0..count {
        let length = steps_per_bar * (1 + rng.below(3) as u32);
        let mut notes = Vec::new();
        let mut words = String::new();
        let instrument = rng.pick(&["synth", "synth", "kick", "snare", "hat", "sample"]);
        let mut sound = format!("name = \"t{index}\"\n");
        if count > 1 && rng.below(2) == 0 {
            let other = (index + 1 + rng.below(count - 1)) % count;
            let (amount, release) = (rng.below(101), rng.below(100));
            sound += &format!(
                "duck = \"t{other}\"\nduck_amount = {}\nduck_release = 0.{release:02}\n",
                amount as f32 / 100.0
            );
        }
        let mono = instrument == "synth" && rng.below(2) == 0;
        let mut tied = false;
        let mut step = 0;
        while step < length {
            if instrument != "synth" {
                let (word, intensity) =
                    [("X", 1.0), ("x", 0.7), ("o", 0.35), (".", 0.0)][rng.below(4)];
                words += word;
                if intensity > 0.0 {
                    let mut hits = 1;
                    if rng.below(3) == 0 {
                        hits = 2 + rng.below(7) as u32;
                        words += &format!("*{hits}");
                    }
                    notes.push((step, 60, 1, intensity, false, hits));
                }
                step += 1;
                continue;
            }
            let lasts = 1 + rng.below((length - step) as usize) as u32;
            if !tied && rng.below(4) == 0 {
                words += &format!(".:{lasts} ");
            } else {
                let lowest = rng.below(100) as u8;
                let chord: Vec<u8> = (0..1 + if mono { 0 } else { rng.below(8) as u8 })
                    .map(|i| lowest + i * 3)
                    .collect();
                let velocity = 1 + rng.below(127);
                let intensity = velocity as f32 / 127.0;
                let sounds = chord.iter().map(|p| (step, *p, lasts, intensity, tied, 1));
                notes.extend(sounds);
                let chord: Vec<String> = chord.iter().map(u8::to_string).collect();
                // Into the next word, or around into the first.
                let starts_at_once = notes[0].0 == 0;
                tied = mono && (step + lasts < length || starts_at_once) && rng.below(3) == 0;
                let tie = if tied { "~" } else { "" };
                words += &format!("{}:{lasts}@{velocity}{tie} ", chord.join("+"));
            }
            step += lasts;
        }
        if rng.below(3) == 0 {
            sound += &format!("drive = {}\n", rng.below(51));
        }
        if tied {
            notes[0].4 = true;
        }
        text += &format!("[[track]]\ninstrument = \"{instrument}\"\n{sound}");
        if mono {
            text += &format!("mono = true\nglide = 0.{:02}\n", rng.below(100));
        }
        if instrument == "synth" && rng.below(2) == 0 {
            let time = rng.below(100);
            text += &format!("pitch_drop = {}\npitch_time = 0.{time:02}\n", rng.below(61));
        }
        text += &match instrument {
            "synth" => format!("release = {}\nnotes = \"{words}\"\n", rng.below(3)),
            "sample" => format!("file = \"fuzz-small.wav\"\nsteps = \"{words}\"\n"),
            _ => format!("steps = \"{words}\"\n"),
        };
        let swing = match rng.below(3) {
            0 => 50_000 + rng.below(25_001) as u32,
            _ => score_swing,
        };
        if swing != score_swing {
            text += &percent(swing);
        }
        tracks.push(ExpectedTrack {
            length,
            swing,
            notes,
        });
    }
    let expected = Expected {
        id: id_of(seed),
        from: from_of(seed),
        milli_bpm,
        beats,
        steps_per_bar,
        tracks,
    };
    (text, expected)
}

struct Due {
    track: usize,
    /// In frames, not rounded.
    exact: f64,
    /// At a tempo that has just gone up, the next step may start in the
    /// middle of a roll and ends it. On the same frame, either may be first.
    maybe: bool,
    note: ExpectedNote,
}

/// A second scheduler, as simple as can be, to hold the engine's log to.
struct Model {
    rate: u32,
    playing: bool,
    /// The exact time of the next step, in frames.
    next: f64,
    bar: u64,
    step: u32,
    current: Option<Expected>,
    pending: Option<Expected>,
    /// The hits still to come of the steps that have started.
    due: VecDeque<Due>,
    take: Option<ExpectedTake>,
    /// Every one so far that wasn't compared yet.
    marks: Vec<Mark>,
    /// The frame it stopped on last.
    stopped: u64,
    frame: u64,
}

struct ExpectedTake {
    bar: u64,
    bars: u32,
    click: bool,
    /// Bars that have started since the record: the first counts in.
    started: u32,
}

/// What the click that counts in is, written here again.
fn click(beats: u32, milli_bpm: u32) -> Expected {
    let note = |step, pitch| (step, pitch, 1, 100.0 / 127.0, false, 1);
    let track = |notes| ExpectedTrack {
        length: beats,
        swing: 50_000,
        notes,
    };
    let mut tracks = vec![track(vec![note(0, 91)])];
    if beats > 1 {
        tracks.push(track((1..beats).map(|step| note(step, 84)).collect()));
    }
    Expected {
        id: None,
        from: None,
        milli_bpm,
        beats,
        steps_per_bar: beats,
        tracks,
    }
}

impl Model {
    fn apply(&mut self, action: Action) {
        match action {
            Action::Load(seed) => {
                let (_, score) = made_up(seed);
                if self.playing {
                    self.pending = Some(score);
                } else {
                    self.current = Some(score);
                }
            }
            Action::Play => {
                if !self.playing && self.current.is_some() {
                    self.playing = true;
                    self.next = self.frame as f64;
                    (self.bar, self.step) = (0, 0);
                }
            }
            Action::Record(bar, bars, beats) => {
                self.apply(Action::Stop);
                let Some(score) = &self.current else {
                    return;
                };
                if beats > 0 {
                    let click = click(beats, score.milli_bpm);
                    self.pending = self.current.replace(click);
                }
                self.apply(Action::Play);
                self.bar = bar.saturating_sub(1);
                self.take = Some(ExpectedTake {
                    bar,
                    bars,
                    click: beats > 0,
                    started: 0,
                });
            }
            Action::Stop => {
                if self.take.take().is_some() {
                    self.marks.push(Mark::Ends(self.frame));
                }
                if self.playing {
                    self.stopped = self.frame;
                }
                self.playing = false;
                self.due.clear();
                if let Some(score) = self.pending.take() {
                    self.current = Some(score);
                }
            }
            Action::Tempo(milli) => {
                for score in [&mut self.current, &mut self.pending].into_iter().flatten() {
                    score.milli_bpm = milli;
                }
            }
            // What is heard changes, and never what plays, nor when.
            Action::Mute(..) | Action::Gain(..) | Action::Run(_) => {}
        }
    }

    /// Holds a callback's log to what had to happen in it.
    fn check(&mut self, frames: usize, log: &[Happening]) {
        let end = self.frame + frames as u64;
        // The engine rounds down; the rest is this sum's own error.
        let on_time = |exact: f64, frame: u64| (-0.001..1.001).contains(&(exact - frame as f64));
        for happening in log {
            let (Happening::Step { frame, .. }
            | Happening::Note { frame, .. }
            | Happening::TakeStarts { frame }
            | Happening::TakeEnds { frame }) = *happening;
            assert!(self.playing, "{happening:?} while stopped");
            assert!(
                (self.frame..end).contains(&frame),
                "{happening:?}, outside its callback"
            );
            let (id, bar, step, swapped, is_click) = match *happening {
                Happening::TakeStarts { frame } => {
                    assert!(on_time(self.next, frame) && self.step == 0);
                    let started = self.take.as_ref().map(|take| take.started);
                    assert_eq!(started, Some(1), "a take after one bar, and once");
                    self.marks.push(Mark::Starts(frame));
                    continue;
                }
                Happening::TakeEnds { frame } => {
                    assert!(on_time(self.next, frame) && self.step == 0);
                    let take = self.take.take().expect("no take to end");
                    assert!(take.bars > 0 && take.started == 1 + take.bars);
                    self.marks.push(Mark::Ends(frame));
                    self.apply(Action::Stop);
                    self.stopped = frame;
                    continue;
                }
                Happening::Note { track, note, .. } => {
                    // Tracks that swing apart take turns; within a track
                    // the notes keep their order.
                    let started = (
                        note.step,
                        note.pitch,
                        note.length,
                        note.intensity,
                        note.tied,
                        note.hits,
                    );
                    let (exact, expected) = loop {
                        let at = self.due.iter().position(|due| due.track == track);
                        let due = at
                            .and_then(|at| self.due.remove(at))
                            .unwrap_or_else(|| panic!("a note too many: {happening:?}"));
                        let this = on_time(due.exact, frame) && due.note == started;
                        if this || !due.maybe {
                            break (due.exact, due.note);
                        }
                    };
                    assert!(on_time(exact, frame), "{happening:?}, not at {exact}");
                    assert_eq!(started, expected, "the wrong note on track {track}");
                    continue;
                }
                Happening::Step {
                    id,
                    bar,
                    step,
                    swapped,
                    click,
                    ..
                } => (id, bar, step, swapped, click),
            };
            // A roll in a long step goes on after the next one starts.
            for due in &self.due {
                assert!(
                    due.maybe || due.exact + 0.001 >= frame as f64,
                    "{:?} of track {}, at {}, never came",
                    due.note,
                    due.track,
                    due.exact
                );
            }
            assert!(
                on_time(self.next, frame),
                "step {step} of bar {bar} at {frame}, not {}",
                self.next
            );
            assert_eq!(
                swapped,
                step == 0 && self.pending.is_some(),
                "a swap must be at the first bar after its load, and only there"
            );
            if swapped {
                self.current = self.pending.take();
                let from = self.current.as_ref().and_then(|score| score.from);
                self.bar = from.unwrap_or(self.bar);
            }
            if let Some(take) = self.take.as_mut().filter(|_| self.step == 0) {
                take.started += 1;
                assert!(
                    take.bars == 0 || take.started <= 1 + take.bars,
                    "a take that goes on"
                );
                if take.started == 2 {
                    self.bar = take.bar;
                    let started = Mark::Starts(frame);
                    assert_eq!(self.marks.last(), Some(&started), "a start untold");
                }
            }
            let take = self.take.as_ref();
            let counts_in = take.is_some_and(|take| take.click && take.started == 1);
            assert_eq!(is_click, counts_in, "a click only counts in");
            assert_eq!((bar, step), (self.bar, self.step), "a step lost or doubled");
            let score = self.current.as_ref().expect("playing needs a score");
            assert_eq!(id, score.id, "the step of another score");
            let length = 60_000.0 * f64::from(score.beats) * f64::from(self.rate)
                / (f64::from(score.milli_bpm) * f64::from(score.steps_per_bar));

            let position = bar * u64::from(score.steps_per_bar) + u64::from(step);
            for (track, expected) in score.tracks.iter().enumerate() {
                let here = (position % u64::from(expected.length)) as u32;
                let late = length * (f64::from(expected.swing) / 50_000.0 - 1.0);
                let (mut start, mut end) = (self.next, self.next + length);
                if step % 2 == 1 {
                    start += late;
                } else if step + 1 < score.steps_per_bar {
                    end += late;
                }
                self.due
                    .retain(|d| d.track != track || d.exact < start + 1.0);
                for due in self.due.iter_mut().filter(|d| d.track == track) {
                    due.maybe |= due.exact > start - 1.0;
                }
                for note in expected.notes.iter().filter(|n| n.0 == here) {
                    self.due.extend((0..note.5).map(|hit| Due {
                        track,
                        exact: start + (end - start) * f64::from(hit) / f64::from(note.5),
                        maybe: false,
                        note: *note,
                    }));
                }
            }

            self.next += length;
            self.step += 1;
            if self.step == score.steps_per_bar {
                self.step = 0;
                self.bar += 1;
            }
        }
        for due in &self.due {
            assert!(
                due.maybe || due.exact + 0.001 >= end as f64,
                "{:?} of track {}, at {}, never came",
                due.note,
                due.track,
                due.exact
            );
        }
        assert!(
            !self.playing || self.next + 0.001 >= end as f64,
            "the step at {} never came",
            self.next
        );
        self.frame = end;
    }
}

fn session(rate: u32, actions: &[Action]) {
    let mut rig = Rig::new(rate);
    let mut model = Model {
        rate,
        playing: false,
        next: 0.0,
        bar: 0,
        step: 0,
        current: None,
        pending: None,
        due: VecDeque::new(),
        take: None,
        marks: Vec::new(),
        stopped: 0,
        frame: 0,
    };
    let (mut loaded, mut freed, mut waiting) = (0, 0, 0);
    for action in actions {
        let sent = match *action {
            Action::Load(seed) => {
                let score = Score::from_toml(&made_up(seed).0).unwrap();
                let mut program = Program::new(&score, &mut rig.bank).unwrap();
                program.id = id_of(seed);
                program.from = from_of(seed);
                rig.controller.load(program)
            }
            Action::Play => rig.controller.play(),
            Action::Stop => rig.controller.stop(),
            Action::Record(bar, bars, beats) => rig.controller.record(Take {
                bar,
                bars: NonZeroU32::new(bars),
                click: (beats > 0).then(|| Box::new(Program::click(beats))),
            }),
            Action::Tempo(milli) => rig
                .controller
                .tempo(Tempo::from_bpm(f64::from(milli) / 1000.0).unwrap()),
            Action::Mute(of, track) => rig.controller.mute(of, Tracks::new(&[track]).unwrap()),
            Action::Gain(of, track, gain) => rig.controller.gain(of, track, gain as f32 / 1000.0),
            Action::Run(frames) => {
                let mut out = vec![0f32; frames * 2];
                let mut log = Vec::new();
                rig.callback.fill_watched(&mut out, 2, |h| log.push(h));
                model.check(frames, &log);
                waiting = 0;

                assert!(
                    out.iter().all(|s| s.abs() <= 1.0),
                    "a sample out of range, or not a number"
                );
                let voices = rig.callback.sounding_voices();
                assert!(voices <= VOICES, "{voices} voices");
                assert!(
                    model.playing
                        || voices == 0
                        || model.frame - model.stopped <= u64::from(rate) / 90,
                    "voices left sounding after a stop"
                );

                let steps: Vec<Step> = std::iter::from_fn(|| rig.controller.next_step()).collect();
                let logged: Vec<Step> = log
                    .iter()
                    .filter_map(|h| match h {
                        // The click isn't of a score, and goes untold.
                        Happening::Step { click: true, .. } => None,
                        Happening::Step { id, bar, step, .. } => Some(Step {
                            id: *id,
                            bar: *bar,
                            step: *step,
                        }),
                        _ => None,
                    })
                    .collect();
                assert_eq!(steps, logged, "the steps reported");
                let marks: Vec<Mark> = std::iter::from_fn(|| rig.controller.next_mark()).collect();
                assert_eq!(
                    marks,
                    std::mem::take(&mut model.marks),
                    "the marks of takes"
                );

                freed += rig.controller.free_retired();
                rig.bank.free_unused();
                let held = usize::from(model.current.is_some());
                let held = held + usize::from(model.pending.is_some());
                assert_eq!(loaded, freed + held, "a program lost or freed early");
                continue;
            }
        };
        // A full queue refuses the command, and says so; nothing else does.
        waiting += 1;
        assert_eq!(sent.is_ok(), waiting <= 64);
        if sent.is_ok() {
            let brings_one = matches!(action, Action::Load(_) | Action::Record(_, _, 1..));
            loaded += usize::from(brings_one);
            model.apply(*action);
        }
    }
}

fn random_actions(seed: u64) -> (u32, Vec<Action>) {
    let mut rng = Rng(seed);
    let rate = [8_000, 11_025, 22_050][rng.below(3)];
    let mut actions = vec![Action::Load(rng.next() % 100_000), Action::Play];
    for _ in 0..rng.below(120) {
        if rng.below(60) == 0 {
            // A burst, more than the queue holds.
            for _ in 0..70 {
                actions.push(Action::random(&mut rng));
                if let Some(Action::Run(_)) = actions.last() {
                    actions.pop();
                }
            }
        }
        actions.push(Action::random(&mut rng));
    }
    (rate, actions)
}

fn survives(case: impl FnOnce()) -> bool {
    catch_unwind(AssertUnwindSafe(case)).is_ok()
}

/// Drops actions as long as it still breaks.
fn shrink(rate: u32, mut actions: Vec<Action>) -> Vec<Action> {
    let mut size = actions.len() / 2;
    while size > 0 {
        let mut at = 0;
        while at < actions.len() {
            let mut fewer = actions.clone();
            fewer.drain(at..(at + size).min(actions.len()));
            if survives(|| session(rate, &fewer)) {
                at += size;
            } else {
                actions = fewer;
            }
        }
        size /= 2;
    }
    actions
}

fn scheduler_case(seed: u64) {
    let (rate, actions) = random_actions(seed);
    if survives(|| session(rate, &actions)) {
        return;
    }
    let actions = shrink(rate, actions);
    let lines: Vec<String> = actions.iter().map(|a| a.to_line()).collect();
    let file = regressions("scheduler").join(format!("seed-{seed}.txt"));
    std::fs::write(&file, format!("{rate}\n{}\n", lines.join("\n"))).unwrap();
    panic!("seed {seed} breaks the scheduler: see {}", file.display());
}

// ---- running them ----

fn regressions(kind: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/regressions")
        .join(kind)
}

fn prepare() {
    // One writes it for all: tests run at the same time.
    static FILE: std::sync::Once = std::sync::Once::new();
    FILE.call_once(|| {
        let samples: Vec<f32> = (0..200).map(|i| 1.0 - i as f32 / 200.0).collect();
        wav("fuzz-small.wav", 8_000, &samples);
    });
}

#[test]
fn a_short_run_breaks_no_parser() {
    prepare();
    for seed in 0..PARSER_SEEDS {
        assert!(survives(|| parser_case(seed)), "parser seed {seed}");
    }
}

#[test]
fn a_short_run_breaks_no_schedule() {
    prepare();
    for seed in 0..SCHEDULER_SEEDS {
        scheduler_case(seed);
    }
}

#[test]
fn every_regression_stays_fixed() {
    prepare();
    let files = |kind| {
        let folder = std::fs::read_dir(regressions(kind)).unwrap();
        folder
            .map(|f| f.unwrap().path())
            .filter(|p| p.file_name().unwrap() != "README")
    };
    for file in files("scheduler") {
        let text = std::fs::read_to_string(&file).unwrap();
        let (rate, actions) = text.split_once('\n').unwrap();
        let actions: Vec<Action> = actions.lines().map(Action::from_line).collect();
        println!("{}", file.display());
        session(rate.parse().unwrap(), &actions);
    }
    for file in files("score") {
        println!("{}", file.display());
        check_score(&String::from_utf8_lossy(&std::fs::read(&file).unwrap()));
    }
    for file in files("request") {
        println!("{}", file.display());
        check_request(&std::fs::read(&file).unwrap());
    }
}

/// The checks can fail: a model told something else than the engine was
/// must notice.
#[test]
fn the_model_notices_a_difference() {
    prepare();
    let play = |change: &dyn Fn(&mut Model)| {
        let (text, _) = made_up(7);
        let mut rig = Rig::new(8_000);
        rig.load(&text);
        rig.controller.play().unwrap();
        let mut model = Model {
            rate: 8_000,
            playing: false,
            next: 0.0,
            bar: 0,
            step: 0,
            current: None,
            pending: None,
            due: VecDeque::new(),
            take: None,
            marks: Vec::new(),
            stopped: 0,
            frame: 0,
        };
        model.apply(Action::Load(7));
        model.apply(Action::Play);
        change(&mut model);
        rig.run(20_000, 20_000);
        survives(|| model.check(20_000, &rig.log))
    };
    assert!(!made_up(7).1.tracks.is_empty());
    assert!(play(&|_| {}));
    assert!(!play(&|m| m.apply(Action::Tempo(99_000))));
    assert!(!play(&|m| m.apply(Action::Load(8))));
    assert!(!play(&|m| m.current.as_mut().unwrap().id = Some(8)));
    assert!(!play(&|m| m.playing = false));
    assert!(!play(&|m| m.next += 2.0));
    assert!(!play(&|m| m.step += 1));
    assert!(!play(&|m| {
        for track in &mut m.current.as_mut().unwrap().tracks {
            track.swing = 100_000 - track.swing;
        }
    }));
    assert!(!play(&|m| {
        for track in &mut m.current.as_mut().unwrap().tracks {
            for note in &mut track.notes {
                note.5 += 1;
            }
        }
    }));
    assert!(!play(&|m| {
        m.current.as_mut().unwrap().tracks.pop();
    }));
}

/// `AIRSTEEL_FUZZ_SECONDS=600 cargo test --profile fuzz --test fuzz long --
/// --ignored --nocapture`
#[test]
#[ignore = "runs for as long as AIRSTEEL_FUZZ_SECONDS says"]
fn a_long_run() {
    prepare();
    let number = |name: &str| std::env::var(name).ok().map(|v| v.parse::<u64>().unwrap());
    let seconds = number("AIRSTEEL_FUZZ_SECONDS").unwrap_or(60);
    let first = number("AIRSTEEL_FUZZ_SEED").unwrap_or_else(|| {
        let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
        now.as_millis() as u64
    });
    let start = Instant::now();
    let mut broken = HashSet::new();
    let mut seed = first;
    while start.elapsed() < Duration::from_secs(seconds) {
        for (what, case) in [
            ("parser", parser_case as fn(u64)),
            ("scheduler", scheduler_case),
        ] {
            if !survives(|| case(seed)) {
                broken.insert((what, seed));
            }
        }
        seed += 1;
    }
    println!("{} seeds from {first}, broken: {broken:?}", seed - first);
    assert!(broken.is_empty());
}

/// The bank gives the same data for the same file, and reads it again
/// when it changes.
#[test]
fn a_sample_that_changes_is_read_again() {
    let name = wav("bank.wav", 8_000, &[0.5; 10]);
    let mut bank = SampleBank::new(8_000, tmp());
    let first = bank.load(&name).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &bank.load(&name).unwrap()));
    wav("bank.wav", 8_000, &[0.25; 20]);
    let second = bank.load(&name).unwrap();
    assert_eq!((first.frames.len(), second.frames.len()), (10, 20));
}
