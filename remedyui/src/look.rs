//! The shipped app's look: a warm light page, a lavender accent, larger headings, rounded cards
//! and pill buttons. The colors are theme tokens (`vr-…` custom colors), so a theme file can
//! change them; the rules below only read tokens.

use remedy_ui::core::{Color, Insets};
use remedy_ui::style::{
    BorderEdge, BorderSide, LetterSpacing, LineHeight, States, StylePatch, StyleSheet, Theme,
};
use remedy_ui::themes::{self, ThemeChoice};

/// The page's colours: paper, two inks, a hairline, and the one second colour, which marks the
/// notes to be sung and nothing else (as the red of a two-colour music book does).
const COLORS: [(&str, &str); 5] = [
    ("vr-paper", "#f6f4f0"),
    ("vr-ink", "#1c1a17"),
    ("vr-ink2", "#5f5a52"),
    ("vr-rule", "#d6d0c6"),
    ("vr-target", "#b5451f"),
];

fn hex(s: &str) -> Color {
    Color::from_hex(s).unwrap_or(Color::BLACK)
}

/// The typefaces the coach can be drawn in, all Remedy's own and bundled by the engine: the
/// setting's id, the family, and the name shown. The first is the default.
pub const FONTS: [(&str, &str, &str); 4] = [
    ("", "Remedy Sans UI", "Remedy Sans UI"),
    ("remedy-sans", "Remedy Sans", "Remedy Sans"),
    ("ahmi-print", "AhmiPrint", "Ahmi Print"),
    ("ahmi-pixel", "Ahmi Pixel", "Ahmi Pixel"),
];

/// The theme in the typeface with the id `font` (an unknown id is the default): the Light
/// palette with the shipped app's colors and radii. Headings and the caption use the same face
/// as the text; letters a face lacks come from Remedy Sans UI, then the engine's script faces
/// (CJK and the like); fixed-width text is AhmiPrint.
pub fn theme(font: &str) -> Theme {
    let mut t = ThemeChoice::Palette("light".into()).resolve(None, false);
    t.name = "VoiceRemedy".into();
    let c = &mut t.colors;
    c.bg = hex("#f6f4f0");
    c.panel = hex("#fffdf9");
    c.card = hex("#f6f4f0");
    c.text = hex("#1c1a17");
    c.muted = hex("#5f5a52");
    c.accent = hex("#1c1a17");
    c.on_accent = hex("#f6f4f0");
    c.danger = hex("#8f2f25");
    c.line = Some(hex("#d6d0c6"));
    for (name, value) in COLORS {
        c.custom.insert(name.into(), hex(value));
    }
    let family = FONTS.iter().find(|f| f.0 == font).map_or(FONTS[0].1, |f| f.1);
    t.font_families = vec![family.to_owned(), FONTS[0].1.to_owned()];
    t.font_families.dedup();
    t.heading_families.clear();
    t.mono_families = vec!["AhmiPrint".to_owned(), FONTS[0].1.to_owned()];
    t.radii.small = 4.0;
    t.radii.medium = 5.0;
    t.radii.large = 6.0;
    t
}

fn tok(t: &Theme, name: &str) -> Color {
    t.colors.custom.get(name).copied().unwrap_or(t.colors.text)
}

/// The widget sheet plus the coach's own rules.
///
/// The page is set like print: paper, ink, a secondary ink, hairlines, and one second colour
/// that is used for the notes to be sung and nothing else. Text sits on a left edge at five
/// sizes and two weights; nothing is centred, boxed for decoration, shaded or rounded beyond
/// what a control needs to read as one.
pub fn sheet(t: &Theme) -> StyleSheet {
    let mut s = themes::sheet(t);
    let c = &t.colors;
    let (ink, ink2, hair, paper) = (tok(t, "vr-ink"), tok(t, "vr-ink2"), tok(t, "vr-rule"), tok(t, "vr-paper"));
    // The scale: 13, 16, 22, 34 and 64 (48 on a phone); regular and semibold.
    let text = |size: f32| StylePatch::new().text_size(size).weight(400.0);
    let strong = |size: f32| StylePatch::new().text_size(size).weight(600.0);
    let head = |size: f32| StylePatch::new().heading(true).text_size(size).weight(600.0).foreground(ink);
    let mut rule = |w: &'static str, v: &'static str, st: States, p: StylePatch| s.rule(w, Some(v), st, p);
    let none = States::NONE;
    let under = |color: Color| BorderSide::new(1.0, color);

    // Page frame.
    rule("row", "vr_header", none, StylePatch::new().padding(Insets::symmetric(14.0, 0.0)).border_side(BorderEdge::Bottom, under(hair)));
    rule("label", "vr_brand", none, strong(16.0).foreground(ink));
    rule("icon_button", "vr_header", none, StylePatch::new().background(Color::TRANSPARENT).border(Color::TRANSPARENT).foreground(ink2).radius(5.0).padding(Insets::all(10.0)));
    rule("icon_button", "vr_header", States::HOVER, StylePatch::new().foreground(ink));

    // The lesson.
    rule("column", "vr_stage", none, StylePatch::new().padding(Insets { top: 26.0, ..Insets::ZERO }));
    rule("heading", "vr_topic", none, head(22.0));
    rule("heading", "vr_topic_narrow", none, head(20.0));
    rule("label", "vr_topic_small", none, text(13.0).foreground(ink2));
    rule("label", "vr_caption", none, text(22.0).foreground(ink).line_height(LineHeight::Relative(1.45)));
    rule("label", "vr_caption_narrow", none, text(20.0).foreground(ink).line_height(LineHeight::Relative(1.45)));
    rule("heading", "vr_instruction", none, head(64.0).letter_spacing(LetterSpacing::Px(-1.5)).line_height(LineHeight::Relative(1.1)));
    rule("heading", "vr_instruction_narrow", none, head(48.0).letter_spacing(LetterSpacing::Px(-1.0)).line_height(LineHeight::Relative(1.1)));
    rule("label", "vr_state", none, text(13.0).foreground(ink2));
    rule("label", "vr_direction", none, strong(16.0).foreground(ink));
    // The word being sung is marked without changing its size, so the words never move.
    rule("label", "vr_word", none, text(16.0).foreground(ink2).border_side(BorderEdge::Bottom, BorderSide::new(2.0, Color::TRANSPARENT)));
    rule("label", "vr_word", States::SELECTED, StylePatch::new().foreground(ink).border_side(BorderEdge::Bottom, BorderSide::new(2.0, ink)));
    rule("label", "vr_privacy", none, text(13.0).foreground(ink2).line_height(LineHeight::Relative(1.6)));
    rule("label", "vr_error", none, text(13.0).foreground(c.danger).padding(Insets { start: 12.0, ..Insets::ZERO }).border_side(BorderEdge::Start, BorderSide::new(3.0, c.danger)).line_height(LineHeight::Relative(1.6)));
    rule("row", "vr_tools", none, StylePatch::new());
    rule("column", "vr_actions_sticky", none, StylePatch::new().background(paper.with_alpha(0.96)).padding(Insets::symmetric(8.0, 0.0)).sticky(remedy_ui::style::StickyInsets::bottom(8.0)));

    // Buttons: one filled in ink, the rest plain text with a line under it.
    let ring = StylePatch::new().outline(ink).outline_width(2.0).outline_offset(3.0);
    for w in ["button", "icon_button"] {
        for v in ["vr_primary", "vr_secondary", "vr_request", "vr_header", "vr_finder_primary", "vr_finder_secondary", "vr_text", "vr_small"] {
            rule(w, v, States::FOCUS_VISIBLE, ring.clone());
        }
    }
    rule("button", "vr_primary", none, strong(16.0).background(ink).foreground(paper).border(ink).radius(5.0).padding(Insets::symmetric(14.0, 24.0)));
    rule("button", "vr_primary", States::HOVER, StylePatch::new().background(hex("#3a3631")).border(hex("#3a3631")));
    rule("button", "vr_primary", States::PRESSED, StylePatch::new().background(hex("#000000")));
    let quiet = text(16.0).background(Color::TRANSPARENT).border(Color::TRANSPARENT).foreground(ink).radius(5.0).padding(Insets::symmetric(12.0, 12.0));
    rule("button", "vr_secondary", none, quiet.clone());
    rule("button", "vr_secondary", States::HOVER, StylePatch::new().background(hair.with_alpha(0.5)));
    rule("button", "vr_request", none, text(16.0).background(Color::TRANSPARENT).border(Color::TRANSPARENT).foreground(ink).radius(0.0).padding(Insets::symmetric(13.0, 0.0)).border_side(BorderEdge::Bottom, under(hair)));
    rule("button", "vr_request", States::HOVER, StylePatch::new().background(hair.with_alpha(0.35)));
    rule("label", "vr_list_head", none, text(13.0).foreground(ink2).padding(Insets { bottom: 6.0, ..Insets::ZERO }).border_side(BorderEdge::Bottom, under(ink)));

    // Disclosures and settings.
    rule("disclosure", "vr_options", none, StylePatch::new().padding(Insets { top: 6.0, ..Insets::ZERO }).border_side(BorderEdge::Bottom, under(hair)));
    rule("label", "vr_note", none, text(13.0).foreground(ink2).line_height(LineHeight::Relative(1.6)));
    rule("label", "vr_about_name", none, strong(16.0).foreground(ink));
    rule("label", "vr_about", none, text(13.0).foreground(ink2).line_height(LineHeight::Relative(1.6)));
    rule("label", "vr_sign", none, text(16.0).foreground(ink));
    rule("label", "vr_footer", none, text(13.0).foreground(ink2));

    // Songbook, importer, progress: a section of the page under a rule, not a box on it.
    let panel = StylePatch::new().background(Color::TRANSPARENT).foreground(ink).border(Color::TRANSPARENT).border_width(0.0).radius(0.0).padding(Insets { top: 22.0, bottom: 8.0, start: 0.0, end: 0.0 }).border_side(BorderEdge::Top, under(ink));
    rule("card", "vr_panel", none, panel.clone());
    rule("card", "vr_panel_narrow", none, panel.clone());
    rule("heading", "vr_panel_title", none, head(22.0));
    rule("heading", "vr_panel_title_narrow", none, head(20.0));
    rule("heading", "vr_song", none, head(16.0));
    rule("label", "vr_body", none, text(16.0).foreground(ink).line_height(LineHeight::Relative(1.55)));
    rule("label", "vr_hint_small", none, text(13.0).foreground(ink2));
    rule("column", "vr_entry", none, StylePatch::new().padding(Insets { top: 8.0, ..Insets::ZERO }).border_side(BorderEdge::Top, under(hair)));
    rule("column", "vr_file", none, StylePatch::new().padding(Insets { start: 12.0, ..Insets::ZERO }).border_side(BorderEdge::Start, BorderSide::new(3.0, hair)));
    rule("column", "vr_note_box", none, StylePatch::new().border(hair).border_width(1.0).radius(5.0).padding(Insets::all(9.0)));
    rule("label", "vr_note_label", none, text(13.0));
    for w in ["text_input", "search"] {
        rule(w, "vr", none, StylePatch::new().background(c.panel).border(ink2).radius(5.0).padding(Insets::all(11.0)));
        rule(w, "vr", States::FOCUS, StylePatch::new().border(ink).outline(ink).outline_width(2.0).outline_offset(2.0));
    }
    rule("button", "vr_small", none, text(13.0).background(Color::TRANSPARENT).foreground(ink).border(hair).border_width(1.0).radius(5.0).padding(Insets::all(9.0)));

    // The note finder: the same section, in the same ink.
    rule("card", "vr_finder", none, panel.clone());
    rule("card", "vr_finder_narrow", none, panel);
    rule("label", "vr_eyebrow", none, text(13.0).foreground(ink2));
    rule("label", "vr_finder_text", none, text(16.0).foreground(ink).line_height(LineHeight::Relative(1.55)));
    rule("column", "vr_answer", none, StylePatch::new().padding(Insets { top: 14.0, ..Insets::ZERO }).border_side(BorderEdge::Top, under(hair)));
    rule("heading", "vr_finder_strong", none, head(34.0));
    rule("heading", "vr_finder_answer", none, head(22.0));
    rule("button", "vr_finder_primary", none, strong(16.0).background(ink).foreground(paper).border(ink).radius(5.0).padding(Insets::symmetric(14.0, 24.0)));
    rule("button", "vr_finder_primary", States::HOVER, StylePatch::new().background(hex("#3a3631")).border(hex("#3a3631")));
    rule("button", "vr_finder_secondary", none, quiet.clone());
    rule("button", "vr_finder_secondary", States::HOVER, StylePatch::new().background(hair.with_alpha(0.5)));
    rule("button", "vr_text", none, quiet);
    rule("icon_button", "vr_close", none, StylePatch::new().background(Color::TRANSPARENT).border(Color::TRANSPARENT).radius(5.0).foreground(ink));
    rule("icon_button", "vr_close", States::HOVER, StylePatch::new().background(hair.with_alpha(0.5)));

    // Every focusable control gets the same ring, in ink.
    for w in ["button", "icon_button", "disclosure_head", "check"] {
        s.rule(w, None, States::FOCUS_VISIBLE, ring.clone());
    }
    s.rule("disclosure_head", None, none, text(16.0).foreground(ink).padding(Insets::symmetric(12.0, 0.0)));
    s.rule("field", None, none, text(13.0).foreground(ink2));
    // Progress: the stave's own baseline, filling in ink as the round goes.
    s.rule("progress", None, none, StylePatch::new().foreground(ink).background(hair).radius(0.0));
    s
}

/// Colors a painter needs.
pub fn color(t: &Theme, name: &str) -> Color {
    tok(t, name)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_font_is_its_family_first_and_the_default_is_remedy_sans_ui() {
        let bundled: Vec<&str> = remedy_ui_fonts::all().iter().map(|f| f.family).collect();
        for (id, family, _) in super::FONTS {
            assert!(bundled.contains(&family), "{family} is in the program");
            let t = super::theme(id);
            assert_eq!(t.families(false, false).first().map(String::as_str), Some(family));
            assert_eq!(t.families(false, true), t.families(false, false), "headings use the text face");
            assert_eq!(t.font_families.last().map(String::as_str), Some("Remedy Sans UI"));
        }
        assert_eq!(super::theme("gone").font_families, ["Remedy Sans UI"]);
        assert_eq!(super::theme("").mono_families.first().map(String::as_str), Some("AhmiPrint"));
    }
}
