// SPDX-License-Identifier: GPL-3.0-or-later
//! Sections, and the song they make.

use std::path::PathBuf;

use airsteel::{Error, Function, Song};
use airsteel_engine::engine::Happening;
use airsteel_engine::link::link;
use airsteel_engine::play::Playable;
use airsteel_engine::program::Program;
use airsteel_engine::sample::SampleBank;

const START: &str = "(tempo 120)\n(steps-per-bar 4)\n\
    (track \"kick\" (instrument \"kick\"))\n\
    (track \"bass\" (instrument \"synth\") (mono #t))\n";

fn song(source: &str) -> Song {
    Song::read(source).unwrap_or_else(|e| panic!("{e}\n{source}"))
}

fn error(source: &str) -> Error {
    match Song::read(source) {
        Ok(song) => panic!("it was read:\n{source}\n{song}"),
        Err(e) => e,
    }
}

fn example() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/song.airs");
    std::fs::read_to_string(path).unwrap()
}

/// What a track plays in the whole song, a bar to a string.
fn bars(song: &Song, track: usize) -> Vec<String> {
    let lines = song.tracks[track].pattern().unwrap();
    lines.lines(song.steps_per_bar())
}

// ---- what plays ----

#[test]
fn a_song_plays_its_sections_in_order() {
    let song = song(&format!(
        "{START}(track \"hat\" (instrument \"hat\") (steps \"x.x.\"))
        (define a (section \"a\" 2 (play \"kick\" \"x...\") (play \"bass\" \"a1:8\")))
        (define b (section \"b\" 1 (play \"kick\" \"xxxx\")))
        (song a b a)"
    ));
    let arrangement = song.arrangement.as_ref().unwrap();
    assert_eq!(arrangement.bars(), 5);
    // It repeats to fill its section.
    let beat = "x . . .".to_owned();
    let all = "x x x x".to_owned();
    assert_eq!(
        bars(&song, 0),
        [beat.clone(), beat.clone(), all, beat.clone(), beat]
    );
    // One that isn't in a section rests, and a note may last many bars.
    let bass = song.tracks[1].pattern().unwrap();
    let words: Vec<_> = bass.words.iter().map(|w| (w.step, w.text())).collect();
    let words: Vec<_> = words.iter().map(|(step, text)| (*step, &**text)).collect();
    assert_eq!(words, [(0, "a1:8"), (8, ".:4"), (12, "a1:8")]);
    // One with a pattern of its own is under all of it.
    assert_eq!(bars(&song, 2), ["x . x ."]);

    // The place, which goes round.
    let place = |bar| {
        let place = arrangement.place(bar);
        (&*place.section.name, place.index, place.bar)
    };
    let places: Vec<_> = (0..6).map(place).collect();
    let once = [("a", 0, 0), ("a", 0, 1), ("b", 1, 0), ("a", 2, 0)];
    assert_eq!(places[..4], once);
    assert_eq!(places[4..], [("a", 2, 1), ("a", 0, 0)]);
}

#[test]
fn a_word_knows_its_section_and_where_it_is_written() {
    let source = format!(
        "{START}(define a (section \"a\" 2 (play \"kick\" \"x...\")
           (play \"bass\" (times 2 \"a1 .:3\"))))
        (song a a)"
    );
    let song = song(&source);
    let kick = song.tracks[0].pattern().unwrap();
    let ways = kick.words.iter().step_by(4).map(|word| {
        assert_eq!(word.origin.at.clone().map(|at| &source[at]), Some("x"));
        let [through] = word.origin.through[..] else {
            panic!("{word:?}")
        };
        (through.function, through.nth_use, through.copy)
    });
    let ways: Vec<_> = ways.collect();
    let section = Function::Section;
    assert_eq!(
        ways,
        [
            (section, 1, 1),
            (section, 1, 2),
            (section, 2, 1),
            (section, 2, 2)
        ]
    );
    // The section is outside of what makes the pattern.
    let bass = song.tracks[1].pattern().unwrap();
    let through: Vec<_> = bass.words[0]
        .origin
        .through
        .iter()
        .map(|t| t.function)
        .collect();
    assert_eq!(through, [section, Function::Times]);
}

#[test]
fn a_section_can_be_computed_or_wait() {
    for forms in [
        // Lists of plays, and one section made in the song.
        "(song (section \"a\" 1 (map (lambda (name) (play name (if (equal? name \"kick\") \
         \"x...\" \"a1:4\"))) '(\"kick\" \"bass\"))))",
        // Those that no song uses yet: kept under a name, in a list, or returned.
        "(define a (section \"a\" 1 (play \"kick\" \"x...\") (play \"bass\" \"a1:4\")))
         (define later (section \"b\" 4 (play \"kick\" \"x...\")))
         (define more (list 1 (section \"c\" 4 (play \"kick\" \"x...\"))))
         (section \"d\" 4 (play \"kick\" \"x...\"))
         (song a)",
        // The song may come first, if what it has is made.
        "(define s (song (section \"a\" 1 (play \"kick\" \"x...\") (play \"bass\" \"a1:4\"))))
         (list s)",
    ] {
        let song = song(&format!("{START}{forms}"));
        assert_eq!(bars(&song, 0), ["x . . ."], "{forms}");
        assert_eq!(bars(&song, 1), ["a1:4"], "{forms}");
    }
    // A section with no plays is a silence.
    let quiet = "(define a (section \"a\" 1 (play \"kick\" \"x...\") (play \"bass\" \"a1:4\")))
                 (song a (section \"rest\" 2))";
    assert_eq!(bars(&song(&format!("{START}{quiet}")), 0).len(), 3);
}

// ---- mistakes ----

#[test]
fn a_mistake_is_told_where_it_is_written() {
    let both = "(play \"kick\" \"x...\") (play \"bass\" \"a1:4\")";
    for (forms, section, says) in [
        // The rules.
        (
            format!("(song (section \"a\" 8 ¶(play \"kick\" (times 3 \"x...\")) {both}))"),
            Some("a"),
            "3 bars, which don't fit in the section's 8",
        ),
        (
            format!("(song (section \"a\" 1 {both} ¶(play \"kick\" \"x...\")))"),
            Some("a"),
            "two `play`s",
        ),
        (
            format!("(song (section \"a\" 1 {both} (play ¶\"kik\" \"x...\")))"),
            Some("a"),
            "no track is called \"kik\"",
        ),
        (
            format!(
                "(track \"hat\" (instrument \"hat\") (steps \"x...\"))\n\
                 (song (section \"a\" 1 {both} (play ¶\"hat\" \"x...\")))"
            ),
            Some("a"),
            "a pattern of its own",
        ),
        (
            format!("(define a (section \"a\" 1 {both}))\n(song a ¶(section \"a\" 2 {both}))"),
            None,
            "two sections are called \"a\"",
        ),
        // Also when no song has it.
        (
            format!("(define b ¶(section \"a\" 1 {both}))\n(song (section \"a\" 1 {both}))"),
            None,
            "two sections are called \"a\"",
        ),
        (
            format!("(define a (section \"a\" 1 {both}))\n(song a)\n¶(song a a)"),
            None,
            "`song` is given twice",
        ),
        (
            format!("(define a (section \"a\" 300 {both}))\n¶(song a a)"),
            None,
            "the song has 600 bars",
        ),
        // What is lost.
        (
            format!("(define p ¶(play \"kick\" \"x...\"))\n(song (section \"a\" 1 {both}))"),
            None,
            "is in no section",
        ),
        (
            format!("(begin ¶(section \"b\" 1 {both}) 1)\n(song (section \"a\" 1 {both}))"),
            None,
            "this section is lost",
        ),
        (
            format!("(define s ¶(song (section \"a\" 1 {both})))"),
            None,
            "no form returns this `song`",
        ),
        (
            format!("¶(play \"kick\" \"x...\")\n(song (section \"a\" 1 {both}))"),
            None,
            "a `play` goes in a section",
        ),
        // The wrong kinds.
        (
            format!("(song (section ¶1 \"a\" {both}))"),
            None,
            "a section's name is a string, not 1",
        ),
        (
            format!("(song (section \"a\" ¶0 {both}))"),
            None,
            "from 1 to 512 bars, not 0",
        ),
        (
            format!("(song (section \"a\" 1 {both} ¶\"x...\"))"),
            None,
            "a `play` for each track, not \"x...\"",
        ),
        (
            "(song (section \"a\" 1 (play ¶3 \"x...\")))".into(),
            None,
            "the name of a track first, a string, not 3",
        ),
        (
            "(song (section \"a\" 1 (play \"kick\" ¶3)))".into(),
            None,
            "`play` takes a pattern, not 3",
        ),
        (
            format!("(define a (section \"a\" 1 {both}))\n(song a ¶\"a\")"),
            None,
            "`song` takes sections, not \"a\"",
        ),
        // In the pattern: the front's to say, and the engine's.
        (
            format!("(song (section \"a\" 2 (play \"kick\" (bars \"x...\" \"¶x..\")){both}))")
                .replace("(play \"kick\" \"x...\")", ""),
            Some("a"),
            "3 steps, not 4",
        ),
        (
            format!(
                "(define a (section \"a\" 1 {both}))\n(song a (section \"b\" 2 (play \"kick\" \"x... .¶q..\")))"
            ),
            Some("b"),
            "\"q\"",
        ),
        // A slide needs its note, also when that would be in another section.
        (
            "(define a (section \"a\" 1 (play \"bass\" \"a1:3 ¶a1~\")))\n(song a (section \"b\" 1 (play \"kick\" \"x...\")))"
                .into(),
            Some("a"),
            "`~` needs a note",
        ),
    ] {
        let source = format!("{START}{forms}");
        let before = source.split('¶').next().unwrap();
        let line = before.split('\n').count();
        let column = before.split('\n').next_back().unwrap().chars().count() + 1;
        let source = source.replacen('¶', "", 1);
        let e = error(&source);
        assert!(e.message.contains(says), "{e}\n{source}");
        assert_eq!(
            (e.line, e.column),
            (Some(line), Some(column)),
            "{e}\n{source}"
        );
        assert_eq!(e.section.as_deref(), section, "{e}\n{source}");
    }
}

#[test]
fn a_bar_is_counted_in_its_section() {
    let e = error(&format!(
        "{START}(define a (section \"a\" 3 (play \"kick\" \"x...\") (play \"bass\" \"a1:4\")))
        (song a (section \"b\" 2 (play \"kick\" \"x... .q..\")))"
    ));
    assert_eq!(e.bar, Some(2), "{e}");
    assert!(
        e.to_string()
            .contains("section \"b\", track \"kick\", bar 2: "),
        "{e}"
    );
}

#[test]
fn a_track_that_never_plays_is_told() {
    let a = "(section \"a\" 1 (play \"kick\" \"x...\"))";
    for (forms, says) in [
        (format!("(song {a})"), "no section plays it"),
        (
            format!("(define a {a})").replace("(play", "(play \"bass\" \"a1:4\") (play"),
            "there is no (song ...)",
        ),
        (
            format!(
                "(track \"hat\" (instrument \"hat\") (steps (times 2 \"x...\")))
                (song {a} (section \"b\" 2 (play \"bass\" \"a1:4\")))"
            ),
            "2 bars, which don't fit in the song's 3",
        ),
    ] {
        let e = error(&format!("{START}{forms}"));
        assert!(e.message.contains(says) && e.track.is_some(), "{e}");
        assert!(e.line.is_some(), "{e}");
    }
    // With no sections at all, it is as it was.
    let e = error(START);
    assert!(e.message.contains("needs `steps`"), "{e}");
}

#[test]
fn a_song_has_a_limit_of_words() {
    let names: Vec<String> = (0..9).map(|n| n.to_string()).collect();
    let tracks: String = names
        .iter()
        .map(|n| format!("(track \"{n}\" (instrument \"hat\"))\n"))
        .collect();
    let plays: String = names
        .iter()
        .map(|n| format!("(play \"{n}\" (times 64 \"x\"))\n"))
        .collect();
    let e = error(&format!(
        "(tempo 120)\n(steps-per-bar 64)\n{tracks}(song (section \"a\" 512 {plays}))"
    ));
    assert!(e.message.contains("steps and notes in all"), "{e}");
}

// ---- expand ----

#[test]
fn sections_are_printed_as_sections() {
    let source = format!(
        "{START}(define a (section \"Verse 1\" 2 (play \"bass\" (times 2 (transpose 2 \"a1:4\")))))
        (define b (section \"verse-1\" 1 (play \"kick\" \"x...\")))
        (song a b a)"
    );
    let plain = song(&source).to_string();
    let expected = "(tempo 120)
(steps-per-bar 4)

(track \"kick\"
  (instrument \"kick\"))

(track \"bass\"
  (instrument \"synth\")
  (mono #t))

(define verse-1-section
  (section \"Verse 1\" 2
    (play \"bass\" \"b1:4
                  b1:4\")))

(define verse-1-section-2
  (section \"verse-1\" 1
    (play \"kick\" \"x . . .\")))

(song verse-1-section verse-1-section-2 verse-1-section)
";
    assert_eq!(plain, expected);
    let again = song(&plain);
    assert_eq!(again.to_string(), plain);
    assert_eq!(again.score(), song(&source).score());
}

// ---- playing ----

/// The frame, the bar and the id of each step, and the notes: the frame, the
/// track, the pitch.
#[derive(Default)]
struct Heard {
    steps: Vec<(u64, u64, Option<u64>)>,
    notes: Vec<(u64, usize, u8)>,
}

struct Player {
    controller: airsteel_engine::link::Controller,
    callback: airsteel_engine::link::Callback,
    bank: SampleBank,
    heard: Heard,
}

const RATE: u32 = 8_000;

impl Player {
    fn new() -> Self {
        let (controller, callback) = link(RATE);
        let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let (bank, heard) = (SampleBank::new(RATE, tmp), Heard::default());
        Self {
            controller,
            callback,
            bank,
            heard,
        }
    }

    fn load(&mut self, song: &Song, id: u64, from: Option<u64>) {
        let mut program = Program::new(song.score(), &mut self.bank).unwrap();
        (program.id, program.from) = (Some(id), from);
        self.controller.load(program).unwrap();
    }

    /// Plays until this many steps have started, in all.
    fn until(&mut self, steps: usize) {
        let mut out = [0f32; 128];
        while self.heard.steps.len() < steps {
            let heard = &mut self.heard;
            self.callback
                .fill_watched(&mut out, 2, |happening| match happening {
                    Happening::Step { frame, bar, id, .. } => heard.steps.push((frame, bar, id)),
                    Happening::Note {
                        frame, track, note, ..
                    } => {
                        heard.notes.push((frame, track, note.pitch));
                    }
                    _ => {}
                });
            self.controller.free_retired();
        }
    }
}

#[test]
fn the_whole_song_plays_and_starts_again() {
    let song = song(&example());
    let arrangement = song.arrangement.as_ref().unwrap();
    assert_eq!(arrangement.bars(), 36);
    let steps = 36 * 16;
    let mut player = Player::new();
    player.load(&song, 0, None);
    player.controller.play().unwrap();
    player.until(2 * steps + 1);
    let Heard {
        steps: started,
        notes,
    } = &player.heard;
    // 36 bars of four beats, at 130.
    let end = started[steps].0;
    assert_eq!(end, 36 * 4 * 60 * u64::from(RATE) / 130);
    let again = started[2 * steps].0;

    let first: Vec<_> = notes.iter().filter(|n| n.0 < end).collect();
    let second: Vec<_> = notes
        .iter()
        .filter(|n| (end..again).contains(&n.0))
        .collect();
    assert_eq!(first.len(), second.len());
    for (a, b) in first.iter().zip(&second) {
        assert_eq!((a.1, a.2), (b.1, b.2));
        assert!((a.0 + end).abs_diff(b.0) <= 1, "{a:?} {b:?}");
    }
    // Each section has the tracks that it names, and no others.
    let bar_at = |frame| started.iter().rev().find(|step| step.0 <= frame).unwrap().1;
    for (name, silent) in [("intro", "kick"), ("drop", "hat")] {
        let track = song.tracks.iter().position(|t| t.name == silent).unwrap();
        let in_it = |n: &&&(u64, usize, u8)| arrangement.place(bar_at(n.0)).section.name == name;
        let there: Vec<_> = first.iter().filter(in_it).collect();
        assert!(!there.is_empty(), "nothing plays in {name}");
        assert!(there.iter().all(|n| n.1 != track), "{silent} in {name}");
    }
}

/// Four sections of the kick alone, whose lengths are these.
fn arranged(sections: &[(&str, u32)], order: &str) -> Song {
    let sections: String = sections
        .iter()
        .map(|(name, bars)| {
            format!("(define {name}-s (section \"{name}\" {bars} (play \"kick\" \"x...\")))\n")
        })
        .collect();
    song(&format!(
        "(tempo 400)\n(steps-per-bar 4)\n(track \"kick\" (instrument \"kick\"))\n\
         {sections}(song {order})"
    ))
}

#[test]
fn an_edited_song_goes_on_in_the_same_place() {
    let old = arranged(
        &[("intro", 4), ("verse", 8), ("chorus", 8)],
        "intro-s verse-s chorus-s verse-s chorus-s",
    );
    let go_on = |new: &Song, bar| new.go_on(&old, bar);
    // Nothing moved: it goes on counting, also at the end.
    for bar in [0, 11, 35, 36, 80] {
        assert_eq!(go_on(&old, bar), None, "{bar}");
    }
    // The intro is longer by four: bar 2 of the first chorus is bar 18.
    let new = arranged(
        &[("intro", 8), ("verse", 8), ("chorus", 8)],
        "intro-s verse-s chorus-s verse-s chorus-s",
    );
    assert_eq!(go_on(&new, 13), Some(18));
    // The second chorus stays the second, also the next time round.
    assert_eq!(go_on(&new, 29), Some(34));
    assert_eq!(go_on(&new, 36 + 29), Some(34));
    // From the last bar of a section, to what comes after it.
    assert_eq!(go_on(&new, 19), Some(24));
    assert_eq!(go_on(&new, 35), Some(0), "round the end");

    // It is shorter than the bar that plays: what comes after it.
    let new = arranged(
        &[("intro", 4), ("verse", 8), ("chorus", 4)],
        "intro-s verse-s chorus-s verse-s chorus-s",
    );
    assert_eq!(go_on(&new, 18), Some(16));
    // There is one chorus left: that one.
    let new = arranged(&[("verse", 8), ("chorus", 8)], "chorus-s verse-s");
    assert_eq!(go_on(&new, 29), Some(2));
    // It is gone: the next that is still there.
    let new = arranged(&[("intro", 4), ("verse", 8)], "intro-s verse-s");
    assert_eq!(go_on(&new, 13), Some(4));
    assert_eq!(go_on(&new, 29), Some(0), "round the end");
    // Nothing of it is left, or there are no sections: it goes on counting.
    assert_eq!(go_on(&arranged(&[("new", 4)], "new-s"), 13), None);
    let plain = song("(tempo 120)\n(steps-per-bar 4)");
    assert_eq!((go_on(&plain, 13), plain.go_on(&old, 1)), (None, None));
}

/// Through the engine: the chorus that plays is edited, and the verse before
/// it is cut.
#[test]
fn the_engine_stays_in_the_section_that_was_edited() {
    let source = example();
    let old = song(&source);
    let new = song(
        &source
            .replace("(song intro verse chorus", "(song verse chorus")
            .replace("(define chorus\n", "(define chorus ; edited\n"),
    );
    let mut player = Player::new();
    player.load(&old, 0, None);
    player.controller.play().unwrap();
    // In bar 3 of the chorus, which starts at bar 12.
    player.until(14 * 16 + 5);
    let bar = player.heard.steps.last().unwrap().1;
    player.load(&new, 1, new.go_on(&old, bar));
    player.until(17 * 16);
    let first_of_new = player.heard.steps.iter().find(|s| s.2 == Some(1)).unwrap();
    let place = |song: &Song, bar| {
        let place = song.arrangement.as_ref().unwrap().place(bar);
        (place.section.name.clone(), place.bar)
    };
    assert_eq!(place(&old, bar), ("chorus".into(), 2));
    assert_eq!(place(&new, first_of_new.1), ("chorus".into(), 3));
    assert_eq!(first_of_new.1, 11);
}

/// The command: all of the song, and no more.
#[test]
fn render_stops_at_the_end() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (score, out) = (tmp.join("short.airs"), tmp.join("short.wav"));
    let run = |text: &str, more: &[&str]| {
        std::fs::write(&score, text).unwrap();
        std::process::Command::new(env!("CARGO_BIN_EXE_airsteel"))
            .arg("render")
            .args([&score, &PathBuf::from("-o"), &out])
            .args(more)
            .output()
            .unwrap()
    };
    let seconds = || {
        let bytes = std::fs::read(&out).unwrap().len() as f64;
        bytes / f64::from(airsteel_engine::render::DEFAULT_RATE)
    };
    let text = arranged(&[("a", 2), ("b", 2)], "a-s b-s a-s").to_string();
    let done = run(&text, &[]);
    assert!(done.status.success(), "{done:?}");
    let whole = seconds();
    assert!(run(&text, &["--bars", "6"]).status.success());
    assert_eq!(seconds(), whole);
    assert!(run(&text, &["--bars", "3"]).status.success());
    assert!(seconds() < whole);
    let plain =
        "(tempo 120)\n(steps-per-bar 4)\n(track \"a\" (instrument \"hat\") (steps \"x...\"))";
    let refused = run(plain, &[]);
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--bars"));
    assert!(run(plain, &["--bars", "1"]).status.success());
}
