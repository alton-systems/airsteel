// SPDX-License-Identifier: GPL-3.0-or-later
//! The screen in GPUI, with gpui-component's editor.

mod core;
mod draw;
mod score;

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use gpui::profiler::{FrameEvent, FrameTimingCollector, set_trace_enabled};
use gpui::{
    Bounds, Context, Entity, Font, FontFeatures, FontStyle, HighlightStyle, MouseButton,
    MouseMoveEvent, Pixels, Point, Render, TitlebarOptions, Window, WindowBounds, WindowOptions,
    div, point, prelude::*, px, rgb, size,
};
use gpui_component::input::{
    Editor, EditorState, InputEvent, TextDecoration, TextDecorationCollection,
};
use gpui_component::{Root, Theme, ThemeMode};
use serde_json::{Value, json};

use crate::core::Core;
use crate::draw::{ACCENT, AGENT, DIM, FG, LINE, LIVE};
use crate::score::{KNOBS, Pattern};

const FONT: &str = "JetBrainsMono Nerd Font";

enum Drag {
    Knob { index: usize, y: Pixels, value: f64 },
    Device { index: usize, grip: Point<Pixels> },
}

struct Studio {
    core: Core,
    editor: Entity<EditorState>,
    playing: TextDecorationCollection,
    syntax: TextDecorationCollection,
    patterns: Vec<Pattern>,
    values: [f64; 4],
    step: Option<usize>,
    bar: u64,
    levels: [f32; 2],
    devices: [Point<Pixels>; 3],
    drag: Option<Drag>,
    recording: bool,
}

impl Studio {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(false)
                .default_value(score::SOURCE)
        });
        // The first collection wins where both colour the same text.
        let (playing, syntax) = editor.update(cx, |editor, cx| {
            let playing = editor.create_decorations_collection(Vec::new(), cx);
            (playing, editor.create_decorations_collection(Vec::new(), cx))
        });
        cx.subscribe(&editor, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.read_text(cx);
            }
        })
        .detach();

        let (core, mut messages) = Core::connect();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(message) = messages.next().await {
                let done =
                    this.update_in(cx, |this, window, cx| this.receive(&message, window, cx));
                if done.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut this = Self {
            core,
            editor,
            playing,
            syntax,
            patterns: Vec::new(),
            values: [0.0; 4],
            step: None,
            bar: 0,
            levels: [0.0; 2],
            devices: [(40.0, 50.0), (40.0, 280.0), (390.0, 165.0)]
                .map(|(x, y)| point(px(x), px(y))),
            drag: None,
            recording: false,
        };
        this.read_text(cx);
        this
    }

    /// The text is the truth: the knobs, the devices and the colours follow it.
    fn read_text(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).value();
        self.patterns = score::find_patterns(&text);
        for (value, knob) in self.values.iter_mut().zip(&KNOBS) {
            *value = score::find_number(&text, knob.id).map_or(0.0, |(_, value)| value);
        }
        let coloured = score::highlight(&text).into_iter().map(|(range, colour)| {
            let color = Some(rgb(colour).into());
            let font_style = text[range.start..].starts_with(';').then_some(FontStyle::Italic);
            TextDecoration::new(range, HighlightStyle { color, font_style, ..Default::default() })
        });
        self.syntax.set(coloured.collect(), cx);
        self.light_step(cx);
        cx.notify();
    }

    fn light_step(&self, cx: &mut Context<Self>) {
        let marks = self.step.map(|step| {
            let marks = self.patterns.iter().map(|Pattern(steps)| {
                let (at, char) = steps[step % steps.len()];
                let (background, color) =
                    if char == '.' { (LINE, None) } else { (LIVE, Some(rgb(0x0a0f14).into())) };
                let background_color = Some(rgb(background).into());
                let style = HighlightStyle { color, background_color, ..Default::default() };
                TextDecoration::new(at..at + 1, style)
            });
            marks.collect()
        });
        self.playing.set(marks.unwrap_or_default(), cx);
    }

    fn receive(&mut self, message: &Value, window: &mut Window, cx: &mut Context<Self>) {
        match message["type"].as_str() {
            Some("tick") => {
                self.levels = ["l", "r"].map(|side| message[side].as_f64().unwrap_or(0.0) as f32);
                self.bar = message["bar"].as_u64().unwrap_or(0);
                let step = message["step"].as_u64().map(|step| step as usize);
                if step != self.step {
                    self.step = step;
                    self.light_step(cx);
                }
                cx.notify();
            }
            Some("record") => {
                let name = message["name"].as_str().unwrap_or_default().to_owned();
                let time = Duration::from_millis(message["ms"].as_u64().unwrap_or(0));
                self.record(name, time, window, cx);
            }
            _ => {}
        }
    }

    /// What the app measures of itself, from GPUI's own profiler.
    fn record(
        &mut self,
        name: String,
        time: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.recording = true;
        cx.notify();
        set_trace_enabled(true);
        let mut frames = FrameTimingCollector::new();
        let keys_before = window.input_latency_snapshot().latency_histogram;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update_in(cx, |this, window, _| {
                this.recording = false;
                let (mut intervals, mut work, mut last) = (Vec::new(), Vec::new(), None);
                let ms = |time: Duration| time.as_secs_f64() * 1000.0;
                for event in frames.collect_unseen() {
                    match event {
                        FrameEvent::Draw(draw) => work.push(ms(draw.draw_duration())),
                        FrameEvent::Present(present) => {
                            if let Some(last) = last.replace(present.present_end) {
                                intervals.push(ms(present.present_end - last));
                            }
                        }
                    }
                }
                set_trace_enabled(false);
                let mut latency = window.input_latency_snapshot().latency_histogram;
                let _ = latency.subtract(&keys_before);
                let keys: Vec<f64> = latency
                    .iter_recorded()
                    .flat_map(|at| {
                        let ms = at.value_iterated_to() as f64 / 1e6;
                        std::iter::repeat_n(ms, at.count_at_value() as usize)
                    })
                    .collect();
                this.core.send(json!({
                    "type": "report", "name": name,
                    "intervals": intervals, "work": work, "keys": keys,
                }));
            });
        })
        .detach();
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.drag {
            Some(Drag::Knob { index, y, value }) => {
                let knob = &KNOBS[index];
                let turned = value + f64::from((y - event.position.y) / px(180.0)) * knob.max;
                self.turn(index, turned.clamp(0.0, knob.max), window, cx);
            }
            Some(Drag::Device { index, grip }) => {
                self.devices[index] = event.position - grip;
                cx.notify();
            }
            None => {}
        }
    }

    /// Rewrites the knob's number in the text, and leaves the cursor alone.
    fn turn(&mut self, index: usize, value: f64, window: &mut Window, cx: &mut Context<Self>) {
        let knob = &KNOBS[index];
        let text = self.editor.read(cx).value();
        let new = format!("{value:.*}", knob.digits);
        let Some((range, _)) = score::find_number(&text, knob.id) else { return };
        if text[range.clone()] == new {
            return;
        }
        self.editor.update(cx, |editor, cx| {
            let mut cursor = editor.selected_range();
            if cursor.start >= range.end {
                let shift = |at: usize| at + new.len() - range.len();
                cursor = shift(cursor.start)..shift(cursor.end);
            }
            editor.set_selected_range(range, cx);
            editor.replace(new, window, cx);
            editor.set_selected_range(cursor, cx);
        });
        self.read_text(cx);
        self.core.send(json!({"type": "knob", "id": knob.id, "value": value}));
    }

    fn header(&self) -> impl IntoElement {
        let step = self.step.map_or(0, |step| step + 1);
        div()
            .h(px(40.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .bg(rgb(0x0f1419))
            .border_b_1()
            .border_color(rgb(LINE))
            .text_color(rgb(DIM))
            .child(
                div()
                    .text_color(rgb(FG))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("airsteel studio"),
            )
            .child(div().size(px(8.0)).rounded_full().bg(rgb(if self.step.is_some() {
                LIVE
            } else {
                LINE
            })))
            .child("132 BPM")
            .child(div().flex_1())
            .child(
                div().text_color(rgb(ACCENT)).child(format!("BAR {:03} STEP {step:02}", self.bar)),
            )
    }

    fn graph(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let [kick, bass, mixer] = self.devices;
        let out = point(px(200.0), px(70.0));
        let ends = [
            (kick + out, mixer + point(px(0.0), px(45.0)), ACCENT),
            (bass + out, mixer + point(px(0.0), px(95.0)), AGENT),
        ];
        let looks = [("KICK 808", Some(0)), ("ACID BASS", Some(3)), ("MIXER", None)];
        let devices = looks.into_iter().enumerate().map(|(index, (title, pattern))| {
            let place = self.devices[index];
            let pattern = pattern.and_then(|pattern| self.patterns.get(pattern));
            draw::device(title, pattern, self.step, self.bar)
                .left(place.x)
                .top(place.y)
                .map(|device| match index {
                    2 => device.child(draw::jack(-1.0, 44.0)).child(draw::jack(-1.0, 94.0)),
                    _ => device.child(draw::jack(199.0, 69.0)),
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, _| {
                        let grip = event.position - this.devices[index];
                        this.drag = Some(Drag::Device { index, grip });
                    }),
                )
        });
        div()
            .relative()
            .h(px(480.0))
            .overflow_hidden()
            .bg(rgb(0x0a0f14))
            .child(draw::cables(ends))
            .children(devices)
    }

    fn rack(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let knobs = KNOBS.iter().enumerate().map(|(index, knob)| {
            let value = self.values[index];
            div()
                .w(px(110.0))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .id(knob.id)
                        .cursor_ns_resize()
                        .child(draw::knob((value / knob.max) as f32))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                // The editor keeps the focus, and a drag is one undo.
                                window.prevent_default();
                                this.editor.update(cx, |editor, _| editor.begin_undo_group());
                                let value = this.values[index];
                                this.drag = Some(Drag::Knob { index, y: event.position.y, value });
                            }),
                        ),
                )
                .child(div().mt(px(4.0)).text_size(px(11.0)).text_color(rgb(DIM)).child(knob.label))
                .child(
                    div()
                        .mt(px(5.0))
                        .w(px(56.0))
                        .py(px(1.0))
                        .flex()
                        .justify_center()
                        .bg(rgb(draw::SCREEN))
                        .border_1()
                        .border_color(rgb(LINE))
                        .rounded(px(3.0))
                        .text_color(rgb(ACCENT))
                        .child(format!("{value:.*}", knob.digits)),
                )
        });
        div()
            .relative()
            .h(px(280.0))
            .pt(px(55.0))
            .pl(px(15.0))
            .flex()
            .bg(gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(rgb(0x161d24), 0.0),
                gpui::linear_color_stop(rgb(0x0c1116), 1.0),
            ))
            .border_t_1()
            .border_color(rgb(LINE))
            .children(knobs)
            .child(
                div()
                    .absolute()
                    .left(px(520.0))
                    .top(px(24.0))
                    .w(px(70.0))
                    .h(px(200.0))
                    .bg(rgb(draw::SCREEN))
                    .rounded(px(4.0))
                    .child(draw::meter(self.levels)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(520.0))
                    .top(px(226.0))
                    .w(px(70.0))
                    .flex()
                    .justify_center()
                    .gap(px(20.0))
                    .text_size(px(11.0))
                    .text_color(rgb(DIM))
                    .child("L")
                    .child("R"),
            )
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.recording {
            window.request_animation_frame();
        }
        div()
            .size_full()
            .bg(rgb(0x0a0f14))
            .text_color(rgb(FG))
            .font_family(FONT)
            .text_size(px(12.0))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some(Drag::Knob { .. }) = this.drag.take() {
                        this.editor.update(cx, |editor, _| editor.end_undo_group());
                    }
                }),
            )
            .child(self.header())
            .child(
                div()
                    .flex()
                    .child(
                        div().w(px(640.0)).h(px(760.0)).border_r_1().border_color(rgb(LINE)).child(
                            Editor::new(&self.editor)
                                .appearance(false)
                                .bordered(false)
                                .h(px(760.0))
                                .font(Font {
                                    features: FontFeatures::disable_ligatures(),
                                    ..gpui::font(FONT)
                                })
                                .text_size(px(14.0))
                                .line_height(px(22.0)),
                        ),
                    )
                    .child(div().w(px(640.0)).child(self.graph(cx)).child(self.rack(cx))),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let theme = Theme::global_mut(cx);
        theme.mono_font_family = FONT.into();
        theme.background = rgb(0x0a0f14).into();
        theme.foreground = rgb(FG).into();
        theme.caret = rgb(ACCENT).into();
        theme.selection = rgb(0x1d4a4a).into();
        let editor = &mut Arc::make_mut(&mut theme.highlight_theme).style;
        editor.editor_background = Some(rgb(0x0a0f14).into());
        editor.editor_gutter_background = Some(rgb(0x0a0f14).into());
        editor.editor_active_line = Some(rgb(0x10181f).into());
        editor.editor_line_number = Some(rgb(0x3b4a55).into());

        let bounds = Bounds::new(point(px(100.0), px(100.0)), size(px(1280.0), px(800.0)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("spike-gpui".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let window = cx.open_window(options, |window, cx| {
            let studio = cx.new(|cx| Studio::new(window, cx));
            let core = studio.read(cx).core.clone();
            // The second callback runs once the first frame is on its way out.
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |_, _| {
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
                    let at = now.as_secs_f64() * 1000.0;
                    core.send(json!({"type": "report", "name": "ready", "at": at}));
                });
            });
            cx.new(|cx| Root::new(studio, window, cx))
        });
        cx.spawn(async move |_| {
            window.await.expect("the window opens");
        })
        .detach();
    });
}
