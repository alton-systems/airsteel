// SPDX-License-Identifier: GPL-3.0-or-later
//! The window: the code, what plays, and the notes when they are asked for.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use airsteel::Kind;
use airsteel_engine::play::folder_of;
use airsteel_history::{Change, Found, History};
use futures::StreamExt as _;
use gpui::{
    AnyElement, Bounds, Context, Decorations, Entity, FocusHandle, Focusable as _, FontStyle,
    HighlightStyle, Hsla, KeyBinding, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Render, ScrollEvent, SharedString, StyledText,
    UnderlineStyle, Window, actions, canvas, div, img, linear_color_stop, linear_gradient, point,
    prelude::*, px, size,
};
use gpui_component::Rope;
use gpui_component::input::{
    Editor, EditorState, InputEdit, InputEditsEvent, Redo, TextDecoration,
    TextDecorationCollection, Undo,
};

use crate::blank::{Filled, Mistake, see, understand};
use crate::engine::{Engine, Said};
use crate::gesture::{Brush, Edits, Grip, Motion, Outcome, Paint, Strip, between};
use crate::listen::Listen;
use crate::notes::{LABELS, Layout};
use crate::panel::{Look, Picture};
use crate::score::{Edit, Read, is_rest, word_at};
use crate::session::Session;
use crate::syntax::{Class, classes};
use crate::theme::{self, colour, faint};
use crate::typing::{Run, Shape};
use crate::versions::Versions;

const HEADER: f32 = 46.0;
const STATUS: f32 = 28.0;
/// Narrower than this, the state is a word, and the keys give way to what is
/// said.
const NARROW: f32 = 1100.0;
/// What all the keys at the bottom take, and what a late sound takes besides.
const KEYS: f32 = 750.0;
const LATE: f32 = 190.0;
/// The notes: their title, and themselves.
const TITLE: f32 = 32.0;
const NOTES: f32 = 290.0;
/// At full size, how many characters of a line show before the note.
const LINE_BEFORE: usize = 50;

actions!(
    studio,
    [
        Save,
        Send,
        PlayOrStop,
        ShowNotes,
        ShowVersions,
        FullSize,
        Back,
        DeleteNote,
        Solo,
        AlsoSolo,
        Mute,
        HearAll,
        TakeOrStop
    ]
);

/// Where the keys go to the notes, and not to the code.
const ON_NOTES: &str = "Notes";

pub fn keys() -> Vec<KeyBinding> {
    let notes = Some(ON_NOTES);
    vec![
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-enter", Send, None),
        KeyBinding::new("ctrl-space", PlayOrStop, None),
        KeyBinding::new("ctrl-shift-space", TakeOrStop, None),
        KeyBinding::new("ctrl-r", ShowNotes, None),
        KeyBinding::new("ctrl-shift-h", ShowVersions, None),
        KeyBinding::new("ctrl-shift-r", FullSize, None),
        KeyBinding::new("alt-s", Solo, None),
        KeyBinding::new("alt-shift-s", AlsoSolo, None),
        KeyBinding::new("alt-m", Mute, None),
        KeyBinding::new("alt-0", HearAll, None),
        KeyBinding::new("escape", Back, notes),
        KeyBinding::new("delete", DeleteNote, notes),
        KeyBinding::new("backspace", DeleteNote, notes),
        KeyBinding::new("ctrl-z", Undo, notes),
        KeyBinding::new("ctrl-shift-z", Redo, notes),
        KeyBinding::new("ctrl-y", Redo, notes),
    ]
}

pub struct Studio {
    path: PathBuf,
    /// What the file has, as far as we know.
    saved: String,
    unsaved: bool,
    /// What wasn't saved the last time, until it is heard: with a gesture on
    /// it, or because somebody asked. Alone, it isn't sent by itself.
    recovered: Option<String>,
    /// The key of the last shortcut, until it is up.
    pressed: Option<String>,
    /// Told that the file has changed, or that there is something to save, and
    /// asked again.
    warned: bool,
    pub editor: Entity<EditorState>,
    /// What there is to undo, and the versions. The editor has an undo of its
    /// own, which nothing reaches.
    pub(crate) history: History,
    /// The typing that goes on, if it does.
    run: Option<Run>,
    /// Something about the history, until the next save.
    news: Option<SharedString>,
    watch: Watch,
    pub(crate) versions: Versions,
    marks: Marks,
    cursor: usize,
    session: Session,
    reading: Reading,
    /// The text that the notes were read from, if it was the editor's then.
    shown: Option<String>,
    /// That text with a bar of rest in its empty strings, if it has any.
    filled: Option<Rc<Filled>>,
    engine: Option<Engine>,
    xruns: u64,
    /// What went wrong, and at which byte of the text.
    trouble: Option<(SharedString, Option<usize>)>,
    tempo: Option<f64>,
    /// What is kept beside the song of how one listens.
    kept: Option<String>,
    /// Something isn't heard as it is, and the top bar says so: lit or not.
    blinking: bool,
    lit: bool,
    volume: Option<Volume>,
    /// Less than a notch of the wheel, so far.
    turned: f32,
    pub notes: Notes,
    record: Recording,
}

/// Whether the history is being kept.
#[derive(PartialEq)]
enum Watch {
    Idle,
    /// Asking in a moment.
    Asked,
    /// It isn't, and that was said. Once is enough.
    Told,
}

/// What is painted over the text. The first wins where two meet.
struct Marks {
    playing: TextDecorationCollection,
    trouble: TextDecorationCollection,
    syntax: TextDecorationCollection,
}

/// Scores being read, away from the window's thread: one may take a while.
#[derive(Default)]
struct Reading {
    last: u64,
    /// The last one that was for the engine and is done.
    sent: u64,
    /// Those under way, with what was typed since each started.
    jobs: Vec<(u64, Vec<Edit>)>,
    /// One of them is of what is being typed. No more than one is, and if
    /// there was more typing it is done again.
    live: bool,
    again: bool,
}

/// The piano roll or the step grid.
pub struct Notes {
    pub open: bool,
    /// Over the whole window.
    full: bool,
    /// Of the steps and of the rows, at full size.
    zoom: (f32, f32),
    focus: FocusHandle,
    track: Option<usize>,
    /// Where the word is that the cursor is on.
    word: Option<Range<usize>>,
    /// `None` until somebody scrolls: then the notes are in the middle.
    scroll: Option<(f32, f32)>,
    /// The cursor went to another word: it has to be shown.
    follow: bool,
    /// The pointer is at the end of a note.
    at_end: bool,
    /// The trouble that shows is a gesture that can't be done.
    refused: bool,
    /// What a gesture did that one may not have meant, and the text it left.
    pub(crate) said: Option<(SharedString, SharedString)>,
    /// The note of a chord that was clicked: where the cursor went for it, and
    /// which of its word's it is.
    chosen: Option<(usize, usize)>,
    drag: Option<Drag>,
    paint: Option<Painting>,
}

impl Notes {
    fn held(&self) -> bool {
        self.drag.is_some() || self.paint.is_some()
    }
}

/// Steps being painted, while the button is down.
struct Painting {
    paint: Paint,
    /// The bars of rest that weren't written when it began.
    filled: Option<Rc<Filled>>,
    /// Where the pointer was, in the layout.
    from: (f32, f32),
    text: SharedString,
    edits: Edits,
    /// It changed the text already: what comes is the same action.
    wrote: bool,
}

struct Drag {
    strip: Strip,
    /// As in [`Painting`].
    filled: Option<Rc<Filled>>,
    word: usize,
    pitch: usize,
    grip: Grip,
    from: gpui::Point<Pixels>,
    by: Motion,
    /// The text before it began, and what has been done to it.
    text: SharedString,
    edits: Edits,
    wrote: bool,
    /// It stays as it was while the note moves, or the rows would run away
    /// from the pointer.
    layout: Layout,
}

/// What is at a point of the notes.
enum Spot {
    /// The indexes of a word and of its pitch.
    Note(usize, usize, Grip),
    /// A step and a pitch.
    Empty(u32, u8),
}

impl Studio {
    pub fn new(path: PathBuf, text: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (history, found) = History::open(&path, &text);
        // The file's, or what wasn't saved the last time.
        let shown = history.text().to_owned();
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(false)
                .default_value(shown.clone())
        });
        let marks = editor.update(cx, |editor, cx| Marks {
            playing: editor.create_decorations_collection(Vec::new(), cx),
            trouble: editor.create_decorations_collection(Vec::new(), cx),
            syntax: editor.create_decorations_collection(Vec::new(), cx),
        });
        cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &InputEditsEvent, window, cx| {
                for (edit, _) in event.edits() {
                    this.edited(Edit {
                        at: edit.start_byte..edit.old_end_byte,
                        length: edit.new_end_byte - edit.start_byte,
                    });
                }
                this.typed(event.edits(), window, cx);
            },
        )
        .detach();
        // Moving the cursor is no event, but it is a reason to paint.
        cx.observe(&editor, |this, editor, cx| {
            let cursor = editor.read(cx).cursor();
            if cursor != this.cursor {
                this.cursor = cursor;
                // It moved, and not because of a letter that is still to come
                // as an event: what is typed here is something else.
                let left = this.run.as_ref().is_some_and(|run| run.cursor != cursor);
                if left && *this.text(cx) == *this.history.text() {
                    this.run = None;
                }
                this.point(cx);
            }
        })
        .detach();
        let studio = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let may = studio.update(cx, |this, cx| this.may_close(cx));
            may.unwrap_or(true)
        });
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        let studio = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let ours = studio.update(cx, |this, cx| {
                let stroke = &event.keystroke;
                let esc = stroke.key == "escape" && stroke.modifiers == Modifiers::default();
                this.repeats(stroke) || esc && this.leave_take(window, cx)
            });
            if ours.unwrap_or(false) {
                cx.stop_propagation();
            }
        })
        .detach();
        // Its key may go up where nobody here hears of it.
        cx.observe_window_activation(window, |this, _, _| this.pressed = None)
            .detach();

        let kept = history.aside();
        let mut session = Session::default();
        session.listen = kept.as_deref().map(Listen::from_json).unwrap_or_default();
        let mut this = Self {
            path,
            saved: text.clone(),
            unsaved: shown != text,
            recovered: (shown != text).then(|| shown.clone()),
            pressed: None,
            warned: false,
            editor,
            history,
            run: None,
            news: match found {
                Found::Same => None,
                Found::Unsaved => {
                    Some("not saved the last time: ctrl-enter plays it, ctrl-s saves it")
                }
                Found::Outside => Some("the file was changed outside: undo gives what it was"),
                Found::OutsideOverUnsaved => {
                    Some("the file was changed outside: undo gives what you hadn't saved")
                }
            }
            .map(SharedString::from),
            watch: Watch::Idle,
            versions: Versions::default(),
            marks,
            cursor: 0,
            session,
            reading: Reading::default(),
            shown: None,
            filled: None,
            engine: None,
            xruns: 0,
            trouble: None,
            tempo: None,
            kept,
            blinking: false,
            lit: false,
            volume: None,
            turned: 0.0,
            notes: Notes {
                open: false,
                full: false,
                zoom: (1.0, 1.0),
                focus: cx.focus_handle(),
                track: None,
                word: None,
                scroll: None,
                follow: false,
                at_end: false,
                refused: false,
                said: None,
                chosen: None,
                drag: None,
                paint: None,
            },
            record: Recording::default(),
        };
        this.record.choice = this.kept_choice();
        this.colour_text(&shown, cx);
        this.set_title(window);
        this.read(text.clone(), true, cx);
        if shown != text {
            // The file is what plays, and the words of it are in this text.
            let change = Change::between(&text, &shown);
            this.edited(Edit {
                at: change.at..change.at + change.removed.len(),
                length: change.inserted.len(),
            });
            this.read(shown, false, cx);
        }
        this.tell(cx);
        this
    }

    fn text(&self, cx: &Context<Self>) -> SharedString {
        self.editor.read(cx).value()
    }

    fn set_title(&self, window: &mut Window) {
        let star = if self.unsaved { "*" } else { "" };
        window.set_window_title(&format!("{star}{} - airsteel", self.name()));
    }

    fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    // ---- the keys ----

    /// Whether a key is only the last shortcut's, still down. With `alt` or
    /// `ctrl` up before it, the server repeats it as a letter of its own.
    fn repeats(&mut self, stroke: &Keystroke) -> bool {
        let key = stroke.key.to_lowercase();
        let Modifiers {
            control,
            alt,
            platform,
            ..
        } = stroke.modifiers;
        if control || alt || platform {
            self.pressed = Some(key);
            return false;
        }
        // Only the last key that went down is repeated.
        if self.pressed.as_ref() != Some(&key) {
            self.pressed = None;
            return false;
        }
        // The arrows and the like write nothing, and may go on.
        stroke.key_char.is_some() || key == "enter" || key == "tab"
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if self.pressed.as_ref() == Some(&event.keystroke.key.to_lowercase()) {
            self.pressed = None;
        }
    }

    // ---- the text ----

    fn edited(&mut self, edit: Edit) {
        self.session.edit(&edit);
        for (_, edits) in &mut self.reading.jobs {
            edits.push(edit.clone());
        }
        if let Some((_, Some(at))) = &mut self.trouble
            && edit.at.end <= *at
        {
            *at = *at - edit.at.len() + edit.length;
        }
    }

    /// The text changed: by the keyboard, or by what wrote it in the history
    /// already.
    fn typed(&mut self, edits: &[(InputEdit, Rope)], window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if *text != *self.history.text() {
            self.try_again(cx);
            let now = cx.background_executor().now();
            let shape = Shape::of(edits, self.history.text(), &text);
            let goes_on = self.run.is_some_and(|run| run.goes_on(shape, now));
            let cursor = self.editor.read(cx).cursor();
            self.run = shape.map(|shape| Run { shape, cursor, now });
            self.record(goes_on, cx);
        }
        let unsaved = *text != *self.saved;
        self.warned = false;
        if self
            .notes
            .said
            .as_ref()
            .is_some_and(|(_, left)| *left != text)
        {
            self.notes.said = None;
        }
        // Not at every key: on X11 it waits for the server's answer.
        if unsaved != self.unsaved {
            self.unsaved = unsaved;
            self.set_title(window);
        }
        self.colour_text(&text, cx);
        self.read(text.to_string(), false, cx);
        cx.notify();
    }

    fn colour_text(&self, text: &str, cx: &mut Context<Self>) {
        let marks = classes(text).into_iter().map(|(at, class)| {
            let (ink, font_style) = match class {
                Class::Comment => (theme::STEEL_500, Some(FontStyle::Italic)),
                Class::String => (theme::AIR_500, None),
                Class::Value => (theme::STEEL_300, None),
                Class::Head => (theme::STEEL_50, None),
                Class::Bracket => (theme::STEEL_700, None),
            };
            let color = Some(colour(ink));
            TextDecoration::new(
                at,
                HighlightStyle {
                    color,
                    font_style,
                    ..Default::default()
                },
            )
        });
        self.marks.syntax.set(marks.collect(), cx);
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        // Another editor may have it open too.
        let on_disk = std::fs::read_to_string(&self.path).ok();
        let theirs = on_disk.filter(|on_disk| *on_disk != self.saved);
        if theirs.is_some() && !self.warned {
            self.warned = true;
            let why = "not saved: the file has changed on disk. Save again to write over it";
            return self.fail(why, None, cx);
        }
        self.history.saving();
        if let Err(e) = std::fs::write(&self.path, text.as_bytes()) {
            return self.fail(format!("not saved: {e}"), None, cx);
        }
        if let Some(theirs) = theirs {
            // It is written over, and still there: a version, and an undo away.
            self.history.outside(&theirs);
            self.history.act(&text);
        }
        self.history.saved();
        self.news = None;
        self.list_versions(window, cx);
        self.ask(cx);
        self.saved = text.to_string();
        self.unsaved = false;
        self.warned = false;
        self.set_title(window);
        self.send(&Send, window, cx);
    }

    /// The text is to be heard, from the next bar on.
    fn send(&mut self, _: &Send, _: &mut Window, cx: &mut Context<Self>) {
        self.hear_recovered();
        // What is said now is about this.
        self.notes.refused = false;
        self.read(self.text(cx).to_string(), true, cx);
        cx.notify();
    }

    /// What came back no longer waits, and the line at the bottom that said so
    /// goes.
    fn hear_recovered(&mut self) {
        if self.recovered.take().is_some() && self.watch != Watch::Told {
            self.news = None;
        }
    }

    /// So is what a gesture left, with all that is in the editor.
    fn send_gesture(&mut self, cx: &mut Context<Self>) {
        self.hear_recovered();
        self.send_by_itself(cx);
    }

    /// And what an undo or a version left: nobody has to ask.
    pub(crate) fn send_by_itself(&mut self, cx: &mut Context<Self>) {
        // Once the editor has told of the change: a reading that started
        // before would take it for a later one.
        let studio = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = studio.update(cx, |this, cx| {
                let text = this.text(cx);
                if this.recovered.as_deref() != Some(&*text) {
                    this.read(text.to_string(), true, cx);
                }
            });
        });
    }

    fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.record.is_on() {
            self.stop_take(cx);
            self.fail(
                "a take was being recorded: it is stopped. Close again",
                None,
                cx,
            );
            return false;
        }
        if !self.unsaved || self.warned {
            return true;
        }
        self.warned = true;
        let why = match self.history.trouble() {
            None => "there are unsaved changes. Close again, and they are here the next time",
            Some(_) => "there are unsaved changes. Close again to lose them",
        };
        self.fail(why, None, cx);
        false
    }

    // ---- the history ----

    /// The text is another: a new action, or more of the last one.
    fn record(&mut self, goes_on: bool, cx: &mut Context<Self>) {
        let text = self.text(cx);
        match goes_on {
            true => self.history.go_on(&text),
            false => self.history.act(&text),
        }
        self.ask(cx);
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        self.replay(History::undo, window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.replay(History::redo, window, cx);
    }

    /// It hears of these keys before the editor does.
    fn replay(
        &mut self,
        what: fn(&mut History) -> Option<Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let code = self.editor.focus_handle(cx);
        if !code.is_focused(window) && !self.notes.focus.is_focused(window) {
            // The field of the search, say, which has its own.
            return;
        }
        cx.stop_propagation();
        self.release(cx);
        if let Some(change) = what(&mut self.history) {
            self.change(change, window, cx);
            self.ask(cx);
            self.send_by_itself(cx);
        }
    }

    /// Makes in the editor a change that the history has already.
    pub(crate) fn change(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        self.run = None;
        self.try_again(cx);
        let at = change.at..change.at + change.removed.len();
        // After what came back; but on a word that changed, for the notes.
        let cursor = match change.removed.is_empty() {
            true => change.at + change.inserted.len(),
            false => change.at,
        };
        self.editor.update(cx, |editor, cx| {
            editor.replace_ranges([(at, change.inserted)], window, cx);
            editor.set_selected_range(cursor..cursor, cx);
        });
        debug_assert_eq!(*self.text(cx), *self.history.text());
        cx.notify();
    }

    /// Asks in a second whether the history could be written.
    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        if self.watch != Watch::Idle {
            return;
        }
        self.watch = Watch::Asked;
        cx.spawn(async move |this, cx| {
            let timer = cx.background_executor().timer(Duration::from_secs(1));
            timer.await;
            let _ = this.update(cx, |this, cx| {
                this.watch = Watch::Idle;
                this.tell(cx);
            });
        })
        .detach();
    }

    fn tell(&mut self, cx: &mut Context<Self>) {
        if let Some(why) = self.history.trouble() {
            self.watch = Watch::Told;
            self.news = Some(format!("undo and versions are not being kept: {why}").into());
            cx.notify();
        }
    }

    /// Reads a score in the background: to be `sent` to the engine, or only for
    /// the notes to show it.
    fn read(&mut self, text: String, sent: bool, cx: &mut Context<Self>) {
        let reading = &mut self.reading;
        if !sent && reading.live {
            reading.again = true;
            return;
        }
        reading.live |= !sent;
        reading.last += 1;
        let job = reading.last;
        reading.jobs.push((job, Vec::new()));
        let read = async move {
            let read = match sent {
                true => understand(&text).map(|read| (read, None)),
                false => see(&text),
            };
            (read, text)
        };
        let read = cx.background_executor().spawn(read);
        cx.spawn(async move |this, cx| {
            let (read, text) = read.await;
            let _ = this.update(cx, |this, cx| this.done(job, sent, text, read, cx));
        })
        .detach();
    }

    /// Before a gesture: the notes are those of the text, even if it was typed
    /// a moment ago. With a mistake in it there is nothing to change: that is
    /// told, and where it is. But an empty string is mended by a note in it, if
    /// the gesture is on the notes of its track.
    fn catch_up(&mut self, on_notes: bool, cx: &mut Context<Self>) -> bool {
        let text = self.text(cx);
        if self.shown.as_deref() != Some(&*text) {
            match see(&text) {
                Ok((read, filled)) => {
                    self.session.read(read);
                    self.shown = Some(text.to_string());
                    self.filled = filled.map(Rc::new);
                    self.keep_listening(cx);
                    self.point(cx);
                }
                Err(mistake) => {
                    self.fail(mistake.0.to_string(), mistake.1, cx);
                    return false;
                }
            }
        }
        let Some(filled) = self.filled.clone() else {
            return true;
        };
        if on_notes && self.notes.track.is_some_and(|track| filled.is_in(track)) {
            return true;
        }
        let (error, at) = &*filled.mistake;
        self.fail(error.to_string(), *at, cx);
        false
    }

    /// What a gesture works on: the score on the screen and its text, with the
    /// bars of rest that aren't written yet.
    fn score(&self, cx: &Context<Self>) -> Option<(&Read, SharedString)> {
        match &self.filled {
            Some(filled) => Some((&filled.read, filled.text.clone().into())),
            None => Some((self.session.now()?, self.text(cx))),
        }
    }

    /// And what it then writes in the text that there is.
    fn written(&self, outcome: Outcome) -> Outcome {
        match &self.filled {
            Some(filled) => filled.without(outcome),
            None => outcome,
        }
    }

    fn done(
        &mut self,
        job: u64,
        sent: bool,
        text: String,
        read: Result<(Read, Option<Filled>), Mistake>,
        cx: &mut Context<Self>,
    ) {
        let reading = &mut self.reading;
        let at = reading.jobs.iter().position(|(id, _)| *id == job);
        let edits = at.map_or(Vec::new(), |at| reading.jobs.remove(at).1);
        let live = !sent;
        reading.live &= !live;
        let late = job < reading.sent;
        if !live && !late {
            reading.sent = job;
        }
        match read {
            _ if late => {}
            Ok((mut read, filled)) => {
                edits.iter().for_each(|edit| read.edit(edit));
                // Why a gesture did nothing stays until something else is done.
                if !self.notes.refused && filled.is_none() {
                    self.trouble = None;
                    self.marks.trouble.clear(cx);
                }
                self.shown = edits.is_empty().then(|| text.clone());
                self.filled = filled.map(Rc::new);
                if sent {
                    self.tempo = read.song.to_json()["tempo"].as_f64();
                    self.session.send(&text, read);
                    self.give();
                } else {
                    self.session.read(read);
                }
                self.keep_listening(cx);
                self.point(cx);
            }
            // Half a word is no mistake: what is typed is judged when sent.
            Err(_) if live => {}
            Err(mistake) => {
                let (e, at) = *mistake;
                self.fail(e.to_string(), at.filter(|_| edits.is_empty()), cx);
                // It may still be one to show.
                if self.shown.as_ref() != Some(&text) {
                    self.read(self.text(cx).to_string(), false, cx);
                }
            }
        }
        if live && std::mem::take(&mut self.reading.again) {
            let text = self.text(cx).to_string();
            self.read(text, false, cx);
        }
        cx.notify();
    }

    pub(crate) fn fail(
        &mut self,
        why: impl Into<SharedString>,
        at: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.notes.refused = false;
        let text = self.text(cx);
        let mark = at.map(|at| {
            let underline = UnderlineStyle {
                thickness: px(1.0),
                color: Some(colour(theme::RECORD)),
                wavy: true,
            };
            let style = HighlightStyle {
                underline: Some(underline),
                background_color: Some(faint(theme::RECORD, 0.16)),
                ..Default::default()
            };
            TextDecoration::new(word_at(&text, at), style)
        });
        self.marks.trouble.set(mark.into_iter().collect(), cx);
        self.trouble = Some((why.into(), at));
        cx.notify();
    }

    // ---- the engine ----

    pub fn play_or_stop(&mut self, _: &PlayOrStop, window: &mut Window, cx: &mut Context<Self>) {
        if self.record.is_on() {
            return self.stop_take(cx);
        }
        if self.session.is_playing() {
            if let Some(engine) = &self.engine {
                engine.stop();
            }
            self.session.stop();
        } else if self.session.play() {
            if self.engine.is_none()
                && let Err(e) = self.start_engine(window, cx)
            {
                self.session.stop();
                return self.fail(e, None, cx);
            }
            self.give();
            if let Some(engine) = &self.engine {
                engine.play();
            }
        } else if self.trouble.is_none() {
            self.fail("nothing to play yet: ctrl-enter sends the text", None, cx);
        }
        self.light(cx);
        cx.notify();
    }

    fn start_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let (engine, mut said) = Engine::start(&folder_of(&self.path))?;
        self.engine = Some(engine);
        self.xruns = 0;
        cx.spawn_in(window, async move |this, cx| {
            while let Some(said) = said.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.hear(said, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Ok(())
    }

    /// The engine plays the last good score sent: at once, or from the next bar.
    fn give(&mut self) {
        if let Some(engine) = &self.engine
            && let Some((id, read, silent, bar)) = self.session.give()
        {
            engine.load(id, read.song.to_json(), silent, bar);
        }
    }

    fn hear(&mut self, said: Said, window: &mut Window, cx: &mut Context<Self>) {
        match said {
            Said::Step { id, bar, step } => {
                self.session.step(id, bar, step);
                self.light(cx);
            }
            Said::Xrun(count) => self.xruns += count,
            Said::Error(message) => {
                // It never started: a sample that isn't there, say.
                if self.session.position().is_none() {
                    self.session.stop();
                }
                self.take_failed();
                self.fail(format!("the engine: {message}"), None, cx);
            }
            Said::Gone => {
                self.engine = None;
                self.take_lost(cx);
                if self.session.is_playing() && self.trouble.is_none() {
                    self.fail("the engine ended", None, cx);
                }
                self.session.gone();
                self.light(cx);
            }
            said => self.hear_of_take(said, window, cx),
        }
        cx.notify();
    }

    /// Lights the words that play, in the code.
    fn light(&self, cx: &mut Context<Self>) {
        let marks = self.session.lights().into_iter().map(|word| {
            let (back, ink) = match word.sounds {
                true => (theme::AIR_100, Some(colour(theme::CARBON_900))),
                false => (theme::LINE, None),
            };
            let style = HighlightStyle {
                color: ink,
                background_color: Some(colour(back)),
                ..Default::default()
            };
            TextDecoration::new(word.at, style)
        });
        self.marks.playing.set(marks.collect(), cx);
    }

    // ---- the notes ----

    pub fn show_notes(&mut self, _: &ShowNotes, window: &mut Window, cx: &mut Context<Self>) {
        if self.record.open {
            // They come back where the take is, unless one is being made.
            if !self.record.is_busy() {
                self.close_panel(cx);
                self.show(true, false, window, cx);
            }
            return;
        }
        let open = !self.notes.open && !self.notes.full;
        self.show(open, false, window, cx);
    }

    pub fn full_size(&mut self, _: &FullSize, window: &mut Window, cx: &mut Context<Self>) {
        self.show(self.notes.open, !self.notes.full, window, cx);
    }

    pub(crate) fn leave_full_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.full {
            self.show(self.notes.open, false, window, cx);
        }
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        self.show(self.notes.open, false, window, cx);
    }

    fn show(&mut self, open: bool, full: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.release(cx);
        let opens = open && !self.notes.open;
        if opens || full != self.notes.full {
            // Other sizes, or other notes since: what was scrolled to is
            // somewhere else.
            self.notes.scroll = None;
            self.notes.follow = true;
        }
        self.notes.open = open;
        self.notes.full = full;
        match full {
            true => window.focus(&self.notes.focus, cx),
            false => self
                .editor
                .update(cx, |editor, cx| editor.focus(window, cx)),
        }
        self.point(cx);
        cx.notify();
    }

    /// The notes follow the cursor: its track, and its word. Where there is no
    /// track they stay as they were.
    fn point(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.session.now() else {
            return;
        };
        let pointed = now.pointed(self.cursor, self.notes.track);
        let word = pointed.as_ref().and_then(|pointed| pointed.word.clone());
        let moved = self.notes.word != word;
        self.notes.word = word;
        if let Some(pointed) = pointed
            && self.notes.track != Some(pointed.track)
        {
            self.notes.track = Some(pointed.track);
            self.notes.scroll = None;
        }
        self.notes.follow |= moved && !self.notes.held();
        cx.notify();
    }

    /// Scrolls to the word of the cursor, if none of its copies is in view.
    fn reveal(&mut self, view: (f32, f32)) {
        let (Some(now), Some(track), Some(at)) =
            (self.session.now(), self.notes.track, &self.notes.word)
        else {
            return;
        };
        let Some(pattern) = now.pattern(track) else {
            return;
        };
        let layout = self.fit(now, pattern, view);
        let scroll = self.scrolled(&layout);
        let copies = pattern
            .words
            .iter()
            .filter(|word| now.place(word).as_ref() == Some(at));
        let shown = copies.filter_map(|word| {
            // A rest is at no height: only its step has to be seen.
            let pitch = word.pitches().next();
            let rect = layout.rect(word.step, word.length, pitch.unwrap_or(0))?;
            let to = layout.reveal(rect, scroll);
            let sideways = pitch.is_none() && pattern.kind == Kind::Notes;
            // Typed before it, the notes may be out of view.
            Some(match sideways {
                true if layout.sees_a_note(pattern, scroll.1) => (to.0, scroll.1),
                true => (to.0, layout.home().1),
                false => to,
            })
        });
        // The one that takes the least scrolling.
        let far = |to: &(f32, f32)| (to.0 - scroll.0).abs() + (to.1 - scroll.1).abs();
        if let Some(to) = shown.min_by(|a, b| far(a).total_cmp(&far(b))) {
            self.notes.scroll = Some(to);
        }
    }

    /// Where the notes are in the window.
    fn notes_bounds(&self, window: &Window) -> Bounds<Pixels> {
        let inside = inside(window);
        let height = match self.notes.full {
            true => inside.size.height - px(TITLE + STATUS),
            false => px(NOTES),
        };
        let top = inside.bottom() - px(STATUS) - height;
        Bounds::new(
            point(inside.left(), top),
            size(inside.size.width, height.max(px(1.0))),
        )
    }

    fn fit(&self, now: &Read, pattern: &airsteel::Pattern, view: (f32, f32)) -> Layout {
        let zoom = if self.notes.full {
            self.notes.zoom
        } else {
            (1.0, 1.0)
        };
        Layout::new(pattern, now.song.steps_per_bar(), view, zoom)
    }

    fn scrolled(&self, layout: &Layout) -> (f32, f32) {
        let scroll = self.notes.scroll.unwrap_or_else(|| layout.home());
        layout.clamp(scroll)
    }

    /// The pattern on the screen, and its layout.
    fn laid_out(&self, view: (f32, f32)) -> Option<(&Read, &airsteel::Pattern, Layout)> {
        let now = self.session.now()?;
        let pattern = now.pattern(self.notes.track?)?;
        let layout = match &self.notes.drag {
            Some(drag) if drag.layout.steps == pattern.steps => drag.layout,
            _ => self.fit(now, pattern, view),
        };
        Some((now, pattern, layout))
    }

    /// The middle of a note on the screen, for `measure` to take.
    #[cfg(feature = "measure")]
    pub fn some_note(&self, window: &Window) -> Option<gpui::Point<Pixels>> {
        let bounds = self.notes_bounds(window);
        let (_, pattern, layout) = self.laid_out(view(bounds))?;
        let scroll = self.scrolled(&layout);
        let mut notes = pattern.words.iter().filter_map(|word| {
            let pitch = match pattern.kind {
                Kind::Notes => word.pitches().next()?,
                Kind::Steps => 0,
            };
            let rect = layout.rect(word.step, word.length, pitch)?;
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            Some(point(px(x - scroll.0), px(y - scroll.1)))
        });
        Some(bounds.origin + notes.next()?)
    }

    fn spot(&self, position: gpui::Point<Pixels>, window: &Window) -> Option<Spot> {
        let bounds = self.notes_bounds(window);
        if !bounds.contains(&position) {
            return None;
        }
        let (_, pattern, layout) = self.laid_out(view(bounds))?;
        let on = position - bounds.origin;
        // The labels don't scroll sideways.
        if f32::from(on.x) < LABELS {
            return None;
        }
        let scroll = self.scrolled(&layout);
        let (x, y) = (f32::from(on.x) + scroll.0, f32::from(on.y) + scroll.1);
        let Some((index, pitch)) = layout.hit(pattern, x, y) else {
            let (step, pitch) = layout.empty(x, y)?;
            return Some(Spot::Empty(step, pitch));
        };
        let word = &pattern.words[index];
        let sounds = word.pitches().nth(pitch).unwrap_or_default();
        let rect = layout.rect(word.step, word.length, sounds)?;
        let grip = match layout.at_end(rect, x) {
            true => Grip::End,
            false => Grip::Body,
        };
        Some(Spot::Note(index, pitch, grip))
    }

    /// The string of a word of the track on the screen.
    fn strip(&self, index: usize, cx: &Context<Self>) -> Result<(Strip, usize), &'static str> {
        let (Some((now, text)), Some(track)) = (self.score(cx), self.notes.track) else {
            return Err("there is no score to change yet");
        };
        Strip::new(now, track, index, &text)
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.prevent_default();
        self.release(cx);
        self.try_again(cx);
        // Delete is for the notes now, until the code is clicked.
        window.focus(&self.notes.focus, cx);
        if !self.catch_up(true, cx) {
            return;
        }
        match self.spot(event.position, window) {
            Some(Spot::Note(step, ..)) if self.kind() == Some(Kind::Steps) => {
                let brush = match event.modifiers.shift {
                    true => Brush::Ghost,
                    false => Brush::Next,
                };
                self.paint(step, brush, event.position, window, cx);
            }
            Some(Spot::Note(word, pitch, grip)) => self.grab(word, pitch, grip, event, window, cx),
            Some(Spot::Empty(step, pitch)) => self.add(step, pitch, window, cx),
            None => {}
        }
    }

    fn kind(&self) -> Option<Kind> {
        let pattern = self.session.now()?.pattern(self.notes.track?)?;
        Some(pattern.kind)
    }

    /// Where a point of the window is in the layout of the notes.
    fn on_layout(&self, position: gpui::Point<Pixels>, window: &Window) -> Option<(f32, f32)> {
        let bounds = self.notes_bounds(window);
        let (_, _, layout) = self.laid_out(view(bounds))?;
        let scroll = self.scrolled(&layout);
        let on = position - bounds.origin;
        Some((f32::from(on.x) + scroll.0, f32::from(on.y) + scroll.1))
    }

    /// Starts a stroke at a step. It goes on until the button is up, and one
    /// undo takes it all back.
    fn paint(
        &mut self,
        step: usize,
        brush: Brush,
        position: gpui::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.text(cx);
        let (Some((now, filled)), Some(track), Some(from)) = (
            self.score(cx),
            self.notes.track,
            self.on_layout(position, window),
        ) else {
            return;
        };
        match Paint::new(now, track, step, &filled, brush) {
            Ok(paint) => {
                self.notes.paint = Some(Painting {
                    paint,
                    filled: self.filled.clone(),
                    from,
                    text,
                    edits: Edits::new(),
                    wrote: false,
                });
                self.stroke(window, cx);
            }
            Err(why) => self.refuse(why, cx),
        }
    }

    /// Writes the steps that the stroke went over.
    fn stroke(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(painting) = &mut self.notes.paint else {
            return;
        };
        let outcome = painting.paint.outcome();
        let outcome = match &painting.filled {
            Some(filled) => filled.without(outcome),
            None => outcome,
        };
        let edits = between(&painting.text, &painting.edits, &outcome.edits);
        painting.edits = outcome.edits;
        let replaced = painting.paint.replaced();
        let at = outcome.at.start;
        let writes = !edits.is_empty();
        let goes_on = painting.wrote;
        painting.wrote |= writes;
        self.editor.update(cx, |editor, cx| {
            if writes {
                editor.replace_ranges(edits, window, cx);
            }
            editor.set_selected_range(at..at, cx);
        });
        if writes {
            self.record(goes_on, cx);
        }
        let left = self.text(cx);
        self.notes.said = replaced.map(|said| (said.into(), left));
        cx.notify();
    }

    /// Says why a gesture does nothing, until the next one.
    fn refuse(&mut self, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.fail(why, None, cx);
        self.notes.refused = true;
    }

    fn try_again(&mut self, cx: &mut Context<Self>) {
        self.notes.said = None;
        if std::mem::take(&mut self.notes.refused) {
            self.trouble = None;
            cx.notify();
        }
    }

    fn grab(
        &mut self,
        index: usize,
        pitch: usize,
        grip: Grip,
        event: &MouseDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let view = view(self.notes_bounds(window));
        let Some((now, pattern, layout)) = self.laid_out(view) else {
            return;
        };
        let word = &pattern.words[index];
        let Some(at) = now.place(word) else {
            let why = "the score computed that: it isn't written anywhere";
            return self.refuse(why, cx);
        };
        self.notes.scroll = Some(self.scrolled(&layout));
        self.notes.chosen = Some((at.start, pitch));
        self.editor.update(cx, |editor, cx| {
            editor.set_selected_range(at.start..at.start, cx)
        });
        let (strip, word) = match self.strip(index, cx) {
            Ok(strip) => strip,
            Err(why) => return self.refuse(why, cx),
        };
        self.notes.drag = Some(Drag {
            strip,
            filled: self.filled.clone(),
            word,
            pitch,
            grip,
            from: event.position,
            by: Motion::default(),
            text: self.text(cx),
            edits: Edits::new(),
            wrote: false,
            layout,
        });
    }

    /// Writes a note where there is a rest, or where another starts, as a
    /// chord with it.
    fn add(&mut self, step: u32, pitch: u8, window: &mut Window, cx: &mut Context<Self>) {
        let view = view(self.notes_bounds(window));
        let Some((_, pattern, layout)) = self.laid_out(view) else {
            return;
        };
        let index = pattern.words.partition_point(|word| word.step <= step) - 1;
        let word = &pattern.words[index];
        let (into, shift, chord) = (step - word.step, word.shift, !is_rest(word));
        if chord && into > 0 {
            let why = "another note sounds there: a track plays one after the other, or a chord";
            return self.refuse(why, cx);
        }
        let scroll = self.scrolled(&layout);
        let last = word.pitches().len();
        let strip = self.strip(index, cx).map_err(String::from);
        let added = strip.and_then(|(strip, word)| match chord {
            true => strip.chord(word, pitch, shift),
            false => strip
                .add(word, into, pitch, shift)
                .ok_or("there is no such note where that string is used".into()),
        });
        match added {
            Ok(outcome) => {
                let outcome = self.written(outcome);
                self.notes.scroll = Some(scroll);
                self.notes.chosen = Some((outcome.at.start, last));
                self.write(outcome, window, cx);
            }
            Err(why) => self.refuse(why, cx),
        }
    }

    /// The right button: the note or the step under it.
    fn press_right(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.prevent_default();
        self.release(cx);
        self.try_again(cx);
        window.focus(&self.notes.focus, cx);
        if !self.catch_up(true, cx) {
            return;
        }
        if let Some(Spot::Note(word, pitch, _)) = self.spot(event.position, window) {
            self.delete(word, Some(pitch), window, cx);
        }
    }

    /// The key: what is lit, a step, a note, or all of a chord.
    fn delete_note(&mut self, _: &DeleteNote, window: &mut Window, cx: &mut Context<Self>) {
        self.release(cx);
        if !self.catch_up(true, cx) {
            return;
        }
        let (Some(now), Some(track), Some(at)) =
            (self.session.now(), self.notes.track, &self.notes.word)
        else {
            return;
        };
        let words = now.pattern(track).map(|pattern| pattern.words.iter());
        let index =
            words.and_then(|mut words| words.position(|word| now.place(word).as_ref() == Some(at)));
        if let Some(index) = index {
            self.delete(index, self.chosen(), window, cx);
        }
    }

    /// Which note of its word was clicked, if the cursor hasn't moved since.
    fn chosen(&self) -> Option<usize> {
        let (cursor, pitch) = self.notes.chosen?;
        (cursor == self.cursor).then_some(pitch)
    }

    fn delete(
        &mut self,
        index: usize,
        pitch: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notes.chosen = None;
        if self.kind() == Some(Kind::Steps) {
            let (Some((now, text)), Some(track)) = (self.score(cx), self.notes.track) else {
                return;
            };
            return match Paint::new(now, track, index, &text, Brush::Clear) {
                Ok(paint) => {
                    let said = paint.replaced();
                    self.write(self.written(paint.outcome()), window, cx);
                    let left = self.text(cx);
                    self.notes.said = said.map(|said| (said.into(), left));
                }
                Err(why) => self.refuse(why, cx),
            };
        }
        match self.strip(index, cx) {
            Ok((strip, word)) => {
                if let Some(outcome) = strip.delete(word, pitch) {
                    self.write(self.written(outcome), window, cx);
                }
            }
            Err(why) => self.refuse(why, cx),
        }
    }

    /// Changes the text, for one undo, and puts the cursor on the word.
    fn write(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.replace_ranges(outcome.edits, window, cx);
            editor.set_selected_range(outcome.at.start..outcome.at.start, cx);
        });
        self.record(false, cx);
        self.send_gesture(cx);
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.held() && event.pressed_button != Some(MouseButton::Left) {
            self.release(cx);
        }
        if self.notes.paint.is_some() {
            return self.paint_to(event.position, window, cx);
        }
        let Some(drag) = &mut self.notes.drag else {
            if self.notes.open || self.notes.full {
                let spot = self.spot(event.position, window);
                let at_end = matches!(spot, Some(Spot::Note(_, _, Grip::End)));
                if at_end != self.notes.at_end {
                    self.notes.at_end = at_end;
                    cx.notify();
                }
            }
            return;
        };
        let gone = event.position - drag.from;
        let whole = |gone: Pixels, size: f32| (f32::from(gone) / size).round() as i32;
        let by = Motion {
            steps: whole(gone.x, drag.layout.width),
            semitones: match drag.grip {
                Grip::Body => -whole(gone.y, drag.layout.height),
                Grip::End => 0,
            },
            ripple: event.modifiers.alt,
        };
        if by == drag.by {
            return;
        }
        // Where there is no such pitch, it stays at the last one.
        let level = Motion {
            semitones: drag.by.semitones,
            ..by
        };
        let to = [by, level].into_iter().find_map(|by| {
            let outcome = drag.strip.drag(drag.word, drag.pitch, drag.grip, by)?;
            let outcome = match &drag.filled {
                Some(filled) => filled.without(outcome),
                None => outcome,
            };
            Some((by, outcome))
        });
        let Some((by, outcome)) = to else {
            return;
        };
        drag.by = by;
        let stuck = by.ripple && by.steps > 0 && outcome.edits.is_empty();
        let edits = between(&drag.text, &drag.edits, &outcome.edits);
        drag.edits = outcome.edits;
        let pitch = drag.pitch;
        // However far it is dragged, one undo takes it back.
        let goes_on = drag.wrote;
        drag.wrote |= !edits.is_empty();
        if stuck {
            self.refuse(
                "what comes after can't move: its string has no rest at the end",
                cx,
            );
        }
        if edits.is_empty() {
            return;
        }
        let at = outcome.at.start;
        self.notes.chosen = Some((at, pitch));
        self.editor.update(cx, |editor, cx| {
            editor.replace_ranges(edits, window, cx);
            editor.set_selected_range(at..at, cx);
        });
        self.record(goes_on, cx);
    }

    /// The stroke goes on, over all that is between.
    fn paint_to(
        &mut self,
        position: gpui::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.notes_bounds(window);
        let to = self.on_layout(position, window);
        let (Some(painting), Some(to)) = (&self.notes.paint, to) else {
            return;
        };
        let Some((_, pattern, layout)) = self.laid_out(view(bounds)) else {
            return;
        };
        let crossed = layout.crossed(pattern, painting.from, to);
        if let Some(painting) = &mut self.notes.paint {
            painting.from = to;
            let before = painting.paint.outcome();
            crossed.into_iter().for_each(|step| painting.paint.go(step));
            if painting.paint.outcome() != before {
                self.stroke(window, cx);
            }
        }
    }

    pub(crate) fn release(&mut self, cx: &mut Context<Self>) {
        let held = self.notes.held();
        let drag = self.notes.drag.take();
        let drag = drag.filter(|drag| drag.wrote).map(|drag| drag.text);
        let paint = self.notes.paint.take();
        let paint = paint.filter(|paint| paint.wrote).map(|paint| paint.text);
        // Not before: half a gesture isn't to be heard. And one that went back
        // to where it began did nothing.
        if let Some(before) = drag.or(paint)
            && before != self.text(cx)
        {
            self.send_gesture(cx);
        }
        if held {
            cx.notify();
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = self.notes_bounds(window);
        let Some((now, pattern, layout)) = self.laid_out(view(bounds)) else {
            return;
        };
        // What is held would slip from the pointer.
        if self.notes.held() {
            return;
        }
        let delta = event.delta.pixel_delta(px(40.0));
        let (mut x, mut y) = (f32::from(delta.x), f32::from(delta.y));
        let from = self.scrolled(&layout);
        let keys = event.modifiers;
        if self.notes.full && keys.control != keys.shift {
            // One notch of a wheel is a fifth more, or less.
            let more = 1.2f32.powf(if y == 0.0 { x } else { y } / 40.0);
            let old = self.notes.zoom;
            let zoom = match keys.control {
                true => (old.0 * more, old.1),
                false => (old.0, old.1 * more),
            };
            let steps_per_bar = now.song.steps_per_bar();
            let new = Layout::new(pattern, steps_per_bar, view(bounds), zoom);
            // At the end of the zoom, no more of it is kept.
            if (new.width, new.height) == (layout.width, layout.height) {
                return;
            }
            let on = event.position - bounds.origin;
            let on = (f32::from(on.x), f32::from(on.y));
            self.notes.scroll = Some(new.zoomed(&layout, on, from));
            self.notes.zoom = zoom;
            return cx.notify();
        }
        // A wheel only goes up and down. With nothing there, or with shift, it
        // goes along the bars.
        if x == 0.0 && (keys.shift || layout.limits().1 == 0.0) {
            (x, y) = (y, 0.0);
        }
        self.notes.scroll = Some(layout.clamp((from.0 - x, from.1 - y)));
        cx.notify();
    }

    // ---- what it looks like ----

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let corners = gpui_component::window_corner_radii(window, cx);
        // Then there is no title bar but this one.
        let alone = matches!(window.window_decorations(), Decorations::Client { .. });
        let playing = self.session.is_playing();
        let lit = match self.record.is_on() {
            true => theme::RECORD,
            false => theme::AIR_300,
        };
        let readout = match self.session.position() {
            Some((bar, step)) => format!("BAR {bar:03}  STEP {step:02}"),
            None => "BAR ---  STEP --".into(),
        };
        let tempo = self.tempo.map(|tempo| format!("{tempo} BPM"));
        div()
            .h(px(HEADER))
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .flex_none()
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .bg(colour(theme::CARBON_800))
            .border_b_1()
            .border_color(colour(theme::LINE))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    // With the picture's own clear edge, 9 from the mark.
                    .gap(px(7.0))
                    // The mark in it is 26 tall.
                    .child(img(theme::LOGO).w(px(45.5)).h(px(29.0)))
                    .child(
                        div()
                            .font_family(theme::DISPLAY)
                            .text_size(px(16.0))
                            .text_color(colour(theme::STEEL_50))
                            .child("airsteel"),
                    ),
            )
            .child(div().w(px(1.0)).h(px(18.0)).bg(colour(theme::LINE)))
            // In a narrow window the name gives way, and nothing else does.
            .child(
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .text_color(colour(theme::STEEL_100))
                    .child(self.name()),
            )
            .children(self.standing(narrow(window)).map(|standing| {
                div()
                    .debug_selector(|| "standing".into())
                    .flex_none()
                    .text_color(colour(theme::INK_MUTED))
                    .child(standing)
            }))
            .child(div().flex_1())
            .children(self.listening(cx))
            .children(self.rec())
            .children(tempo.map(|tempo| {
                let label = div().flex_none().font_family(theme::CODE);
                let label = label.text_size(px(12.0));
                label.text_color(colour(theme::STEEL_500)).child(tempo)
            }))
            .child(
                div()
                    .debug_selector(|| "readout".into())
                    .flex_none()
                    .font_family(theme::CODE)
                    .text_size(px(12.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(3.0))
                    .bg(colour(theme::CARBON_900))
                    .border_1()
                    .border_color(colour(theme::LINE))
                    .text_color(colour(if playing { lit } else { theme::STEEL_700 }))
                    .child(readout),
            )
            .child(self.record_button(cx))
            .child(self.play_button(playing, cx))
            .when(alone, |header| {
                header
                    .on_mouse_down(MouseButton::Left, |event, window, _| {
                        // Not on a button.
                        if window.default_prevented() {
                            return;
                        }
                        match event.click_count {
                            2 => window.zoom_window(),
                            _ => window.start_window_move(),
                        }
                    })
                    .child(self.close_button(cx))
            })
    }

    /// Whether what is here, what is saved and what plays are the same, if they
    /// aren't. In short, `*` is for unsaved, as in the window's title.
    fn standing(&self, short: bool) -> Option<&'static str> {
        let heard = self.session.heard();
        let here = heard == Some(self.history.text());
        let as_saved = heard == Some(self.saved.as_str());
        let (long, brief) = match (self.unsaved, here, as_saved) {
            (false, true, _) => return None,
            (true, true, _) => ("unsaved \u{b7} plays this", "* \u{25b6} this"),
            (true, false, true) => ("unsaved \u{b7} plays the file", "* \u{25b6} file"),
            (true, false, false) if heard.is_some() => {
                ("unsaved \u{b7} plays an older text", "* \u{25b6} older")
            }
            (false, false, _) if heard.is_some() => {
                ("saved \u{b7} plays an older text", "\u{25b6} older")
            }
            (true, ..) => ("unsaved \u{b7} plays nothing", "* \u{25b6} nothing"),
            (false, ..) => ("saved \u{b7} plays nothing", "\u{25b6} nothing"),
        };
        Some(if short { brief } else { long })
    }

    fn close_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("close")
            .flex_none()
            .size(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.0))
            .text_size(px(16.0))
            .text_color(colour(theme::STEEL_300))
            .hover(|button| button.bg(colour(theme::CARBON_600)))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| {
                if this.may_close(cx) {
                    window.remove_window();
                }
            }))
            .child("\u{d7}")
    }

    /// One touches it: so it is of bright steel.
    fn play_button(&self, playing: bool, cx: &mut Context<Self>) -> impl IntoElement {
        // It ends a take too, and is red while there is one.
        let (red, playing) = (self.record.is_on(), playing || self.record.is_on());
        let lit = if red { theme::RECORD } else { theme::AIR_300 };
        let ring = match red {
            true => (theme::RECORD, theme::RECORD),
            false => (theme::STEEL_50, theme::STEEL_700),
        };
        let sign = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let ink = colour(if playing { lit } else { theme::STEEL_100 });
                let centre = bounds.center();
                if playing {
                    let corner = centre - point(px(4.0), px(4.0));
                    let square = Bounds::new(corner, size(px(8.0), px(8.0)));
                    return window.paint_quad(gpui::fill(square, ink));
                }
                let mut path = gpui::PathBuilder::fill();
                path.move_to(centre + point(px(-3.0), px(-5.0)));
                path.line_to(centre + point(px(5.5), px(0.0)));
                path.line_to(centre + point(px(-3.0), px(5.0)));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink);
                }
            },
        );
        div()
            .id("play")
            .flex_none()
            .size(px(30.0))
            .p(px(2.0))
            .rounded_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(colour(ring.0), 0.0),
                linear_color_stop(colour(ring.1), 1.0),
            ))
            .when(playing && !red, |ring| ring.shadow(theme::glow()))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| this.play_or_stop(&PlayOrStop, window, cx)))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .bg(colour(theme::CARBON_700))
                    .hover(|button| button.bg(colour(theme::CARBON_600)))
                    .child(sign.size_full()),
            )
    }

    fn code(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // The glow is behind the text: the editor has no such thing.
        let editor = self.editor.clone();
        let sounding = self.session.lights().into_iter().filter(|word| word.sounds);
        let sounding: Vec<Range<usize>> = sounding.map(|word| word.at).collect();
        let glow = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let editor = editor.read(cx);
                let lit = sounding.iter().filter_map(|at| editor.range_to_bounds(at));
                let lit: Vec<Bounds<Pixels>> = lit.collect();
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    for word in lit {
                        window.paint_drop_shadows(word, px(2.0).into(), &theme::glow());
                    }
                });
            },
        );
        div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .bg(colour(theme::VOID))
            .flex()
            .flex_row_reverse()
            .child(glow.absolute().size_full())
            .child(
                div().flex_1().min_w(px(0.0)).h_full().child(
                    Editor::new(&self.editor)
                        .appearance(false)
                        .bordered(false)
                        .h(gpui::relative(1.0))
                        .font(theme::code_font())
                        .text_size(px(14.0))
                        .line_height(px(23.0)),
                ),
            )
            // Painted after the code, and on its left.
            .child(self.margin(cx))
            .child(self.wheel(cx))
            .children(self.versions(cx))
    }

    /// What the notes are in: the keys go to them when it has the focus.
    fn keyed(&self, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .flex_none()
            .key_context(ON_NOTES)
            .track_focus(&self.notes.focus)
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::delete_note))
    }

    /// The line of the code that the cursor is on, to be seen while a note
    /// changes it.
    fn line(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let text = self.text(cx);
        let word = self.notes.word.clone();
        let word = word.filter(|word| text.get(word.clone()).is_some());
        let word = word.unwrap_or(self.cursor..self.cursor);
        let start = text[..word.start].rfind('\n').map_or(0, |at| at + 1);
        let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
        let number = text[..start].matches('\n').count() + 1;
        let line = &text[start..end];
        let mut from = start + line.len() - line.trim_start().len();
        // The word is in sight, however long the line.
        let before = text.get(from..word.start).unwrap_or_default();
        let far = before.char_indices().rev().nth(LINE_BEFORE);
        let cut = far.map_or("", |(at, _)| {
            from += at;
            "\u{2026}"
        });
        let shown = format!("{cut}{}", text.get(from..end).unwrap_or_default());
        let place = |at: usize| (at.max(from) - from + cut.len()).min(shown.len());
        let lit = place(word.start)..place(word.end);
        let style = HighlightStyle {
            color: Some(colour(theme::CARBON_900)),
            background_color: Some(colour(theme::AIR_300)),
            ..Default::default()
        };
        let lit = (!lit.is_empty()).then_some((lit, style));
        let number = div()
            .flex_none()
            .text_color(colour(theme::STEEL_700))
            .child(number.to_string());
        div()
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .gap(px(12.0))
            .font(theme::code_font())
            .text_size(px(13.0))
            .text_color(colour(theme::STEEL_100))
            .child(number)
            .child(StyledText::new(shown).with_highlights(lit))
    }

    fn notes(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let bounds = self.notes_bounds(window);
        let view = view(bounds);
        let corners = gpui_component::window_corner_radii(window, cx);
        let small = |ink: u32| div().text_size(px(12.0)).text_color(colour(ink));
        let mut title = div()
            .h(px(TITLE))
            .flex_none()
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .bg(colour(theme::CARBON_700))
            .border_t_1()
            .border_b_1()
            .border_color(colour(theme::LINE))
            .when(self.notes.full, |title| {
                title
                    .rounded_tl(corners.top_left)
                    .rounded_tr(corners.top_right)
            });
        let space = div()
            .h(bounds.size.height)
            .flex_none()
            .w_full()
            .bg(colour(theme::CARBON_800));
        let Some((now, pattern, layout)) = self.laid_out(view) else {
            let hint = small(theme::STEEL_500).child("Put the cursor in a track to see its notes");
            return div()
                .child(title.child(hint))
                .child(space)
                .into_any_element();
        };
        let what = match pattern.kind {
            Kind::Notes => "piano roll",
            Kind::Steps => "step grid",
        };
        let bars = pattern.steps / now.song.steps_per_bar();
        let bars = format!("{bars} {}", if bars == 1 { "bar" } else { "bars" });
        title = title
            .children(self.track_name(self.notes.track.unwrap_or_default(), cx))
            .child(small(theme::STEEL_500).child(what))
            .child(small(theme::STEEL_500).child(bars))
            .when(self.notes.full, |title| {
                title.child(self.line(cx)).children(self.listening(cx))
            });

        let position = self.session.position();
        let step = position.map(|(bar, step)| now.step(bar, step));
        let playing: Vec<Range<usize>> = self
            .session
            .lights()
            .into_iter()
            .map(|word| word.at)
            .collect();
        let chosen = self.chosen().filter(|_| pattern.kind == Kind::Notes);
        let picture = Picture::new(
            pattern,
            layout,
            self.scrolled(&layout),
            view,
            step,
            |word, pitch| {
                let here = step.map(|step| (step % u64::from(pattern.steps)) as u32);
                let on =
                    here.is_some_and(|here| (word.step..word.step + word.length).contains(&here));
                let Some(at) = now.place(word) else {
                    return if on { Look::Playing } else { Look::Plain };
                };
                // Of the copies of a word, the one that plays. And the score
                // on the screen may not be the one that plays.
                if on && playing.contains(&at) {
                    Look::Playing
                } else if self.notes.word.as_ref() == Some(&at)
                    && chosen.is_none_or(|chosen| chosen == pitch)
                {
                    Look::Pointed
                } else {
                    Look::Plain
                }
            },
        );
        let paint = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| picture.paint(bounds, window, cx),
        );
        div()
            .child(title)
            .child(
                space
                    .id("notes")
                    .cursor_pointer()
                    .when(self.notes.at_end, |space| space.cursor_col_resize())
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::press_right))
                    .on_scroll(cx.listener(Self::scroll))
                    .child(paint.size_full()),
            )
            .into_any_element()
    }

    fn status(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let corners = gpui_component::window_corner_radii(window, cx);
        // A long message takes more lines, upwards and over what is there: if
        // the notes moved, they would run away from the pointer.
        let line = div()
            .debug_selector(|| "status".into())
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .min_h(px(STATUS))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .px(px(16.0))
            .py(px(3.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .bg(colour(theme::CARBON_800))
            .border_t_1()
            .border_color(colour(theme::LINE))
            .text_size(px(12.0))
            .text_color(colour(theme::STEEL_500));
        let message = || {
            let message = div().debug_selector(|| "message".into());
            message.flex_1().min_w(px(0.0))
        };
        let line = match &self.trouble {
            Some((why, at)) => {
                let at = *at;
                line.child(
                    div()
                        .size(px(7.0))
                        .flex_none()
                        .rounded_full()
                        .bg(colour(theme::RECORD)),
                )
                .child(
                    message()
                        .id("trouble")
                        .font_family(theme::CODE)
                        .text_color(colour(theme::STEEL_100))
                        .when_some(at, |why, at| {
                            why.cursor_pointer().on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.editor.update(cx, |editor, cx| {
                                        editor.set_selected_range(at..at, cx);
                                        editor.focus(window, cx);
                                    });
                                },
                            ))
                        })
                        .child(why.clone()),
                )
            }
            None if let Some(says) = self.take_says() => line.child(message().child(says)),
            None if let Some((said, _)) = &self.notes.said => {
                line.child(message().child(said.clone()))
            }
            None if let Some(news) = &self.news => line.child(message().child(news.clone())),
            None => line.child(message().child(match self.xruns {
                0 => String::new(),
                1 => "the sound was late once".into(),
                times => format!("the sound was late {times} times"),
            })),
        };
        // In a narrow window, what is said matters more than the keys.
        let says = self.trouble.is_some() || self.notes.said.is_some() || self.news.is_some();
        let says = says || self.record.is_busy();
        let none = says && narrow(window);
        let late = if self.xruns > 0 { LATE } else { 0.0 };
        let few = inside(window).size.width < px(KEYS + late);
        let key = |key: &'static str, what: &'static str| {
            let key = div()
                .font_family(theme::CODE)
                .text_color(colour(theme::STEEL_300))
                .child(key);
            div().flex().flex_none().gap(px(6.0)).child(key).child(what)
        };
        let play = match self.session.is_playing() {
            true => "stop",
            false => "play",
        };
        let mut keys = vec![
            ("ctrl-space", play),
            ("ctrl-enter", "send"),
            ("ctrl-s", "save"),
        ];
        match self.notes.full {
            _ if self.record.is_busy() => keys = vec![("esc", "stop")],
            _ if none => keys.clear(),
            _ if few => {}
            true => keys.extend([("ctrl/shift-scroll", "zoom"), ("esc", "back")]),
            false => keys.extend([
                ("ctrl-r", "notes"),
                ("ctrl-shift-r", "full size"),
                ("ctrl-shift-h", "versions"),
            ]),
        }
        let keys = keys.into_iter().map(|(name, what)| key(name, what));
        let line = line.when(!none, |line| {
            let hints = div().debug_selector(|| "keys".into()).flex_none();
            line.child(hints.flex().gap(px(10.0)).children(keys))
        });
        let room = div().relative().h(px(STATUS)).flex_none();
        room.child(line)
    }
}

/// The window without its shadow and its edge.
fn inside(window: &Window) -> Bounds<Pixels> {
    let mut out = gpui_component::window_paddings(window);
    // The library keeps a line of its own, clear, on each side with a shadow.
    for side in [&mut out.top, &mut out.right, &mut out.bottom, &mut out.left] {
        let line = if *side > px(0.0) { 1.0 } else { 0.0 };
        *side += px(theme::EDGE + line);
    }
    let space = window.viewport_size();
    Bounds::from_corners(
        point(out.left, out.top),
        point(space.width - out.right, space.height - out.bottom),
    )
}

fn narrow(window: &Window) -> bool {
    inside(window).size.width < px(NARROW)
}

fn view(bounds: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(bounds.size.width), f32::from(bounds.size.height))
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Notes { open, full, .. } = self.notes;
        let takes = self.record.open && !full;
        if (open || full) && std::mem::take(&mut self.notes.follow) {
            self.reveal(view(self.notes_bounds(window)));
        }
        let ink: Hsla = colour(theme::STEEL_100);
        // Square if the window is tiled, or if its corners can't be seen
        // through: nothing may show in them, and no space is lost.
        let corners = gpui_component::window_corner_radii(window, cx);
        let within = |radius: Pixels| (radius - px(theme::EDGE)).max(px(0.0));
        let studio = div()
            .relative()
            .size_full()
            .rounded_tl(within(corners.top_left))
            .rounded_tr(within(corners.top_right))
            .rounded_bl(within(corners.bottom_left))
            .rounded_br(within(corners.bottom_right))
            .flex()
            .flex_col()
            .bg(colour(theme::VOID))
            .font_family(theme::TEXT)
            .text_size(px(13.0))
            .text_color(ink)
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::send))
            .on_action(cx.listener(Self::play_or_stop))
            .on_action(cx.listener(Self::take_or_stop))
            .on_action(cx.listener(Self::show_notes))
            .on_action(cx.listener(Self::full_size))
            .on_action(cx.listener(Self::show_versions))
            .on_action(cx.listener(Self::solo))
            .on_action(cx.listener(Self::also_solo))
            .on_action(cx.listener(Self::mute))
            .on_action(cx.listener(Self::hear_all))
            .capture_key_up(cx.listener(Self::key_up))
            .capture_action(cx.listener(Self::undo))
            .capture_action(cx.listener(Self::redo))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.release(cx)),
            )
            .child(self.header(window, cx))
            .child(self.code(cx))
            .when(takes, |studio| {
                studio.child(self.take_panel(Self::take_height(window), cx))
            })
            .when(open && !full && !takes, |studio| {
                studio.child(self.keyed(cx).child(self.notes(window, cx)))
            })
            // The code goes on under the roll, for its undo, and takes no less
            // room, so that it isn't laid out again.
            .when(open && full, |studio| {
                studio.child(div().flex_none().h(px(TITLE + NOTES)))
            })
            .when(full, |studio| {
                let over = self.keyed(cx).occlude().absolute().top_0().left_0();
                // What is under it no longer hears of the mouse.
                let over = over.on_mouse_move(cx.listener(Self::drag)).on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.release(cx)),
                );
                studio.child(over.w_full().child(self.notes(window, cx)))
            })
            // Over the roll, where it takes more than a line.
            .child(self.status(window, cx));
        div()
            .size_full()
            .p(px(theme::EDGE))
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .bg(linear_gradient(
                180.0,
                linear_color_stop(colour(theme::STEEL_300), 0.0),
                linear_color_stop(colour(theme::STEEL_500), 1.0),
            ))
            .child(studio)
    }
}

mod mix;
mod record;

use mix::Volume;
use record::Recording;

#[cfg(test)]
mod tests;
