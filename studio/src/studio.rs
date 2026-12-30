// SPDX-License-Identifier: GPL-3.0-or-later
//! The window: the code, what plays, and the notes when they are asked for.

use std::ops::Range;
use std::path::PathBuf;

use airsteel::{Error, Kind, Song};
use airsteel_engine::play::folder_of;
use futures::StreamExt as _;
use gpui::{
    AnyElement, Bounds, Context, Decorations, Entity, FontStyle, HighlightStyle, Hsla, KeyBinding,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Render, ScrollEvent, SharedString,
    UnderlineStyle, Window, actions, canvas, div, img, linear_color_stop, linear_gradient, point,
    prelude::*, px, size,
};
use gpui_component::input::{
    Editor, EditorState, InputEditsEvent, TextDecoration, TextDecorationCollection,
};

use crate::engine::{Engine, Said};
use crate::notes::Layout;
use crate::panel::{Look, Picture};
use crate::score::{Edit, Held, Read, offset, word_at};
use crate::session::Session;
use crate::syntax::{Class, classes};
use crate::theme::{self, colour, faint};

const HEADER: f32 = 46.0;
const STATUS: f32 = 28.0;
/// The notes: their title, and themselves.
const TITLE: f32 = 32.0;
const NOTES: f32 = 290.0;

actions!(studio, [Save, PlayOrStop, ShowNotes]);

pub fn keys() -> [KeyBinding; 3] {
    [
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-space", PlayOrStop, None),
        KeyBinding::new("ctrl-r", ShowNotes, None),
    ]
}

pub struct Studio {
    path: PathBuf,
    /// What the file has, as far as we know.
    saved: String,
    unsaved: bool,
    /// Told that the file has changed, or that there is something to save, and
    /// asked again.
    warned: bool,
    pub editor: Entity<EditorState>,
    marks: Marks,
    cursor: usize,
    session: Session,
    reading: Reading,
    engine: Option<Engine>,
    xruns: u64,
    /// What went wrong, and at which byte of the text.
    trouble: Option<(SharedString, Option<usize>)>,
    tempo: Option<f64>,
    pub notes: Notes,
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
    /// The last one that was a save and is done.
    saved: u64,
    /// Those under way, with what was typed since each started.
    jobs: Vec<(u64, Vec<Edit>)>,
    /// One of them is of what is being typed. No more than one is, and if
    /// there was more typing it is done again.
    live: bool,
    again: bool,
}

/// The piano roll or the step grid.
#[derive(Default)]
pub struct Notes {
    pub open: bool,
    track: Option<usize>,
    /// Where the word is that the cursor is on.
    word: Option<Range<usize>>,
    scroll: (f32, f32),
    /// The cursor went to another word: it has to be shown.
    follow: bool,
    drag: Option<Drag>,
}

struct Drag {
    held: Held,
    from: Pixels,
    by: i32,
    /// It stays as it was while the note moves, or the rows would run away
    /// from the pointer.
    layout: Layout,
}

impl Studio {
    pub fn new(path: PathBuf, text: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(false)
                .default_value(text.clone())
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
                this.typed(window, cx);
            },
        )
        .detach();
        // Moving the cursor is no event, but it is a reason to paint.
        cx.observe(&editor, |this, editor, cx| {
            let cursor = editor.read(cx).cursor();
            if cursor != this.cursor {
                this.cursor = cursor;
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

        let mut this = Self {
            path,
            saved: text.clone(),
            unsaved: false,
            warned: false,
            editor,
            marks,
            cursor: 0,
            session: Session::default(),
            reading: Reading::default(),
            engine: None,
            xruns: 0,
            trouble: None,
            tempo: None,
            notes: Notes::default(),
        };
        this.colour_text(&text, cx);
        this.set_title(window);
        this.read(text, true, window, cx);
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

    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let unsaved = *text != *self.saved;
        self.warned = false;
        // Not at every key: on X11 it waits for the server's answer.
        if unsaved != self.unsaved {
            self.unsaved = unsaved;
            self.set_title(window);
        }
        self.colour_text(&text, cx);
        self.read(text.to_string(), false, window, cx);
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
        let on_disk = std::fs::read_to_string(&self.path);
        if on_disk.is_ok_and(|on_disk| on_disk != self.saved) && !self.warned {
            self.warned = true;
            let why = "not saved: the file has changed on disk. Save again to write over it";
            return self.fail(why, None, cx);
        }
        if let Err(e) = std::fs::write(&self.path, text.as_bytes()) {
            return self.fail(format!("not saved: {e}"), None, cx);
        }
        self.saved = text.to_string();
        self.unsaved = false;
        self.warned = false;
        self.set_title(window);
        self.read(self.saved.clone(), true, window, cx);
        cx.notify();
    }

    fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.unsaved || self.warned {
            return true;
        }
        self.warned = true;
        self.fail(
            "there are unsaved changes. Close again to lose them",
            None,
            cx,
        );
        false
    }

    /// Reads a score in the background: the file, if it was `saved`, or what
    /// is being typed.
    fn read(&mut self, text: String, saved: bool, window: &mut Window, cx: &mut Context<Self>) {
        let reading = &mut self.reading;
        if !saved && reading.live {
            reading.again = true;
            return;
        }
        reading.live |= !saved;
        reading.last += 1;
        let job = reading.last;
        reading.jobs.push((job, Vec::new()));
        let read = cx.background_executor().spawn(async move {
            let read = Song::read(&text).map(Read::new);
            read.map_err(|e| {
                let at = e
                    .line
                    .map(|line| offset(&text, line, e.column.unwrap_or(1)));
                (e, at)
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.done(job, saved, read, window, cx)
            });
        })
        .detach();
    }

    fn done(
        &mut self,
        job: u64,
        saved: bool,
        read: Result<Read, (Error, Option<usize>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reading = &mut self.reading;
        let at = reading.jobs.iter().position(|(id, _)| *id == job);
        let edits = at.map_or(Vec::new(), |at| reading.jobs.remove(at).1);
        reading.live &= saved;
        let late = job < reading.saved;
        if saved && !late {
            reading.saved = job;
        }
        match read {
            _ if late => {}
            Ok(mut read) => {
                edits.iter().for_each(|edit| read.edit(edit));
                self.trouble = None;
                self.marks.trouble.clear(cx);
                if saved {
                    self.tempo = read.song.to_json()["tempo"].as_f64();
                    self.session.save(read);
                    self.give();
                } else {
                    self.session.read(read);
                }
                self.point(cx);
            }
            // Half a word is no mistake: what is typed is judged when saved.
            Err(_) if !saved => {}
            Err((e, at)) if edits.is_empty() => self.fail(e.to_string(), at, cx),
            Err((e, _)) => self.fail(e.to_string(), None, cx),
        }
        if !saved && std::mem::take(&mut self.reading.again) {
            let text = self.text(cx).to_string();
            self.read(text, false, window, cx);
        }
        cx.notify();
    }

    fn fail(&mut self, why: impl Into<SharedString>, at: Option<usize>, cx: &mut Context<Self>) {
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
            self.fail("there is no score to play yet", None, cx);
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
                if this.update(cx, |this, cx| this.hear(said, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Ok(())
    }

    /// The engine plays the last good save: at once, or from the next bar.
    fn give(&mut self) {
        if let Some(engine) = &self.engine
            && let Some((id, read)) = self.session.give()
        {
            engine.load(id, read.song.to_json());
        }
    }

    fn hear(&mut self, said: Said, cx: &mut Context<Self>) {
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
                self.fail(format!("the engine: {message}"), None, cx);
            }
            Said::Gone => {
                self.engine = None;
                if self.session.is_playing() && self.trouble.is_none() {
                    self.fail("the engine ended", None, cx);
                }
                self.session.gone();
                self.light(cx);
            }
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

    pub fn show_notes(&mut self, _: &ShowNotes, _: &mut Window, cx: &mut Context<Self>) {
        self.notes.open = !self.notes.open;
        self.notes.drag = None;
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
            self.notes.scroll = (0.0, 0.0);
        }
        self.notes.follow |= moved && self.notes.drag.is_none();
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
        let layout = Layout::new(pattern, now.song.steps_per_bar(), view);
        let scroll = layout.clamp(self.notes.scroll);
        let copies = pattern
            .words
            .iter()
            .filter(|word| now.place(word).as_ref() == Some(at));
        let shown = copies.filter_map(|word| {
            let pitch = word.pitches().next().unwrap_or(layout.highest as u8);
            let rect = layout.rect(word.step, word.length, pitch)?;
            Some(layout.reveal(rect, scroll))
        });
        // The one that takes the least scrolling.
        let far = |to: &(f32, f32)| (to.0 - scroll.0).abs() + (to.1 - scroll.1).abs();
        if let Some(to) = shown.min_by(|a, b| far(a).total_cmp(&far(b))) {
            self.notes.scroll = to;
        }
    }

    /// Where the notes are in the window.
    pub fn notes_bounds(window: &Window) -> Bounds<Pixels> {
        let inside = inside(window);
        let top = inside.bottom() - px(STATUS + NOTES);
        let across = size(inside.size.width, px(NOTES));
        Bounds::new(point(inside.left(), top), across)
    }

    /// The pattern on the screen, and its layout.
    fn laid_out(&self, view: (f32, f32)) -> Option<(&Read, &airsteel::Pattern, Layout)> {
        let now = self.session.now()?;
        let pattern = now.pattern(self.notes.track?)?;
        let layout = match &self.notes.drag {
            Some(drag) if drag.layout.steps == pattern.steps => drag.layout,
            _ => Layout::new(pattern, now.song.steps_per_bar(), view),
        };
        Some((now, pattern, layout))
    }

    /// The middle of a note on the screen, for `measure` to take.
    #[cfg(feature = "measure")]
    pub fn some_note(&self, window: &Window) -> Option<gpui::Point<Pixels>> {
        let bounds = Self::notes_bounds(window);
        let (_, pattern, layout) = self.laid_out(view(bounds))?;
        let mut notes = pattern.words.iter().filter_map(|word| {
            let rect = layout.rect(word.step, word.length, word.pitches().next()?)?;
            Some(point(px(rect.x + rect.w / 2.0), px(rect.y + rect.h / 2.0)))
        });
        Some(bounds.origin + notes.next()?)
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The code keeps the focus.
        window.prevent_default();
        let bounds = Self::notes_bounds(window);
        let view = view(bounds);
        let text = self.text(cx);
        let Some((now, pattern, layout)) = self.laid_out(view) else {
            return;
        };
        let scroll = layout.clamp(self.notes.scroll);
        let on = event.position - bounds.origin;
        let (x, y) = (f32::from(on.x), f32::from(on.y));
        // The labels don't scroll sideways.
        if x < crate::notes::LABELS {
            return;
        }
        let Some((word, pitch)) = layout.hit(pattern, x + scroll.0, y + scroll.1) else {
            return;
        };
        let word = &pattern.words[word];
        let Some(at) = now.place(word) else {
            let why = "the score computed that note: it isn't written anywhere";
            return self.fail(why, None, cx);
        };
        let held = now.take(word, pitch, &text);
        self.notes.scroll = scroll;
        self.notes.drag = held.map(|held| Drag {
            held,
            from: event.position.y,
            by: 0,
            layout,
        });
        self.editor.update(cx, |editor, cx| {
            // However far it is dragged, one undo takes it back.
            editor.begin_undo_group();
            editor.set_selected_range(at.start..at.start, cx);
        });
        if self.notes.drag.is_none() {
            self.editor.update(cx, |editor, _| editor.end_undo_group());
        }
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.drag.is_some() && event.pressed_button != Some(MouseButton::Left) {
            return self.release(cx);
        }
        let Some(drag) = &mut self.notes.drag else {
            return;
        };
        let up = f32::from(drag.from - event.position.y) / drag.layout.height;
        let by = up.round() as i32;
        if by == drag.by {
            return;
        }
        // Where it can't go, it stays at the last place where it could.
        let Some(new) = drag.held.moved(by) else {
            return;
        };
        drag.by = by;
        let old = drag.held.at.clone();
        drag.held.at.end = old.start + new.len();
        self.editor.update(cx, |editor, cx| {
            editor.replace_ranges([(old.clone(), new)], window, cx);
            editor.set_selected_range(old.start..old.start, cx);
        });
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if self.notes.drag.take().is_some() {
            self.editor.update(cx, |editor, _| editor.end_undo_group());
            cx.notify();
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let view = view(Self::notes_bounds(window));
        let Some((_, _, layout)) = self.laid_out(view) else {
            return;
        };
        let delta = event.delta.pixel_delta(px(40.0));
        let (mut x, mut y) = (f32::from(delta.x), f32::from(delta.y));
        // A wheel only goes up and down. With nothing there, or with shift, it
        // goes along the bars.
        if x == 0.0 && (event.modifiers.shift || layout.limits().1 == 0.0) {
            (x, y) = (y, 0.0);
        }
        let from = layout.clamp(self.notes.scroll);
        self.notes.scroll = layout.clamp((from.0 - x, from.1 - y));
        cx.notify();
    }

    // ---- what it looks like ----

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let corners = gpui_component::window_corner_radii(window, cx);
        // Then there is no title bar but this one.
        let alone = matches!(window.window_decorations(), Decorations::Client { .. });
        let playing = self.session.is_playing();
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
            .child(
                div()
                    .text_color(colour(theme::STEEL_100))
                    .child(self.name()),
            )
            .when(self.unsaved, |header| {
                header.child(div().text_color(colour(theme::INK_MUTED)).child("unsaved"))
            })
            .child(div().flex_1())
            .children(tempo.map(|tempo| {
                let label = div().font_family(theme::CODE).text_size(px(12.0));
                label.text_color(colour(theme::STEEL_500)).child(tempo)
            }))
            .child(
                div()
                    .font_family(theme::CODE)
                    .text_size(px(12.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(3.0))
                    .bg(colour(theme::CARBON_900))
                    .border_1()
                    .border_color(colour(theme::LINE))
                    .text_color(colour(if playing {
                        theme::AIR_300
                    } else {
                        theme::STEEL_700
                    }))
                    .child(readout),
            )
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

    fn close_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("close")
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
        let sign = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let ink = colour(if playing {
                    theme::AIR_300
                } else {
                    theme::STEEL_100
                });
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
            .size(px(30.0))
            .p(px(2.0))
            .rounded_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(colour(theme::STEEL_50), 0.0),
                linear_color_stop(colour(theme::STEEL_700), 1.0),
            ))
            .when(playing, |ring| ring.shadow(theme::glow()))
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

    fn code(&self) -> impl IntoElement {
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
            .child(glow.absolute().size_full())
            .child(
                Editor::new(&self.editor)
                    .appearance(false)
                    .bordered(false)
                    .h(gpui::relative(1.0))
                    .font(theme::code_font())
                    .text_size(px(14.0))
                    .line_height(px(23.0)),
            )
    }

    fn notes(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let view = view(Self::notes_bounds(window));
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
            .border_color(colour(theme::LINE));
        let space = div()
            .h(px(NOTES))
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
        let track = &now.song.tracks[self.notes.track.unwrap_or_default()];
        let what = match pattern.kind {
            Kind::Notes => "piano roll",
            Kind::Steps => "step grid",
        };
        let bars = pattern.steps / now.song.steps_per_bar();
        let bars = format!("{bars} {}", if bars == 1 { "bar" } else { "bars" });
        title = title
            .child(
                div()
                    .font_family(theme::DISPLAY)
                    .text_size(px(11.0))
                    .text_color(colour(theme::STEEL_50))
                    .child(track.name.clone()),
            )
            .child(small(theme::STEEL_500).child(what))
            .child(small(theme::STEEL_500).child(bars));

        let position = self.session.position();
        let step = position.map(|(bar, step)| now.step(bar, step));
        let playing: Vec<Range<usize>> = self
            .session
            .lights()
            .into_iter()
            .map(|word| word.at)
            .collect();
        let picture = Picture::new(
            pattern,
            layout,
            layout.clamp(self.notes.scroll),
            view,
            step,
            |word| {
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
                } else if self.notes.word.as_ref() == Some(&at) {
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
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_scroll(cx.listener(Self::scroll))
                    .child(paint.size_full()),
            )
            .into_any_element()
    }

    fn status(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let corners = gpui_component::window_corner_radii(window, cx);
        let line = div()
            .h(px(STATUS))
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .flex_none()
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .bg(colour(theme::CARBON_800))
            .border_t_1()
            .border_color(colour(theme::LINE))
            .text_size(px(12.0))
            .text_color(colour(theme::STEEL_500));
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
                    div()
                        .id("trouble")
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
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
            None => line.child(div().flex_1().child(match self.xruns {
                0 => String::new(),
                1 => "the sound was late once".into(),
                times => format!("the sound was late {times} times"),
            })),
        };
        let key = |key: &'static str, what: &'static str| {
            let key = div()
                .font_family(theme::CODE)
                .text_color(colour(theme::STEEL_300))
                .child(key);
            div().flex().flex_none().gap(px(6.0)).child(key).child(what)
        };
        line.child(key(
            "ctrl-space",
            if self.session.is_playing() {
                "stop"
            } else {
                "play"
            },
        ))
        .child(key("ctrl-s", "save"))
        .child(key("ctrl-r", "notes"))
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

fn view(bounds: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(bounds.size.width), f32::from(bounds.size.height))
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.notes.open && std::mem::take(&mut self.notes.follow) {
            self.reveal(view(Self::notes_bounds(window)));
        }
        let ink: Hsla = colour(theme::STEEL_100);
        // Square if the window is tiled, or if its corners can't be seen
        // through: nothing may show in them, and no space is lost.
        let corners = gpui_component::window_corner_radii(window, cx);
        let within = |radius: Pixels| (radius - px(theme::EDGE)).max(px(0.0));
        let studio = div()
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
            .on_action(cx.listener(Self::play_or_stop))
            .on_action(cx.listener(Self::show_notes))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.release(cx)),
            )
            .child(self.header(window, cx))
            .child(self.code())
            .when(self.notes.open, |studio| {
                studio.child(self.notes(window, cx))
            })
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
