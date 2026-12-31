// SPDX-License-Identifier: GPL-3.0-or-later
//! The studio works itself and says how long its frames took, as the spike of
//! docs/decisions/0005-studio-stack.md did. What it does to the window is made
//! inside the app: nothing goes through the desktop. It saves nothing, but its
//! actions go to the history, as anyone's do.

use std::time::{Duration, SystemTime};

use gpui::profiler::{FrameEvent, FrameTimingCollector, set_trace_enabled};
use gpui::{
    App, AsyncWindowContext, Entity, InputEvent as _, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, point, px,
};

use crate::notes::LABELS;
use crate::studio::{FullSize, PlayOrStop, ShowNotes, Studio, TakeOrStop};

const EACH: Duration = Duration::from_secs(7);

pub fn start(studio: &Entity<Studio>, window: &mut Window, cx: &mut App) {
    // The second frame is asked for when the first has been shown.
    window.on_next_frame(|_, _| {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        eprintln!("shown at {}", now.unwrap_or_default().as_millis());
        if std::env::var_os("ONLY_START").is_some() {
            std::process::exit(0);
        }
    });
    let studio = studio.clone();
    window
        .spawn(cx, async move |cx| {
            if run(&studio, cx).await.is_none() {
                eprintln!("the window closed before the end");
            }
            let _ = cx.update(|_, cx| cx.quit());
        })
        .detach();
}

async fn run(studio: &Entity<Studio>, cx: &mut AsyncWindowContext) -> Option<()> {
    wait(cx, 1500).await;
    let refresh = std::env::var("REFRESH_MS").ok()?.parse().ok()?;
    println!("| | Between frames, p50 / p95 / p99 (ms) | Late | Work a frame (ms) | CPU (%) |");
    println!("|---|---|---|---|---|");
    let play = |window: &mut Window, cx: &mut App| {
        studio.update(cx, |this, cx| this.play_or_stop(&PlayOrStop, window, cx));
    };
    let notes = |window: &mut Window, cx: &mut App| {
        studio.update(cx, |this, cx| this.show_notes(&ShowNotes, window, cx));
    };
    cx.update(play).ok()?;
    wait(cx, 1000).await;
    // As it is when nobody measures it: a step starts, and it draws.
    let (cpu, started) = (cpu_seconds(), SystemTime::now());
    wait(cx, 6000).await;
    let cpu = (cpu_seconds() - cpu) / started.elapsed().ok()?.as_secs_f64() * 100.0;
    measure("playing, the code alone", studio, refresh, cx, async |_| ()).await?;
    cx.update(notes).ok()?;
    // Into the first track that has notes, for the roll to show it.
    let text = studio.read_with(cx, |this, cx| this.editor.read(cx).value());
    let at = text.find("(notes \"")? + "(notes \"".len();
    studio.update(cx, |this, cx| {
        this.editor
            .update(cx, |editor, cx| editor.set_selected_range(at..at, cx));
    });
    wait(cx, 300).await;
    measure("playing, with the notes", studio, refresh, cx, async |_| ()).await?;

    drag("dragging a note", (0.0, 60.0), studio, refresh, cx).await?;
    let full = |window: &mut Window, cx: &mut App| {
        studio.update(cx, |this, cx| this.full_size(&FullSize, window, cx));
    };
    cx.update(full).ok()?;
    wait(cx, 300).await;
    // Up and sideways: the rests around it are written again too.
    let far = (100.0, 60.0);
    drag("dragging a note, full size", far, studio, refresh, cx).await?;
    cx.update(full).ok()?;
    wait(cx, 300).await;

    // A whole bar of the grid, again and again.
    let at = text.find("(steps \"")? + "(steps \"".len();
    studio.update(cx, |this, cx| {
        this.editor
            .update(cx, |editor, cx| editor.set_selected_range(at..at, cx));
    });
    wait(cx, 300).await;
    paint(studio, refresh, cx).await?;

    let before = cx
        .update(|window, _| window.input_latency_snapshot().latency_histogram)
        .ok()?;
    measure(
        "typing, 20 keys a second",
        studio,
        refresh,
        cx,
        async |cx| {
            let pressed = |key: &'static str| Keystroke::parse(key).expect("a key");
            let _ = cx.update(|window, cx| {
                window.dispatch_keystroke(pressed("ctrl-home"), cx);
                window.dispatch_keystroke(pressed("end"), cx);
            });
            for i in 0..120 {
                let key = pressed(if i % 2 == 0 { "m" } else { "backspace" });
                let _ = cx.update(|window, cx| window.dispatch_keystroke(key, cx));
                // Not a multiple of the refresh: keys fall anywhere in a frame.
                wait(cx, 45 + i * 7 % 11).await;
            }
        },
    )
    .await?;
    let mut keys = cx
        .update(|window, _| window.input_latency_snapshot().latency_histogram)
        .ok()?;
    let _ = keys.subtract(&before);
    let ms = |q| keys.value_at_quantile(q) as f64 / 1e6;
    println!(
        "\nA key to the frame handed over, p50 / p95 / p99: {:.1} / {:.1} / {:.1} ms, {} keys",
        ms(0.5),
        ms(0.95),
        ms(0.99),
        keys.len()
    );
    println!("CPU, playing, drawing only what changes: {cpu:.1}%");
    let take = |window: &mut Window, cx: &mut App| {
        studio.update(cx, |this, cx| this.take_or_stop(&TakeOrStop, window, cx));
    };
    cx.update(take).ok()?;
    // The input opens, and a bar counts in.
    wait(cx, 6000).await;
    let (cpu, started) = (cpu_seconds(), SystemTime::now());
    wait(cx, 6000).await;
    let cpu = (cpu_seconds() - cpu) / started.elapsed().ok()?.as_secs_f64() * 100.0;
    measure("recording", studio, refresh, cx, async |_| ()).await?;
    println!("CPU, recording, drawing only what changes: {cpu:.1}%");
    cx.update(take).ok()?;
    wait(cx, 200).await;
    Some(())
}

/// Takes a note around, as `far` as that from where it is.
async fn drag(
    what: &str,
    far: (f64, f64),
    studio: &Entity<Studio>,
    refresh: f64,
    cx: &mut AsyncWindowContext,
) -> Option<()> {
    let note = cx
        .update(|window, cx| studio.read(cx).some_note(window))
        .ok()??;
    measure(what, studio, refresh, cx, async |cx| {
        let mouse = |cx: &mut AsyncWindowContext, event| {
            let _ = cx.update(|window, cx| window.dispatch_event(event, cx));
        };
        mouse(cx, down(note).to_platform_input());
        // By the clock: past the end nobody asks for frames, and there are none
        // to count.
        let start = SystemTime::now();
        let gone = || start.elapsed().unwrap_or_default();
        while gone() + Duration::from_millis(500) < EACH {
            let turn = gone().as_secs_f64() / 1.5 * std::f64::consts::TAU;
            let by = point(
                px((turn.cos() * far.0) as f32),
                px((turn.sin() * far.1) as f32),
            );
            mouse(cx, moved(note + by).to_platform_input());
            wait(cx, 4).await;
        }
        mouse(cx, up(note).to_platform_input());
    })
    .await
}

/// Paints the steps of a bar from the first to the last, a stroke after another.
async fn paint(studio: &Entity<Studio>, refresh: f64, cx: &mut AsyncWindowContext) -> Option<()> {
    let first = cx
        .update(|window, cx| studio.read(cx).some_note(window))
        .ok()??;
    let across = cx
        .update(|window, _| window.viewport_size().width - first.x * 2.0 + px(LABELS))
        .ok()?;
    let what = "painting the step grid";
    measure(what, studio, refresh, cx, async |cx| {
        let mouse = |cx: &mut AsyncWindowContext, event| {
            let _ = cx.update(|window, cx| window.dispatch_event(event, cx));
        };
        let start = SystemTime::now();
        let gone = || start.elapsed().unwrap_or_default();
        while gone() + Duration::from_millis(1000) < EACH {
            let stroke = SystemTime::now();
            mouse(cx, down(first).to_platform_input());
            loop {
                let part = stroke.elapsed().unwrap_or_default().as_secs_f32() / 0.6;
                let at = first + point(across * part.min(1.0), px(0.0));
                mouse(cx, moved(at).to_platform_input());
                if part >= 1.0 {
                    mouse(cx, up(at).to_platform_input());
                    break;
                }
                wait(cx, 4).await;
            }
        }
    })
    .await
}

async fn wait(cx: &AsyncWindowContext, ms: u64) {
    let timer = cx.background_executor().timer(Duration::from_millis(ms));
    timer.await;
}

/// Asks for a frame at every refresh while `meanwhile` goes on.
async fn measure(
    what: &str,
    studio: &Entity<Studio>,
    refresh: f64,
    cx: &mut AsyncWindowContext,
    meanwhile: impl AsyncFnOnce(&mut AsyncWindowContext),
) -> Option<()> {
    set_trace_enabled(true);
    let mut frames = FrameTimingCollector::new();
    let end = SystemTime::now() + EACH;
    let (cpu, started) = (cpu_seconds(), SystemTime::now());
    cx.update(|window, cx| every_frame(studio.clone(), end, window, cx))
        .ok()?;
    meanwhile(cx).await;
    while SystemTime::now() < end {
        wait(cx, 20).await;
    }
    let cpu = (cpu_seconds() - cpu) / started.elapsed().ok()?.as_secs_f64() * 100.0;
    let (mut between, mut work, mut last) = (Vec::new(), Vec::new(), None);
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    for event in frames.collect_unseen() {
        match event {
            FrameEvent::Draw(draw) => work.push(ms(draw.draw_duration())),
            FrameEvent::Present(present) => {
                if let Some(last) = last.replace(present.present_end) {
                    between.push(ms(present.present_end - last));
                }
            }
        }
    }
    set_trace_enabled(false);
    // As the spike counted them.
    let late = between.iter().filter(|ms| **ms > refresh * 1.5).count();
    let late = late as f64 * 100.0 / between.len().max(1) as f64;
    println!(
        "| {what} | {} | {late:.1}% of {} | {} | {cpu:.1} |",
        cuts(&mut between),
        between.len(),
        cuts(&mut work)
    );
    Some(())
}

fn every_frame(studio: Entity<Studio>, end: SystemTime, window: &mut Window, cx: &mut App) {
    if SystemTime::now() < end {
        studio.update(cx, |_, cx| cx.notify());
        window.on_next_frame(move |window, cx| every_frame(studio, end, window, cx));
    }
}

fn cuts(values: &mut [f64]) -> String {
    values.sort_by(f64::total_cmp);
    let at = |part: f64| {
        let last = values.len().saturating_sub(1) as f64;
        values
            .get((last * part).round() as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    format!("{:.1} / {:.1} / {:.1}", at(0.5), at(0.95), at(0.99))
}

/// Of this process: not the engine's, nor the X server's.
fn cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after = stat.rsplit(')').next().unwrap_or_default();
    let ticks = after.split_whitespace().skip(11).take(2);
    ticks.filter_map(|t| t.parse::<f64>().ok()).sum::<f64>() / 100.0
}

fn down(position: Point<Pixels>) -> MouseDownEvent {
    MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    }
}

fn moved(position: Point<Pixels>) -> MouseMoveEvent {
    MouseMoveEvent {
        position,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    }
}

fn up(position: Point<Pixels>) -> MouseUpEvent {
    MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 1,
    }
}
