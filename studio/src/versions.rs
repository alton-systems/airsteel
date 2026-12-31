// SPDX-License-Identifier: GPL-3.0-or-later
//! The list of versions, over the code. It only looks; going back to one is an
//! action like any other, and one undo leaves it.

use std::rc::Rc;

use airsteel_history::{Change, Version, Who};
use gpui::{Context, MouseButton, SharedString, Task, Window, div, prelude::*, px, uniform_list};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::studio::{ShowVersions, Studio};
use crate::theme::{self, colour};

const WIDTH: f32 = 260.0;
const ROW: f32 = 28.0;

#[derive(Default)]
pub struct Versions {
    open: bool,
    /// The newest first.
    list: Rc<Vec<Version>>,
    /// The disk is being read. Asked again, the time before doesn't matter.
    reading: Option<Task<()>>,
}

impl Versions {
    #[cfg(test)]
    pub fn list(&self) -> &[Version] {
        &self.list
    }
}

/// When it was, where the person is.
fn time(version: &Version) -> String {
    let when = Timestamp::try_from(version.when).unwrap_or_default();
    let when = when.to_zoned_datetime(TimeZone::system());
    when.strftime("%Y-%m-%d  %H:%M:%S").to_string()
}

impl Studio {
    pub fn show_versions(&mut self, _: &ShowVersions, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_full_size(window, cx);
        self.versions.open = !self.versions.open;
        self.list_versions(window, cx);
        cx.notify();
    }

    /// Reads the list again, if it can be seen.
    pub fn list_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.versions.open {
            return;
        }
        let list = self.history.versions();
        let list = cx.background_executor().spawn(async move { list() });
        self.versions.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let list = list.await;
            let _ = this.update(cx, |this, cx| match list {
                Ok(list) => {
                    this.versions.list = Rc::new(list);
                    cx.notify();
                }
                Err(e) => this.fail(format!("the versions can't be read: {e}"), None, cx),
            });
        }));
    }

    fn go_back(&mut self, version: Version, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.history.version_text(&version);
        let text = cx.background_executor().spawn(async move { text() });
        self.versions.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let text = text.await;
            let _ = this.update_in(cx, |this, window, cx| match text {
                Ok(text) => {
                    this.release(cx);
                    // A version isn't what a crash left.
                    this.waits = false;
                    let change = Change::between(this.history.text(), &text);
                    this.history.act(&text);
                    this.change(change, window, cx);
                    let said = format!(
                        "the version of {}: undo leaves it, ctrl-s saves it",
                        time(&version)
                    );
                    this.notes.said = Some((said.into(), text.into()));
                    this.ask(cx);
                    this.send_by_itself(cx);
                }
                Err(e) => this.fail(format!("the version can't be read: {e}"), None, cx),
            });
        }));
    }

    /// The list, if it is open.
    pub fn versions(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.versions.open {
            return None;
        }
        let list = Rc::clone(&self.versions.list);
        let studio = cx.entity();
        let rows = uniform_list("versions", list.len(), move |range, _, _| {
            let row = |index: usize| {
                let version = list[index].clone();
                // A line between a session and the one before.
                let first = index > 0 && list[index - 1].session != version.session;
                let who = match version.who {
                    Who::Person => ("you", theme::STEEL_100),
                    Who::Outside => ("outside", theme::INK_MUTED),
                };
                let studio = studio.clone();
                div()
                    .id(index)
                    .debug_selector(move || format!("version {index}"))
                    .h(px(ROW))
                    .w_full()
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(colour(if first {
                        theme::STEEL_700
                    } else {
                        theme::CARBON_800
                    }))
                    .hover(|row| row.bg(colour(theme::CARBON_600)))
                    .cursor_pointer()
                    .child(
                        div()
                            .font_family(theme::CODE)
                            .text_color(colour(theme::STEEL_300))
                            .child(time(&version)),
                    )
                    .child(div().text_color(colour(who.1)).child(who.0))
                    .on_click(move |_, window, cx| {
                        let version = version.clone();
                        studio.update(cx, |this, cx| this.go_back(version, window, cx));
                    })
            };
            range.map(row).collect::<Vec<_>>()
        });
        let hint: SharedString = match self.versions.list.is_empty() {
            true => "Each save is a version. There are none yet".into(),
            false => "Click one to go back to it".into(),
        };
        let panel = div()
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .occlude()
            // The keys stay with the code.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .bg(colour(theme::CARBON_800))
            .border_l_1()
            .border_color(colour(theme::LINE))
            .text_size(px(12.0))
            .child(
                div()
                    .px(px(14.0))
                    .py(px(9.0))
                    .text_color(colour(theme::STEEL_500))
                    .child(hint),
            )
            .child(rows.flex_1());
        Some(panel)
    }
}
