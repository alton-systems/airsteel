// SPDX-License-Identifier: GPL-3.0-or-later
//! Solo, mute and volume, in the window. The first two are how one listens:
//! the engine is told, and the text stays. The volume is music, and is
//! written.

use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, Context, DispatchPhase, HitboxBehavior, MouseButton, MouseDownEvent,
    Pixels, Point, ScrollEvent, SharedString, TextAlign, TextRun, Window, canvas, div, fill, point,
    prelude::*, px, quad, size, transparent_black,
};
use gpui_component::input::InputHitArea;

use super::{AlsoSolo, HearAll, Mute, Solo, Studio};
use crate::score::{Gain, Key, Read};
use crate::take::Choice;
use crate::theme::{self, colour, faint};

/// Beside the code, for the buttons of each track.
const MARGIN: f32 = 46.0;
const BUTTON: f32 = 16.0;
const BLINK: Duration = Duration::from_millis(500);
/// So long after the wheel's last notch, it is another action.
const BURST: Duration = Duration::from_millis(400);
const LOUDEST: f64 = 2.0;
/// The lines that one notch of a wheel sends on X11.
const NOTCH: f32 = 3.0;
/// And the pixels of a touchpad that are as much.
const NOTCH_PIXELS: f32 = 40.0;

/// The gain that the wheel wrote last.
pub(super) struct Volume {
    track: usize,
    /// Where it is, and the text that it is in.
    at: Range<usize>,
    text: SharedString,
    when: Instant,
}

/// What the wheel has to write.
struct Change {
    at: Range<usize>,
    new: String,
    /// Where the number will be.
    number: Range<usize>,
    gain: f64,
    /// The tracks that it is the gain of.
    tracks: Vec<Key>,
}

/// Where one listens differently, and what a button does.
#[derive(Clone, Copy, PartialEq)]
enum Button {
    Solo,
    Mute,
}

const BUTTONS: [(Button, &str, f32); 2] = [(Button::Solo, "S", 6.0), (Button::Mute, "M", 25.0)];

impl Studio {
    // ---- solo and mute ----

    /// The track that the cursor is on, or that the notes show.
    fn current(&self) -> Option<Key> {
        let now = self.session.now()?;
        let pointed = now.pointed(self.cursor, self.notes.track);
        let shown = self
            .notes
            .track
            .filter(|_| self.notes.open || self.notes.full);
        let track = pointed.map(|pointed| pointed.track).or(shown)?;
        now.keys().into_iter().nth(track)
    }

    fn on_current(&mut self, button: Button, more: bool, cx: &mut Context<Self>) {
        self.try_again(cx);
        match self.current() {
            Some(track) => self.press_button(button, more, &[track], cx),
            None => self.refuse("put the cursor in a track, to hear it alone or mute it", cx),
        }
    }

    pub(super) fn solo(&mut self, _: &Solo, _: &mut Window, cx: &mut Context<Self>) {
        self.on_current(Button::Solo, false, cx);
    }

    pub(super) fn also_solo(&mut self, _: &AlsoSolo, _: &mut Window, cx: &mut Context<Self>) {
        self.on_current(Button::Solo, true, cx);
    }

    pub(super) fn mute(&mut self, _: &Mute, _: &mut Window, cx: &mut Context<Self>) {
        self.on_current(Button::Mute, false, cx);
    }

    pub(super) fn hear_all(&mut self, _: &HearAll, _: &mut Window, cx: &mut Context<Self>) {
        self.session.listen.clear();
        self.listened(cx);
    }

    fn press_button(&mut self, button: Button, more: bool, tracks: &[Key], cx: &mut Context<Self>) {
        let listen = &mut self.session.listen;
        match (button, more) {
            (Button::Solo, false) => listen.solo(tracks),
            (Button::Solo, true) => listen.also_solo(tracks),
            (Button::Mute, _) => listen.mute(tracks),
        }
        self.listened(cx);
    }

    /// What is heard is something else, from now on.
    fn listened(&mut self, cx: &mut Context<Self>) {
        for (id, silent) in self.session.hush() {
            if let Some(engine) = &self.engine {
                engine.mute(id, &silent);
            }
        }
        self.keep_listening(cx);
        cx.notify();
    }

    /// How one listens and records, beside the song.
    fn to_keep(&self) -> Option<String> {
        let listen = self.session.listen.to_json();
        let Some(record) = self.record.choice.to_json() else {
            return listen;
        };
        let listen = listen.and_then(|kept| serde_json::from_str(&kept).ok());
        let mut kept = listen.unwrap_or_else(|| serde_json::json!({"v": 1}));
        kept["record"] = record;
        Some(kept.to_string())
    }

    pub(super) fn kept_choice(&self) -> Choice {
        let kept: serde_json::Value = self
            .kept
            .as_deref()
            .and_then(|kept| serde_json::from_str(kept).ok())
            .unwrap_or_default();
        Choice::from_json(&kept["record"])
    }

    /// Keeps it for the next time, if it changed, and blinks while it matters.
    pub(super) fn keep_listening(&mut self, cx: &mut Context<Self>) {
        let now = self.to_keep();
        if now != self.kept {
            self.history.keep_aside(now.clone());
            self.kept = now;
            self.ask(cx);
        }
        if self.blinking || self.session.listening().is_none() {
            return;
        }
        self.blinking = true;
        self.lit = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let goes_on = this.update(cx, |this, cx| {
                    this.blinking = this.session.listening().is_some();
                    this.lit = !this.lit;
                    cx.notify();
                    this.blinking
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// In the top bar, while something isn't heard as it is: a click clears it.
    pub(super) fn listening(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let says = self.session.listening()?;
        let ink = match self.lit {
            true => colour(theme::AIR_300),
            false => faint(theme::AIR_300, 0.35),
        };
        Some(
            div()
                .id("listening")
                .debug_selector(|| "listening".into())
                // In a narrow window its end gives way.
                .min_w(px(90.0))
                .truncate()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(3.0))
                .border_1()
                .border_color(ink)
                .font_family(theme::CODE)
                .text_size(px(11.0))
                .text_color(ink)
                .cursor_pointer()
                .hover(|sign| sign.bg(colour(theme::CARBON_600)))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(|this, _, window, cx| this.hear_all(&HearAll, window, cx)))
                .child(says),
        )
    }

    fn is_on(&self, button: Button, tracks: &[Key]) -> bool {
        let listen = &self.session.listen;
        tracks.iter().all(|track| match button {
            Button::Solo => listen.is_solo(track),
            Button::Mute => listen.is_muted(track),
        })
    }

    /// The name of the track in the panel, with its buttons: the wheel over it
    /// is its volume.
    pub(super) fn track_name(&self, track: usize, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let key = self.session.now()?.keys().into_iter().nth(track)?;
        let name = div()
            .debug_selector(|| "track name".into())
            .font_family(theme::DISPLAY)
            .text_size(px(11.0))
            .text_color(colour(theme::STEEL_50))
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, window, cx| {
                if event.modifiers.alt {
                    this.turn(track, event, window, cx);
                }
            }))
            .child(key.name.clone());
        let buttons = BUTTONS.map(|(button, letter, _)| {
            let on = self.is_on(button, std::slice::from_ref(&key));
            let key = key.clone();
            div()
                .id(letter)
                .debug_selector(|| format!("panel {letter}"))
                .size(px(BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.0))
                .border_1()
                .border_color(edge(on, button))
                .when(on, |sign| sign.bg(edge(on, button)))
                .font_family(theme::CODE)
                .text_size(px(10.0))
                .text_color(ink(on))
                .cursor_pointer()
                .when(!on, |sign| {
                    sign.hover(|sign| sign.bg(colour(theme::CARBON_600)))
                })
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let more = event.modifiers().shift;
                    this.press_button(button, more, std::slice::from_ref(&key), cx);
                }))
                .child(letter)
        });
        let name = div().flex().items_center().gap(px(10.0)).child(name);
        Some(name.child(div().flex().gap(px(4.0)).children(buttons)))
    }

    /// The tracks that start at each line of the code: the byte of the first,
    /// and what they are called.
    fn starts(&self, cx: &App) -> Vec<(usize, Vec<Key>)> {
        let Some(now) = self.session.now() else {
            return Vec::new();
        };
        let text = self.editor.read(cx).value();
        let mut lines: Vec<(usize, Vec<Key>)> = Vec::new();
        for (track, key) in now.keys().into_iter().enumerate() {
            let Some(at) = now.written(track).map(|at| at.start) else {
                continue;
            };
            let same = |other: usize| {
                let between = text.get(at.min(other)..at.max(other));
                between.is_some_and(|between| !between.contains('\n'))
            };
            match lines.iter_mut().find(|(other, _)| same(*other)) {
                Some((_, keys)) => keys.push(key),
                None => lines.push((at, vec![key])),
            }
        }
        lines
    }

    /// The buttons beside each `(track ...)`. Painted after the editor, which
    /// only then knows where its lines are.
    pub(super) fn margin(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = self.editor.clone();
        let rows = self.starts(cx).into_iter();
        let rows: Vec<_> = rows
            .map(|(at, keys)| (at, BUTTONS.map(|(button, ..)| self.is_on(button, &keys))))
            .collect();
        let buttons = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let line = |at: &usize| editor.read(cx).range_to_bounds(&(*at..*at));
                let rows = rows.iter().filter_map(|(at, on)| Some((line(at)?, *on)));
                let rows: Vec<_> = rows.collect();
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    for (line, on) in rows {
                        for ((button, letter, x), on) in BUTTONS.into_iter().zip(on) {
                            let at = square(bounds, line, x);
                            paint_button(at, button, letter, on, window, cx);
                        }
                    }
                });
            },
        );
        div()
            .id("margin")
            .debug_selector(|| "margin".into())
            .flex_none()
            .w(px(MARGIN))
            .h_full()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_margin))
            .child(buttons.size_full())
    }

    fn press_margin(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The keys stay where they were.
        window.prevent_default();
        let x = f32::from(event.position.x - super::inside(window).left());
        let on =
            |(_, _, left): &(Button, &str, f32)| (*left - 2.0..*left + BUTTON + 1.0).contains(&x);
        let Some((button, ..)) = BUTTONS.into_iter().find(on) else {
            return;
        };
        let editor = self.editor.read(cx);
        let rows = self.starts(cx).into_iter();
        let mut here = rows.filter(|(at, _)| {
            let line = editor.range_to_bounds(&(*at..*at));
            line.is_some_and(|line| (line.top()..line.bottom()).contains(&event.position.y))
        });
        if let Some((_, tracks)) = here.next() {
            self.press_button(button, event.modifiers.shift, &tracks, cx);
        }
    }

    // ---- the volume ----

    /// Hears the wheel over the code before the editor does, for `alt`.
    pub(super) fn wheel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let studio = cx.weak_entity();
        let over = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    let ours = phase == DispatchPhase::Capture && event.modifiers.alt;
                    if !ours || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    cx.stop_propagation();
                    let _ = studio.update(cx, |this, cx| {
                        if let Some(track) = this.track_under(event.position, cx) {
                            this.turn(track, event, window, cx);
                        }
                    });
                });
            },
        );
        over.absolute().size_full()
    }

    /// The track that is written at a point of the code, or in its line.
    fn track_under(&self, position: Point<Pixels>, cx: &App) -> Option<usize> {
        let now = self.session.now()?;
        let editor = self.editor.read(cx);
        let hit = editor.hit_test(position)?;
        let text = editor.value();
        let line = hit.row.map(|row| {
            let lines = text.split_inclusive('\n').take(row);
            let start: usize = lines.map(str::len).sum();
            let rest = &text[start..];
            start + rest.len() - rest.trim_start_matches([' ', '\t']).len()
        });
        let on = match hit.area {
            InputHitArea::Text { offset, .. } => Some(offset),
            _ => None,
        };
        let shown = self.notes.track;
        [on, line].into_iter().flatten().find_map(|at| {
            let tracks = now.tracks_at(at);
            shown
                .filter(|track| tracks.contains(track))
                .or(tracks.first().copied())
        })
    }

    /// The wheel over a track: its gain, in the text and at once in the engine.
    fn turn(
        &mut self,
        at: usize,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.notes.held() {
            return;
        }
        let delta = event.delta.pixel_delta(px(NOTCH_PIXELS / NOTCH));
        // With `alt`, some send it sideways.
        let delta = if delta.y == px(0.0) { delta.x } else { delta.y };
        self.turned += f32::from(delta) / NOTCH_PIXELS;
        // Three thirds may be a little less than one.
        let notches = (self.turned + 0.01 * self.turned.signum()).trunc();
        if notches == 0.0 {
            return;
        }
        self.turned -= notches;
        self.try_again(cx);
        // What was just typed may have put another track before it.
        let keys = |this: &Self| this.session.now().map(Read::keys).unwrap_or_default();
        let key = keys(self).into_iter().nth(at);
        if !self.catch_up(false, cx) {
            return;
        }
        let Some(track) = keys(self).iter().position(|now| Some(now) == key.as_ref()) else {
            return;
        };
        match self.louder(track, notches as i32, cx) {
            Ok(change) => self.write_gain(track, change, window, cx),
            Err(why) => self.refuse(why, cx),
        }
    }

    fn louder(&self, track: usize, notches: i32, cx: &App) -> Result<Change, &'static str> {
        const COMPUTED: &str = "the score computes that gain: change it in the code";
        let now = self
            .session
            .now()
            .ok_or("there is no score to change yet")?;
        let text = self.editor.read(cx).value();
        let keys = now.keys();
        // What the wheel wrote a moment ago may not have been read yet.
        let last = self.volume.as_ref();
        let last = last.filter(|last| last.track == track && last.text == text);
        let said = now.gain(track).ok_or(COMPUTED)?;
        let same = |same: &dyn Fn(usize) -> bool| -> Vec<Key> {
            let keys = keys.iter().enumerate();
            let same = keys.filter(|(other, _)| *other == track || same(*other));
            same.map(|(_, key)| key.clone()).collect()
        };
        let written = now.written(track);
        let tracks = match said {
            Gain::At(at) => same(&|other| now.gain(other) == Some(&Gain::At(at.clone()))),
            _ => same(&|other| written.is_some() && now.written(other) == written),
        };
        let number = match (last, said) {
            (Some(last), _) => Some(last.at.clone()),
            (None, Gain::At(at)) => Some(at.clone()),
            (None, Gain::Unsaid) => None,
            (None, Gain::Nowhere) => return Err(COMPUTED),
        };
        let Some(at) = number else {
            // It has the one that a track has when it doesn't say.
            let gain = turned(0.5, notches);
            let written = written.ok_or(COMPUTED)?;
            let (at, before) = place_for_gain(&text, written, now.instrument(track));
            let start = at + before.len() + "(gain ".len();
            let new = format!("{gain:?}");
            return Ok(Change {
                at: at..at,
                number: start..start + new.len(),
                new: format!("{before}(gain {new})"),
                gain,
                tracks,
            });
        };
        let old: Option<f64> = text.get(at.clone()).and_then(|old| old.parse().ok());
        let gain = turned(old.ok_or(COMPUTED)?, notches);
        let new = format!("{gain:?}");
        Ok(Change {
            number: at.start..at.start + new.len(),
            at,
            new,
            gain,
            tracks,
        })
    }

    fn write_gain(
        &mut self,
        track: usize,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Change {
            at,
            new,
            number,
            gain,
            tracks,
        } = change;
        let before = self.text(cx);
        let now = cx.background_executor().now();
        let goes_on = self.volume.as_ref().is_some_and(|last| {
            let soon = now.saturating_duration_since(last.when) < BURST;
            last.track == track && last.text == before && soon
        });
        if before[at.clone()] != *new {
            let moved = |place: usize| match place {
                place if place >= at.end => place - at.len() + new.len(),
                place => place.min(at.start),
            };
            self.editor.update(cx, |editor, cx| {
                // Neither the cursor nor the page moves: one is looking at
                // where the wheel is.
                let (selected, scroll) = (editor.selected_range(), editor.scroll_offset());
                editor.replace_ranges([(at.clone(), &new)], window, cx);
                editor.set_selected_range(moved(selected.start)..moved(selected.end), cx);
                editor.set_scroll_offset(scroll, cx);
            });
            self.record(goes_on, cx);
            self.run = None;
            self.hear_recovered();
        }
        self.gain_now(&tracks, gain);
        let text = self.text(cx);
        let names: Vec<&str> = tracks.iter().map(|key| &*key.name).collect();
        let said = format!("the gain of {} is {gain:?}", names.join(", "));
        self.notes.said = Some((said.into(), text.clone()));
        self.volume = Some(Volume {
            track,
            at: number,
            text,
            when: now,
        });
        // Once the wheel rests, the engine gets the text too.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BURST).await;
            let _ = this.update(cx, |this, cx| {
                let text = this.text(cx);
                let last = this.volume.as_ref();
                if last.is_some_and(|last| last.when == now && last.text == text) {
                    this.send_by_itself(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Of all that sounds, or waits for its bar: the next one may be a while.
    fn gain_now(&self, tracks: &[Key], gain: f64) {
        let Some(engine) = &self.engine else {
            return;
        };
        for (id, keys) in self.session.at_the_engine() {
            for (track, key) in keys.iter().enumerate() {
                if tracks.contains(key) {
                    engine.gain(id, track, gain);
                }
            }
        }
    }
}

/// Some notches up or down, in steps that are smaller where it is soft.
fn turned(gain: f64, notches: i32) -> f64 {
    let mut hundredths = (gain * 100.0).round() as i64;
    let most = (LOUDEST * 100.0) as i64;
    for _ in 0..notches.unsigned_abs().min(200) {
        let up = notches > 0;
        let small = hundredths < 10 || hundredths == 10 && !up;
        let step = if small { 1 } else { 2 };
        hundredths += if up { step } else { -step };
    }
    hundredths.clamp(0, most) as f64 / 100.0
}

/// Where a `(gain ...)` goes in a track that has none, and what is before it:
/// after the instrument, or else at the end.
fn place_for_gain(
    text: &str,
    written: &Range<usize>,
    instrument: Option<&Range<usize>>,
) -> (usize, &'static str) {
    let after = instrument.and_then(|at| {
        let inside = written.start <= at.start && at.end < written.end;
        let rest = text.get(at.end..written.end).filter(|_| inside)?;
        let closes = rest.trim_start().starts_with(')');
        closes.then(|| at.end + rest.len() - rest.trim_start().len() + 1)
    });
    (after.unwrap_or(written.end - 1), " ")
}

/// Where a button is, beside its line.
fn square(margin: Bounds<Pixels>, line: Bounds<Pixels>, x: f32) -> Bounds<Pixels> {
    let down = (line.size.height - px(BUTTON)) / 2.0;
    let corner = point(margin.left() + px(x), line.top() + down);
    Bounds::new(corner, size(px(BUTTON), px(BUTTON)))
}

fn edge(on: bool, button: Button) -> gpui::Hsla {
    colour(match (on, button) {
        (false, _) => theme::LINE,
        (true, Button::Solo) => theme::AIR_300,
        (true, Button::Mute) => theme::STEEL_300,
    })
}

fn ink(on: bool) -> gpui::Hsla {
    colour(if on {
        theme::CARBON_900
    } else {
        theme::STEEL_500
    })
}

fn paint_button(
    at: Bounds<Pixels>,
    button: Button,
    letter: &'static str,
    on: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let line = edge(on, button);
    match on {
        true => window.paint_quad(fill(at, line).corner_radii(px(3.0))),
        false => {
            let none = transparent_black();
            window.paint_quad(quad(at, px(3.0), none, px(1.0), line, Default::default()));
        }
    }
    let run = TextRun {
        len: letter.len(),
        font: theme::code_font(),
        color: ink(on),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = window.text_system();
    let letter = text.shape_line(letter.into(), px(10.0), &[run], None);
    let left = at.left() + (at.size.width - letter.width) / 2.0;
    let from = point(left, at.top());
    let _ = letter.paint(from, at.size.height, TextAlign::Left, None, window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_is_small_and_stays_in_what_a_gain_may_be() {
        assert_eq!(turned(0.5, 1), 0.52);
        assert_eq!(turned(0.7, -1), 0.68);
        assert_eq!(turned(0.1, -1), 0.09);
        assert_eq!(turned(0.1, 1), 0.12);
        assert_eq!(turned(0.01, -3), 0.0);
        assert_eq!(turned(1.99, 2), 2.0);
        // Back where it was.
        assert_eq!(turned(turned(0.55, 7), -7), 0.55);
    }

    #[test]
    fn a_new_gain_goes_after_the_instrument() {
        let place = |text: &str, instrument: Option<&str>| {
            let at = instrument.map(|word| {
                let at = text.find(word).unwrap();
                at..at + word.len()
            });
            let (at, before) = place_for_gain(text, &(0..text.len()), at.as_ref());
            format!("{}{before}(gain 1){}", &text[..at], &text[at..])
        };
        assert_eq!(
            place(
                "(track \"a\" (instrument \"hat\" )\n  (steps \"x\"))",
                Some("\"hat\"")
            ),
            "(track \"a\" (instrument \"hat\" ) (gain 1)\n  (steps \"x\"))"
        );
        assert_eq!(
            place("(track \"a\" (instrument what) (steps \"x\"))", None),
            "(track \"a\" (instrument what) (steps \"x\") (gain 1))"
        );
    }
}
