// SPDX-License-Identifier: GPL-3.0-or-later
//! Recording a take, in the window: the input, its level, the sound on the
//! grid of the bars, and the track that is written at the end.

use std::time::{Duration, Instant};

use airsteel_engine::sample::MAX_FILE_BYTES;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Focusable as _, MouseButton, Pixels,
    SharedString, TextAlign, TextRun, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, size,
};

use super::{STATUS, Studio, TITLE, TakeOrStop};
use crate::engine::Said;
use crate::take::{self, Choice, Input, Plan, Source, WAVE_RATE};
use crate::theme::{self, colour, faint};

/// How many bars are in view, with the one that counts in.
const BARS: f32 = 6.0;
/// Above the wave, for the numbers of the bars.
const NUMBERS: f32 = 20.0;
const METER: f32 = 180.0;
/// The meter goes from here to 0, in decibels.
const SOFTEST: f32 = -60.0;
/// The loudest is shown for so long.
const HOLD: Duration = Duration::from_secs(2);
/// More than this, and some sound was lost: the engine's own number.
const SLIP_MS: f64 = 3.0;

#[derive(Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Idle,
    /// The engine is asked for the input.
    Opening,
    CountingIn(Instant),
    Rolling(String),
    /// Stopped: the last of it is on its way.
    Ending,
}

#[derive(Default)]
pub(super) struct Recording {
    pub(super) open: bool,
    stage: Stage,
    pub(super) choice: Choice,
    inputs: Vec<Input>,
    /// The list of inputs shows.
    picking: bool,
    armed: Option<Source>,
    plan: Option<Plan>,
    /// The loudest now, and the loudest of the last while.
    level: f32,
    top: Option<(f32, Instant)>,
    wave: Vec<f32>,
    /// What to know of the input, while it is used.
    notes: Vec<String>,
    /// The inputs whose latency isn't known, once that was said.
    told: Vec<String>,
    /// One that is muted: asked again, it is recorded.
    muted: Option<String>,
}

impl Recording {
    /// It counts in, or records.
    pub(super) fn is_on(&self) -> bool {
        matches!(self.stage, Stage::CountingIn(_) | Stage::Rolling(_))
    }

    /// From when it is asked for until all of it is there.
    pub(super) fn is_busy(&self) -> bool {
        self.stage != Stage::Idle
    }

    /// What to record from: what was chosen, if it is there.
    fn source(&self) -> Option<Source> {
        let chosen = self.choice.source.as_ref();
        let there = |(id, channels): &&Source| {
            let last = channels.iter().max().copied().unwrap_or(1);
            let mut inputs = self.inputs.iter();
            inputs.any(|input| input.id == *id && last <= input.channels)
        };
        let own = || {
            let default = self.inputs.iter().find(|input| input.default);
            let input = default.or(self.inputs.first())?;
            Some((input.id.clone(), vec![1]))
        };
        chosen.filter(there).cloned().or_else(own)
    }

    fn named(&self, (id, channels): &Source) -> String {
        let input = self.inputs.iter().find(|input| input.id == *id);
        let name = input.map_or(&**id, |input| &input.name);
        format!("{name} \u{b7} {}", take::channels(channels))
    }
}

impl Studio {
    // ---- from the key to the text ----

    pub fn take_or_stop(&mut self, _: &TakeOrStop, window: &mut Window, cx: &mut Context<Self>) {
        self.release(cx);
        self.try_again(cx);
        match self.record.stage {
            Stage::Idle => {}
            Stage::Opening | Stage::Ending => return,
            _ => return self.stop_take(cx),
        }
        // What is recorded over is what is in the editor.
        if !self.catch_up(false, cx) {
            return;
        }
        let Some(now) = self.session.now().cloned() else {
            return self.refuse("there is no score to record over yet", cx);
        };
        self.leave_full_size(window, cx);
        self.hear_recovered();
        self.tempo = now.song.to_json()["tempo"].as_f64();
        // Those that are still being read are older.
        self.reading.last += 1;
        self.reading.sent = self.reading.last;
        let text = self.text(cx);
        let playing = self.session.position().map(|(bar, _)| bar);
        self.record.plan = Some(Plan::new(&now, playing, self.cursor));
        self.session.send(&text, now);
        if self.engine.is_none()
            && let Err(e) = self.start_engine(window, cx)
        {
            return self.fail(e, None, cx);
        }
        self.give();
        let record = &mut self.record;
        record.open = true;
        record.picking = false;
        record.stage = Stage::Opening;
        record.wave.clear();
        record.notes.clear();
        // Each time: one may have been plugged in, or muted.
        self.with_engine(|engine| engine.inputs());
        cx.notify();
    }

    fn with_engine(&self, ask: impl FnOnce(&crate::engine::Engine)) {
        if let Some(engine) = &self.engine {
            ask(engine);
        }
    }

    /// What there is so far is kept, and the music stops with it.
    pub(super) fn stop_take(&mut self, cx: &mut Context<Self>) {
        self.with_engine(|engine| engine.stop());
        self.record.stage = Stage::Ending;
        self.session.stop();
        self.light(cx);
        cx.notify();
    }

    /// `esc`: whether it was for this. A take stops, and the panel closes when
    /// there is none.
    pub(super) fn leave_take(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        match self.record.stage {
            Stage::CountingIn(_) | Stage::Rolling(_) => self.stop_take(cx),
            Stage::Ending => {}
            Stage::Opening => self.record.stage = Stage::Idle,
            Stage::Idle => {
                let code = self.editor.focus_handle(cx).is_focused(window);
                // The search, say, has an `esc` of its own.
                if !self.record.open || !code && !self.notes.focus.is_focused(window) {
                    return false;
                }
                self.close_panel(cx);
            }
        }
        cx.notify();
        true
    }

    /// Nothing listens any more.
    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.record.open = false;
        if self.record.armed.take().is_some() {
            self.with_engine(|engine| engine.disarm());
        }
        cx.notify();
    }

    pub(super) fn hear_of_take(&mut self, said: Said, window: &mut Window, cx: &mut Context<Self>) {
        match said {
            Said::Inputs(inputs) => {
                self.record.inputs = inputs;
                if self.record.stage == Stage::Opening {
                    self.open_input(cx);
                }
            }
            Said::Armed { source, latency_ms } => self.armed(source, latency_ms, cx),
            Said::Level { peak, take } => {
                let now = cx.background_executor().now();
                let record = &mut self.record;
                record.level = peak.max(record.level * 0.8);
                let held = record.top.filter(|(top, since)| {
                    *top > peak && now.saturating_duration_since(*since) < HOLD
                });
                record.top = held.or(Some((peak, now)));
                record.wave.extend(take);
            }
            Said::Recording(file) => {
                self.record.wave.clear();
                // It may have been stopped just then.
                if matches!(self.record.stage, Stage::CountingIn(_)) {
                    self.record.stage = Stage::Rolling(plain(&file));
                }
            }
            Said::Take {
                file,
                seconds,
                peak,
                slip_ms,
            } => {
                let was_on = self.record.stage != Stage::Idle;
                self.record.stage = Stage::Idle;
                self.session.stop();
                self.light(cx);
                match file {
                    Some(file) => {
                        let warnings = warnings(peak, slip_ms);
                        self.keep_take(&plain(&file), seconds, &warnings, window, cx);
                    }
                    None if was_on && self.trouble.is_none() => {
                        self.say("stopped before the first bar: nothing was recorded", cx);
                    }
                    None => {}
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Opens the input that was chosen, once it is known what there is.
    fn open_input(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.record.source() else {
            self.record.stage = Stage::Idle;
            return self.refuse("there is no input to record from", cx);
        };
        let record = &mut self.record;
        record.notes.clear();
        let input = record.inputs.iter().find(|input| input.id == source.0);
        let input = input.cloned().unwrap_or_default();
        if let Some(chosen) = &record.choice.source
            && *chosen != source
        {
            let note = format!("{} isn't there: this is {}", chosen.0, input.name);
            record.notes.push(note);
        }
        if let Some(volume) = input.volume.filter(|volume| *volume > 100) {
            record.notes.push(format!(
                "its volume in the system is {volume}%: over 100% it may be cut at the top"
            ));
        }
        let asked_again = record.muted.take().is_some_and(|id| id == input.id);
        let go = !input.muted || asked_again;
        if !go {
            record.muted = Some(input.id);
            record.stage = Stage::Idle;
        }
        match record.armed.as_ref() == Some(&source) {
            true if go => self.count_in(cx),
            true => {}
            false => {
                record.armed = None;
                self.with_engine(|engine| engine.arm(&source));
            }
        }
        if !go {
            let why = format!(
                "{} is muted in the system: unmute it, or record again to record it so",
                input.name
            );
            self.refuse(why, cx);
        }
    }

    fn armed(&mut self, source: Source, latency_ms: Option<f64>, cx: &mut Context<Self>) {
        let record = &mut self.record;
        if !record.open {
            // Closed while it opened.
            return self.with_engine(|engine| engine.disarm());
        }
        if latency_ms.is_none() && !record.told.contains(&source.0) {
            let all = take::sources(&record.inputs);
            // One channel is enough to measure.
            let place = all.iter().position(|(input, _)| input.id == source.0);
            if let Some(place) = place {
                record.notes.push(format!(
                    "its latency was never measured, so a take may be some milliseconds late: \
                     airsteel latency --input {}",
                    place + 1
                ));
                record.told.push(source.0.clone());
            }
        }
        record.armed = Some(source);
        if record.stage == Stage::Opening {
            self.count_in(cx);
        }
    }

    fn count_in(&mut self, cx: &mut Context<Self>) {
        let playing = self.session.position().map(|(bar, _)| bar);
        let (Some(now), Some(plan)) = (self.session.now(), &mut self.record.plan) else {
            return;
        };
        // The music went on while the input opened.
        plan.bar = Plan::new(now, playing, self.cursor).bar;
        let bar = plan.bar;
        let song = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let with_song = self.record.choice.with_song;
        self.with_engine(|engine| engine.record(bar, with_song, &song));
        self.record.stage = Stage::CountingIn(cx.background_executor().now());
        self.session.record();
        self.light(cx);
    }

    /// The engine refused something, or lost the input.
    pub(super) fn take_failed(&mut self) {
        // Asked for again the next time, whatever it was.
        self.record.armed = None;
        match self.record.stage {
            Stage::Opening => self.record.stage = Stage::Idle,
            Stage::CountingIn(_) => {
                self.with_engine(|engine| engine.stop());
                self.record.stage = Stage::Idle;
                self.session.stop();
            }
            // If it is over, that is told.
            _ => {}
        }
    }

    /// The engine is gone, and the file has what there was a second before.
    pub(super) fn take_lost(&mut self, cx: &mut Context<Self>) {
        self.record.armed = None;
        if let Stage::Rolling(file) = std::mem::take(&mut self.record.stage) {
            let why = format!("the engine ended: what was recorded until then is in {file}");
            self.fail(why, None, cx);
        }
    }

    /// Writes the take in the text, for one undo, and sends it.
    fn keep_take(
        &mut self,
        file: &str,
        seconds: f64,
        warnings: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(plan) = self.record.plan.clone() else {
            return;
        };
        let bytes = std::fs::metadata(super::folder_of(&self.path).join(file));
        let written = if bytes.is_ok_and(|file| file.len() > MAX_FILE_BYTES) {
            let most = MAX_FILE_BYTES >> 20;
            Err(format!(
                "it is over {most} MiB, too long for a track to play"
            ))
        } else {
            self.release(cx);
            if self.catch_up(false, cx) {
                let text = self.text(cx);
                let now = self.session.now().ok_or("there is no score".to_owned());
                now.and_then(|now| take::write(&text, now, &plan, file, seconds))
            } else {
                let why = self.trouble.as_ref().map(|(why, _)| why.to_string());
                Err(why.unwrap_or_default())
            }
        };
        match written {
            Ok(written) => {
                let (at, track) = (written.at, written.track);
                self.run = None;
                self.editor.update(cx, |editor, cx| {
                    editor.replace_ranges(written.edits, window, cx);
                    editor.set_selected_range(at..at, cx);
                });
                self.record(false, cx);
                self.send_gesture(cx);
                let bar = plan.bar;
                self.say(
                    format!("{file} is in track {track:?}, from bar {bar}{warnings}"),
                    cx,
                );
            }
            Err(why) => {
                let at = self.trouble.as_ref().and_then(|(_, at)| *at);
                let why = format!("{file} was recorded, and isn't in the text: {why}{warnings}");
                self.fail(why, at, cx);
            }
        }
    }

    /// It is said until the text is another.
    fn say(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notes.said = Some((what.into(), self.text(cx)));
    }

    // ---- the input ----

    fn pick(&mut self, source: Source, cx: &mut Context<Self>) {
        self.try_again(cx);
        self.record.picking = false;
        self.record.choice.source = Some(source);
        self.keep_listening(cx);
        self.open_input_alone(cx);
        cx.notify();
    }

    /// For its level to be seen, before any take.
    fn open_input_alone(&mut self, cx: &mut Context<Self>) {
        self.record.muted = None;
        // Not to record: a muted one is only told of.
        if let Some(source) = self.record.source()
            && self.record.armed.as_ref() != Some(&source)
        {
            self.record.armed = None;
            self.with_engine(|engine| engine.arm(&source));
        }
        cx.notify();
    }

    // ---- what it looks like ----

    /// In the top bar, while there is a take.
    pub(super) fn rec(&self) -> Option<impl IntoElement + use<>> {
        let ink = match self.record.stage {
            Stage::CountingIn(_) => faint(theme::RECORD, 0.5),
            Stage::Rolling(_) => colour(theme::RECORD),
            _ => return None,
        };
        let sign = div().debug_selector(|| "rec".into()).flex_none();
        let sign = sign.font_family(theme::CODE).text_size(px(12.0));
        Some(sign.text_color(ink).child("\u{25cf} REC"))
    }

    pub(super) fn record_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dot = div().size(px(9.0)).rounded_full().bg(colour(theme::RECORD));
        div()
            .id("record")
            .debug_selector(|| "record".into())
            .flex_none()
            .size(px(30.0))
            .p(px(2.0))
            .rounded_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(colour(theme::STEEL_50), 0.0),
                linear_color_stop(colour(theme::STEEL_700), 1.0),
            ))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| this.take_or_stop(&TakeOrStop, window, cx)))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colour(theme::CARBON_700))
                    .hover(|button| button.bg(colour(theme::CARBON_600)))
                    .child(dot),
            )
    }

    /// For the bottom line: where the take goes, and what to know.
    pub(super) fn take_says(&self) -> Option<String> {
        let plan = self.record.plan.as_ref()?;
        let track = match &plan.into {
            Some(key) => format!("track {:?}", key.name),
            None => "a new track".into(),
        };
        let bar = plan.bar;
        let says = match &self.record.stage {
            Stage::Idle | Stage::Ending => return None,
            Stage::Opening => "opening the input".into(),
            Stage::CountingIn(_) => format!("one bar counts in: into {track}, from bar {bar}"),
            Stage::Rolling(file) => format!("recording {file} into {track}, from bar {bar}"),
        };
        let all = std::iter::once(&says).chain(&self.record.notes);
        Some(all.map(String::as_str).collect::<Vec<_>>().join(" \u{b7} "))
    }

    /// In the place of the notes.
    pub(super) fn take_panel(&self, height: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let record = &self.record;
        let small = |ink: u32| {
            div()
                .flex_none()
                .text_size(px(12.0))
                .text_color(colour(ink))
        };
        let source = record.armed.clone().or_else(|| record.source());
        let name = match &source {
            Some(source) => record.named(source),
            None => "no input yet".into(),
        };
        let busy = record.stage != Stage::Idle;
        let button = |id: &'static str| {
            let button = small(theme::STEEL_100)
                .id(id)
                .debug_selector(move || id.into());
            let button = button.px(px(8.0)).py(px(2.0)).rounded(px(3.0)).border_1();
            button
                .border_color(colour(theme::LINE))
                .when(!busy, |button| {
                    let button = button.cursor_pointer();
                    button.hover(|button| button.bg(colour(theme::CARBON_600)))
                })
        };
        let input = button("input").min_w(px(0.0)).flex_shrink(1.0).truncate();
        let input = input.child(name).on_click(cx.listener(|this, _, _, cx| {
            if this.record.stage == Stage::Idle {
                this.record.picking = !this.record.picking;
                this.with_engine(|engine| engine.inputs());
                cx.notify();
            }
        }));
        let counts = match record.choice.with_song {
            true => "count-in: the song",
            false => "count-in: click",
        };
        let count_in = button("count-in").child(counts);
        let count_in = count_in.on_click(cx.listener(|this, _, _, cx| {
            if this.record.stage == Stage::Idle {
                this.record.choice.with_song = !this.record.choice.with_song;
                this.keep_listening(cx);
                cx.notify();
            }
        }));
        let top = record.top.map_or(0.0, |(top, _)| top);
        let decibels = match decibels(top) {
            db if db <= SOFTEST => "silence".into(),
            db => format!("{db:.1} dB"),
        };
        let ink = if is_cut(top) {
            theme::RECORD
        } else {
            theme::STEEL_500
        };
        let decibels = small(ink)
            .w(px(64.0))
            .font_family(theme::CODE)
            .child(decibels);
        let title = div()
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
            .child(input)
            .child(meter(record.level, top))
            .child(decibels)
            .child(div().flex_1())
            .child(count_in);
        let space = div()
            .h(height)
            .flex_none()
            .w_full()
            .bg(colour(theme::CARBON_800));
        let space = match record.picking {
            true => space
                .id("inputs")
                .overflow_y_scroll()
                .child(self.list_inputs(cx)),
            false => space.id("take").child(self.picture(cx).size_full()),
        };
        let panel = div().debug_selector(|| "take panel".into()).flex_none();
        panel.child(title).child(space).into_any_element()
    }

    fn list_inputs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.record.source();
        let rows = take::sources(&self.record.inputs).into_iter().enumerate();
        let rows = rows.map(|(i, (input, channels))| {
            let source = (input.id.clone(), channels);
            let is_chosen = chosen.as_ref() == Some(&source);
            let mut about = Vec::new();
            if input.default {
                about.push("the system's own".to_owned());
            }
            if input.muted {
                about.push("muted".into());
            }
            about.extend(input.volume.map(|volume| format!("{volume}%")));
            about.push(match input.latency_ms {
                Some(ms) => format!("latency {ms} ms"),
                None => "latency not measured".into(),
            });
            let ink = if is_chosen {
                theme::AIR_300
            } else {
                theme::STEEL_100
            };
            let name = div()
                .text_color(colour(ink))
                .child(self.record.named(&source));
            let about = div()
                .text_color(colour(theme::STEEL_500))
                .child(about.join(" \u{b7} "));
            div()
                .id(i)
                .debug_selector(move || format!("input {}", i + 1))
                .px(px(16.0))
                .py(px(5.0))
                .flex()
                .gap(px(12.0))
                .text_size(px(12.0))
                .cursor_pointer()
                .hover(|row| row.bg(colour(theme::CARBON_600)))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(source.clone(), cx)))
                .child(name)
                .child(about)
        });
        div().py(px(6.0)).children(rows)
    }

    /// In bars from the start of the take, how far it is: less than nothing
    /// while a bar counts in.
    pub(super) fn head(&self, seconds: f64, now: Instant) -> f64 {
        match self.record.stage {
            Stage::CountingIn(since) => {
                let gone = now.saturating_duration_since(since).as_secs_f64();
                (gone / seconds - 1.0).min(0.0)
            }
            _ if self.record.wave.is_empty() => -1.0,
            _ => self.record.wave.len() as f64 / WAVE_RATE / seconds,
        }
    }

    fn picture(&self, cx: &mut Context<Self>) -> gpui::Canvas<()> {
        let plan = self.record.plan.as_ref();
        let (first, seconds) = plan.map_or((1, 2.0), |plan| (plan.bar, plan.seconds));
        let head = self.head(seconds, cx.background_executor().now()) as f32;
        let rolls = self.record.is_on();
        // Only what is in view is taken along: a take may be long.
        let each = (seconds * WAVE_RATE) as f32;
        let from = (head + 1.0 - BARS + 0.5).max(0.0);
        let start = ((from - 1.0).max(0.0) * each) as usize;
        let wave = self.record.wave.get(start..).unwrap_or_default().to_vec();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let bar = f32::from(bounds.size.width) / BARS;
                // The bar that counts in is the first of the picture.
                let x = |bars: f32| (bars + 1.0 - from) * bar;
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let area = |x: f32, y: f32, w: f32, h: f32| {
                        let corner = bounds.origin + point(px(x), px(y));
                        Bounds::new(corner, size(px(w), px(h)))
                    };
                    let tall = f32::from(bounds.size.height);
                    let shade = area(x(-1.0), 0.0, bar, tall);
                    window.paint_quad(fill(shade, faint(theme::STEEL_50, 0.05)));
                    let start_bar = (from as i32 - 1).max(-1);
                    for i in start_bar..=start_bar + BARS as i32 + 1 {
                        let line = area(x(i as f32), 0.0, 1.0, tall);
                        window.paint_quad(fill(line, colour(theme::LINE)));
                        let (number, ink) = match u32::try_from(i) {
                            Ok(i) => ((first + i).to_string(), theme::STEEL_300),
                            Err(_) => ("count-in".into(), theme::STEEL_500),
                        };
                        let at = area(x(i as f32) + 6.0, 0.0, 0.0, 0.0).origin;
                        label(number, ink, at, window, cx);
                    }
                    let (middle, half) = ((tall + NUMBERS) / 2.0, (tall - NUMBERS) / 2.0 - 8.0);
                    let line = area(0.0, middle, f32::from(bounds.size.width), 1.0);
                    window.paint_quad(fill(line, colour(theme::CARBON_600)));
                    // A column each two pixels, with the loudest that is in it.
                    let mut at = x(0.0).max(0.0);
                    while at < x(head.max(0.0)).min(f32::from(bounds.size.width)) {
                        let place = |at: f32| {
                            let peaks = (at / bar + from - 1.0) * each;
                            (peaks.max(0.0) as usize)
                                .saturating_sub(start)
                                .min(wave.len())
                        };
                        let (one, end) = (place(at), place(at + 2.0));
                        let here = &wave[one..end.max(one + 1).min(wave.len())];
                        let loud = here.iter().fold(0.0f32, |loud, peak| loud.max(*peak));
                        let ink = if is_cut(loud) {
                            theme::RECORD
                        } else {
                            theme::AIR_500
                        };
                        let up = (loud * half).max(0.5);
                        window.paint_quad(fill(area(at, middle - up, 2.0, up * 2.0), colour(ink)));
                        at += 2.0;
                    }
                    if rolls {
                        let line = area(x(head), 0.0, 1.0, tall);
                        window.paint_quad(fill(line, colour(theme::RECORD)));
                    }
                });
            },
        )
    }

    /// The height of the notes, for what is in their place.
    pub(super) fn take_height(window: &Window) -> Pixels {
        let most = super::inside(window).size.height - px(TITLE + STATUS + super::HEADER);
        px(super::NOTES).min(most)
    }
}

/// As it is written in a score: from the song's folder.
fn plain(file: &str) -> String {
    file.strip_prefix("./").unwrap_or(file).to_owned()
}

fn warnings(peak: f64, slip_ms: f64) -> String {
    let mut all = String::new();
    if peak == 0.0 {
        all += " \u{b7} it is silent: is the input muted?";
    } else if is_cut(peak as f32) {
        all += " \u{b7} it was too loud for the input, and is cut at the top";
    }
    if slip_ms.abs() > SLIP_MS {
        all += &format!(" \u{b7} some sound was lost: its end is {slip_ms} ms out of time");
    }
    all
}

/// The input could go no higher.
fn is_cut(peak: f32) -> bool {
    peak >= 0.999
}

fn decibels(peak: f32) -> f32 {
    20.0 * peak.max(1e-6).log10()
}

fn meter(level: f32, top: f32) -> impl IntoElement {
    let along = |peak: f32| (1.0 - decibels(peak) / SOFTEST).clamp(0.0, 1.0) * METER;
    let ink = |peak: f32| match is_cut(peak) {
        true => colour(theme::RECORD),
        false => colour(theme::AIR_300),
    };
    let bar = div()
        .absolute()
        .left_0()
        .top_0()
        .h_full()
        .w(px(along(level)));
    let mark = div().absolute().top_0().h_full().w(px(2.0));
    let mark = mark.left(px((along(top) - 2.0).max(0.0)));
    div()
        .debug_selector(|| "meter".into())
        .relative()
        .flex_none()
        .w(px(METER))
        .h(px(8.0))
        .bg(colour(theme::CARBON_900))
        .child(bar.bg(ink(level)))
        .child(mark.bg(ink(top)))
}

fn label(text: String, ink: u32, at: gpui::Point<Pixels>, window: &mut Window, cx: &mut App) {
    let run = TextRun {
        len: text.len(),
        font: theme::code_font(),
        color: colour(ink),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.into(), px(10.0), &[run], None);
    let _ = line.paint(at, px(NUMBERS), TextAlign::Left, None, window, cx);
}
