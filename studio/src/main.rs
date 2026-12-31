// SPDX-License-Identifier: GPL-3.0-or-later
//! `airsteel-studio song.airs`: a score's code, and its notes, as they play.

#![forbid(unsafe_code)]

mod blank;
mod engine;
mod gesture;
mod listen;
#[cfg(feature = "measure")]
mod measure;
mod notes;
mod panel;
mod score;
mod session;
mod studio;
mod syntax;
mod take;
mod theme;
mod typing;
mod versions;

use std::path::PathBuf;
use std::process::ExitCode;

use gpui::{
    App, Bounds, Decorations, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, point, prelude::*, px, size,
};
use gpui_component::Root;

use crate::studio::Studio;

const USAGE: &str = "airsteel-studio FILE.airs";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next().map(PathBuf::from), args.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let text = match airsteel_engine::play::read_score(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("airsteel-studio: {e}");
            return ExitCode::FAILURE;
        }
    };
    let app = gpui_platform::application().with_assets(theme::Assets);
    app.run(move |cx| open(path, text, cx));
    ExitCode::SUCCESS
}

fn open(path: PathBuf, text: String, cx: &mut App) {
    gpui_component::init(cx);
    theme::set(cx);
    cx.bind_keys(studio::keys());
    let bounds = Bounds::new(point(px(100.0), px(100.0)), size(px(1280.0), px(800.0)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(720.0), px(560.0))),
        // Where the window manager can't do it, it draws them, or none.
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("airsteel-studio".into()),
        titlebar: Some(TitlebarOptions {
            title: Some("airsteel".into()),
            ..Default::default()
        }),
        // Over the desktop, and never given its keyboard. And not slowed down
        // for that.
        #[cfg(feature = "measure")]
        kind: gpui::WindowKind::PopUp,
        #[cfg(feature = "measure")]
        inactive_frame_interval: None,
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        // For its round corners. On its own, clear costs the text its sharpness.
        if matches!(window.window_decorations(), Decorations::Client { .. }) {
            window.set_background_appearance(WindowBackgroundAppearance::Transparent);
        }
        let studio = cx.new(|cx| Studio::new(path, text, window, cx));
        #[cfg(feature = "measure")]
        measure::start(&studio, window, cx);
        cx.new(|cx| Root::new(studio, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(e) = window.await {
            eprintln!("airsteel-studio: no window: {e}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.on_window_closed(|cx, _| cx.quit()).detach();
}
