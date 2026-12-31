// SPDX-License-Identifier: GPL-3.0-or-later
//! The gestures and the typing, as the window gets them, and their undo; and
//! what is there when a song is opened again. The window is GPUI's own for
//! tests: it is only in memory, and no desktop hears of it.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;

use airsteel::Song;
use airsteel_history::Who;
use gpui::{Point, TestAppContext, VisualTestContext};
use gpui_component::Root;
use serde_json::Value;

use super::*;

mod record;

const SOURCE: &str = r#"(tempo 120)
(steps-per-bar 8)
(define beat "X . x*3 .  . o . .") ; as it was
(define line "a2:2@120 . c3@60 e3:2@30 .:2")

(track "hat" (instrument "hat")
  (steps (bars beat ". . . .  . . . ." beat)))
(track "bass" (instrument "synth")
  (notes (bars line (transpose 12 line))))
(track "lead" (instrument "synth") (mono #t)
  (notes "a2:4 .:4"))
"#;

/// A studio, and hands on it.
struct Hands<'a> {
    studio: Entity<Studio>,
    cx: &'a mut VisualTestContext,
}

/// An empty folder, of the test that asks.
fn folder() -> PathBuf {
    let test = std::thread::current().name().unwrap().replace("::", "-");
    let target = std::env::current_exe().unwrap();
    let folder = target.ancestors().nth(3).unwrap().join("tmp").join(test);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

impl<'a> Hands<'a> {
    /// On a new song, with the notes open.
    fn on(cx: &'a mut TestAppContext) -> Self {
        let song = folder().join("a.airs");
        std::fs::write(&song, SOURCE).unwrap();
        let mut hands = Self::open(&song, cx);
        hands.press("ctrl-r");
        hands
    }

    fn open(song: &Path, cx: &'a mut TestAppContext) -> Self {
        let text = std::fs::read_to_string(song).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            theme::set(cx);
            cx.bind_keys(keys());
        });
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let studio = cx.new(|cx| Studio::new(song.to_owned(), text, window, cx));
            made = Some(studio.clone());
            Root::new(studio, window, cx)
        });
        let studio = made.unwrap();
        cx.run_until_parked();
        Self { studio, cx }
    }

    /// Without asking about what isn't saved.
    fn close(self) {
        let gone = self.studio.downgrade();
        // What nobody holds is let go of when the window's update ends.
        drop(self.studio);
        self.cx.update(|window, _| window.remove_window());
        self.cx.run_until_parked();
        gone.assert_released();
    }

    /// Letter by letter.
    fn types(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn wait(&mut self, seconds: f32) {
        self.cx
            .executor()
            .advance_clock(Duration::from_secs_f32(seconds));
        self.cx.run_until_parked();
    }

    fn unsaved(&mut self) -> bool {
        self.studio.read_with(self.cx, |this, _| this.unsaved)
    }

    /// What the list of versions shows: who, and whether it is of this session.
    fn listed(&mut self) -> Vec<(Who, bool)> {
        self.studio.read_with(self.cx, |this, _| {
            let list = this.versions.list();
            let of_last = |session: &str| session == list[0].session;
            list.iter().map(|v| (v.who, of_last(&v.session))).collect()
        })
    }

    /// The notes of a track, by the cursor in the code.
    fn show(&mut self, track: &str) {
        let at = self.text().find(&format!("(track {track:?}")).unwrap() + 2;
        self.studio.update_in(self.cx, |this, window, cx| {
            this.editor.update(cx, |editor, cx| {
                editor.focus(window, cx);
                editor.set_selected_range(at..at, cx);
            });
        });
        self.cx.run_until_parked();
    }

    fn text(&mut self) -> String {
        let text = |this: &Studio, cx: &gpui::App| this.editor.read(cx).value().to_string();
        self.studio.read_with(self.cx, text)
    }

    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.cx.simulate_keystrokes(key);
            self.let_go(key);
        }
        self.cx.run_until_parked();
    }

    /// The letter of a shortcut goes up, `alt` or `ctrl` being up already.
    fn let_go(&mut self, keys: &str) {
        let mut keystroke = Keystroke::parse_with_os(keys, gpui::OperatingSystem::Linux).unwrap();
        keystroke.modifiers = Modifiers::default();
        self.cx.simulate_event(KeyUpEvent { keystroke });
    }

    /// The middle of a step, and of a pitch in the roll.
    fn at(&mut self, step: u32, pitch: u8) -> Point<Pixels> {
        self.studio.update_in(self.cx, |this, window, _| {
            let bounds = this.notes_bounds(window);
            let (_, _, layout) = this.laid_out(view(bounds)).unwrap();
            let scroll = this.scrolled(&layout);
            let rect = layout.rect(step, 1, pitch).unwrap();
            let x = rect.x + rect.w / 2.0 - scroll.0;
            let y = rect.y + rect.h / 2.0 - scroll.1;
            bounds.origin + point(px(x), px(y))
        })
    }

    /// Presses at the first, goes over the others, and lets go.
    fn stroke(&mut self, over: &[(u32, u8)], button: MouseButton, keys: Modifiers) {
        let mut at = self.at(over[0].0, over[0].1);
        self.cx.simulate_mouse_down(at, button, keys);
        for (step, pitch) in &over[1..] {
            at = self.at(*step, *pitch);
            self.cx.simulate_mouse_move(at, button, keys);
        }
        self.cx.simulate_mouse_up(at, button, keys);
        self.cx.run_until_parked();
    }

    fn click(&mut self, step: u32, pitch: u8) {
        self.stroke(&[(step, pitch)], MouseButton::Left, Modifiers::default());
    }

    fn says(&mut self) -> String {
        self.studio.read_with(self.cx, |this, _| {
            let trouble = this.trouble.as_ref().map(|(why, _)| why.to_string());
            let said = this.notes.said.as_ref().map(|(said, _)| said.to_string());
            let news = this.news.as_ref().map(|news| news.to_string());
            trouble.or(said).or(news).unwrap_or_default()
        })
    }

    /// The text is the first one with `old` written `new`; one undo gives the
    /// first back, to the byte, and a redo the other.
    fn wrote(&mut self, old: &str, new: &str) {
        let changed = SOURCE.replace(old, new);
        assert_ne!(changed, SOURCE);
        assert_eq!(self.text(), changed);
        assert!(Song::read(&changed).is_ok());
        self.press("ctrl-z");
        assert_eq!(self.text(), SOURCE);
        self.press("ctrl-shift-z");
        assert_eq!(self.text(), changed);
        self.press("ctrl-z");
        assert_eq!(self.text(), SOURCE);
    }
}

const CAME_BACK: &str = "not saved the last time: ctrl-enter plays it, ctrl-s saves it";
const BEAT: &str = "X . x*3 .  . o . .";

#[gpui::test]
fn a_click_on_the_grid(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    let shift = Modifiers::shift();
    hands.click(1, 0);
    hands.wrote(BEAT, "X x x*3 .  . o . .");
    hands.click(0, 0);
    hands.wrote(BEAT, ". . x*3 .  . o . .");
    hands.stroke(&[(3, 0)], MouseButton::Left, shift);
    hands.wrote(BEAT, "X . x*3 o  . o . .");
    hands.stroke(&[(5, 0)], MouseButton::Left, shift);
    hands.wrote(BEAT, "X . x*3 .  . . . .");
    hands.stroke(&[(0, 0)], MouseButton::Right, Modifiers::default());
    hands.wrote(BEAT, ". . x*3 .  . o . .");
    // Three clicks are three, each with its undo.
    for beat in ["x", "X", "."] {
        hands.click(6, 0);
        let new = format!("X . x*3 .  . o {beat} .");
        assert_eq!(hands.text(), SOURCE.replace(BEAT, &new));
    }
    hands.press("ctrl-z ctrl-z ctrl-z");
    assert_eq!(hands.text(), SOURCE);
}

#[gpui::test]
fn a_roll_is_replaced_and_comes_back(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    hands.click(2, 0);
    assert_eq!(hands.says(), "x*3 was replaced by X: undo brings it back");
    hands.wrote(BEAT, "X . X .  . o . .");
    assert_eq!(hands.says(), "");
    hands.stroke(&[(2, 0)], MouseButton::Right, Modifiers::default());
    assert_eq!(hands.says(), "x*3 was replaced by .: undo brings it back");
    hands.wrote(BEAT, "X . . .  . o . .");
}

#[gpui::test]
fn a_stroke_over_the_grid_is_one_undo(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    let plain = Modifiers::default();
    // From one end to the other at once: no step is jumped over.
    hands.stroke(&[(1, 0), (7, 0)], MouseButton::Left, plain);
    hands.wrote(BEAT, "X x x x  x x x x");
    hands.stroke(
        &[(1, 0), (4, 0), (2, 0)],
        MouseButton::Left,
        Modifiers::shift(),
    );
    hands.wrote(BEAT, "X o o o  o o . .");
    // In the third bar, which is the first again: its steps are changed there.
    hands.stroke(&[(17, 0), (19, 0)], MouseButton::Left, plain);
    hands.wrote(BEAT, "X x x x  . o . .");
    // Down, from a string to another.
    hands.stroke(&[(3, 0), (11, 0)], MouseButton::Left, plain);
    let changed = SOURCE.replace(BEAT, "X . x*3 x  . o . .");
    let changed = changed.replace(". . . .  . . . .", ". . . x  . . . .");
    assert_eq!(hands.text(), changed);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
}

#[gpui::test]
fn a_chord_by_mouse(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("bass");
    // `a2` lasts two steps: at its start, a chord as long.
    hands.click(0, 49);
    hands.wrote("a2:2@120", "a2+c#3:2@120");
    // An octave up, where the line is used again.
    hands.click(8, 61);
    hands.wrote("a2:2@120", "a2+c#3:2@120");
    // In its middle, nothing.
    hands.click(1, 49);
    assert_eq!(hands.text(), SOURCE);
    assert!(hands.says().starts_with("another note sounds there"));

    // Built, and taken apart: the key takes the note that was clicked.
    hands.click(0, 49);
    assert_eq!(hands.says(), "");
    hands.click(0, 52);
    let chord = |hands: &mut Hands, word: &str| {
        assert_eq!(hands.text(), SOURCE.replace("a2:2@120", word));
    };
    chord(&mut hands, "a2+c#3+e3:2@120");
    hands.click(0, 49);
    hands.press("delete");
    chord(&mut hands, "a2+e3:2@120");
    hands.stroke(&[(0, 45)], MouseButton::Right, Modifiers::default());
    chord(&mut hands, "e3:2@120");
    hands.press("ctrl-z ctrl-z ctrl-z ctrl-z");
    assert_eq!(hands.text(), SOURCE);
}

#[gpui::test]
fn a_mono_track_has_no_chords(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("lead");
    hands.click(0, 49);
    assert_eq!(hands.says(), "this track is mono: one note at a time");
    assert_eq!(hands.text(), SOURCE);
    hands.click(4, 49);
    hands.wrote("a2:4 .:4", "a2:4 c#3 .:3");
}

#[gpui::test]
fn the_gestures_of_the_roll_and_their_undo(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("bass");
    let plain = Modifiers::default();
    hands.stroke(&[(3, 48), (2, 50)], MouseButton::Left, plain);
    hands.wrote("@120 . c3@60 e3", "@120 d3@60 . e3");
    hands.click(6, 48);
    hands.wrote("@30 .:2", "@30 c3 .");
    hands.stroke(&[(3, 48)], MouseButton::Right, plain);
    hands.wrote(". c3@60 e3", ".:2 e3");
}

/// Gestures by chance, at the window: each leaves a score that can be read,
/// and as many undos as there were changes give the first text back.
#[gpui::test]
fn any_gestures_can_all_be_undone(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut seed = 5u64;
    let mut below = |n: u32| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as u32 % n
    };
    let mut changes = 0;
    for _ in 0..12 {
        let mut texts = vec![SOURCE.to_owned()];
        for _ in 0..12 {
            let track = ["hat", "bass", "lead"][below(3) as usize];
            hands.show(track);
            let steps = if track == "lead" { 8 } else { 16 };
            let over: Vec<(u32, u8)> = (0..1 + below(3))
                .map(|_| match track {
                    "hat" => (below(steps), 0),
                    _ => (below(steps), 45 + below(8) as u8),
                })
                .collect();
            let button = [MouseButton::Left, MouseButton::Left, MouseButton::Right];
            let keys = [Modifiers::default(), Modifiers::shift(), Modifiers::alt()];
            hands.stroke(&over, button[below(3) as usize], keys[below(3) as usize]);
            let text = hands.text();
            if let Err(e) = Song::read(&text) {
                panic!("{track} {over:?}: {e}\n{text}");
            }
            if texts.last() != Some(&text) {
                texts.push(text);
            }
        }
        changes += texts.len() - 1;
        while let Some(text) = texts.pop() {
            assert_eq!(hands.text(), text);
            if !texts.is_empty() {
                hands.press("ctrl-z");
            }
        }
    }
    // Many fall where there is nothing to do.
    assert!(changes > 50, "{changes}");
}

#[gpui::test]
fn typing_in_one_go_is_one_undo(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    let start = hands.text();
    hands.types("abc");
    let abc = hands.text();
    // A pause, a new line, another place, the other way: each is another.
    hands.wait(3.0);
    hands.types("de");
    let de = hands.text();
    hands.press("enter");
    let enter = hands.text();
    hands.types("fg");
    let fg = hands.text();
    hands.press("left right");
    hands.types("h");
    let h = hands.text();
    hands.press("backspace backspace");
    assert_ne!(hands.text(), h);
    for before in [&h, &fg, &enter, &de, &abc, &start] {
        hands.press("ctrl-z");
        assert_eq!(&hands.text(), before);
    }
    hands.press("ctrl-z");
    assert_eq!(hands.text(), start);
    for after in [&abc, &de, &enter, &fg, &h] {
        hands.press("ctrl-y");
        assert_eq!(&hands.text(), after);
    }
}

#[gpui::test]
fn typing_after_a_gesture_is_not_part_of_it(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    hands.click(1, 0);
    let clicked = hands.text();
    hands.show("hat");
    hands.types("x");
    hands.press("ctrl-z");
    assert_eq!(hands.text(), clicked);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
}

/// The field of the search has an undo of its own.
#[gpui::test]
fn undo_in_the_search_leaves_the_code_alone(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    hands.types("abc");
    let typed = hands.text();
    hands.press("ctrl-f");
    hands.types("kick");
    assert_eq!(hands.text(), typed);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), typed);
}

#[gpui::test]
fn a_song_opened_again_has_its_undo(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands
        .studio
        .read_with(hands.cx, |this, _| this.path.clone());
    hands.show("hat");
    hands.click(1, 0);
    let clicked = hands.text();
    hands.press("ctrl-s");
    hands.show("hat");
    hands.types("abc");
    let typed = hands.text();
    assert!(hands.unsaved());
    hands.close();

    let mut hands = Hands::open(&song, cx);
    assert_eq!(hands.text(), typed);
    assert!(hands.unsaved());
    assert_eq!(hands.says(), CAME_BACK);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), clicked);
    assert!(!hands.unsaved());
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
    hands.press("ctrl-shift-z ctrl-s");
    assert_eq!(hands.says(), "");
    hands.close();

    // Something else writes it while it is closed.
    let theirs = SOURCE.replace("(tempo 120)", "(tempo 90)");
    std::fs::write(&song, &theirs).unwrap();
    let mut hands = Hands::open(&song, cx);
    assert_eq!(hands.text(), theirs);
    assert!(!hands.unsaved());
    assert!(hands.says().contains("changed outside"));
    hands.press("ctrl-z");
    assert_eq!(hands.text(), clicked);
}

/// What was read from the file still knows its words, in the text that wasn't
/// saved.
#[gpui::test]
fn what_plays_is_the_file_and_not_what_came_back(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands
        .studio
        .read_with(hands.cx, |this, _| this.path.clone());
    hands.studio.update_in(hands.cx, |this, _, cx| {
        this.editor
            .update(cx, |editor, cx| editor.set_selected_range(0..0, cx));
    });
    hands.types("; ab");
    hands.press("enter");
    hands.close();
    let mut hands = Hands::open(&song, cx);
    let text = hands.text();
    assert!(text.starts_with("; ab\n"));
    hands.studio.update(hands.cx, |this, _| {
        for read in [
            this.session.now().cloned(),
            this.session.give().map(|g| g.1.clone()),
        ] {
            let read = read.unwrap();
            let word = &read.pattern(1).unwrap().words[0];
            assert_eq!(&text[read.place(word).unwrap()], "a2:2@120");
        }
    });
}

#[gpui::test]
fn every_save_is_a_version_to_go_back_to(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands
        .studio
        .read_with(hands.cx, |this, _| this.path.clone());
    hands.show("hat");
    hands.press("ctrl-shift-h");
    assert!(hands.listed().is_empty());
    hands.click(1, 0);
    let first = hands.text();
    hands.press("ctrl-s");
    hands.click(3, 0);
    let second = hands.text();
    hands.press("ctrl-s");
    // What the file had before there was a history is one too.
    let [you, outside] = [(Who::Person, true), (Who::Outside, true)];
    assert_eq!(hands.listed(), [you, you, outside]);

    // The second row is the first save.
    let row = hands.cx.debug_bounds("version 1").unwrap().center();
    hands.cx.simulate_click(row, Modifiers::default());
    hands.cx.run_until_parked();
    assert_eq!(hands.text(), first);
    assert!(hands.unsaved());
    assert!(hands.says().contains("undo leaves it"));
    assert_eq!(std::fs::read_to_string(&song).unwrap(), second);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), second);
    hands.press("ctrl-shift-z ctrl-s");
    assert_eq!(hands.text(), first);
    assert_eq!(hands.listed().len(), 4);
    hands.press("ctrl-shift-h");
    assert!(hands.cx.debug_bounds("version 1").is_none());
}

#[gpui::test]
fn what_was_written_over_is_a_version_and_an_undo_away(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands
        .studio
        .read_with(hands.cx, |this, _| this.path.clone());
    hands.show("hat");
    hands.types("; mine");
    let mine = hands.text();
    std::fs::write(&song, "(tempo 90)\n").unwrap();
    hands.press("ctrl-s");
    assert!(hands.says().contains("the file has changed on disk"));
    assert_eq!(std::fs::read_to_string(&song).unwrap(), "(tempo 90)\n");
    hands.press("ctrl-s ctrl-shift-h");
    assert_eq!(std::fs::read_to_string(&song).unwrap(), mine);
    assert_eq!(
        hands.listed()[..2],
        [(Who::Person, true), (Who::Outside, true)]
    );
    hands.press("ctrl-z");
    assert_eq!(hands.text(), "(tempo 90)\n");
    hands.press("ctrl-z");
    assert_eq!(hands.text(), mine);
}

#[gpui::test]
fn with_no_history_it_says_so_once_and_goes_on(cx: &mut TestAppContext) {
    let song = folder().join("a.airs");
    std::fs::write(&song, SOURCE).unwrap();
    std::fs::write(song.with_file_name(".airsteel"), "in the way").unwrap();
    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    hands.show("hat");
    hands.click(1, 0);
    let typed = hands.text();
    // The disk has its own clock.
    std::thread::sleep(Duration::from_millis(300));
    hands.wait(1.5);
    let said = hands.says();
    assert!(
        said.starts_with("undo and versions are not being kept"),
        "{said}"
    );
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
    hands.press("ctrl-y ctrl-s");
    assert_eq!(std::fs::read_to_string(&song).unwrap(), typed);
    // Not again.
    hands.types("b");
    std::thread::sleep(Duration::from_millis(300));
    hands.wait(1.5);
    assert_eq!(hands.says(), "");
    let ready = |this: &mut Studio, _: &mut Context<Studio>| this.session.play();
    assert!(hands.studio.update(hands.cx, ready));
}

/// The engine, as the studio sees it: what it was asked, and what it says.
struct Ear {
    asked: Receiver<Value>,
    /// Those loaded, with their first track's steps.
    last: Option<(u64, String)>,
}

impl Ear {
    fn deaf(hands: &mut Hands) -> Self {
        let (engine, asked) = Engine::deaf();
        hands
            .studio
            .update(hands.cx, |this, _| this.engine = Some(engine));
        Self { asked, last: None }
    }

    /// The studio plays, and the first step is heard.
    fn on(hands: &mut Hands) -> Self {
        let mut ear = Self::deaf(hands);
        hands.press("ctrl-space");
        assert_eq!(ear.loads().len(), 1);
        ear.bar(hands);
        ear
    }

    /// The steps of the first track, of each score that came since.
    fn loads(&mut self) -> Vec<String> {
        let loads = self.asked.try_iter().filter(|r| r["type"] == "load");
        let loads: Vec<_> = loads
            .map(|load| {
                let steps = load["score"]["track"][0]["steps"].as_str().unwrap();
                (load["id"].as_u64().unwrap(), steps.to_owned())
            })
            .collect();
        self.last = loads.last().cloned().or(self.last.take());
        loads.into_iter().map(|(_, steps)| steps).collect()
    }

    /// The next bar starts, with the last score loaded.
    fn bar(&mut self, hands: &mut Hands) {
        let id = self.last.as_ref().unwrap().0;
        hands.hear(Said::Step {
            id,
            bar: 1,
            step: 1,
        });
    }
}

impl Hands<'_> {
    fn hear(&mut self, said: Said) {
        self.studio
            .update_in(self.cx, |this, window, cx| this.hear(said, window, cx));
        self.cx.run_until_parked();
    }

    /// What the top bar says of what is here, saved and heard.
    fn standing(&mut self) -> &'static str {
        self.studio
            .read_with(self.cx, |this, _| this.standing(false).unwrap_or(""))
    }

    fn song(&mut self) -> PathBuf {
        self.studio.read_with(self.cx, |this, _| this.path.clone())
    }

    fn on_disk(&mut self) -> String {
        std::fs::read_to_string(self.song()).unwrap()
    }

    fn cursor(&mut self, at: usize) {
        self.studio.update_in(self.cx, |this, window, cx| {
            this.editor.update(cx, |editor, cx| {
                editor.focus(window, cx);
                editor.set_selected_range(at..at, cx);
            });
        });
        self.cx.run_until_parked();
    }
}

/// What the engine gets for the first track, with this beat.
fn engine_steps(beat: &str) -> String {
    let song = Song::read(&SOURCE.replace(BEAT, beat)).unwrap();
    let steps = &song.to_json()["track"][0]["steps"];
    steps.as_str().unwrap().to_owned()
}

const HERE: &str = "unsaved \u{b7} plays this";
const SAVED: &str = "unsaved \u{b7} plays the file";
const OLDER: &str = "unsaved \u{b7} plays an older text";

#[gpui::test]
fn a_gesture_is_heard_and_not_saved(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    hands.show("hat");
    assert_eq!(hands.standing(), "");
    hands.click(1, 0);
    assert_eq!(ear.loads(), [engine_steps("X x x*3 .  . o . .")]);
    // Until its bar, the old one plays.
    assert_eq!(hands.standing(), SAVED);
    ear.bar(&mut hands);
    assert_eq!(hands.standing(), HERE);
    assert_eq!(hands.on_disk(), SOURCE);

    // The whole beat cleared, in one stroke: it goes when the button is up.
    let (first, last) = (hands.at(0, 0), hands.at(7, 0));
    let (left, keys) = (MouseButton::Left, Modifiers::default());
    hands.click(0, 0);
    assert_eq!(ear.loads(), [engine_steps(". x x*3 .  . o . .")]);
    hands.press("ctrl-z");
    ear.loads();
    hands.cx.simulate_mouse_down(first, left, keys);
    hands.cx.simulate_mouse_move(last, left, keys);
    hands.cx.run_until_parked();
    assert!(hands.text().contains("\". . . .  . . . .\")"));
    assert!(ear.loads().is_empty(), "half a gesture");
    hands.cx.simulate_mouse_up(last, left, keys);
    hands.cx.run_until_parked();
    assert_eq!(ear.loads(), [engine_steps(". . . .  . . . .")]);

    hands.press("ctrl-s");
    assert_eq!(ear.loads().len(), 1);
    ear.bar(&mut hands);
    assert_eq!(hands.standing(), "");
    assert!(hands.on_disk().contains("\". . . .  . . . .\")"));
}

#[gpui::test]
fn the_roll_is_heard_by_itself_too(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    hands.show("bass");
    let plain = Modifiers::default();
    // Dragged, added, a chord, deleted with the button and with the key.
    hands.stroke(&[(3, 48), (2, 50)], MouseButton::Left, plain);
    assert_eq!(ear.loads().len(), 1);
    hands.click(6, 48);
    assert_eq!(ear.loads().len(), 1);
    hands.click(0, 49);
    assert_eq!(ear.loads().len(), 1);
    hands.stroke(&[(0, 49)], MouseButton::Right, plain);
    assert_eq!(ear.loads().len(), 1);
    hands.click(0, 45);
    assert!(ear.loads().is_empty(), "nothing changed");
    hands.press("delete");
    assert_eq!(ear.loads().len(), 1);
    // Refused, nothing goes.
    hands.show("lead");
    hands.click(0, 49);
    assert!(ear.loads().is_empty());
}

#[gpui::test]
fn why_a_drag_stopped_stays_when_it_is_sent(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    hands.show("bass");
    // With no rest at the end, what comes after has nowhere to go.
    hands.click(6, 48);
    hands.click(7, 48);
    ear.loads();
    let over = [(3, 48), (3, 50), (5, 48)];
    hands.stroke(&over, MouseButton::Left, Modifiers::alt());
    let said = hands.says();
    assert!(ear.loads().is_empty(), "it is back where it began");
    assert!(said.starts_with("what comes after can't move"), "{said}");
    // Until something else is done.
    hands.show("bass");
    hands.types(" ");
    assert_eq!(hands.says(), "");
}

#[gpui::test]
fn typing_waits_for_ctrl_enter(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    // After the first X, a step in place of the rest: valid at the end.
    let at = SOURCE.find(BEAT).unwrap() + 2;
    hands.cursor(at + 1);
    hands.press("backspace");
    hands.types("x");
    assert!(ear.loads().is_empty());
    assert_eq!(hands.standing(), SAVED);
    let lines = hands.text().lines().count();
    hands.press("ctrl-enter");
    assert_eq!(ear.loads(), [engine_steps("X x x*3 .  . o . .")]);
    assert_eq!(hands.text().lines().count(), lines, "no new line");
    ear.bar(&mut hands);
    assert_eq!(hands.standing(), HERE);
    assert_eq!(hands.on_disk(), SOURCE);
    // More typing, over what plays and isn't saved.
    hands.types(" ");
    assert_eq!(hands.standing(), OLDER);
    assert!(ear.loads().is_empty());
    // From the notes, the key does the same.
    hands.press("ctrl-shift-r ctrl-enter");
    assert_eq!(ear.loads().len(), 1);
}

#[gpui::test]
fn a_mistake_keeps_the_music(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    let at = SOURCE.find(BEAT).unwrap();
    hands.cursor(at);
    hands.types("q");
    assert_eq!(hands.says(), "", "half a word is no mistake");
    // With the key, with a gesture somewhere else, and with a save.
    hands.press("ctrl-enter");
    let said = hands.says();
    assert!(said.contains("line 3, column 15"), "{said}");
    hands.show("bass");
    let text = hands.text();
    hands.click(6, 48);
    assert_eq!(hands.text(), text);
    assert!(hands.says().contains("line 3, column 15"));
    hands.press("ctrl-s");
    assert!(hands.says().contains("line 3, column 15"));
    assert!(ear.loads().is_empty());
    assert_eq!(hands.standing(), "saved \u{b7} plays an older text");
    let marked = hands
        .studio
        .read_with(hands.cx, |this, _| this.trouble.as_ref().unwrap().1);
    assert_eq!(marked, Some(at));
    assert!(
        hands
            .studio
            .read_with(hands.cx, |this, _| this.session.is_playing())
    );
    // Right again, it goes when it is asked for.
    hands.cursor(at + 1);
    hands.press("backspace");
    assert_eq!(hands.says(), "");
    assert!(ear.loads().is_empty());
    hands.press("ctrl-enter");
    assert_eq!(ear.loads().len(), 1);
}

/// A sample that isn't there, say: only the engine finds out.
#[gpui::test]
fn what_the_engine_refuses_does_not_play(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    let old = ear.last.clone().unwrap().0;
    hands.show("hat");
    hands.click(1, 0);
    assert_eq!(ear.loads().len(), 1);
    hands.hear(Said::Error("no such sample".into()));
    let (id, bar, step) = (old, 2, 1);
    hands.hear(Said::Step { id, bar, step });
    assert_eq!(hands.says(), "the engine: no such sample");
    assert_eq!(hands.standing(), SAVED);
}

#[gpui::test]
fn undo_redo_and_versions_are_heard(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    let clicked = engine_steps("X x x*3 .  . o . .");
    let first = engine_steps(BEAT);
    hands.show("hat");
    hands.click(1, 0);
    assert_eq!(ear.loads(), [clicked.as_str()]);
    hands.press("ctrl-z");
    assert_eq!(ear.loads(), [first.as_str()]);
    ear.bar(&mut hands);
    assert_eq!(hands.standing(), "");
    hands.press("ctrl-shift-z");
    assert_eq!(ear.loads(), [clicked.as_str()]);
    hands.press("ctrl-z ctrl-z");
    assert_eq!(ear.loads(), [first.as_str()], "there was one to undo");

    // From the code, what was typed is undone the same way.
    hands.press("ctrl-shift-z ctrl-s ctrl-shift-h");
    ear.loads();
    hands.cursor(0);
    hands.types("; a");
    assert!(ear.loads().is_empty());
    hands.press("ctrl-z");
    assert_eq!(ear.loads(), [clicked.as_str()]);

    // The second row is what the file had at first.
    let row = hands.cx.debug_bounds("version 1").unwrap().center();
    hands.cx.simulate_click(row, Modifiers::default());
    hands.cx.run_until_parked();
    assert_eq!(hands.text(), SOURCE);
    assert_eq!(ear.loads(), [first.as_str()]);
    assert_ne!(hands.on_disk(), SOURCE);
    hands.press("ctrl-z");
    assert_eq!(ear.loads(), [clicked.as_str()]);
}

#[gpui::test]
fn what_came_back_waits_to_be_asked_for(cx: &mut TestAppContext) {
    let clicked = engine_steps("X x x*3 .  . o . .");
    let mut hands = Hands::on(cx);
    let song = hands.song();
    hands.show("hat");
    hands.click(1, 0);
    hands.close();

    // The file plays, and no undo sends what came back, alone.
    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    let mut ear = Ear::on(&mut hands);
    assert_eq!(ear.last.as_ref().unwrap().1, engine_steps(BEAT));
    assert_eq!(hands.standing(), SAVED);
    hands.show("hat");
    hands.press("ctrl-z");
    assert_eq!(ear.loads(), [engine_steps(BEAT)]);
    hands.press("ctrl-shift-z");
    assert!(ear.loads().is_empty());
    assert_eq!(hands.says(), CAME_BACK);
    hands.press("ctrl-enter");
    assert_eq!(hands.says(), "");
    assert_eq!(ear.loads(), [clicked.as_str()]);
    // From here on they do.
    hands.click(3, 0);
    assert_eq!(ear.loads(), [engine_steps("X x x*3 x  . o . .")]);
    hands.press("ctrl-z");
    hands.close();

    // A save sends it too.
    let mut hands = Hands::open(&song, cx);
    let mut ear = Ear::on(&mut hands);
    hands.press("ctrl-s");
    assert_eq!(ear.loads(), [clicked.as_str()]);
    hands.show("hat");
    hands.press("ctrl-r");
    hands.click(3, 0);
    assert_eq!(ear.loads().len(), 1);
    hands.close();

    // With all of it undone, nothing of it is left to wait for.
    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    let mut ear = Ear::on(&mut hands);
    hands.show("hat");
    hands.press("ctrl-z");
    assert!(!hands.unsaved());
    ear.loads();
    hands.click(3, 0);
    assert_eq!(ear.loads().len(), 1);
}

/// What Gabriel did: a song opened again, steps painted, and nothing heard.
#[gpui::test]
fn a_gesture_on_what_came_back_is_heard(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands.song();
    hands.show("hat");
    hands.click(1, 0);
    hands.close();

    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    let mut ear = Ear::on(&mut hands);
    // The mouse on the grid, and nothing changed: it still waits.
    hands.show("bass");
    hands.click(3, 48);
    assert!(ear.loads().is_empty());
    assert_eq!(hands.says(), CAME_BACK);
    hands.show("hat");
    let plain = Modifiers::default();
    hands.stroke(&[(3, 0), (5, 0)], MouseButton::Left, plain);
    assert_eq!(ear.loads(), [engine_steps("X x x*3 x  x x . .")]);
    ear.bar(&mut hands);
    assert_eq!(hands.standing(), HERE);
    assert_eq!(hands.says(), "", "it no longer waits");
    // It has been heard: without the gesture it is heard too.
    hands.press("ctrl-z");
    assert_eq!(ear.loads(), [engine_steps("X x x*3 .  . o . .")]);
    hands.close();

    // With a mistake in what came back, that is what is told.
    let mut hands = Hands::open(&song, cx);
    hands.cursor(SOURCE.find(BEAT).unwrap());
    hands.types("q");
    hands.close();
    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    let mut ear = Ear::on(&mut hands);
    hands.show("bass");
    hands.click(6, 48);
    assert!(ear.loads().is_empty());
    assert!(hands.says().contains("line 3, column 15"));
}

/// As wide as Gabriel's window, half of his screen, the least there can be, and
/// a wide one.
#[gpui::test]
fn nothing_that_is_said_is_cut(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let _ear = Ear::on(&mut hands);
    hands.show("hat");
    hands.click(1, 0);
    let long =
        "line 3, column 15, track \"hat\", bar 1: ".to_owned() + &"what is wrong ".repeat(16);
    for (width, short) in [(930.0, true), (960.0, true), (720.0, true), (1280.0, false)] {
        hands.cx.simulate_resize(size(px(width), px(800.0)));
        let bounds = |hands: &mut Hands, what: &'static str| {
            hands.cx.run_until_parked();
            hands.cx.debug_bounds(what)
        };
        // With nothing said there are the keys, all of them inside.
        let quiet = bounds(&mut hands, "status").unwrap();
        assert_eq!(quiet.size.height, px(STATUS));
        let keys = bounds(&mut hands, "keys").unwrap();
        assert!(keys.left() >= px(0.0) && keys.right() <= px(width));
        let state = bounds(&mut hands, "standing").unwrap();
        assert!(state.right() <= bounds(&mut hands, "readout").unwrap().left());

        for kind in 0..3 {
            hands.studio.update(hands.cx, |this, cx| {
                let text = this.text(cx);
                match kind {
                    0 => this.fail(long.clone(), None, cx),
                    1 => this.notes.said = Some((long.clone().into(), text)),
                    _ => this.news = Some(long.clone().into()),
                }
                cx.notify();
            });
            let status = bounds(&mut hands, "status").unwrap();
            let message = bounds(&mut hands, "message").unwrap();
            // More lines, up from the same place, and all of them in it.
            assert!(status.size.height > px(STATUS), "{width} {kind}");
            assert_eq!(status.bottom(), quiet.bottom());
            assert!(message.top() >= status.top() && message.bottom() <= status.bottom());
            assert!(message.right() <= px(width));
            assert_eq!(bounds(&mut hands, "keys").is_none(), short);
            hands.studio.update(hands.cx, |this, cx| {
                (this.trouble, this.notes.said, this.news) = (None, None, None);
                cx.notify();
            });
        }
    }
    let states = |this: &Studio, _: &gpui::App| (this.standing(true), this.standing(false));
    let states = hands.studio.read_with(hands.cx, states);
    assert_eq!(states, (Some("* \u{25b6} file"), Some(SAVED)));
}

/// A version is heard, and leaving it for what came back isn't.
#[gpui::test]
fn what_came_back_waits_after_a_version_too(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands.song();
    hands.show("hat");
    hands.click(1, 0);
    hands.press("ctrl-s");
    hands.click(3, 0);
    let lost = hands.text();
    hands.close();

    let mut hands = Hands::open(&song, cx);
    let mut ear = Ear::on(&mut hands);
    hands.press("ctrl-shift-h");
    let row = hands.cx.debug_bounds("version 1").unwrap().center();
    hands.cx.simulate_click(row, Modifiers::default());
    hands.cx.run_until_parked();
    assert_eq!(hands.text(), SOURCE);
    assert_eq!(ear.loads(), [engine_steps(BEAT)]);
    hands.show("hat");
    hands.press("ctrl-z");
    assert_eq!(hands.text(), lost);
    assert!(ear.loads().is_empty());
    // And undone to the file, and done again.
    hands.press("ctrl-z");
    assert_eq!(ear.loads().len(), 1);
    hands.press("ctrl-shift-z");
    assert_eq!(hands.text(), lost);
    assert!(ear.loads().is_empty());
    hands.press("ctrl-enter");
    assert_eq!(ear.loads().len(), 1);
}

/// What was changed while it was stopped is what plays.
#[gpui::test]
fn play_starts_with_the_last_gesture(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    hands.click(1, 0);
    assert_eq!(hands.standing(), HERE);
    let ear = Ear::on(&mut hands);
    assert_eq!(ear.last.unwrap().1, engine_steps("X x x*3 .  . o . ."));
    assert_eq!(hands.on_disk(), SOURCE);
}

const KILLED: &str = "AIRSTEEL_STUDIO_KILLED_SONG";

/// Not a test, but what the next one kills: it saves, types, and stays.
#[gpui::test]
fn to_be_killed(cx: &mut TestAppContext) {
    let Some(song) = std::env::var_os(KILLED).map(PathBuf::from) else {
        return;
    };
    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    hands.show("hat");
    hands.click(1, 0);
    hands.press("ctrl-s");
    hands.show("hat");
    hands.types("lost?");
    std::fs::write(song.with_extension("typed"), "").unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

#[gpui::test]
fn killed_and_opened_again(cx: &mut TestAppContext) {
    let song = folder().join("a.airs");
    std::fs::write(&song, SOURCE).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["studio::tests::to_be_killed", "--exact"])
        .env(KILLED, &song)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let typed = song.with_extension("typed");
    let start = std::time::Instant::now();
    while !typed.exists() && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(5));
    }
    // All that it may lose is its last second.
    std::thread::sleep(Duration::from_secs(1));
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(typed.exists());

    let saved = std::fs::read_to_string(&song).unwrap();
    assert_ne!(saved, SOURCE);
    let mut hands = Hands::open(&song, cx);
    assert!(hands.text().contains("lost?"));
    assert!(hands.unsaved());
    assert_eq!(hands.says(), CAME_BACK);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), saved);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
    hands.press("ctrl-shift-h");
    assert_eq!(hands.listed(), [(Who::Person, true), (Who::Outside, true)]);
}

// ---- solo, mute and volume ----

impl Ear {
    /// Of what came since: the ids and the tracks of each `mute`.
    fn mutes(&mut self) -> Vec<Vec<u64>> {
        self.of("mute")
            .iter()
            .map(|mute| {
                let tracks = mute["tracks"].as_array().unwrap().iter();
                tracks.map(|track| track.as_u64().unwrap()).collect()
            })
            .collect()
    }

    fn of(&mut self, kind: &str) -> Vec<Value> {
        self.asked
            .try_iter()
            .filter(|r| r["type"] == kind)
            .collect()
    }
}

impl Hands<'_> {
    fn listening(&mut self) -> String {
        self.studio
            .read_with(self.cx, |this, _| this.session.listening())
            .unwrap_or_default()
    }

    /// Something with a name, on the screen.
    fn middle(&mut self, of: &'static str) -> Point<Pixels> {
        self.cx
            .debug_bounds(of)
            .unwrap_or_else(|| panic!("no {of}"))
            .center()
    }

    /// Where a byte of the code is.
    fn place(&mut self, at: usize) -> Bounds<Pixels> {
        let place = |this: &Studio, cx: &gpui::App| this.editor.read(cx).range_to_bounds(&(at..at));
        self.studio.read_with(self.cx, place).unwrap()
    }

    /// The `(track ...)` of that name, in the code.
    fn track(&mut self, name: &str) -> Bounds<Pixels> {
        let at = self.text().find(&format!("(track {name:?}")).unwrap();
        self.place(at)
    }

    /// A button in the margin, by how far it is from the edge.
    fn margin(&mut self, track: &str, right: f32, keys: Modifiers) {
        let y = self.track(track).center().y;
        let left = self.cx.debug_bounds("margin").unwrap().left();
        self.cx.simulate_click(point(left + px(right), y), keys);
        self.cx.run_until_parked();
    }

    /// `alt` and the wheel, up or down.
    fn wheel(&mut self, at: Point<Pixels>, notches: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Lines(point(0.0, notches * 3.0)),
            modifiers: Modifiers::alt(),
            ..Default::default()
        });
        self.cx.run_until_parked();
    }
}

const SOLO: f32 = 14.0;
const MUTE: f32 = 33.0;

#[gpui::test]
fn solo_and_mute_act_at_once_and_write_nothing(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    hands.show("bass");
    hands.press("alt-s");
    assert_eq!(ear.mutes(), [[0, 2]]);
    assert_eq!(hands.listening(), "SOLO bass");
    // Only one, unless it is added.
    hands.show("lead");
    hands.press("alt-s");
    assert_eq!(ear.mutes(), [[0, 1]]);
    hands.show("hat");
    hands.press("alt-shift-s");
    assert_eq!(ear.mutes(), [[1]]);
    assert_eq!(hands.listening(), "SOLO hat, lead");
    hands.press("alt-m");
    assert_eq!(ear.mutes(), [[0, 1]]);
    // To hear it is to have it back.
    hands.press("alt-s");
    assert_eq!(ear.mutes(), [[1, 2]]);
    hands.press("alt-s");
    assert_eq!(ear.mutes(), [Vec::<u64>::new()]);
    assert_eq!(hands.listening(), "");
    hands.press("alt-m alt-0");
    assert_eq!(ear.mutes(), [vec![0], vec![]]);

    assert_eq!(hands.text(), SOURCE);
    assert!(!hands.unsaved());
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
    // Off every track, with the notes closed, it says what it needs.
    hands.press("ctrl-r");
    hands.cursor(0);
    hands.press("alt-s");
    assert!(hands.says().starts_with("put the cursor in a track"));
    assert!(ear.mutes().is_empty());
    // With them open, it is the track that they show.
    hands.press("ctrl-r alt-m");
    assert_eq!(ear.mutes(), [[0]]);
}

#[gpui::test]
fn a_new_score_starts_with_the_same_ones_silent(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    hands.show("bass");
    hands.press("alt-s");
    ear.mutes();
    // A track before it, and another name: it is still that one.
    let at = SOURCE.find("(track \"hat\"").unwrap();
    hands.cursor(at);
    hands.types("(track \"new\" (instrument \"kick\") (steps \"x . . . . . . .\"))\n");
    hands.press("ctrl-enter");
    let loads = ear.of("load");
    assert_eq!(loads.last().unwrap()["mute"], serde_json::json!([0, 1, 3]));
    let at = hands.text().find("bass").unwrap();
    hands.cursor(at + 4);
    hands.types("line");
    assert_eq!(hands.listening(), "SOLO bassline");
    assert!(ear.mutes().is_empty(), "nothing changed for the engine");
    hands.press("ctrl-enter");
    let loads = ear.of("load");
    assert_eq!(loads.last().unwrap()["mute"], serde_json::json!([0, 1, 3]));
}

#[gpui::test]
fn the_buttons_do_as_the_keys(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    let plain = Modifiers::default();
    hands.margin("bass", SOLO, plain);
    assert_eq!(hands.listening(), "SOLO bass");
    hands.margin("hat", SOLO, Modifiers::shift());
    assert_eq!(hands.listening(), "SOLO hat, bass");
    hands.margin("bass", SOLO, plain);
    hands.margin("bass", SOLO, plain);
    hands.margin("lead", MUTE, plain);
    assert_eq!(hands.listening(), "MUTE lead");
    // Between lines there is nothing.
    let below = hands.track("hat");
    let left = hands.cx.debug_bounds("margin").unwrap().left();
    let line = point(left + px(SOLO), below.bottom() + px(4.0));
    hands.cx.simulate_click(line, plain);
    assert_eq!(hands.listening(), "MUTE lead");

    // In the panel, for its track.
    hands.show("bass");
    let (solo, mute) = (hands.middle("panel S"), hands.middle("panel M"));
    hands.cx.simulate_click(mute, plain);
    assert_eq!(hands.listening(), "MUTE bass, lead");
    hands.cx.simulate_click(solo, plain);
    assert_eq!(hands.listening(), "SOLO bass \u{b7} MUTE lead");
    // The sign in the top bar takes it all away.
    let sign = hands.middle("listening");
    hands.cx.simulate_click(sign, plain);
    hands.cx.run_until_parked();
    assert_eq!(hands.listening(), "");
    assert!(hands.cx.debug_bounds("listening").is_none());
    assert_eq!(ear.mutes().last().unwrap(), &Vec::<u64>::new());
    assert_eq!(hands.text(), SOURCE);
}

#[gpui::test]
fn what_was_soloed_is_so_the_next_day_and_blinks(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands.song();
    hands.show("bass");
    hands.press("alt-s");
    hands.close();

    let mut hands = Hands::open(&song, cx);
    assert_eq!(hands.listening(), "SOLO bass");
    assert!(!hands.unsaved());
    assert_eq!(hands.says(), "");
    let lit = |hands: &mut Hands| hands.studio.read_with(hands.cx, |this, _| this.lit);
    let first = lit(&mut hands);
    hands.wait(0.6);
    assert_ne!(lit(&mut hands), first);
    hands.wait(0.5);
    assert_eq!(lit(&mut hands), first);
    // The first score that plays has it already.
    let (engine, asked) = Engine::deaf();
    hands
        .studio
        .update(hands.cx, |this, _| this.engine = Some(engine));
    hands.press("ctrl-space");
    let load = asked.try_iter().next().unwrap();
    assert_eq!(load["mute"], serde_json::json!([0, 2]));
    hands.press("alt-0");
    hands.wait(1.0);
    assert!(!hands.studio.read_with(hands.cx, |this, _| this.blinking));
    hands.close();
    let mut hands = Hands::open(&song, cx);
    assert_eq!(hands.listening(), "");
}

#[gpui::test]
fn the_wheel_writes_the_gain_and_is_heard_at_once(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let mut ear = Ear::on(&mut hands);
    hands.show("bass");
    let cursor = |hands: &mut Hands| hands.studio.read_with(hands.cx, |this, _| this.cursor);
    let before = cursor(&mut hands);
    // One that has no gain gets the one that it had, and a notch.
    let over = hands.track("lead").center() + point(px(30.0), px(0.0));
    let instrument = "\"synth\") (mono #t)";
    let with =
        |gain: &str| SOURCE.replace(instrument, &format!("\"synth\") (gain {gain}) (mono #t)"));
    hands.wheel(over, 0.5);
    assert_eq!(hands.text(), SOURCE, "half a notch, as some send it");
    hands.wheel(over, 0.5);
    assert_eq!(hands.text(), with("0.52"));
    hands.wait(0.3);
    hands.wheel(over, 1.0);
    hands.wait(0.3);
    hands.wheel(over, 1.0);
    assert_eq!(hands.text(), with("0.56"));
    assert_eq!(hands.says(), "the gain of lead is 0.56");
    let gains = ear.of("gain");
    let said: Vec<_> = gains
        .iter()
        .map(|g| (g["track"].as_u64(), g["gain"].as_f64()))
        .collect();
    assert_eq!(said, [0.52, 0.54, 0.56].map(|gain| (Some(2), Some(gain))));
    assert_eq!(cursor(&mut hands), before, "the cursor stays");
    // Then, once, the text.
    hands.wait(0.5);
    assert_eq!(ear.of("load").len(), 1);
    // After a pause it is another action; each is one undo.
    hands.wheel(over, -1.0);
    hands.wheel(over, -1.0);
    assert_eq!(hands.text(), with("0.52"));
    hands.wait(0.5);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), with("0.56"));
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
}

#[gpui::test]
fn the_volume_of_what_came_back_is_heard(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let song = hands.song();
    hands.show("hat");
    hands.click(1, 0);
    hands.close();

    let mut hands = Hands::open(&song, cx);
    let mut ear = Ear::on(&mut hands);
    assert_eq!(hands.says(), CAME_BACK);
    let over = hands.track("lead").center() + point(px(30.0), px(0.0));
    hands.wheel(over, 1.0);
    hands.wait(0.5);
    assert_eq!(ear.of("load").len(), 1);
    // Without the notch it is heard too: it no longer waits.
    hands.press("ctrl-z");
    assert_eq!(ear.of("load").len(), 1);
    assert_eq!(hands.says(), "");
}

/// In a narrow window, the sign and what plays are both inside.
#[gpui::test]
fn the_sign_fits_in_the_top_bar(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let _ear = Ear::on(&mut hands);
    hands.show("hat");
    hands.click(1, 0);
    hands.press("alt-s");
    for width in [720.0, 930.0, 1280.0] {
        hands.cx.simulate_resize(size(px(width), px(800.0)));
        hands.cx.run_until_parked();
        let mut bounds = |what| hands.cx.debug_bounds(what).unwrap();
        let (state, sign) = (bounds("standing"), bounds("listening"));
        let readout = bounds("readout");
        assert!(state.right() <= sign.left() && sign.right() <= readout.left());
        assert!(readout.right() <= px(width), "{width}");
    }
}

#[gpui::test]
fn the_wheel_over_the_name_in_the_panel(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("hat");
    let name = hands.middle("track name");
    hands.wheel(name, -1.0);
    let quieter = SOURCE.replace("(instrument \"hat\")", "(instrument \"hat\") (gain 0.48)");
    assert_eq!(hands.text(), quieter);
    // As at a wheel's pace, and typing after it is another action.
    hands.show("hat");
    hands.types("x");
    hands.press("ctrl-z");
    assert_eq!(hands.text(), quieter);
    hands.press("ctrl-z");
    assert_eq!(hands.text(), SOURCE);
}

#[gpui::test]
fn a_gain_that_many_have_and_one_that_is_computed(cx: &mut TestAppContext) {
    let song = folder().join("a.airs");
    let source = r#"(tempo 120) (steps-per-bar 1)
(define level 0.7)
(track "a" (instrument "hat") (gain level) (steps "x"))
(track "b" (instrument "hat") (gain level) (steps "x"))
(track "c" (instrument "hat") (gain (* level 0.5)) (steps "x"))
"#;
    std::fs::write(&song, source).unwrap();
    let mut hands = Hands::open(&song, cx);
    let over = hands.track("b").center() + point(px(30.0), px(0.0));
    hands.wheel(over, 1.0);
    assert_eq!(hands.text(), source.replace("0.7", "0.72"));
    assert_eq!(hands.says(), "the gain of a, b is 0.72");
    let over = hands.track("c").center() + point(px(30.0), px(0.0));
    hands.wheel(over, 1.0);
    assert_eq!(hands.text(), source.replace("0.7", "0.72"));
    assert!(hands.says().starts_with("the score computes that gain"));
}

// ---- the keys ----

/// `alt` goes up before the letter, which the server then repeats as if it was
/// typed: Gabriel had an `s` in his notes.
#[gpui::test]
fn no_shortcut_types_its_letter(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    let at = SOURCE.find("a2:4 .:4").unwrap() + 2;
    let ours = keys();
    let ours = ours.iter().map(|key| key.keystrokes()[0].inner().clone());
    // And those of the editor itself.
    let editors = ["ctrl-a", "ctrl-c", "ctrl-v", "ctrl-x", "ctrl-z", "ctrl-y"];
    let editors = editors.map(|key| Keystroke::parse(key).unwrap());
    let with = |key: &Keystroke| key.modifiers.control || key.modifiers.alt;
    let all: Vec<_> = ours.chain(editors).filter(with).collect();
    assert!(all.len() > 12);
    for shortcut in all {
        hands.cursor(at);
        let shortcut = shortcut.unparse(gpui::OperatingSystem::Linux);
        let letter = shortcut.rsplit('-').next().unwrap().to_owned();
        hands.cx.simulate_keystrokes(&shortcut);
        let text = hands.text();
        for held in [letter.clone(), format!("shift-{letter}"), letter.clone()] {
            hands.cx.simulate_keystrokes(&held);
            assert_eq!(hands.text(), text, "{shortcut}, then {held}");
        }
        hands.let_go(&shortcut);
        // Up, and pressed alone, it is a letter again.
        hands.cursor(at);
        hands.cx.simulate_keystrokes(&letter);
        assert_ne!(hands.text(), text, "{letter} after {shortcut}");
        hands.press("ctrl-z");
    }
}

#[gpui::test]
fn what_is_typed_after_a_shortcut_is_typed(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.cursor(0);
    // Another key went down, so the first is not repeated any more.
    hands.cx.simulate_keystrokes("alt-s ; s");
    assert_eq!(hands.text(), format!(";s{SOURCE}"));
    // The arrows may go on, and the key that goes up elsewhere is forgotten.
    hands.cx.simulate_keystrokes("ctrl-right right");
    hands.cx.simulate_keystrokes("alt-m");
    hands.cx.deactivate_window();
    hands.cx.update(|window, _| window.activate_window());
    hands.cx.run_until_parked();
    hands.cursor(0);
    hands.cx.simulate_keystrokes("m");
    assert_eq!(hands.text(), format!("m;s{SOURCE}"));
}

// ---- the notes are those of the text ----

const TAMBORZAO: &str = include_str!("../../../examples/tamborzao.airs");
const CONGAS: &str = ".:3 a4 .:2 a4 .:5 c4:2 c4:2";

impl Hands<'_> {
    /// Another song, on a track of it, with one of its strings taken out and
    /// the cursor there.
    fn without<'a>(source: &str, string: &str, cx: &'a mut TestAppContext) -> Hands<'a> {
        let song = folder().join("a.airs");
        std::fs::write(&song, source).unwrap();
        let mut hands = Hands::open(&song, cx);
        hands.press("ctrl-r");
        let at = source.find(string).unwrap();
        hands.studio.update_in(hands.cx, |this, window, cx| {
            this.editor.update(cx, |editor, cx| {
                editor.focus(window, cx);
                editor.set_selected_range(at..at + string.len(), cx);
            });
        });
        hands.cx.run_until_parked();
        hands
    }

    /// The words of the track on the screen.
    fn shown(&mut self) -> String {
        self.studio.read_with(self.cx, |this, _| {
            let pattern = this
                .session
                .now()
                .unwrap()
                .pattern(this.notes.track.unwrap());
            pattern.unwrap().for_engine()
        })
    }

    /// The lowest and the highest pitch in view.
    fn in_view(&mut self) -> (u8, u8) {
        self.studio.update_in(self.cx, |this, window, _| {
            let view = view(this.notes_bounds(window));
            let (_, _, layout) = this.laid_out(view).unwrap();
            let y = this.scrolled(&layout).1;
            let at = |y: f32| layout.empty(LABELS + 1.0, y).unwrap().1;
            (at(y + view.1 - 1.0), at(y))
        })
    }
}

/// What Gabriel did: typed, not sent, and then the piano roll.
#[gpui::test]
fn the_roll_is_of_what_was_typed_and_not_sent(cx: &mut TestAppContext) {
    let mut hands = Hands::without(TAMBORZAO, CONGAS, cx);
    let mut ear = Ear::on(&mut hands);
    hands.types(".:2 f4 .:13");
    assert_eq!(hands.shown(), ".:2 65 .:13");
    assert!(ear.of("load").is_empty(), "it is only shown");
    hands.click(8, 67);
    assert!(hands.text().contains("(notes \".:2 f4 .:5 g4 .:7\")"));
    assert_eq!(hands.says(), "");
    let loads = ear.of("load");
    assert_eq!(loads.len(), 1);
    assert_eq!(loads[0]["score"]["track"][2]["notes"], ".:2 65 .:5 67 .:7");
}

/// Quicker than it is read.
#[gpui::test]
fn a_click_right_after_a_key(cx: &mut TestAppContext) {
    let mut hands = Hands::without(TAMBORZAO, CONGAS, cx);
    hands.types(".:2 f4 .:1");
    let at = hands.at(8, 67);
    hands.studio.update_in(hands.cx, |this, window, cx| {
        this.editor
            .update(cx, |editor, cx| editor.replace("3", window, cx));
    });
    let read = |this: &Studio, cx: &gpui::App| {
        this.shown.as_deref() == Some(&*this.editor.read(cx).value())
    };
    assert!(!hands.studio.read_with(hands.cx, read));
    hands.cx.simulate_click(at, Modifiers::default());
    hands.cx.run_until_parked();
    assert!(
        hands.text().contains("(notes \".:2 f4 .:5 g4 .:7\")"),
        "{}",
        hands.text()
    );
}

/// `alt-s` and the others left their letters in it once.
#[gpui::test]
fn a_mistake_is_told_with_its_place(cx: &mut TestAppContext) {
    let mut hands = Hands::without(TAMBORZAO, CONGAS, cx);
    hands.types(".:2 fsSM4 .:13");
    let text = hands.text();
    let at = text.find("fsSM4").unwrap();
    let error = Song::read(&text).unwrap_err().to_string();
    assert!(error.starts_with("line 39, column 15"), "{error}");
    let place = hands.at(8, 67);
    for button in [MouseButton::Left, MouseButton::Right] {
        hands
            .cx
            .simulate_mouse_down(place, button, Modifiers::default());
        hands
            .cx
            .simulate_mouse_up(place, button, Modifiers::default());
        hands.cx.run_until_parked();
        assert_eq!(hands.says(), error);
    }
    hands.press("delete");
    let name = hands.middle("track name");
    hands.wheel(name, 1.0);
    assert_eq!(hands.says(), error);
    assert_eq!(hands.text(), text);
    // Mended, it goes by itself, and the notes are there.
    hands.cursor(at + 4);
    hands.press("backspace backspace backspace");
    assert_eq!(hands.says(), "");
    assert_eq!(hands.shown(), ".:2 65 .:13");
}

/// A track put before it a moment ago: the volume is still of the same one.
#[gpui::test]
fn the_wheel_right_after_a_track_was_put_before(cx: &mut TestAppContext) {
    let mut hands = Hands::on(cx);
    hands.show("lead");
    let name = hands.middle("track name");
    let new = "(track \"new\" (instrument \"hat\") (steps \"x . . . . . . .\"))\n";
    let hat = SOURCE.find("(track \"hat\"").unwrap();
    hands.studio.update_in(hands.cx, |this, window, cx| {
        this.editor.update(cx, |editor, cx| {
            let cursor = editor.cursor() + new.len();
            editor.replace_ranges([(hat..hat, new)], window, cx);
            editor.set_selected_range(cursor..cursor, cx);
        });
    });
    hands.wheel(name, 1.0);
    let after = "\"synth\") (mono #t)";
    let mut louder = SOURCE.replace(after, "\"synth\") (gain 0.52) (mono #t)");
    louder.insert_str(hat, new);
    assert_eq!(hands.text(), louder);
}

#[gpui::test]
fn the_roll_opens_around_its_notes(cx: &mut TestAppContext) {
    let sees = |hands: &mut Hands, pitch: u8| {
        let (low, high) = hands.in_view();
        assert!((low..=high).contains(&pitch), "{pitch} in {low}..{high}");
        (low, high)
    };
    let source = SOURCE.replace("a2:4 .:4", ".:8");
    let mut hands = Hands::without(&source, ".:8", cx);
    // With nothing in it, c4 is in the middle.
    let (low, high) = sees(&mut hands, 60);
    assert!((60 - low).abs_diff(high - 60) <= 1, "{low}..{high}");
    // Typed far from there, and with the cursor on the rest after it.
    hands.types("a1 .:7");
    sees(&mut hands, 33);
    // The same with the notes closed in the meantime.
    hands.press("ctrl-r");
    let at = hands.text().find("a1 .:7").unwrap();
    hands.cursor(at + 2);
    hands.press("backspace backspace");
    hands.types("c7");
    hands.press("ctrl-r");
    sees(&mut hands, 96);
    // Too far from each other for the view: one of them, not what is between.
    hands.press("ctrl-r");
    hands.cursor(at + 6);
    hands.press("backspace backspace backspace");
    hands.types(".:6 c1");
    hands.press("ctrl-r");
    hands.show("lead");
    let (low, high) = hands.in_view();
    assert!(low <= 24 || high >= 96, "{low}..{high}");
}

/// A song that plays, and changes before the place that is heard.
#[gpui::test]
fn who_edits_the_verse_stays_in_it(cx: &mut TestAppContext) {
    let song = folder().join("a.airs");
    let source = "(tempo 120)\n(steps-per-bar 1)\n(track \"a\" (instrument \"hat\"))\n\
        (define intro (section \"intro\" 4 (play \"a\" \"x\")))\n\
        (define verse (section \"verse\" 4 (play \"a\" \"X\")))\n(song intro verse)\n";
    std::fs::write(&song, source).unwrap();
    let mut hands = Hands::open(&song, cx);
    let (engine, asked) = Engine::deaf();
    hands
        .studio
        .update(hands.cx, |this, _| this.engine = Some(engine));
    hands.press("ctrl-space");
    let load = asked.try_iter().next().unwrap();
    assert!(load.get("bar").is_none());
    let id = load["id"].as_u64().unwrap();
    let (bar, step) = (6, 1);
    hands.hear(Said::Step { id, bar, step });
    hands.cursor(source.find("4 (play").unwrap() + 1);
    hands.press("backspace");
    hands.types("2");
    hands.press("ctrl-enter");
    let load = asked.try_iter().find(|asked| asked["type"] == "load");
    assert_eq!(load.unwrap()["bar"], 5);
}

// ---- empty strings ----

const EMPTY: &str = "an empty pattern: write \".:16\" for a bar of rest";

#[gpui::test]
fn a_click_in_an_empty_track_writes_its_bar(cx: &mut TestAppContext) {
    let mut hands = Hands::without(TAMBORZAO, CONGAS, cx);
    let mut ear = Ear::on(&mut hands);
    hands.press("backspace");
    let empty = TAMBORZAO.replace(CONGAS, "");
    assert_eq!(hands.text(), empty);
    // It is shown, around c4, and to the language it is a mistake.
    assert_eq!(hands.shown(), ".:16");
    let (low, high) = hands.in_view();
    assert!((low..=high).contains(&60));
    hands.press("ctrl-enter");
    assert!(hands.says().starts_with("line 39, column 10"));
    assert!(hands.says().ends_with(EMPTY), "{}", hands.says());
    assert!(ear.of("load").is_empty());

    hands.click(4, 62);
    let one = TAMBORZAO.replace(CONGAS, ".:4 d4 .:11");
    assert_eq!(hands.text(), one);
    assert_eq!(hands.says(), "");
    assert_eq!(ear.of("load").len(), 1);
    // The cursor is on it, and the key takes it away again.
    hands.press("delete");
    assert_eq!(hands.text(), TAMBORZAO.replace(CONGAS, ".:16"));
    hands.press("ctrl-z ctrl-z");
    assert_eq!(hands.text(), empty, "the bar and its note are one undo");
    hands.press("ctrl-shift-z");
    assert_eq!(hands.text(), one);
}

#[gpui::test]
fn a_stroke_in_an_empty_grid(cx: &mut TestAppContext) {
    let beat = "X . . . . . X . . . X . . . . .";
    let mut hands = Hands::without(TAMBORZAO, beat, cx);
    hands.press("backspace");
    let empty = hands.text();
    let dots = [". "; 16].concat();
    assert_eq!(hands.shown(), dots.trim());
    // The right button has nothing to take away, and writes nothing.
    let plain = Modifiers::default();
    hands.stroke(&[(3, 0)], MouseButton::Right, plain);
    assert_eq!(hands.text(), empty);
    hands.stroke(&[(1, 0), (3, 0)], MouseButton::Left, plain);
    let beat = ". x x x . . . . . . . . . . . .";
    assert!(hands.text().contains(&format!("(steps \"{beat}\")")));
    hands.press("ctrl-z");
    assert_eq!(hands.text(), empty);
}

/// Two of them, and a click in the second: the first stays as it is, and what
/// is still wrong is told.
#[gpui::test]
fn only_the_track_that_is_clicked_is_written(cx: &mut TestAppContext) {
    let toms = "d3:4@80 d3:4@80 d3:4@105 a2:4@127";
    let source = TAMBORZAO.replace(toms, "").replace(CONGAS, "  ");
    let song = folder().join("a.airs");
    std::fs::write(&song, &source).unwrap();
    let mut hands = Hands::open(&song, cx);
    hands.press("ctrl-r");
    // From the moment that it opens.
    assert!(hands.says().ends_with(EMPTY));
    hands.show("congas");
    assert_eq!(hands.shown(), ".:16");
    hands.click(0, 60);
    let after = "(pan -0.25)";
    let (before, congas) = source.split_at(source.find(after).unwrap());
    let congas = congas.replacen("(notes \"  \")", "(notes \"c4 .:15\")", 1);
    assert_eq!(hands.text(), format!("{before}{congas}"));
    assert!(hands.says().starts_with("line 27") && hands.says().ends_with(EMPTY));
    // On a track with notes it is a mistake as any other.
    hands.show("808");
    let text = hands.text();
    hands.click(5, 45);
    assert_eq!(hands.text(), text);
    assert!(hands.says().starts_with("line 27"));
    hands.show("toms");
    hands.click(0, 50);
    assert!(hands.text().contains("(notes \"d3 .:15\")"));
    assert_eq!(hands.says(), "");
}

/// Beside others in `bars`: a note of them is dragged where it is.
#[gpui::test]
fn an_empty_bar_among_others(cx: &mut TestAppContext) {
    let source = TAMBORZAO.replace(&format!("\"{CONGAS}\""), "(bars \"\" \"c4 .:15\")");
    let mut hands = Hands::without(&source, "c4 .:15", cx);
    hands.show("congas");
    assert_eq!(hands.shown(), ".:16 60 .:15");
    let plain = Modifiers::default();
    hands.stroke(&[(16, 60), (18, 62)], MouseButton::Left, plain);
    assert_eq!(hands.text(), source.replace("c4 .:15", ".:2 d4 .:13"));
    hands.click(1, 60);
    let both = "(bars \".:1 c4 .:14\" \".:2 d4 .:13\")".replace(".:1 ", ". ");
    assert!(hands.text().contains(&both), "{}", hands.text());
}
