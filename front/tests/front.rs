// SPDX-License-Identifier: GPL-3.0-or-later
//! An `.airs` score comes out as the plain one, each word knows where it
//! came from, and a mistake says where it is.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use airsteel::{Error, Function, Pattern, Song, Value};
use airsteel_engine::score::Score;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(file: impl AsRef<Path>) -> String {
    std::fs::read_to_string(root().join(file)).unwrap()
}

fn song(source: &str) -> Song {
    Song::read(source).unwrap_or_else(|e| panic!("{e}\n{source}"))
}

fn error(source: &str) -> Error {
    Song::read(source).expect_err(source)
}

/// A snare with these steps, in bars of `bar`, after some definitions.
fn snare(bar: u32, before: &str, steps: &str) -> String {
    format!(
        "(tempo 120)\n(steps-per-bar {bar})\n{before}\n\
         (track \"snare\" (instrument \"snare\") (steps {steps}))\n"
    )
}

fn bass(notes: &str) -> String {
    format!(
        "(tempo 120)\n(steps-per-bar 4)\n\
         (track \"bass\" (instrument \"synth\") (notes {notes}))\n"
    )
}

/// The pattern of the last track.
fn pattern(song: &Song) -> &Pattern {
    let fields = &song.tracks.last().unwrap().fields;
    let pattern = fields.iter().find_map(|field| match &field.value {
        Value::Pattern(pattern) => Some(pattern),
        Value::Plain(_) => None,
    });
    pattern.unwrap()
}

fn plain(source: &str) -> String {
    let song = song(source);
    let words: Vec<String> = pattern(&song).words.iter().map(|w| w.text()).collect();
    words.join(" ")
}

// ---- the plain score ----

#[test]
fn each_example_is_the_same_score_as_its_toml() {
    let mut count = 0;
    for file in std::fs::read_dir(root().join("examples")).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|e| e != "airs") {
            continue;
        }
        let song = song(&read(&file));
        // TOML has no sections.
        if song.arrangement.is_some() {
            continue;
        }
        let toml = Score::from_toml(&read(file.with_extension("toml"))).unwrap();
        assert_eq!(*song.score(), toml, "{}", file.display());
        count += 1;
    }
    assert!(count >= 2, "only {count} examples");
}

#[test]
fn the_plain_score_is_the_same_music_with_no_function_left() {
    for file in ["examples/tamborzao.airs", "examples/trap-hats.airs"] {
        let written = song(&read(file));
        let printed = written.to_string();
        for function in ["(bars", "(times", "(transpose", "(define"] {
            assert!(!printed.contains(function), "{printed}");
        }
        let again = song(&printed);
        assert_eq!(again.score(), written.score());
        assert_eq!(again.to_string(), printed, "nothing left to do");
    }
}

#[test]
fn it_prints_as_one_would_write_it() {
    let source = "\
(tempo (/ 266.666 2))
(steps-per-bar 4)
(define line \"a1:2 c2+e2@90 . \")
(define dry 0.05)
(track \"a \\\"bass\\\"\"
  (instrument \"synth\")
  (mono #f)
  (gain (+ 0.5 0.03))
  (sustain 1/3)
  (notes (bars line (transpose -2 line) \"33:6 .:2\")))
";
    let expected = "\
(tempo 133.333)
(steps-per-bar 4)

(track \"a \\\"bass\\\"\"
  (instrument \"synth\")
  (mono #f)
  (gain 0.53)
  (sustain 1/3)
  (notes \"a1:2 c2+e2@90 .
          g1:2 a#1+d2@90 .
          33:6
          .:2\"))
";
    assert_eq!(song(source).to_string(), expected);
    assert_eq!(song(expected).to_string(), expected);
}

#[test]
fn a_latency_is_measured_or_clapped_or_set() {
    for (args, says) in [
        (
            &["latency", "--set", "soon"][..],
            "--set must be milliseconds",
        ),
        (&["latency", "--set", "nan"], "--set must be milliseconds"),
        (&["latency", "--set"], "--set must be milliseconds"),
        (&["latency", "--set", "2000"], "from -1000 to 1000"),
        (
            &["latency", "--tap", "--set", "37"],
            "either --tap or --set",
        ),
        (&["record", "a.airs", "--tap"], "are for latency"),
        (&["play", "a.airs", "--set", "-3.5"], "are for latency"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_airsteel"))
            .args(args)
            .output()
            .unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(
            out.status.code() == Some(2) && said.contains(says),
            "{args:?}: {said}"
        );
    }
}

#[test]
fn the_command_prints_it() {
    let run = |file: &Path| {
        let out = Command::new(env!("CARGO_BIN_EXE_airsteel"))
            .args([Path::new("expand"), file])
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.success(), text(out.stdout), text(out.stderr))
    };
    let example = root().join("examples/tamborzao.airs");
    let printed = song(&read(&example)).to_string();
    assert_eq!(run(&example), (true, printed, String::new()));

    let bad = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bad.airs");
    std::fs::write(&bad, snare(4, "", "\"x..\"")).unwrap();
    let (good, printed, said) = run(&bad);
    assert!(!good && printed.is_empty());
    assert!(
        said.contains("bad.airs: line 4, column 45, track \"snare\", bar 1: 3 steps, not 4"),
        "{said}"
    );

    // A sample that isn't there is only known when it is loaded.
    let track = "(track \"a\" (instrument \"sample\")\n  (file \"no-such.wav\") (steps \"x\"))";
    std::fs::write(&bad, format!("(tempo 90) (steps-per-bar 1)\n{track}")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_airsteel"))
        .args([
            Path::new("render"),
            &bad,
            Path::new("--bars"),
            Path::new("1"),
        ])
        .args([Path::new("-o"), &bad.with_extension("wav")])
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.contains("line 3, column 9, track \"a\": `file`: sample ") && !out.status.success(),
        "{said}"
    );
}

#[test]
fn a_score_can_compute() {
    let source = "\
(tempo 120)
(steps-per-bar 4)
(define (drum name level steps-of)
  (track name (instrument name) (gain level) (steps steps-of)))
(map (lambda (name) (drum name 1/4 \"x...\")) '(\"kick\" \"snare\"))
(list (drum \"hat\" 0.5 \"xxxx\") (drum \"hat\" 0.5 \"o*2 . . .\"))";
    let names: Vec<String> = song(source).tracks.into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["kick", "snare", "hat", "hat"]);
}

#[test]
fn notes_have_names_or_numbers() {
    assert_eq!(
        song(&bass("\"a1 33 C#4+eb3:2@9\"")).to_json()["track"][0]["notes"],
        "33 33 61+51:2@9"
    );
    assert_eq!(plain(&bass("(transpose 12 \"a1 33 .:2\")")), "a2 45 .:2");
    assert_eq!(
        plain(&bass("(transpose 12 (transpose -5 \"a1:4@90\"))")),
        "e2:4@90"
    );
}

#[test]
fn notes_keep_their_spelling() {
    for (notes, printed) in [
        // As written.
        ("\"bb3 eb4 c#4 .\"", "bb3 eb4 c#4 ."),
        ("\"cb4 b#3 C#4+eb3 58\"", "cb4 b#3 C#4+eb3 58"),
        ("(transpose 2 (transpose -2 \"cb4:4\"))", "cb4:4"),
        // Moved: flats stay flats, and numbers numbers.
        ("(transpose 2 \"bb3:4\")", "c4:4"),
        ("(transpose 1 \"eb4:4\")", "e4:4"),
        ("(transpose 5 \"bb3 a#3 f3 58\")", "eb4 d#4 a#3 63"),
        // A chord is spelled as one, unless it was written with both.
        ("(transpose 3 \"eb3+g3+c4:4\")", "gb3+bb3+eb4:4"),
        ("(transpose 2 \"c#4+ab3:4\")", "d#4+bb3:4"),
    ] {
        let expanded = song(&bass(notes)).to_string();
        assert!(
            expanded.contains(&format!("(notes \"{printed}\")")),
            "{notes}: {expanded}"
        );
        assert_eq!(song(&expanded).to_string(), expanded);
    }
}

// ---- where each word came from ----

/// The way through functions, as text: `bars 1, pattern 2`.
fn way(song: &Song, step: u64) -> Vec<(Function, u32, u32)> {
    let origin = &pattern(song).playing(step).origin;
    let through = origin.through.iter();
    through.map(|t| (t.function, t.nth_use, t.copy)).collect()
}

#[test]
fn a_bar_points_at_the_string_it_came_from() {
    use Function::{Bars, Times};
    let groove = ". . . x . . X . . o . . X . . .";
    let fill = ". . . x . . X . . o X X X o X x";
    let song = song(&snare(
        16,
        &format!("(define groove \"{groove}\")\n(define fill \"{fill}\")"),
        "(bars (times 7 groove) fill)",
    ));
    let bar = |bar: u64| (bar - 1) * 16;
    let string = |step: u64| &*pattern(&song).playing(step).origin.string;

    assert_eq!(string(bar(8)), fill);
    assert_eq!(way(&song, bar(8)), [(Bars, 1, 2)]);
    assert_eq!(string(bar(3)), groove);
    assert_eq!(way(&song, bar(3)), [(Bars, 1, 1), (Times, 1, 3)]);
    // The pattern repeats: bar 11 is the third again.
    assert_eq!(way(&song, bar(11)), way(&song, bar(3)));

    // The very word: the sixteenth step of the fill, and the fourth of the
    // groove.
    let origin = &pattern(&song).playing(bar(8) + 15).origin;
    assert_eq!(origin.within, 30..31);
    assert_eq!(&fill[origin.within.clone()], "x");
    let origin = &pattern(&song).playing(bar(3) + 3).origin;
    assert_eq!(origin.within, 6..7);
}

/// The text of the file that a word was written as.
fn written<'a>(source: &'a str, song: &Song, step: u64) -> Option<&'a str> {
    let at = pattern(song).playing(step).origin.at.clone()?;
    Some(&source[at])
}

#[test]
fn a_word_knows_its_bytes_in_the_file() {
    use Function::{Bars, Times};
    let groove = ". . . x . . X . . o . . X . . .";
    let fill = ". . . x . . X . . o X X X o X x";
    // The same text elsewhere, before and after, is not where it came from.
    let source = snare(
        16,
        &format!(
            "; Ação: \"{groove}\"\n(define other \"{fill}\")\n\
             (define groove \"{groove}\")\n(define fill \"{fill}\")\n\
             (define again \"{groove}\")"
        ),
        "(bars (times 7 groove) fill)",
    );
    let song = song(&source);
    let string = |name: &str| source.find(&format!("(define {name} \"")).unwrap() + 10 + name.len();
    for (bar, name, way_there) in [
        (8, "fill", vec![(Bars, 1, 2)]),
        (3, "groove", vec![(Bars, 1, 1), (Times, 1, 3)]),
    ] {
        for step in 0..16 {
            let at = string(name) + 2 * step as usize;
            let playing = (bar - 1) * 16 + step;
            let origin = &pattern(&song).playing(playing).origin;
            assert_eq!(origin.at, Some(at..at + 1), "bar {bar}, step {step}");
            assert_eq!(way(&song, playing), way_there);
        }
    }
}

#[test]
fn a_track_knows_its_form_and_its_pattern() {
    let source = bass("\"a1+c2:2 . 33\"");
    let song = song(&source);
    let track = &song.tracks[0];
    assert!(source[track.at()].starts_with("(track \"bass\""));
    assert!(source[track.at()].ends_with("33\"))"));
    let words = &track.pattern().unwrap().words;
    let pitches: Vec<Vec<u8>> = words.iter().map(|w| w.pitches().collect()).collect();
    assert_eq!(pitches, [vec![33, 36], vec![], vec![33]]);
}

#[test]
fn a_place_is_kept_through_all_that_passes_a_string_on() {
    let source = bass(
        "(let ((a \"a1 .\") (n 2))
           (bars (transpose 3 (times n a))
                 (car (list \"é\\tb1:3\\n c2\"))))",
    )
    .replace('é', " ");
    let read = song(&source);
    let all: Vec<_> = [0, 1, 2, 3, 4, 7]
        .map(|step| written(&source, &read, step).unwrap())
        .into();
    // After an escape too, which is longer in the file.
    assert_eq!(all, ["a1", ".", "a1", ".", "b1:3", "c2"]);

    // A string that was put together wasn't written anywhere.
    let source = bass("(bars (string-append \"a1 . \" \". .\") \"c2:4\")");
    let read = song(&source);
    assert_eq!(written(&source, &read, 0), None);
    assert_eq!(written(&source, &read, 4), Some("c2:4"));
}

/// Of the two examples, which are written with no string computed.
#[test]
fn every_word_of_the_examples_has_its_place() {
    for file in ["examples/tamborzao.airs", "examples/trap-hats.airs"] {
        let source = read(file);
        for track in song(&source).tracks {
            for field in &track.fields {
                let Value::Pattern(pattern) = &field.value else {
                    continue;
                };
                for word in &pattern.words {
                    assert_eq!(source[word.origin.at.clone().unwrap()], word.text());
                }
            }
        }
    }
}

#[test]
fn each_use_of_a_function_has_its_number() {
    use Function::{Bars, Times, Transpose};
    let song = song(&bass(
        "(let ((a (times 2 \"a1 .\")))
           (bars a (transpose 3 a) (times 1 \"c2:3 d2\")))",
    ));
    assert_eq!(way(&song, 2), [(Bars, 1, 1), (Times, 1, 2)]);
    assert_eq!(
        way(&song, 6),
        [(Bars, 1, 2), (Transpose, 1, 1), (Times, 1, 2)]
    );
    assert_eq!(way(&song, 9), [(Bars, 1, 3), (Times, 2, 1)]);
    // In the middle of a long note, that note.
    let word = pattern(&song).playing(10);
    assert_eq!((word.step, word.text().as_str()), (8, "c2:3"));
    // What was written is the note before it was moved.
    let word = pattern(&song).playing(6);
    assert_eq!(word.text(), "c2");
    assert_eq!(&word.origin.string[word.origin.within.clone()], "a1");
}

// ---- mistakes ----

#[test]
fn a_bar_of_the_wrong_length_is_told_by_track_and_bar() {
    let four = "\"x...\"";
    for (steps, bar, says) in [
        ("\"x..\"".to_owned(), 1, "3 steps, not 4: \"x . .\""),
        ("\"x....\"".to_owned(), 1, "5 steps, not 4"),
        (
            format!("(bars {four} \"x..\")"),
            2,
            "pattern 2 of `bars`: 3 steps",
        ),
        // One short and one long: together they are whole bars.
        (
            format!("(bars {four} \"x..\" \"x....\")"),
            2,
            "3 steps, not 4",
        ),
        (
            format!("(bars (times 7 {four}) \"x.....\")"),
            8,
            "6 steps, not 4",
        ),
        (
            format!("(times 3 (bars {four} \"x.\"))"),
            2,
            "2 steps, not 4",
        ),
        ("(times 3 \"x.\")".to_owned(), 1, "6 steps, not 4"),
        (
            "\"x... x... x\"".to_owned(),
            3,
            "1 step, not 4, if those before",
        ),
        (
            "(bars \"\")".to_owned(),
            1,
            "an empty pattern: write \". . . .\" for a bar of rest",
        ),
    ] {
        let e = error(&snare(4, "", &steps));
        assert_eq!(
            (e.track.as_deref(), e.bar),
            (Some("snare"), Some(bar)),
            "{e}"
        );
        assert!(e.message.contains(says), "{steps}: {e}");
    }
    // Half a bar, twice, is a whole one.
    assert_eq!(plain(&snare(4, "", "(times 2 \"x.\")")), "x . x .");
}

/// The line and the column of the `¶` in a source, and the source without it.
fn marked(source: &str) -> (String, usize, usize) {
    let before = source.split('¶').next().unwrap();
    let line = before.split('\n').count();
    let column = before.split('\n').next_back().unwrap().chars().count() + 1;
    (source.replacen('¶', "", 1), line, column)
}

#[test]
fn a_mistake_is_reported_where_it_was_written() {
    let drum = |before: &str, steps: &str| {
        snare(4, before, steps).replace("(track", "; far\n; from it\n(track")
    };
    let line = |before: &str, notes: &str| {
        drum(before, notes)
            .replace("\"snare\") (steps", "\"synth\") (notes")
            .replace("\"snare\"", "\"line\"")
    };
    for (source, bar, says) in [
        // The engine's to say, by the step.
        (
            drum(
                "(define good \"x...\")\n(define f \"x.¶qx\")",
                "(bars (times 7 good) f)",
            ),
            8,
            "\"q\" at step 31: a step is",
        ),
        (
            drum("(define f \"é\")(define g \"x. ¶x*9 .\")", "(times 2 g)"),
            1,
            "\"x*9\" at step 3",
        ),
        (
            line(
                "(define f \"a1:3 ¶a1@200\")",
                "(bars \"a1:4\" (transpose 2 f))",
            ),
            2,
            "\"b1@200\" at step 8: the intensity",
        ),
        (
            line("(define f \"a1 a1 a1+c2 ¶a1+33\")", "f"),
            1,
            "\"a1+33\" at step 4: the same note",
        ),
        // The front's.
        (
            line("(define f \"a1:3 ¶h2\")", "(bars \"a1:4\" f)"),
            2,
            "\"h2\": a note is a name",
        ),
        (
            line(
                "(define f \"\n  a1:2\n  é ¶a8:2\")"
                    .replace("é ", "")
                    .as_str(),
                "(transpose 40 f)",
            ),
            1,
            "moved +40 semitones",
        ),
        (
            line("(define f \"a1:2000 ¶a1:2000\")", "f"),
            501,
            "over 512 bars",
        ),
        (
            drum("(define f ¶\"\")", "(bars \"x...\" f)"),
            2,
            "an empty pattern: write \". . . .\" for a bar of rest",
        ),
        (
            line("(define f ¶\"\")", "f"),
            1,
            "an empty pattern: write \".:4\" for a bar of rest",
        ),
        // The first word of the bar that is wrong.
        (
            drum(
                "(define good \"x...\") (define f \"¶x..\")",
                "(bars (times 7 good) f)",
            ),
            8,
            "3 steps",
        ),
        (
            drum("(define f \"x... .... ¶x.\")", "f"),
            3,
            "2 steps, not 4, if",
        ),
    ] {
        let (source, line, column) = marked(&source);
        let e = error(&source);
        assert_eq!(
            (e.line, e.column, e.bar),
            (Some(line), Some(column), Some(bar)),
            "{e}\n{source}"
        );
        assert!(e.track.is_some() && e.message.contains(says), "{e}");
    }
    // Slides: the engine lets only a `mono` track have them. Not the first
    // `a1~`, which is right.
    let (source, line, column) = marked(
        "(tempo 120)\n(steps-per-bar 4)\n(define f \"a1~ a1 ¶a1~ .\")\n\
         (track \"b\" (instrument \"synth\") (mono #t) (notes f))",
    );
    let e = error(&source);
    assert_eq!((e.line, e.column), (Some(line), Some(column)), "{e}");

    // Outside a pattern: what a function refused.
    for (source, says) in [
        ("(define n ¶0)\n\n(times n \"x\")", "a number from 1, not 0"),
        ("(define n ¶0.5)\n(transpose n \"a1\")", "whole semitones"),
        ("(bars \"x\"\n  ¶33)", "takes patterns, not 33"),
        ("(track ¶808 (instrument \"kick\"))", "a string, not 808"),
        (
            "(define gain ¶\"loud\")\n(track \"a\" (gain (+ gain 1)))",
            "loud",
        ),
    ] {
        let (source, line, column) = marked(source);
        let e = error(&source);
        assert_eq!((e.line, e.column), (Some(line), Some(column)), "{e}");
        assert!(e.message.contains(says), "{e}");
    }
    // What only the engine knows is wrong: at the value, or at the track if that
    // was computed or isn't there. A setting is at its value or its form.
    let score = |track: &str| format!("(tempo 120)\n(steps-per-bar 4)\n\n{track}");
    for (source, says) in [
        (
            score("(track \"a\"\n  (instrument ¶\"synths\") (notes \"a1:4\"))"),
            "`instrument`: unknown variant `synths`, expected one of",
        ),
        (
            score("(track \"a\" (instrument \"hat\")\n  (steps \"x...\") (pan ¶7))"),
            "`pan` must be",
        ),
        (
            score("(track \"a\" (instrument \"hat\")\n  (steps \"x...\") (gain ¶\"loud\"))"),
            "`gain`: invalid type: string",
        ),
        (
            score("(track \"a\" (instrument \"synth\")\n  (notes \"a1:4\") (pitch-drop ¶61))"),
            "`pitch-drop` must be",
        ),
        (
            score("(track \"a\" (instrument \"synth\") (mono #t)\n  (notes ¶\"a1+c2:4\"))"),
            "not chords",
        ),
        (
            score("(list 1\n  ¶(track \"a\" (instrument \"hat\") (steps \"x...\") (pan (+ 3 4))))"),
            "`pan` must be",
        ),
        (
            score("(list 1\n  ¶(track \"a\" (steps \"x...\")))"),
            "missing field `instrument`",
        ),
        (
            score("(track \"a\" (instrument \"hat\") (steps \"x...\") (pam ¶0))"),
            "`pam`",
        ),
        (
            "\n(tempo ¶900)\n(steps-per-bar 4)".into(),
            "`tempo` must be",
        ),
        (
            "(steps-per-bar 4)\n  ¶(tempo (* 9 100))".into(),
            "`tempo` must be",
        ),
        (
            "(steps-per-bar 4) (tempo ¶\"fast\")".into(),
            "`tempo`: invalid type",
        ),
        (
            "(steps-per-bar 4) (tempo 90)\n(swing ¶20)".into(),
            "`swing` must be",
        ),
        ("¶(steps-per-bar 4)".into(), "missing field `tempo`"),
        ("¶(tempo 90)".into(), "needs (steps-per-bar 16)"),
    ] {
        let (source, line, column) = marked(&source);
        let e = error(&source);
        assert_eq!((e.line, e.column), (Some(line), Some(column)), "{e}");
        assert!(e.message.contains(says), "{e}");
    }
    // One that was computed: the line of its form.
    let e = error(&snare(4, "", "(string-append \"x.\" \"q.\")"));
    assert_eq!((e.line, e.column, e.bar), (Some(4), None, Some(1)), "{e}");
}

#[test]
fn an_error_names_its_form() {
    let start = "(tempo 120)\n(steps-per-bar 4)\n";
    for (form, says) in [
        ("(define x (+ 1 nothing))", "unbound variable: nothing"),
        ("(track \"a\" (instrument \"kick\")", "never closed"),
        ("(track)", "a track is written (track"),
        ("(track \"a\" 3)", "a track is written (track"),
        ("(track 808 (instrument \"kick\"))", "a string, not 808"),
        ("(gain 0.5)", "unbound variable: gain"),
        ("(times \"x\" 3)", "(times 4 pattern)"),
        ("(times 0 \"x\")", "a number from 1, not 0"),
        ("(times 1/2 \"x\")", "a number from 1, not 1/2"),
        ("(transpose 0.5 \"a1\")", "whole semitones, not 1/2"),
        (
            "(transpose \"a1\")",
            "expected 2 argument(s), got 1: it is written (transpose -2 pattern)",
        ),
        (
            "(define p (bars))",
            "at least 1 argument(s), got 0: it is written",
        ),
        ("(bars \"x\" 3)", "takes patterns, not 3"),
        ("(tempo 100)", "`tempo` is given twice"),
        ("(swing)", "`swing` has no value"),
        ("(swing 50 60)", "`swing` takes one value"),
        ("(swing car)", "takes a number"),
    ] {
        let e = error(&format!("{start}\n; Here:\n{form}\n(track \"b\")"));
        assert_eq!(e.line, Some(5), "{form}: {e}");
        assert!(e.message.contains(says), "{form}: {e}");
        let head: String = form.chars().take(20).collect();
        assert!(e.form.as_ref().unwrap().starts_with(&head), "{e}");
    }
    // Bytes are counted from the start of the file, not of the form.
    let e = error(&format!("{start}(track \"a\""));
    assert!(e.message.contains(&format!("byte {}", start.len())), "{e}");
}

#[test]
fn an_error_in_a_track_names_it() {
    for (fields, says) in [
        ("(pitch_drop 3)", "`pitch_drop` is written `pitch-drop`"),
        ("(name \"b\")", "the name is written first"),
        ("(gain 1) (gain 1)", "`gain` is given twice"),
        ("(gain (bars \"a1\"))", "`gain` doesn't take a pattern"),
        ("(notes 33)", "`notes` takes a pattern, not 33"),
        ("(notes \"a1:4\" \"a1:4\")", "(bars ...)"),
        ("(steps (transpose 1 \"x...\"))", "`transpose` moves notes"),
        ("(notes \"a1:4 h2:4\")", "\"h2:4\": a note is a name"),
        ("(notes \"128:4\")", "a note is a name"),
        ("(notes \"a1:0\")", "the length"),
        ("(notes (transpose 90 \"a4:4\"))", "moved +90 semitones"),
        ("(notes \"a1:3000\")", "over 512 bars"),
        // The engine's own checks, with the names of here.
        (
            "(notes \"a1:4\") (pitch-time 0.1)",
            "`pitch-time` does nothing without `pitch-drop`",
        ),
        (
            "(notes \"a1:4\") (gain 3)",
            "`gain` must be between 0 and 2",
        ),
        (
            "(notes \"a1:4\") (duck \"my_kick\")",
            "no track is called \"my_kick\"",
        ),
        (
            "(notes \"a1:4\") (duck-amount 1)",
            "`duck-amount` does nothing without `duck`",
        ),
        ("(notes \"a1:4@200\")", "the intensity must be"),
        ("(steps \"x...\")", "`steps` doesn't apply"),
    ] {
        let source = format!(
            "(tempo 120)\n(steps-per-bar 4)\n(track \"a\" (instrument \"synth\") {fields})"
        );
        let e = error(&source);
        assert_eq!((e.track.as_deref(), e.line), (Some("a"), Some(3)), "{e}");
        assert!(e.message.contains(says), "{fields}: {e}");
    }
    let e =
        error("(tempo 120)\n(steps-per-bar 4)\n(track \"a\" (instrument \"kick\") (pitch-dorp 3))");
    assert!(
        e.message.contains("`pitch-dorp`") && e.message.contains("`pitch-drop`"),
        "{e}"
    );
    assert!(!e.message.contains('_'), "{e}");
}

#[test]
fn an_error_of_the_whole_score_has_the_names_of_here() {
    assert!(error("(tempo 120)").message.contains("(steps-per-bar 16)"));
    assert!(error("(steps-per-bar 4)").message.contains("tempo"));
    for n in ["0", "65", "1/2", "\"4\""] {
        let e = error(&format!("(steps-per-bar {n})"));
        assert!(
            e.message.contains("`steps-per-bar` must be from 1 to 64"),
            "{e}"
        );
        assert_eq!(e.line, Some(1));
    }
    let e = error("(tempo 120) (steps-per-bar 4) (beats-per-bar 17)");
    assert!(e.message.contains("`beats-per-bar` must be between"), "{e}");
}

// ---- what a score can't do ----

#[test]
fn a_score_gets_no_capability() {
    let start = "(tempo 120)\n(steps-per-bar 4)\n";
    let e = error(&format!("{start}(map-ref caps 'fs)"));
    assert!(e.line == Some(3), "{e}");
    song(&format!(
        "{start}(if (null? (map-keys caps)) 1 (error \"there are some\"))"
    ));
}

#[test]
fn a_score_that_never_ends_is_stopped() {
    let started = Instant::now();
    for forms in [
        "(let loop () (loop))",
        "(let loop ((all '())) (loop (cons 1 all)))",
        "(let loop ((n 0)) (bars \"x...\") (loop (+ n 1)))",
        // Twice as long at each of 60 steps.
        "(track \"a\" (instrument \"hat\")
           (steps (let loop ((n 0) (p \"x\")) (if (= n 60) p (loop (+ n 1) (bars p p))))))",
        "(let loop ((n 0) (p \"x...\")) (if (= n 900) p (loop (+ n 1) (times 1 p))))",
        "(track \"a\" (instrument \"hat\") (steps (times 4000000000 \"x\")))",
    ] {
        error(&format!("(tempo 120)\n(steps-per-bar 4)\n{forms}"));
    }
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// The cases of section 1 of Ashilla's `docs/research/host-functions.md`,
/// which the records that the front once kept in `state` let through.
#[test]
fn a_score_cannot_touch_what_the_front_reads() {
    let track = |notes: &str| format!("(track \"a\" (instrument \"synth\") (notes {notes}))");
    let score = |forms: &str| format!("(tempo 120)\n(steps-per-bar 4)\n{forms}");
    let good = song(&score(&track("(times 2 \"a1 .\")"))).to_string();

    // A pattern made by hand is only a vector.
    for forged in ["(vector '%pattern 0)", "(vector 'times 2 \"a1 .\")"] {
        let e = error(&score(&format!(
            "(define p (times 2 \"a1 .\"))\n{}",
            track(forged)
        )));
        assert!(e.message.contains("`notes` takes a pattern, not #("), "{e}");
        assert_eq!((e.line, e.track.as_deref()), (Some(4), Some("a")));
    }

    // One that was made can't be changed.
    for change in [
        "(vector-set! p 1 1)",
        "(vector-fill! p 1)",
        "(map-set! p 1 1)",
    ] {
        let e = error(&score(&format!(
            "(define p (times 2 \"a1 .\"))\n{change}\n{}",
            track("p")
        )));
        assert!(e.message.contains("got #<times>"), "{change}: {e}");
        assert_eq!(e.line, Some(4), "{e}");
    }

    // Nothing of the score is in `state`: there is nothing there to erase.
    let source = score(&format!(
        "{}\n(map-set! state '%items '())\n(for-each (lambda (k) (map-delete! state k)) (map-keys state))",
        track("(times 2 \"a1 .\")")
    ));
    assert_eq!(song(&source).to_string(), good);
    let e = error(&score("(if (null? (map-keys state)) (error \"empty\"))"));
    assert!(e.message.contains("empty"), "{e}");

    // Still so: a wrong value is found when the score is read, and by then no
    // `try` is waiting. Only the number of values is checked by the call.
    let e = error(&score("(try (times 0 \"x...\") (lambda (e) \"x...\"))"));
    assert!(e.message.contains("a number from 1, not 0"), "{e}");
    assert_eq!((e.line, e.column), (Some(3), Some(13)));
    let caught = track("(try (times \"a1 .\") (lambda (e) (times 2 \"a1 .\")))");
    assert_eq!(song(&score(&caught)).to_string(), good);
}

// ---- what the forms return ----

#[test]
fn what_any_form_returns_is_played() {
    let track = |name: &str| format!("(track \"{name}\" (instrument \"hat\") (steps \"x...\"))");
    let (a, b) = (track("a"), track("b"));
    for (forms, names) in [
        (format!("{a} {b}"), &["a", "b"][..]),
        // Kept, and returned by a later form, in its order.
        (
            format!("(define verse {a})\n(define chorus {b})\n(list chorus verse)"),
            &["b", "a"],
        ),
        (format!("(define verse {a}) {b} verse"), &["b", "a"]),
        (format!("(define all (list {a} {b})) all"), &["a", "b"]),
        // Lists in lists, and what is of no use to a score.
        (
            format!("(list 1 (list {a} \"x\" '()) (list {b}))"),
            &["a", "b"],
        ),
        (format!("(let ((t {a})) t)"), &["a"]),
        (format!("(define (f) {a}) (list (f) (f))"), &["a", "a"]),
        // A pattern may play nowhere.
        (
            format!("(times 2 \"x.\") (define p (bars \"x\")) (begin (bars \"x\") {a})"),
            &["a"],
        ),
        (format!("(define both (list (swing 60) {a})) both"), &["a"]),
    ] {
        let song = song(&format!("(list (tempo 120) (steps-per-bar 4))\n{forms}"));
        let found: Vec<&str> = song.tracks.iter().map(|t| &*t.name).collect();
        assert_eq!(found, names, "{forms}");
    }
}

#[test]
fn what_no_form_returns_is_an_error_where_it_was_made() {
    let start = "(tempo 120)\n(steps-per-bar 4)\n";
    let rest = "(instrument \"hat\") (steps \"x...\"))";
    for (forms, says) in [
        (
            format!("(define verse\n  ¶(track \"a\" {rest})"),
            "no form returns this track",
        ),
        (
            format!("(begin ¶(track \"a\" {rest} (track \"b\" {rest})"),
            "no form returns this track",
        ),
        // In a function, where the call is written.
        (
            format!("(define (drum name)\n  ¶(track name {rest})\n(for-each drum '(\"a\" \"b\"))"),
            "with `map`, not `for-each`",
        ),
        (
            format!("(vector ¶(track \"a\" {rest})"),
            "no form returns this track",
        ),
        (
            "(define s\n ¶(swing 60))".into(),
            "no form returns this `swing`",
        ),
        (
            "(begin ¶(swing 60) 1)".into(),
            "no form returns this `swing`",
        ),
        // The first of many.
        (
            format!("(define s ¶(swing 60)) (define a (track \"a\" {rest})"),
            "no form returns this `swing`",
        ),
        // Once is right, and twice is doubled.
        (
            format!("(define a ¶(track \"a\" {rest})\na\n(list a)"),
            "returned twice",
        ),
        (
            format!("(let ((a ¶(track \"a\" {rest})) (list a a))"),
            "returned twice",
        ),
    ] {
        let (source, line, column) = marked(&format!("{start}{forms}"));
        let e = error(&source);
        assert!(e.message.contains(says), "{e}\n{source}");
        assert_eq!(
            (e.line, e.column),
            (Some(line), Some(column)),
            "{e}\n{source}"
        );
        // Its form is the one that made it.
        assert!(e.form.is_some(), "{e}");
    }
    let e = error("(tempo 120)\n(steps-per-bar 4)\n(define t (tempo 90)) (list t)");
    assert!(e.message.contains("`tempo` is given twice"), "{e}");
}

/// A pattern used in many places is one use of its function.
#[test]
fn a_pattern_is_one_use_wherever_it_is_returned() {
    use Function::{Bars, Times};
    // The first `times` is the one that plays nowhere.
    let source = "(tempo 120)\n(steps-per-bar 4)\n(define lost (times 4 \"a1\"))
        (define two (times 2 \"a1 .\"))\n(define t (track \"b\" (notes (bars two two))))
        two\n(list t)";
    let song = song(&source.replace("(notes", "(instrument \"synth\") (notes"));
    assert_eq!(way(&song, 2), [(Bars, 1, 1), (Times, 2, 2)]);
    assert_eq!(way(&song, 6), [(Bars, 1, 2), (Times, 2, 2)]);
    // The track is of the form that made it.
    assert_eq!(
        song.tracks[0].at().start,
        source.find("(define t ").unwrap()
    );
}

/// Whatever the text: a score or an error with a message, never a panic.
#[test]
fn spoiled_scores_are_refused_or_read() {
    let pieces = [
        "(",
        ")",
        "\"",
        "'",
        "#",
        "|#",
        "#|",
        ";",
        "\n",
        "\\",
        "é",
        "*",
        "x*9",
        "a1",
        ":",
        "~",
        "+",
        "@",
        "bars",
        "(bars ",
        "(times 3 ",
        "(transpose -200 ",
        "0.1",
        "1/0",
        "-",
        "%track",
        "(%track 1)",
        "(%track \"a\" 3)",
        "(%track \"a\" (vector (bars \"x\")))",
        "(%track \"a\" (vector 'notes (tempo 3)))",
        "(list ",
        "(define a ",
        "define",
        "state",
        "(section \"a\" 2 ",
        "(section ",
        "(play \"hat\" ",
        "(play \"kick\" \"x...............\")",
        "(song verse ",
        "verse",
        "drop",
        "(song ",
    ];
    let examples = [
        "examples/tamborzao.airs",
        "examples/trap-hats.airs",
        "examples/song.airs",
    ]
    .map(read);
    // `SplitMix64`, as in the engine's fuzzer.
    let mut state = 0u64;
    let mut below = |n: usize| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    };
    let mut good = 0;
    for _ in 0..1_500 {
        let mut text: Vec<char> = examples[below(3)].chars().collect();
        for _ in 0..1 + below(3) {
            let at = below(text.len());
            let end = (at + below(6)).min(text.len());
            text.splice(at..end, pieces[below(pieces.len())].chars());
        }
        let text: String = text.into_iter().collect();
        match Song::read(&text) {
            Ok(song) => {
                good += 1;
                let again = Song::read(&song.to_string()).unwrap();
                assert_eq!(again.score(), song.score(), "{text}");
            }
            Err(e) => assert!(!e.message.trim().is_empty(), "{text}"),
        }
    }
    assert!(good > 50, "only {good} still good");
}

// ---- the repository ----

/// The blocks of `docs/score.md` in `.airs`, which is most of them whole.
#[test]
fn every_airs_score_in_the_docs_is_good() {
    let doc = read("docs/score.md");
    let blocks: Vec<&str> = doc
        .split("```")
        .skip(1)
        .step_by(2)
        .filter_map(|block| block.strip_prefix("scheme\n"))
        .collect();
    assert!(blocks.len() >= 2, "only {} blocks", blocks.len());
    for block in blocks {
        song(block);
    }
}

#[test]
fn the_engine_never_depends_on_ashilla() {
    let lock = read("Cargo.lock");
    let engine = lock
        .split("[[package]]")
        .find(|p| p.contains("name = \"airsteel-engine\""))
        .unwrap();
    assert!(engine.contains("fundsp"));
    assert!(!engine.contains("ashilla"));
}
