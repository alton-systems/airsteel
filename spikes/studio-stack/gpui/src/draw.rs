// SPDX-License-Identifier: GPL-3.0-or-later
//! The knobs, the cables and the devices: drawn by hand.

use gpui::{
    BoxShadow, Canvas, Div, PathBuilder, Pixels, Point, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, quad, rgb, rgba, size,
};

use crate::score::Pattern;

pub const LINE: u32 = 0x26323c;
pub const FG: u32 = 0xd6e4ea;
pub const DIM: u32 = 0x8a9ba6;
pub const ACCENT: u32 = 0x2dd4bf;
pub const AGENT: u32 = 0xd49a4a;
pub const LIVE: u32 = 0x86efac;
pub const ATTENTION: u32 = 0xa78bfa;
pub const SCREEN: u32 = 0x050a0d;

/// From 7 o'clock to 5 o'clock, in degrees from the top.
const SWEEP: f32 = 270.0;

fn down(from: u32, to: u32) -> gpui::Background {
    let (from, to) = (rgb(from), rgb(to));
    linear_gradient(180.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0))
}

fn glow(colour: u32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgb(colour).into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(9.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

fn stroke(window: &mut Window, width: f32, colour: gpui::Rgba, build: impl Fn(&mut PathBuilder)) {
    let mut path = PathBuilder::stroke(px(width));
    build(&mut path);
    // A path of no length can't be built, and has nothing to show.
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

fn disc(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: f32,
    fill: impl Into<gpui::Background>,
) {
    let radius = px(radius);
    let bounds = gpui::Bounds {
        origin: centre - point(radius, radius),
        size: size(radius * 2.0, radius * 2.0),
    };
    let none = gpui::transparent_black();
    window.paint_quad(quad(bounds, radius, fill, px(0.0), none, Default::default()));
}

/// A knob turned to `turn`, from 0 to 1, in 110 by 110.
pub fn knob(turn: f32) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let centre = bounds.origin + point(px(55.0), px(55.0));
            let at = |degrees: f32, radius: f32| {
                let (sin, cos) = (degrees - 90.0).to_radians().sin_cos();
                centre + point(px(radius * cos), px(radius * sin))
            };
            let arc = |path: &mut PathBuilder, to: f32| {
                let radii = point(px(41.0), px(41.0));
                path.move_to(at(-SWEEP / 2.0, 41.0));
                path.arc_to(radii, px(0.0), to + SWEEP / 2.0 > 180.0, true, at(to, 41.0));
            };
            for i in 0..=10 {
                let tick = (i as f32 / 10.0 - 0.5) * SWEEP;
                stroke(window, 1.5, rgb(0x55666f), |path| {
                    path.move_to(at(tick, 47.0));
                    path.line_to(at(tick, 51.0));
                });
            }
            let angle = (turn - 0.5) * SWEEP;
            stroke(window, 4.0, rgb(0x1b242c), |path| arc(path, SWEEP / 2.0));
            if turn > 0.001 {
                stroke(window, 4.0, rgb(ACCENT), |path| arc(path, angle));
            }
            disc(window, centre + point(px(0.0), px(4.0)), 34.0, rgba(0x00000073));
            disc(window, centre, 34.0, down(0x4a5963, 0x11171c));
            disc(window, centre, 29.0, down(0x2b363f, 0x171e24));
            stroke(window, 3.0, rgb(FG), |path| {
                path.move_to(at(angle, 14.0));
                path.line_to(at(angle, 27.0));
            });
        },
    )
    .size(px(110.0))
}

/// The dots of the graph's background, and the cables over them.
pub fn cables(ends: [(Point<Pixels>, Point<Pixels>, u32); 2]) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for i in 0..32 * 24 {
                let dot = point(px((i % 32) as f32 * 20.0), px((i / 32) as f32 * 20.0));
                let dot = gpui::Bounds::new(bounds.origin + dot, size(px(1.0), px(1.0)));
                window.paint_quad(fill(dot, rgb(0x1b242c)));
            }
            for (from, to, colour) in ends {
                let (from, to) = (bounds.origin + from, bounds.origin + to);
                // It leaves its jack sideways and hangs a little.
                let reach = ((to.x - from.x).abs() * 0.5).max(px(60.0));
                let mut cable = |y: f32, width: f32, colour| {
                    let shift = point(px(0.0), px(y));
                    let hang = px(40.0);
                    stroke(window, width, colour, |path| {
                        path.move_to(from + shift);
                        path.cubic_bezier_to(
                            to + shift,
                            from + shift + point(reach, hang),
                            to + shift + point(-reach, hang),
                        );
                    });
                };
                cable(4.0, 6.0, rgba(0x00000080));
                cable(0.0, 5.0, rgb(colour));
                cable(-1.0, 1.0, rgba(0xffffff4d));
            }
        },
    )
    .absolute()
    .size_full()
}

fn round(x: f32, y: f32, diameter: f32) -> Div {
    div().absolute().left(px(x)).top(px(y)).size(px(diameter)).rounded_full()
}

pub fn jack(x: f32, y: f32) -> Div {
    round(x - 7.0, y - 7.0, 14.0).bg(rgb(SCREEN)).border_3().border_color(rgb(DIM))
}

/// A device without its jacks, 200 by 140. Without a pattern, its screen
/// shows the time.
pub fn device(
    title: &'static str,
    pattern: Option<&Pattern>,
    step: Option<usize>,
    bar: u64,
) -> Div {
    let now = |steps: &Pattern| step.map(|step| step % steps.0.len());
    let lit = match pattern {
        Some(steps) => now(steps).is_some_and(|now| steps.0[now].1 != '.'),
        None => step.is_some(),
    };
    let screen = div()
        .absolute()
        .left(px(19.0))
        .top(px(33.0))
        .w(px(160.0))
        .h(px(46.0))
        .px(px(10.0))
        .py(px(7.0))
        .bg(rgb(SCREEN))
        .border_1()
        .border_color(gpui::black())
        .rounded(px(3.0))
        .flex();
    let screen = match pattern {
        Some(steps) => {
            screen.gap(px(2.0)).children(steps.0.iter().enumerate().map(|(i, (_, step))| {
                div().flex_1().h_full().bg(rgb(match step {
                    _ if now(steps) == Some(i) => LIVE,
                    '.' => 0x14201f,
                    _ => 0x1c7f73,
                }))
            }))
        }
        None => screen
            .flex_col()
            .text_color(rgb(ACCENT))
            .line_height(px(16.0))
            .child(format!("BAR {bar:03}"))
            .child(format!("STEP {:02}", step.map_or(0, |step| step + 1))),
    };
    div()
        .absolute()
        .w(px(200.0))
        .h(px(140.0))
        .bg(down(0x26313a, 0x141b21))
        .border_1()
        .border_color(rgb(0x3a4853))
        .rounded(px(6.0))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000099).into(),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(12.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .children([(6.0, 6.0), (185.0, 6.0), (6.0, 125.0), (185.0, 125.0)].map(|(x, y)| {
            round(x, y, 7.0).bg(rgb(0x0b1014)).border_1().border_color(rgb(0x4a5963))
        }))
        .child(
            div()
                .absolute()
                .left(px(24.0))
                .top(px(8.0))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child(title),
        )
        .child(
            round(165.0, 13.0, 9.0)
                .bg(rgb(if lit { LIVE } else { 0x24352b }))
                .when(lit, |led| led.shadow(glow(LIVE))),
        )
        .child(screen)
        .children([24.0, 60.0, 96.0].map(|x| {
            round(x, 94.0, 26.0).bg(down(0x4a5963, 0x11171c)).border_3().border_color(rgb(0x11171c))
        }))
}

/// Two columns of segments, in 70 by 200.
pub fn meter(levels: [f32; 2]) -> Canvas<()> {
    const SEGMENTS: usize = 32;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (channel, level) in levels.into_iter().enumerate() {
                for i in 0..SEGMENTS {
                    let colour = match i {
                        _ if i as f32 >= level * SEGMENTS as f32 => 0x1b242c,
                        29.. => ATTENTION,
                        23.. => AGENT,
                        _ => LIVE,
                    };
                    let (x, y) = (8.0 + channel as f32 * 30.0, 194.0 - i as f32 * 6.0);
                    let origin = bounds.origin + point(px(x), px(y));
                    let segment = gpui::Bounds::new(origin, size(px(24.0), px(4.0)));
                    window.paint_quad(fill(segment, rgb(colour)));
                }
            }
        },
    )
    .size_full()
}
