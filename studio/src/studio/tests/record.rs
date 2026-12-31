// SPDX-License-Identifier: GPL-3.0-or-later
//! Takes, with an engine that only notes what it is asked and says what the
//! test has it say.

use super::*;
use crate::take::Input;

const SONG: &str = r#"(tempo 120)
(steps-per-bar 4)
(track "hat" (instrument "hat")
  (steps (times 4 "x . x .")))
(track "voice" (instrument "sample")
  (file "old.wav") (steps "x . . ."))
"#;

fn mic() -> Input {
    Input {
        id: "mic".into(),
        name: "A microphone".into(),
        channels: 1,
        default: true,
        latency_ms: Some(2.0),
        volume: Some(100),
        muted: false,
    }
}

fn ssl() -> Input {
    Input {
        id: "ssl".into(),
        name: "SSL 2".into(),
        channels: 2,
        default: false,
        latency_ms: None,
        volume: Some(100),
        muted: false,
    }
}

/// A studio on a song, its engine, and the cursor on the hat.
fn studio(cx: &mut TestAppContext) -> (Hands<'_>, Ear) {
    let song = folder().join("teste.airs");
    std::fs::write(&song, SONG).unwrap();
    let mut hands = Hands::open(&song, cx);
    hands.show("hat");
    let ear = Ear::deaf(&mut hands);
    (hands, ear)
}

fn armed(id: &str, channels: &[u16], latency_ms: Option<f64>) -> Said {
    Said::Armed {
        source: (id.into(), channels.to_vec()),
        latency_ms,
    }
}

fn ended(file: Option<&str>, seconds: f64) -> Said {
    Said::Take {
        file: file.map(str::to_owned),
        seconds,
        peak: 0.5,
        slip_ms: 0.0,
    }
}

const FILE: &str = "./gravacoes/teste-1.wav";

/// The types of what the engine was asked, but for the ones of listening.
fn asked(ear: &mut Ear) -> Vec<Value> {
    ear.asked.try_iter().collect()
}

fn types(all: &[Value]) -> Vec<&str> {
    all.iter().map(|r| r["type"].as_str().unwrap()).collect()
}

/// From the key to the bar that counts in.
fn counts_in(hands: &mut Hands, ear: &mut Ear) -> Value {
    hands.press("ctrl-shift-space");
    assert_eq!(types(&asked(ear)), ["load", "inputs"]);
    hands.hear(Said::Inputs(vec![mic()]));
    let arm = asked(ear);
    assert_eq!(types(&arm), ["arm"]);
    assert_eq!(
        (&arm[0]["input"], &arm[0]["levels"]),
        (&"mic".into(), &true.into())
    );
    hands.hear(armed("mic", &[1], Some(2.0)));
    let record = asked(ear);
    assert_eq!(types(&record), ["record"]);
    record[0].clone()
}

impl Hands<'_> {
    fn bottom(&mut self) -> String {
        let says = self.studio.read_with(self.cx, |this, _| this.take_says());
        says.unwrap_or_else(|| self.says())
    }

    fn bar_and_step(&mut self) -> Option<(u64, u32)> {
        self.studio
            .read_with(self.cx, |this, _| this.session.position())
    }

    fn is_there(&mut self, what: &'static str) -> bool {
        self.cx.debug_bounds(what).is_some()
    }

    fn click_on(&mut self, what: &'static str) {
        let at = self.cx.debug_bounds(what).unwrap().center();
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }
}

fn track(steps: &str) -> String {
    format!(
        "\n(track \"take-1\"\n  (instrument \"sample\")\n  \
         (file \"gravacoes/teste-1.wav\")\n  (steps {steps}))\n"
    )
}

#[gpui::test]
fn a_take_becomes_a_track_and_one_undo_takes_it_out(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    let record = counts_in(&mut hands, &mut ear);
    assert_eq!(record["bar"], 1);
    assert_eq!(
        (&record["count_in"], &record["song"]),
        (&"click".into(), &"teste".into())
    );
    assert_eq!(
        hands.bottom(),
        "one bar counts in: into a new track, from bar 1"
    );
    assert!(hands.is_there("rec") && hands.is_there("take panel") && hands.is_there("meter"));

    hands.hear(Said::Recording(FILE.into()));
    let says = "recording gravacoes/teste-1.wav into a new track, from bar 1";
    assert_eq!(hands.bottom(), says);
    hands.hear(Said::Level {
        peak: 0.5,
        take: vec![0.5; 150],
    });
    // The file, as the engine would have left it.
    let file = hands.song().with_file_name("gravacoes").join("teste-1.wav");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "a take").unwrap();

    hands.press("escape");
    assert_eq!(types(&asked(&mut ear)), ["stop"]);
    assert_eq!(hands.text(), SONG, "not before it is all there");
    // In the middle of the second bar: all of it is kept.
    hands.hear(ended(Some(FILE), 3.0));
    let rests = "\". . . .\"";
    let taken = track(&format!("(bars \"x . . .\" (times 3 {rests}))"));
    let text = format!("{SONG}{taken}");
    assert_eq!(hands.text(), text);
    assert!(Song::read(&text).is_ok());
    assert_eq!(
        hands.bottom(),
        "gravacoes/teste-1.wav is in track \"take-1\", from bar 1"
    );
    assert!(!hands.is_there("rec"));
    // It goes to the engine by itself, as a gesture does.
    let loads = asked(&mut ear);
    assert_eq!(types(&loads), ["load"]);
    let last = loads[0]["score"]["track"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(last["file"], "gravacoes/teste-1.wav");

    hands.press("ctrl-z");
    assert_eq!(hands.text(), SONG);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "a take");
    hands.press("ctrl-shift-z");
    assert_eq!(hands.text(), text);
}

#[gpui::test]
fn it_starts_on_the_bar_after_the_one_that_plays(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    hands.press("ctrl-space");
    let load = asked(&mut ear);
    let id = load[0]["id"].as_u64().unwrap();
    let step = |bar| Said::Step { id, bar, step: 3 };
    hands.hear(step(1));
    hands.press("ctrl-shift-space");
    let id = asked(&mut ear)[0]["id"].as_u64().unwrap();
    hands.hear(Said::Inputs(vec![mic()]));
    // The music goes on while the input opens: a loop of four bars, the
    // second time.
    hands.hear(Said::Step {
        id,
        bar: 6,
        step: 1,
    });
    asked(&mut ear);
    hands.hear(armed("mic", &[1], Some(2.0)));
    assert_eq!(asked(&mut ear)[0]["bar"], 3);
    hands.hear(Said::Recording(FILE.into()));
    hands.hear(Said::Step {
        id,
        bar: 3,
        step: 1,
    });
    assert_eq!(hands.bar_and_step(), Some((3, 1)));
    hands.press("ctrl-shift-space");
    hands.hear(ended(Some(FILE), 2.0));
    let rests = "\". . . .\"";
    let steps = format!("(bars (times 2 {rests}) \"x . . .\" {rests})");
    assert_eq!(hands.text(), format!("{SONG}{}", track(&steps)));
}

#[gpui::test]
fn stopped_while_it_counts_in_it_writes_nothing(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    counts_in(&mut hands, &mut ear);
    hands.press("escape");
    assert_eq!(types(&asked(&mut ear)), ["stop"]);
    hands.hear(ended(None, 0.0));
    assert_eq!(hands.text(), SONG);
    assert!(hands.bottom().contains("nothing was recorded"));
    assert!(asked(&mut ear).is_empty());
    // The input is still open, and the next one counts in at once.
    hands.press("ctrl-shift-space");
    hands.hear(Said::Inputs(vec![mic()]));
    assert_eq!(types(&asked(&mut ear)), ["load", "inputs", "record"]);
    // `ctrl-space` ends a take too, and `esc` then closes the panel.
    hands.press("ctrl-space");
    assert_eq!(types(&asked(&mut ear)), ["stop"]);
    hands.hear(ended(None, 0.0));
    hands.press("escape");
    assert!(!hands.is_there("take panel"));
    assert_eq!(types(&asked(&mut ear)), ["disarm"]);
}

#[gpui::test]
fn on_a_sample_track_it_goes_there(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    hands.show("voice");
    counts_in(&mut hands, &mut ear);
    hands.hear(Said::Recording(FILE.into()));
    assert!(hands.bottom().contains("into track \"voice\", from bar 1"));
    hands.hear(ended(Some(FILE), 7.9));
    let voice = SONG
        .replace("old.wav", "gravacoes/teste-1.wav")
        .replace("\"x . . .\"", "(bars \"x . . .\" (times 3 \". . . .\"))");
    assert_eq!(hands.text(), voice);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SONG);
}

#[gpui::test]
fn what_is_wrong_with_the_input_is_told_before(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    let muted = Input {
        muted: true,
        ..mic()
    };
    hands.press("ctrl-shift-space");
    hands.hear(Said::Inputs(vec![muted.clone()]));
    hands.hear(armed("mic", &[1], Some(2.0)));
    assert!(
        hands
            .bottom()
            .starts_with("A microphone is muted in the system")
    );
    assert_eq!(
        types(&asked(&mut ear)),
        ["load", "inputs", "arm"],
        "it waits"
    );
    // Asked again, it is what one wants.
    hands.press("ctrl-shift-space");
    hands.hear(Said::Inputs(vec![muted]));
    assert_eq!(types(&asked(&mut ear)), ["load", "inputs", "record"]);
    hands.press("escape");
    hands.hear(ended(None, 0.0));

    let loud = Input {
        volume: Some(130),
        ..mic()
    };
    hands.press("ctrl-shift-space");
    hands.hear(Said::Inputs(vec![loud]));
    assert!(hands.bottom().contains("its volume in the system is 130%"));
}

/// Of the second input of the list, which has the numbers 2, 3 and 4.
#[gpui::test]
fn an_input_is_chosen_and_kept(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    counts_in(&mut hands, &mut ear);
    hands.press("escape");
    hands.hear(ended(None, 0.0));
    hands.click_on("input");
    hands.hear(Said::Inputs(vec![mic(), ssl()]));
    asked(&mut ear);
    hands.click_on("input 4");
    let arm = asked(&mut ear);
    assert_eq!(
        (types(&arm), &arm[0]["channels"]),
        (vec!["arm"], &vec![1, 2].into())
    );
    hands.click_on("count-in");
    hands.hear(armed("ssl", &[1, 2], None));
    let song = hands.song();
    hands.wait(2.0);
    hands.close();

    let mut hands = Hands::open(&song, cx);
    let mut ear = Ear::deaf(&mut hands);
    let take = |hands: &mut Hands, ear: &mut Ear| {
        hands.press("ctrl-shift-space");
        hands.hear(Said::Inputs(vec![mic(), ssl()]));
        hands.hear(armed("ssl", &[1, 2], None));
        let asked = asked(ear);
        let says = hands.bottom();
        hands.press("escape");
        hands.hear(ended(None, 0.0));
        (asked, says)
    };
    let (first, says) = take(&mut hands, &mut ear);
    assert_eq!(types(&first), ["load", "inputs", "arm", "record"]);
    assert_eq!(
        (&first[2]["input"], &first[3]["count_in"]),
        (&"ssl".into(), &"score".into())
    );
    assert!(says.ends_with("airsteel latency --input 2"), "{says}");
    // Once is enough.
    let (_, says) = take(&mut hands, &mut ear);
    assert!(!says.contains("latency"), "{says}");

    // Unplugged, the system's own takes its place, and that is said.
    hands.press("ctrl-shift-space");
    hands.hear(Said::Inputs(vec![mic()]));
    assert!(
        hands
            .bottom()
            .contains("ssl isn't there: this is A microphone")
    );
}

#[gpui::test]
fn what_cannot_be_recorded_or_written_says_so(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    // A mistake in the text: nothing to record over.
    hands.types("(");
    hands.press("ctrl-shift-space");
    assert!(asked(&mut ear).is_empty());
    assert!(hands.says().starts_with("line "), "{}", hands.says());
    hands.press("ctrl-z");

    // One made while it records: the take is safe, and the text as it was.
    asked(&mut ear);
    counts_in(&mut hands, &mut ear);
    hands.hear(Said::Recording(FILE.into()));
    hands.types("(");
    let text = hands.text();
    hands.hear(ended(Some(FILE), 2.0));
    assert_eq!(hands.text(), text);
    let says = hands.says();
    assert!(says.starts_with("gravacoes/teste-1.wav was recorded, and isn't in the text: line"));
    hands.press("ctrl-z");

    // Refused by the engine, there is no take, and the next one opens the
    // input again.
    asked(&mut ear);
    hands.press("ctrl-shift-space");
    hands.hear(Said::Inputs(vec![mic()]));
    hands.hear(Said::Error("the input isn't ready yet".into()));
    assert_eq!(
        types(&asked(&mut ear)),
        ["load", "inputs", "record", "stop"]
    );
    assert!(!hands.is_there("rec"));
    counts_in(&mut hands, &mut ear);
    // It ends in the middle.
    hands.hear(Said::Recording(FILE.into()));
    hands.hear(Said::Gone);
    let says = hands.says();
    assert!(
        says.ends_with("recorded until then is in gravacoes/teste-1.wav"),
        "{says}"
    );
    assert_eq!(hands.text(), SONG);
}

#[gpui::test]
fn a_silent_take_and_one_that_was_too_loud(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    for (peak, slip_ms, says) in [
        (0.0, 0.0, "it is silent: is the input muted?"),
        (
            1.0,
            0.0,
            "it was too loud for the input, and is cut at the top",
        ),
        (
            0.5,
            9.5,
            "some sound was lost: its end is 9.5 ms out of time",
        ),
    ] {
        hands.press("ctrl-shift-space");
        hands.hear(Said::Inputs(vec![mic()]));
        hands.hear(armed("mic", &[1], Some(2.0)));
        hands.hear(Said::Recording(FILE.into()));
        hands.hear(Said::Take {
            file: Some(FILE.into()),
            seconds: 1.0,
            peak,
            slip_ms,
        });
        assert!(hands.bottom().ends_with(says), "{}", hands.bottom());
        hands.press("ctrl-z");
        asked(&mut ear);
    }
}

/// The wave is where its bar is, and stays in the window.
#[gpui::test]
fn the_wave_grows_on_the_grid(cx: &mut TestAppContext) {
    let (mut hands, mut ear) = studio(cx);
    counts_in(&mut hands, &mut ear);
    let head = |hands: &mut Hands| {
        hands.studio.update(hands.cx, |this, cx| {
            this.head(2.0, cx.background_executor().now())
        })
    };
    assert_eq!(head(&mut hands), -1.0);
    hands.wait(1.0);
    assert!((head(&mut hands) + 0.5).abs() < 0.01);
    // However late it starts, it isn't in the bar before it.
    hands.wait(5.0);
    assert_eq!(head(&mut hands), 0.0);
    hands.hear(Said::Recording(FILE.into()));
    for _ in 0..100 {
        hands.hear(Said::Level {
            peak: 0.2,
            take: vec![0.2; 30],
        });
    }
    // 30 seconds, of bars of two.
    assert!((head(&mut hands) - 15.0).abs() < 1e-9);
}
