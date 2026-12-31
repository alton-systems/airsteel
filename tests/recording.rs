// SPDX-License-Identifier: GPL-3.0-or-later
//! Takes are in time: a room made of numbers plays what the engine renders to
//! a microphone, late by as much as a real one is, and what was on the beat
//! has to be on the beat in the file.

mod common;

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use airsteel_engine::input::{Input, Inputs, Open};
use airsteel_engine::latency;
use airsteel_engine::link::{Callback, link};
use airsteel_engine::program::Program;
use airsteel_engine::protocol::Reply;
use airsteel_engine::recorder::{Channels, Ears, Place, Recorder, Taken, Told, ears, new_file};
use airsteel_engine::sequencer::Take;
use airsteel_engine::serve::Session;
use airsteel_engine::timeline::Stamp;
use common::{Rig, frame_of, tmp, wav};

/// Where sound goes round, with no real clock: time is what was rendered.
struct Room {
    rate: u32,
    /// Frames from the engine to the microphone, all in all.
    around: usize,
    /// What of it the system doesn't tell, in nanoseconds.
    untold: i64,
    /// Frames a callback, out and in.
    blocks: (usize, usize),
    /// All that was rendered, as mono.
    played: Vec<f32>,
    /// Frames the microphone has given.
    given: usize,
    /// Of those that never reach us.
    lost: usize,
    calls: u64,
    ears: Ears,
}

impl Room {
    fn new(rate: u32, around: usize, untold_ms: f64, blocks: (usize, usize)) -> (Self, Recorder) {
        // Two channels, of which the second one is ours.
        let (ears, heard) = ears(Channels::One(2), 2, rate).unwrap();
        let room = Self {
            rate,
            around,
            untold: (untold_ms * 1e6) as i64,
            blocks,
            played: Vec::new(),
            given: 0,
            lost: 0,
            calls: 0,
            ears,
        };
        (room, Recorder::new(heard, rate, untold_ms))
    }

    fn nanos(&self, frame: usize) -> i64 {
        (frame as u128 * 1_000_000_000 / u128::from(self.rate)) as i64
    }

    /// One callback out, and as many in as there is sound for.
    fn step(&mut self, callback: &mut Callback) -> Stamp {
        self.calls += 1;
        let (out, into) = self.blocks;
        let frame = self.played.len();
        let mut block = vec![0f32; out * 2];
        callback.fill(&mut block, 2);
        self.played.extend(block.chunks(2).map(|f| f[0]));
        // The two are off by no whole number of frames, and told unevenly.
        let stamp = Stamp {
            frame: frame as u64,
            nanos: self.nanos(frame) + 5_000_000_000 + (self.calls % 7) as i64 * 2_000,
        };
        while self.given + into <= self.played.len() {
            let from = self.given;
            self.given += into;
            if self.lost >= into {
                self.lost -= into;
                continue;
            }
            // Frame g of the microphone is what was rendered `around` before.
            let sound = |g: usize| g.checked_sub(self.around).map_or(0.0, |f| self.played[f]);
            let block: Vec<f32> = (from..from + into).flat_map(|g| [9.0, sound(g)]).collect();
            // Told late by up to 0.7 ms, in one of five.
            let late = if (from / into).is_multiple_of(5) {
                700_000
            } else {
                0
            };
            let told = self.nanos(from) + 5_000_000_000 - self.nanos(self.around) + self.untold;
            self.ears.hear(&block, told - late);
        }
        stamp
    }
}

/// A rig, a room, and what was told.
struct Studio {
    rig: Rig,
    room: Room,
    recorder: Recorder,
    told: Vec<Told>,
}

impl Studio {
    fn new(rate: u32, score: &str, room: (Room, Recorder)) -> Self {
        let mut rig = Rig::new(rate);
        rig.load(score);
        let mut studio = Self {
            rig,
            room: room.0,
            recorder: room.1,
            told: Vec::new(),
        };
        while !studio.recorder.is_ready() {
            studio.step();
        }
        studio
    }

    fn step(&mut self) {
        let stamp = self.room.step(&mut self.rig.callback);
        self.recorder.played(stamp);
        self.rig.controller.free_retired();
        let marks: Vec<_> = std::iter::from_fn(|| self.rig.controller.next_mark()).collect();
        self.told.extend(self.recorder.poll(marks));
    }

    fn record(&mut self, bar: u64, bars: u32, click: Option<u32>, place: Place) {
        self.recorder.arm(place).unwrap();
        let take = Take {
            bar,
            bars: NonZeroU32::new(bars),
            click: click.map(|beats| Box::new(Program::click(beats))),
        };
        self.rig.controller.record(take).unwrap();
    }

    fn taken(&mut self) -> Taken {
        for _ in 0..100_000 {
            match self.told.pop() {
                Some(Told::Taken(taken)) => return taken,
                Some(Told::Failed(message)) => panic!("{message}"),
                _ => self.step(),
            }
        }
        panic!("the take never ends");
    }
}

/// Where a sound starts after silence.
fn onsets(take: &[f32], quiet: usize) -> Vec<usize> {
    let mut since = quiet;
    let mut found = Vec::new();
    for (i, s) in take.iter().enumerate() {
        if s.abs() > 0.05 {
            if since >= quiet {
                found.push(i);
            }
            since = 0;
        } else {
            since += 1;
        }
    }
    found
}

/// A click on every beat of 4, in bars of 16 steps.
fn beats(rate: u32, tempo: &str) -> String {
    let file = wav(&format!("beat-{rate}.wav"), rate, &[1.0, 0.0]);
    format!(
        "tempo = {tempo}\nsteps_per_bar = 16\n[[track]]\ninstrument = \"sample\"\n\
         file = \"{file}\"\ngain = 1\nsteps = \"x...x...x...x...\""
    )
}

#[test]
fn a_click_on_the_beat_is_on_the_beat_in_the_take() {
    let mut worst = 0;
    for (rate, tempo, milli) in [
        (48_000, "120", 120_000),
        (44_100, "133.333", 133_333),
        (48_000, "174.5", 174_500),
    ] {
        // Milliseconds around, what isn't told of them, frames a callback.
        for (around, untold, blocks) in [
            (8, 0.0, (64, 256)),
            (35, 3.2, (256, 1024)),
            (180, 95.5, (1024, 1024)),
            (22, -1.7, (256, 480)),
        ] {
            for (bar, click) in [(0, Some(4)), (0, None), (2, Some(4)), (5, None)] {
                let around = around * rate as usize / 1_000 + 13;
                let room = Room::new(rate, around, untold, blocks);
                let mut studio = Studio::new(rate, &beats(rate, tempo), room);
                studio.record(bar, 2, click, Place::Memory);
                let taken = studio.taken();
                let found = onsets(&taken.samples, 1_000);
                let expected: Vec<u64> = (0..8)
                    .map(|b| frame_of(b * 4, rate, milli, 4, 16))
                    .collect();
                assert_eq!(found.len(), expected.len(), "{found:?}");
                for (found, expected) in found.iter().zip(&expected) {
                    worst = worst.max(found.abs_diff(*expected as usize));
                }
                // As long as two bars, to the frame.
                let start = frame_of(bar * 16, rate, milli, 4, 16);
                let end = frame_of((bar + 2) * 16, rate, milli, 4, 16);
                assert!(taken.frames.abs_diff(end - start) <= 1);
                assert!(taken.slip_ms.abs() < 0.1, "{}", taken.slip_ms);
            }
        }
    }
    println!("at most {worst} frames off");
    // A millisecond is 44 at the least; this is far under it.
    assert!(worst <= 3, "{worst} frames off");
}

#[test]
fn without_the_measured_latency_it_is_late_by_it() {
    let (room, _) = Room::new(48_000, 960, 5.0, (256, 1024));
    let (ears, heard) = ears(Channels::One(2), 2, 48_000).unwrap();
    let recorder = Recorder::new(heard, 48_000, 0.0);
    let mut studio = Studio::new(
        48_000,
        &beats(48_000, "120"),
        (Room { ears, ..room }, recorder),
    );
    studio.record(0, 1, Some(4), Place::Memory);
    let found = onsets(&studio.taken().samples, 1_000);
    assert!(found[0].abs_diff(240) <= 3, "{found:?}");
}

/// Somebody who claps with what they hear, exactly, is as late as the way there
/// and back that the system doesn't tell.
#[test]
fn claps_along_tell_what_is_not_known() {
    for (rate, untold) in [(48_000, 37.0), (44_100, -4.0)] {
        let around = 60 * rate as usize / 1_000;
        let (mut room, _) = Room::new(rate, around, untold, (256, 1024));
        let (ears, heard) = ears(Channels::One(2), 2, rate).unwrap();
        room.ears = ears;
        let recorder = Recorder::new(heard, rate, 0.0);
        let mut studio = Studio::new(rate, "tempo = 90\nsteps_per_bar = 3", (room, recorder));
        studio.rig.controller.load(latency::clap_program()).unwrap();
        studio.record(0, latency::CLAP_BARS, None, Place::Memory);
        let claps = latency::claps(&studio.taken().samples, rate).unwrap();
        // The clicks themselves come back, and start in a few milliseconds.
        assert!((claps.ms - untold).abs() <= 2.0, "{untold}: {claps:?}");
        assert_eq!(claps.near, latency::Claps::ASKED);
    }
}

/// Bar n of four has n clicks, which says what was recorded.
const COUNTED: &str = "tempo = 240\nsteps_per_bar = 8\n[[track]]\ninstrument = \"sample\"\n\
                       file = \"beat-48000.wav\"\ngain = 1\n\
                       steps = \"x....... x.x..... x.x.x... x.x.x.x.\"";

fn counted() -> Studio {
    wav("beat-48000.wav", 48_000, &[1.0, 0.0]);
    let room = Room::new(48_000, 1_700, 2.0, (256, 1024));
    Studio::new(48_000, COUNTED, room)
}

/// How many clicks are in each second, which is a bar.
fn clicks(samples: &[f32]) -> Vec<usize> {
    samples
        .chunks(48_000)
        .map(|bar| onsets(bar, 100).len())
        .collect()
}

#[test]
fn it_starts_on_the_bar_asked_for() {
    for click in [Some(4), None] {
        for (bar, expected) in [(0, [1, 2]), (2, [3, 4]), (3, [4, 1])] {
            let mut studio = counted();
            // Something already plays, and something else waits for its bar.
            studio.rig.load("tempo = 90\nsteps_per_bar = 3");
            studio.rig.controller.play().unwrap();
            studio.step();
            studio.rig.load(COUNTED);
            studio.record(bar, 2, click, Place::Memory);
            assert_eq!(clicks(&studio.taken().samples), expected);
        }
    }
}

#[test]
fn it_goes_on_until_a_stop_and_keeps_what_there_was() {
    let mut studio = counted();
    let file = tmp().join("mid-bar/take.wav");
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
    studio.record(1, 0, Some(4), Place::File(file.clone()));
    let begun = studio.room.played.len();
    // The bar that counts in, one whole, and less than half of the next.
    while studio.room.played.len() < begun + 48_000 * 12 / 5 {
        studio.step();
    }
    studio.rig.controller.stop().unwrap();
    let taken = studio.taken();
    assert_eq!(taken.file.as_ref(), Some(&file));
    assert!(taken.frames.abs_diff(67_200) <= 256, "{}", taken.frames);

    let mut reader = hound::WavReader::open(&file).unwrap();
    let spec = reader.spec();
    assert_eq!(
        (spec.channels, spec.sample_rate, spec.bits_per_sample),
        (1, 48_000, 24)
    );
    let samples: Vec<f32> = reader
        .samples::<i32>()
        .map(|s| s.unwrap() as f32 / 8_388_608.0)
        .collect();
    assert_eq!(samples.len() as u64, taken.frames);
    assert_eq!(clicks(&samples), [2, 2]);
    // The original stays as it is.
    assert!(std::fs::metadata(&file).unwrap().permissions().readonly());
}

#[test]
fn a_crash_leaves_a_file_that_opens() {
    let mut studio = counted();
    let file = tmp().join("crash/take.wav");
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
    studio.record(0, 0, None, Place::File(file.clone()));
    for _ in 0..48_000 * 6 / 256 {
        studio.step();
    }
    // As it is on the disk while it is still being written.
    let frames = hound::WavReader::open(&file).unwrap().duration();
    assert!(frames > 48_000 * 3, "{frames}");
}

#[test]
fn stopped_before_the_first_bar_there_is_no_file() {
    let mut studio = counted();
    let file = tmp().join("cancelled/take.wav");
    studio.record(0, 1, Some(4), Place::File(file.clone()));
    for _ in 0..20 {
        studio.step();
    }
    studio.rig.controller.stop().unwrap();
    studio.step();
    assert_eq!(studio.told, [Told::Cancelled]);
    assert!(!file.exists() && !studio.recorder.has_take());
}

#[test]
fn a_take_is_never_written_over_another() {
    let folder = tmp().join("names");
    let _ = std::fs::remove_dir_all(&folder);
    let takes = folder.join("gravacoes");
    std::fs::create_dir_all(&takes).unwrap();
    assert_eq!(new_file(&folder, "song").unwrap(), takes.join("song-1.wav"));
    // The highest counts, and nobody else's names do.
    for name in ["song-3.wav", "song-7.txt", "song-x.wav", "songs-9.wav"] {
        std::fs::write(takes.join(name), "old").unwrap();
    }
    assert_eq!(new_file(&folder, "song").unwrap(), takes.join("song-4.wav"));
    for bad in ["", "../song", "a/b", ".hidden"] {
        assert!(new_file(&folder, bad).is_err(), "{bad}");
    }

    let mut studio = counted();
    let old = takes.join("song-3.wav");
    let refused = studio.recorder.arm(Place::File(old.clone())).unwrap_err();
    assert!(refused.contains("already"), "{refused}");
    // And if it appears while the bar counts in.
    let late = takes.join("song-4.wav");
    studio.record(0, 1, Some(4), Place::File(late.clone()));
    std::fs::write(&late, "someone else's").unwrap();
    while studio.told.is_empty() {
        studio.step();
    }
    assert!(matches!(&studio.told[..], [Told::Failed(_)]));
    assert_eq!(std::fs::read_to_string(&late).unwrap(), "someone else's");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");
}

#[test]
fn sound_that_was_lost_shows() {
    let mut studio = counted();
    studio.record(0, 5, Some(4), Place::Memory);
    let begun = studio.room.played.len();
    while studio.room.played.len() < begun + 48_000 * 2 {
        studio.step();
    }
    studio.room.lost = 2_048;
    let slip = studio.taken().slip_ms;
    assert!((slip - 2_048.0 / 48.0).abs() < 0.2, "{slip}");
}

#[test]
fn an_input_that_is_gone_ends_with_what_it_brought() {
    let mut studio = counted();
    studio.record(0, 2, Some(4), Place::Memory);
    let begun = studio.room.played.len();
    while studio.room.played.len() < begun + 48_000 * 5 / 2 {
        studio.step();
    }
    studio.room.lost = usize::MAX;
    let taken = studio.taken();
    assert!((60_000..75_000).contains(&taken.frames), "{}", taken.frames);
}

/// One input, that isn't a device.
struct Fake(Option<airsteel_engine::recorder::Heard>);

fn fake_input() -> Input {
    Input {
        id: "mic".into(),
        name: "A microphone".into(),
        channels: 2,
        default: true,
        volume: Some(130),
        muted: Some(false),
    }
}

impl Inputs for Fake {
    fn list(&mut self) -> Result<Vec<(Input, Option<f64>)>, String> {
        Ok(vec![(fake_input(), Some(2.0))])
    }

    fn open(&mut self, id: Option<&str>, _: Channels) -> Result<Open, String> {
        assert_eq!(id, Some("mic"));
        Ok(Open {
            input: fake_input(),
            heard: self.0.take().ok_or("busy")?,
            latency_ms: Some(2.0),
            listening: None,
        })
    }
}

/// The whole of it by the protocol, as the studio will.
#[test]
fn a_session_records() {
    wav("beat-48000.wav", 48_000, &[1.0, 0.0]);
    let folder: PathBuf = tmp().join("session");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(tmp().join("beat-48000.wav"), folder.join("beat.wav")).unwrap();

    let (ears, heard) = ears(Channels::One(2), 2, 48_000).unwrap();
    let (mut room, _) = Room::new(48_000, 1_700, 2.0, (256, 1024));
    room.ears = ears;
    let (controller, mut callback) = link(48_000);
    let mut session = Session::new(controller, 48_000, &folder, Box::new(Fake(Some(heard))));
    let mut until = |session: &mut Session, wanted: &str| -> Vec<Reply> {
        let mut all = Vec::new();
        for _ in 0..10_000 {
            let stamp = room.step(&mut callback);
            session.played(stamp);
            all.extend(session.poll());
            let line = all.last().map(Reply::to_line).unwrap_or_default();
            if line.contains(&format!("\"type\":\"{wanted}\"")) {
                return all;
            }
        }
        panic!("no {wanted}: {all:?}");
    };

    session.handle(r#"{"v":1,"type":"inputs"}"#).unwrap();
    let inputs = until(&mut session, "inputs");
    let told = r#""latency_ms":2.0,"volume":130,"muted":false"#;
    assert!(inputs[0].to_line().contains(told));
    let refused = session.handle(r#"{"v":1,"type":"record"}"#).unwrap_err();
    assert!(refused.contains("no score"), "{refused}");
    let load = r#"{"v":1,"type":"load","id":7,"score":{"tempo":240,"steps_per_bar":4,"track":[{"instrument":"sample","file":"beat.wav","gain":1,"steps":"x... xx.."}]}}"#;
    session.handle(load).unwrap();
    let refused = session.handle(r#"{"v":1,"type":"record"}"#).unwrap_err();
    assert!(refused.contains("no input"), "{refused}");
    let arm = r#"{"v":1,"type":"arm","input":"mic","channels":[2],"levels":true}"#;
    session.handle(arm).unwrap();
    let early = session.handle(r#"{"v":1,"type":"record"}"#).unwrap_err();
    assert!(early.contains("isn't ready"), "{early}");
    until(&mut session, "armed");

    for take in 1..=2 {
        let record = r#"{"v":1,"type":"record","bar":2,"bars":1,"song":"teste"}"#;
        session.handle(record).unwrap();
        assert!(session.handle(record).is_err(), "one at a time");
        assert!(session.handle(arm).is_err());
        // The click isn't of the score, and no bar is told for it.
        let started = until(&mut session, "recording");
        let bars = |replies: &[Reply]| -> Vec<u64> {
            let bar = |r: &Reply| match r {
                Reply::Bar { bar } => Some(*bar),
                _ => None,
            };
            replies.iter().filter_map(bar).collect()
        };
        let mut told = bars(&started);
        let ended = until(&mut session, "take");
        told.extend(bars(&ended));
        assert_eq!(told, [2]);
        // All of its wave is told before it.
        let level = |reply: &Reply| match reply {
            Reply::Level { take, .. } => take.clone(),
            _ => Vec::new(),
        };
        assert_eq!(started.iter().flat_map(level).count(), 0);
        let wave: Vec<f32> = ended.iter().flat_map(level).collect();
        let Some(Reply::Take {
            file: Some(file),
            seconds,
            ..
        }) = ended.last()
        else {
            panic!("{ended:?}");
        };
        assert!(
            file.ends_with(&format!("gravacoes/teste-{take}.wav")),
            "{file}"
        );
        assert!((seconds - 1.0).abs() < 1e-4);
        let samples: Vec<f32> = hound::WavReader::open(Path::new(file))
            .unwrap()
            .samples::<i32>()
            .map(|s| s.unwrap() as f32 / 8_388_608.0)
            .collect();
        assert_eq!(clicks(&samples), [2]);
        // The wave is what is in the file, a hundredth of a second at a time.
        assert_eq!(wave.len(), 100);
        for (told, part) in wave.iter().zip(samples.chunks(480)) {
            let loudest = part.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            assert!((told - loudest).abs() < 1e-6, "{told} for {loudest}");
        }
    }
    // One that can't be written is over, and that is told too.
    let takes = folder.join("gravacoes");
    let record = r#"{"v":1,"type":"record","bar":2,"bars":1,"song":"late"}"#;
    session.handle(record).unwrap();
    std::fs::write(takes.join("late-1.wav"), "someone else's").unwrap();
    let failed = until(&mut session, "take");
    let failed: Vec<String> = failed[failed.len() - 2..]
        .iter()
        .map(Reply::to_line)
        .collect();
    assert!(failed[0].contains("late-1.wav"), "{failed:?}");
    assert!(failed[1].contains("\"file\":null"), "{failed:?}");
    session.handle(r#"{"v":1,"type":"disarm"}"#).unwrap();
    assert!(session.handle(r#"{"v":1,"type":"record"}"#).is_err());
}
