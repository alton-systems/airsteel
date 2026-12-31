// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws the piano roll and the step grid.

use airsteel::{Kind, Pattern};
use gpui::{
    App, Bounds, ContentMask, Hsla, Pixels, Point, SharedString, TextAlign, TextRun, Window, fill,
    point, px, quad, size, transparent_black,
};

use crate::notes::{LABELS, Layout, Rect, hit, is_black};
use crate::score::is_rest;
use crate::theme::{self, colour, faint};

/// How a word is shown.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Look {
    Plain,
    /// The cursor is on it.
    Pointed,
    Playing,
}

struct Drawn {
    rect: Rect,
    look: Look,
    /// How hard it is played, from 0 to 1, and in how many hits.
    level: f32,
    hits: u32,
}

/// All that is on the screen, worked out before it is painted.
pub struct Picture {
    layout: Layout,
    scroll: (f32, f32),
    words: Vec<Drawn>,
    /// The step that plays, within the pattern.
    now: Option<u32>,
}

impl Picture {
    pub fn new(
        pattern: &Pattern,
        layout: Layout,
        scroll: (f32, f32),
        view: (f32, f32),
        now: Option<u64>,
        look: impl Fn(&airsteel::Word, usize) -> Look,
    ) -> Self {
        let seen = |rect: &Rect| {
            let (x, y) = (rect.x - scroll.0, rect.y - scroll.1);
            x < view.0 && x + rect.w > LABELS && y < view.1 && y + rect.h > 0.0
        };
        let mut words = Vec::new();
        for word in &pattern.words {
            let (level, hits) = match pattern.kind {
                Kind::Steps => hit(&word.text()),
                Kind::Notes if is_rest(word) => continue,
                Kind::Notes => (word.velocity() as f32 / 127.0, 1),
            };
            // A drum's step has no pitch, and one rectangle.
            let pitches: Vec<u8> = match pattern.kind {
                Kind::Steps => vec![0],
                Kind::Notes => word.pitches().collect(),
            };
            let rects = pitches
                .into_iter()
                .enumerate()
                .filter_map(|(i, pitch)| Some((i, layout.rect(word.step, word.length, pitch)?)));
            words.extend(rects.filter(|(_, rect)| seen(rect)).map(|(i, rect)| Drawn {
                rect,
                look: look(word, i),
                level,
                hits,
            }));
        }
        // What plays goes over what is next to it.
        words.sort_by_key(|word| word.look);
        Self {
            layout,
            scroll,
            words,
            now: now.map(|step| (step % u64::from(pattern.steps)) as u32),
        }
    }

    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let corner = bounds.origin;
        let view = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            // Under the labels nothing shows.
            let mut inside = bounds;
            inside.origin.x += px(LABELS);
            inside.size.width -= px(LABELS);
            window.with_content_mask(Some(ContentMask { bounds: inside }), |window| {
                match self.layout.kind {
                    Kind::Notes => self.roll(corner, view, window),
                    Kind::Steps => self.grid(corner, window),
                }
            });
            self.labels(corner, view, window, cx);
        });
    }

    fn at(&self, corner: Point<Pixels>, rect: Rect) -> Bounds<Pixels> {
        let (x, y) = (rect.x - self.scroll.0, rect.y - self.scroll.1);
        let corner = corner + point(px(x), px(y));
        Bounds::new(corner, size(px(rect.w), px(rect.h)))
    }

    fn rows(&self, view: f32) -> std::ops::Range<u32> {
        let first = (self.scroll.1 / self.layout.height) as u32;
        let last = ((self.scroll.1 + view) / self.layout.height).ceil() as u32;
        first..last.min(self.layout.rows)
    }

    fn roll(&self, corner: Point<Pixels>, view: (f32, f32), window: &mut Window) {
        let Layout { width, height, .. } = self.layout;
        let across = self.layout.steps as f32 * width;
        for row in self.rows(view.1) {
            let pitch = self.layout.highest - row as i32;
            let y = row as f32 * height;
            let lane = |y, h| Rect {
                x: LABELS,
                y,
                w: across,
                h,
            };
            if is_black(pitch) {
                let lane = self.at(corner, lane(y, height));
                window.paint_quad(fill(lane, colour(theme::CARBON_900)));
            }
            // Under each C, where an octave starts.
            if pitch % 12 == 0 {
                let line = self.at(corner, lane(y + height - 1.0, 1.0));
                window.paint_quad(fill(line, colour(theme::LINE)));
            }
        }
        let down = self.layout.rows as f32 * height;
        let first = (self.scroll.0 / width) as u32;
        let last = ((self.scroll.0 + view.0) / width).ceil() as u32;
        for step in first..=last.min(self.layout.steps) {
            let line = match step.is_multiple_of(self.layout.steps_per_bar) {
                true => theme::STEEL_700,
                false => theme::CARBON_700,
            };
            let x = LABELS + step as f32 * width;
            let line_at = self.at(
                corner,
                Rect {
                    x,
                    y: 0.0,
                    w: 1.0,
                    h: down,
                },
            );
            window.paint_quad(fill(line_at, colour(line)));
        }
        if let Some(step) = self.now {
            let x = LABELS + step as f32 * width;
            let column = self.at(
                corner,
                Rect {
                    x,
                    y: 0.0,
                    w: width,
                    h: down,
                },
            );
            window.paint_quad(fill(column, faint(theme::AIR_300, 0.08)));
        }
        for word in &self.words {
            let Rect { x, y, w, h } = word.rect;
            let note = Rect {
                x: x + 1.0,
                y: y + 1.0,
                w: w - 2.0,
                h: h - 2.0,
            };
            // The softer, the dimmer, but never too dim to be seen.
            block(
                self.at(corner, note),
                word.look,
                0.25 + 0.75 * word.level,
                window,
            );
        }
    }

    fn grid(&self, corner: Point<Pixels>, window: &mut Window) {
        for word in &self.words {
            let Rect { x, y, w, h } = word.rect;
            let cell = Rect {
                x: x + 1.5,
                y: y + 2.5,
                w: w - 3.0,
                h: h - 5.0,
            };
            let edge = match word.look {
                Look::Plain => theme::LINE,
                Look::Pointed => theme::AIR_300,
                // Of a rest: it passes, and nothing sounds.
                Look::Playing => theme::AIR_500,
            };
            let back = colour(theme::CARBON_700);
            let at = self.at(corner, cell);
            window.paint_quad(quad(
                at,
                px(3.0),
                back,
                px(1.0),
                colour(edge),
                Default::default(),
            ));
            if word.level == 0.0 {
                continue;
            }
            let each = (cell.w - 4.0 + 1.0) / word.hits as f32;
            let tall = (cell.h - 4.0) * word.level;
            for i in 0..word.hits {
                let bar = Rect {
                    x: cell.x + 2.0 + i as f32 * each,
                    y: cell.y + cell.h - 2.0 - tall,
                    w: each - 1.0,
                    h: tall,
                };
                hit_bar(self.at(corner, bar), word, window);
            }
        }
    }

    fn labels(&self, corner: Point<Pixels>, view: (f32, f32), window: &mut Window, cx: &mut App) {
        let strip = Rect {
            x: self.scroll.0,
            y: self.scroll.1,
            w: LABELS,
            h: view.1,
        };
        window.paint_quad(fill(self.at(corner, strip), colour(theme::CARBON_800)));
        let height = self.layout.height;
        for row in self.rows(view.1) {
            let (text, bright) = match self.layout.kind {
                Kind::Steps => {
                    let now = self.now.map(|step| step / self.layout.steps_per_bar);
                    ((row + 1).to_string(), now == Some(row))
                }
                Kind::Notes => {
                    let pitch = self.layout.highest - row as i32;
                    if is_black(pitch) {
                        continue;
                    }
                    let letter = ["c", "", "d", "", "e", "f", "", "g", "", "a", "", "b"];
                    let octave = pitch / 12 - 1;
                    (
                        format!("{}{octave}", letter[(pitch % 12) as usize]),
                        pitch % 12 == 0,
                    )
                }
            };
            let ink = match (self.layout.kind, bright) {
                (Kind::Steps, true) => theme::AIR_300,
                (Kind::Notes, true) => theme::STEEL_300,
                _ => theme::STEEL_700,
            };
            let run = TextRun {
                len: text.len(),
                font: theme::code_font(),
                color: colour(ink),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let text = SharedString::from(text);
            let line = window
                .text_system()
                .shape_line(text, px(10.0), &[run], None);
            let right = px(LABELS - 10.0) - line.width;
            let y = px(row as f32 * height - self.scroll.1);
            let at = corner + point(right, y);
            let _ = line.paint(at, px(height), TextAlign::Left, None, window, cx);
        }
    }
}

/// A hit of the grid: an accent, a hit and a ghost are each of their own
/// colour. The edge of the cell says where the cursor is.
fn hit_bar(at: Bounds<Pixels>, word: &Drawn, window: &mut Window) {
    if word.look == Look::Playing {
        return block(at, word.look, 1.0, window);
    }
    let ink = match word.level {
        level if level >= 1.0 => colour(theme::AIR_300),
        level if level >= 0.5 => colour(theme::AIR_500),
        _ => faint(theme::AIR_500, 0.5),
    };
    let none = transparent_black();
    window.paint_quad(quad(at, px(2.0), ink, px(0.0), none, Default::default()));
}

fn block(at: Bounds<Pixels>, look: Look, level: f32, window: &mut Window) {
    let ink: Hsla = match look {
        Look::Plain => faint(theme::AIR_500, level),
        Look::Pointed => faint(theme::AIR_300, level),
        Look::Playing => {
            window.paint_drop_shadows(at, px(2.0).into(), &theme::glow());
            colour(theme::AIR_100)
        }
    };
    // However soft it is, one sees where the cursor is, and its other uses.
    let (edge, line) = match look {
        Look::Pointed => (px(1.0), colour(theme::AIR_300)),
        _ => (px(0.0), transparent_black()),
    };
    window.paint_quad(quad(at, px(2.0), ink, edge, line, Default::default()));
}
