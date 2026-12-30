// SPDX-License-Identifier: GPL-3.0-or-later
//! airsteel's own look. Bright steel is only on what one touches, and
//! `AIR_300` is the one accent: what plays, the selection, the focus.

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{
    App, AssetSource, BoxShadow, Font, FontFeatures, Hsla, Result, SharedString, font, point, px,
    rgb,
};
use gpui_component::{Theme, ThemeMode};

pub const VOID: u32 = 0x0e0f13;
pub const CARBON_900: u32 = 0x07090b;
/// Panels.
pub const CARBON_800: u32 = 0x0d1013;
/// Devices, cards.
pub const CARBON_700: u32 = 0x151a1f;
pub const CARBON_600: u32 = 0x1f262d;
pub const LINE: u32 = 0x2a3138;
pub const STEEL_700: u32 = 0x5b6268;
/// Labels.
pub const STEEL_500: u32 = 0x888c8f;
/// Icons.
pub const STEEL_300: u32 = 0xc0c4c8;
/// Text.
pub const STEEL_100: u32 = 0xdddfe1;
/// Titles.
pub const STEEL_50: u32 = 0xeff0f1;
pub const INK_MUTED: u32 = 0x9aa1a7;
pub const AIR_500: u32 = 0x8a9eaa;
pub const AIR_300: u32 = 0xb7d4de;
/// The step that plays, with a glow.
pub const AIR_100: u32 = 0xd5f1f8;
/// Errors, small. Recording too, when there is any.
pub const RECORD: u32 = 0xff5a5f;
// Brass, `#d9a85b`, is the assistant's, and cobalt, `#7f9cf5`, the side
// chain's. Neither is here yet.

/// Around the whole window, a line of steel, brighter at the top.
pub const EDGE: f32 = 1.0;
/// `radius-lg`, of the window's corners when they are round.
pub const RADIUS: f32 = 14.0;

/// The wordmark, and the names of devices.
pub const DISPLAY: &str = "Michroma";
pub const TEXT: &str = "Inter";
pub const CODE: &str = "JetBrains Mono";

const FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/Michroma-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
];

/// The mark, reduced from `assets/logo.png` to twice the size that the bar shows
/// it at: GPUI has no good way to make a picture much smaller.
pub const LOGO: &str = "logo-bar.png";

/// The logo; everything else is drawn.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let logo = include_bytes!("../assets/logo-bar.png");
        Ok((path == LOGO).then_some(Cow::Borrowed(logo)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![LOGO.into()])
    }
}

pub fn colour(colour: u32) -> Hsla {
    rgb(colour).into()
}

pub fn faint(from: u32, opacity: f32) -> Hsla {
    colour(from).opacity(opacity)
}

/// `x*2` is two characters and a number, not a ligature.
pub fn code_font() -> Font {
    Font {
        features: FontFeatures::disable_ligatures(),
        ..font(CODE)
    }
}

/// Around what plays.
pub fn glow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: faint(AIR_100, 0.55),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(9.0),
        spread_radius: px(1.0),
        inset: false,
    }]
}

pub fn set(cx: &mut App) {
    let fonts = FONTS.map(Cow::Borrowed).to_vec();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("the fonts: {e}");
    }
    // Without one of them GPUI takes another, and says nothing.
    let there = cx.text_system().all_font_names();
    for font in [DISPLAY, TEXT, CODE] {
        if !there.iter().any(|name| name == font) {
            eprintln!("the font {font} isn't there: another takes its place");
        }
    }
    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    theme.window_radius = px(RADIUS);
    theme.font_family = TEXT.into();
    theme.mono_font_family = CODE.into();
    let colours = &mut theme.colors;
    for (part, is) in [
        (&mut colours.background, VOID),
        (&mut colours.foreground, STEEL_100),
        (&mut colours.border, LINE),
        (&mut colours.input, LINE),
        (&mut colours.muted, CARBON_700),
        (&mut colours.muted_foreground, INK_MUTED),
        (&mut colours.popover, CARBON_700),
        (&mut colours.popover_foreground, STEEL_100),
        (&mut colours.accent, CARBON_600),
        (&mut colours.accent_foreground, STEEL_50),
        (&mut colours.secondary, CARBON_600),
        (&mut colours.secondary_foreground, STEEL_100),
        (&mut colours.primary, AIR_300),
        (&mut colours.primary_foreground, CARBON_900),
        (&mut colours.ring, AIR_300),
        (&mut colours.caret, AIR_300),
        (&mut colours.scrollbar_thumb, CARBON_600),
        (&mut colours.scrollbar_thumb_hover, STEEL_700),
        (&mut colours.danger, RECORD),
    ] {
        *part = colour(is);
    }
    // The edge is ours, inside this one: it has two colours.
    colours.window_border = gpui::transparent_black();
    colours.selection = faint(AIR_300, 0.25);
    colours.scrollbar = gpui::transparent_black();
    let editor = &mut Arc::make_mut(&mut theme.highlight_theme).style;
    // Clear, for the glow behind the text to be seen. The gutter covers what
    // scrolls under it.
    editor.editor_background = Some(gpui::transparent_black());
    editor.editor_gutter_background = Some(colour(VOID));
    editor.editor_foreground = Some(colour(STEEL_100));
    editor.editor_active_line = Some(faint(STEEL_50, 0.03));
    editor.editor_line_number = Some(colour(STEEL_700));
    editor.editor_active_line_number = Some(colour(STEEL_300));
}
