//! The shipped app's look: a warm light page, a lavender accent, larger headings, rounded cards
//! and pill buttons. The colors are theme tokens (`vr-…` custom colors), so a theme file can
//! change them; the rules below only read tokens.

use remedy_ui::core::{Color, Insets};
use remedy_ui::style::{
    BorderEdge, BorderSide, LetterSpacing, LineHeight, Shadow, States, StylePatch, StyleSheet, TextAlign, Theme,
};
use remedy_ui::themes::{self, ThemeChoice};

/// (token, color) from coach.css.
const COLORS: [(&str, &str); 26] = [
    ("vr-title", "#393144"),
    ("vr-caption", "#44384e"),
    ("vr-presence", "#80708f"),
    ("vr-presence-light", "#f0e9f7"),
    ("vr-presence-deep", "#dfd1e7"),
    ("vr-halo", "#f1eaf6"),
    ("vr-hearing", "#427265"),
    ("vr-hearing-light", "#e6f4ee"),
    ("vr-hearing-deep", "#b9dccc"),
    ("vr-listen-bg", "#f5f4f6"),
    ("vr-bars", "#9c8dac"),
    ("vr-progress", "#9680a7"),
    ("vr-heard-bg", "#f3f0f6"),
    ("vr-heard", "#6f5f7b"),
    ("vr-error-bg", "#fbefeb"),
    ("vr-pill-bg", "#f2edf5"),
    ("vr-chip-bg", "#f5f1f7"),
    ("vr-request-line", "#ded6e1"),
    ("vr-request", "#75677e"),
    ("vr-rule", "#e2dce4"),
    ("vr-import-line", "#ddd4e1"),
    ("vr-input-line", "#c8b9d1"),
    ("vr-finder-bg", "#ede7f0"),
    ("vr-finder", "#4d3e59"),
    ("vr-finder-line", "#d5c6df"),
    ("vr-finder-primary", "#cbb7d9"),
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
    c.panel = hex("#ffffff");
    c.card = hex("#fffdfb");
    c.text = hex("#302e3d");
    c.muted = hex("#75677e");
    c.accent = hex("#796288");
    c.on_accent = hex("#ffffff");
    c.danger = hex("#94443e");
    c.line = Some(hex("#e5e0e6"));
    for (name, value) in COLORS {
        c.custom.insert(name.into(), hex(value));
    }
    let family = FONTS.iter().find(|f| f.0 == font).map_or(FONTS[0].1, |f| f.1);
    t.font_families = vec![family.to_owned(), FONTS[0].1.to_owned()];
    t.font_families.dedup();
    t.heading_families.clear();
    t.mono_families = vec!["AhmiPrint".to_owned(), FONTS[0].1.to_owned()];
    t.radii.small = 8.0;
    t.radii.medium = 13.0;
    t.radii.large = 28.0;
    t
}

fn tok(t: &Theme, name: &str) -> Color {
    t.colors.custom.get(name).copied().unwrap_or(t.colors.text)
}

fn line(width: f32, color: Color) -> BorderSide {
    BorderSide::new(width, color)
}

/// The widget sheet plus the coach's own rules.
pub fn sheet(t: &Theme) -> StyleSheet {
    let mut s = themes::sheet(t);
    let c = &t.colors;
    let d = t.derive();
    let muted = d.muted;
    let display = |size: f32| StylePatch::new().heading(true).weight(400.0).text_size(size);
    let text = |size: f32| StylePatch::new().text_size(size).weight(400.0);
    let center = |p: StylePatch| p.text_align(TextAlign::Center);
    let mut rule = |w: &'static str, v: &'static str, st: States, p: StylePatch| s.rule(w, Some(v), st, p);
    let none = States::NONE;

    // Page frame.
    rule(
        "row",
        "vr_header",
        none,
        StylePatch::new()
            .padding(Insets::symmetric(27.0, 35.0))
            .border_side(BorderEdge::Bottom, line(1.0, hex("#e3dfdf"))),
    );
    rule("row", "vr_header_narrow", none, StylePatch::new().padding(Insets::symmetric(18.0, 22.0)).border_side(BorderEdge::Bottom, line(1.0, hex("#e3dfdf"))));
    rule("label", "vr_brand", none, text(20.0).foreground(hex("#383342")).letter_spacing(LetterSpacing::Px(-0.7)));
    rule("label", "vr_tagline", none, text(12.0).foreground(muted));
    rule("icon_button", "vr_header", none, StylePatch::new().background(Color::TRANSPARENT).border(Color::TRANSPARENT).foreground(hex("#72657e")).padding(Insets::all(10.0)));
    rule("icon_button", "vr_header", States::HOVER, StylePatch::new().background(tok(t, "vr-pill-bg")));

    // Intro.
    rule("label", "vr_kicker", none, center(text(10.0).foreground(muted).letter_spacing(LetterSpacing::Px(2.1))));
    rule("heading", "vr_title", none, center(display(44.0).foreground(tok(t, "vr-title")).letter_spacing(LetterSpacing::Px(-1.3))));
    rule("heading", "vr_title_narrow", none, center(display(34.0).foreground(tok(t, "vr-title")).letter_spacing(LetterSpacing::Px(-1.3))));
    rule("label", "vr_intro", none, center(text(13.0).foreground(muted).line_height(LineHeight::Relative(1.7))));
    rule("label", "vr_intro_narrow", none, center(text(12.0).foreground(muted).line_height(LineHeight::Relative(1.7))));

    // The conversation card.
    let card = StylePatch::new()
        .background(c.card)
        .border(hex("#e5e0e6"))
        .border_width(1.0)
        .radius(28.0)
        .padding(Insets { top: 32.0, bottom: 23.0, start: 44.0, end: 44.0 })
        .shadow(Shadow::new(0.0, 15.0, 50.0, hex("#4f3a66").with_alpha(0.063)));
    rule("card", "vr_conversation", none, card.clone());
    rule("card", "vr_conversation_narrow", none, card.radius(23.0).padding(Insets { top: 26.0, bottom: 21.0, start: 22.0, end: 22.0 }));
    rule("label", "vr_coach", none, text(9.0).foreground(muted).letter_spacing(LetterSpacing::Px(1.6)));
    rule(
        "label",
        "vr_presence",
        none,
        text(11.0).foreground(muted).padding(Insets { start: 12.0, ..Insets::ZERO }).border_side(BorderEdge::Start, line(1.0, hex("#dcd5df"))),
    );
    rule("label", "vr_caption", none, center(display(23.0).foreground(tok(t, "vr-caption")).line_height(LineHeight::Relative(1.55))));
    rule("label", "vr_caption_narrow", none, center(display(21.0).foreground(tok(t, "vr-caption")).line_height(LineHeight::Relative(1.55))));
    rule("label", "vr_state", none, center(text(12.0).foreground(muted)));
    rule("label", "vr_topic", none, text(11.0).foreground(muted));
    rule("label", "vr_topic_small", none, text(10.0).foreground(muted));
    rule("label", "vr_pill", none, text(10.0).foreground(muted).background(tok(t, "vr-pill-bg")).radius(5.0).padding(Insets::symmetric(5.0, 8.0)));
    rule("icon", "vr_soft", none, StylePatch::new().foreground(muted));
    rule("icon", "vr_presence", none, StylePatch::new().foreground(tok(t, "vr-presence")));
    rule("icon", "vr_hearing", none, StylePatch::new().foreground(tok(t, "vr-hearing")));
    rule("icon", "vr_brand", none, StylePatch::new().foreground(hex("#383342")));
    rule("icon", "vr_heard", none, StylePatch::new().foreground(tok(t, "vr-heard")));
    rule(
        "label",
        "vr_error",
        none,
        text(12.0).foreground(c.danger).background(tok(t, "vr-error-bg")).radius(10.0).padding(Insets::all(15.0)).line_height(LineHeight::Relative(1.6)),
    );
    rule("column", "vr_listening", none, StylePatch::new().background(tok(t, "vr-listen-bg")).radius(15.0).padding(Insets::all(18.0)));
    rule("heading", "vr_strong", none, center(display(26.0).foreground(c.text)));
    rule("label", "vr_hint", none, center(text(12.0).foreground(muted).line_height(LineHeight::Relative(1.6))));
    rule("label", "vr_time", none, center(text(12.0).foreground(muted)));
    rule("row", "vr_heard", none, StylePatch::new().background(tok(t, "vr-heard-bg")).radius(14.0).padding(Insets::all(18.0)).foreground(tok(t, "vr-heard")));
    rule("label", "vr_heard", none, text(12.0).foreground(tok(t, "vr-heard")).line_height(LineHeight::Relative(1.8)));
    rule("label", "vr_word", none, display(17.0).foreground(muted).background(tok(t, "vr-chip-bg")).radius(7.0).padding(Insets::symmetric(6.0, 9.0)));
    rule("label", "vr_word", States::SELECTED, StylePatch::new().background(c.accent).foreground(c.on_accent));
    rule("label", "vr_privacy", none, center(text(12.0).foreground(muted).line_height(LineHeight::Relative(1.7))));
    rule("column", "vr_tools", none, StylePatch::new().padding(Insets { top: 10.0, ..Insets::ZERO }).border_side(BorderEdge::Top, line(1.0, hex("#e5dfe8"))));
    rule("column", "vr_actions_sticky", none, StylePatch::new().background(c.card.with_alpha(0.95)).radius(16.0).padding(Insets::all(8.0)).sticky(remedy_ui::style::StickyInsets::bottom(12.0)));

    // Buttons.
    for w in ["button", "icon_button"] {
        let ring = StylePatch::new().outline(hex("#a48bb9")).outline_width(3.0).outline_offset(4.0);
        rule(w, "vr_primary", States::FOCUS_VISIBLE, ring.clone());
        rule(w, "vr_secondary", States::FOCUS_VISIBLE, ring.clone());
        rule(w, "vr_request", States::FOCUS_VISIBLE, ring.clone());
        rule(w, "vr_header", States::FOCUS_VISIBLE, ring);
    }
    rule(
        "button",
        "vr_primary",
        none,
        // `.coach-app button{font:inherit}` outranks the class sizes: buttons are 16px.
        text(16.0)
            .background(c.accent)
            .foreground(c.on_accent)
            .border(c.accent)
            .radius(13.0)
            .padding(Insets::symmetric(16.0, 26.0))
            .shadow(Shadow::new(0.0, 4.0, 10.0, hex("#675171").with_alpha(0.125))),
    );
    rule("button", "vr_primary", States::HOVER, StylePatch::new().background(hex("#685274")).border(hex("#685274")));
    rule("button", "vr_primary", States::PRESSED, StylePatch::new().background(hex("#5c4867")));
    let quiet = text(16.0).background(Color::TRANSPARENT).border(Color::TRANSPARENT).foreground(c.accent).padding(Insets::all(14.0));
    rule("button", "vr_secondary", none, quiet);
    rule("button", "vr_secondary", States::HOVER, StylePatch::new().background(tok(t, "vr-pill-bg")));
    rule(
        "button",
        "vr_request",
        none,
        text(11.0)
            .background(Color::TRANSPARENT)
            .border(tok(t, "vr-request-line"))
            .border_width(1.0)
            .foreground(tok(t, "vr-request"))
            .radius(30.0)
            .padding(Insets::symmetric(11.0, 14.0)),
    );
    rule("button", "vr_request", States::HOVER, StylePatch::new().background(tok(t, "vr-pill-bg")));

    // Disclosures and settings.
    rule("disclosure", "vr_options", none, StylePatch::new().padding(Insets { top: 18.0, ..Insets::ZERO }).border_side(BorderEdge::Top, line(1.0, tok(t, "vr-rule"))));
    rule("label", "vr_note", none, text(12.0).foreground(muted).line_height(LineHeight::Relative(1.7)));
    rule("label", "vr_about_name", none, center(display(22.0).foreground(tok(t, "vr-title"))));
    rule("label", "vr_about", none, center(text(13.0).foreground(muted).line_height(LineHeight::Relative(1.6))));
    rule("label", "vr_sign", none, center(display(16.0).foreground(tok(t, "vr-caption"))));
    rule("label", "vr_footer", none, center(display(14.0).foreground(muted)));

    // Songbook and importer cards.
    let panel = StylePatch::new()
        .background(c.card)
        .foreground(hex("#54445f"))
        .border(tok(t, "vr-import-line"))
        .border_width(1.0)
        .radius(20.0)
        .padding(Insets::all(25.0));
    rule("card", "vr_panel", none, panel.clone());
    rule("card", "vr_panel_narrow", none, panel.padding(Insets::all(20.0)));
    rule("heading", "vr_panel_title", none, display(28.0).foreground(tok(t, "vr-title")));
    rule("heading", "vr_panel_title_narrow", none, display(24.0).foreground(tok(t, "vr-title")));
    rule("heading", "vr_song", none, display(19.0).foreground(tok(t, "vr-title")));
    rule("label", "vr_body", none, text(13.0).line_height(LineHeight::Relative(1.7)));
    rule("label", "vr_hint_small", none, text(12.0).foreground(muted));
    rule("column", "vr_entry", none, StylePatch::new().padding(Insets { top: 6.0, ..Insets::ZERO }).border_side(BorderEdge::Top, line(1.0, hex("#e5dfe8"))));
    rule("column", "vr_file", none, StylePatch::new().background(tok(t, "vr-pill-bg")).radius(12.0).padding(Insets::all(16.0)));
    rule("column", "vr_note_box", none, StylePatch::new().border(hex("#e0d7e6")).border_width(1.0).radius(9.0).padding(Insets::all(9.0)));
    rule("label", "vr_note_label", none, text(11.0));
    for w in ["text_input", "search"] {
        rule(w, "vr", none, StylePatch::new().background(c.panel).border(tok(t, "vr-input-line")).radius(8.0).padding(Insets::all(11.0)));
        // coach.css: `.song-import input:focus-visible{outline:3px solid #a48bb9}`.
        rule(w, "vr", States::FOCUS, StylePatch::new().border(c.accent).outline(hex("#a48bb9")).outline_width(3.0).outline_offset(3.0));
    }
    rule("button", "vr_small", none, text(11.0).background(tok(t, "vr-pill-bg")).foreground(hex("#6e577b")).border(Color::TRANSPARENT).radius(6.0).padding(Insets::all(9.0)));

    // The note finder.
    rule("card", "vr_finder", none, StylePatch::new().background(tok(t, "vr-finder-bg")).foreground(tok(t, "vr-finder")).border(tok(t, "vr-finder-line")).border_width(1.0).radius(14.0).padding(Insets::symmetric(25.0, 30.0)));
    rule("card", "vr_finder_narrow", none, StylePatch::new().background(tok(t, "vr-finder-bg")).foreground(tok(t, "vr-finder")).border(tok(t, "vr-finder-line")).border_width(1.0).radius(14.0).padding(Insets::symmetric(23.0, 20.0)));
    rule("label", "vr_eyebrow", none, text(9.0).weight(600.0).foreground(hex("#76608a")).letter_spacing(LetterSpacing::Px(1.6)));
    rule("label", "vr_finder_text", none, text(12.0).foreground(hex("#665274")).line_height(LineHeight::Relative(1.65)));
    rule("column", "vr_answer", none, StylePatch::new().padding(Insets { top: 18.0, ..Insets::ZERO }).border_side(BorderEdge::Top, line(1.0, hex("#567044"))));
    rule("heading", "vr_finder_strong", none, display(38.0).foreground(tok(t, "vr-finder")));
    rule("heading", "vr_finder_answer", none, display(23.0).foreground(hex("#665274")));
    let finder_button = text(16.0).radius(8.0).padding(Insets::symmetric(13.0, 18.0)).foreground(tok(t, "vr-finder"));
    rule("button", "vr_finder_primary", none, finder_button.clone().background(tok(t, "vr-finder-primary")).border(tok(t, "vr-finder-primary")));
    rule("button", "vr_finder_secondary", none, finder_button.background(Color::TRANSPARENT).border(hex("#53654e")).border_width(1.0));
    rule("button", "vr_finder_secondary", States::HOVER, StylePatch::new().background(hex("#e0d2e8")));
    rule("button", "vr_text", none, text(16.0).background(Color::TRANSPARENT).border(Color::TRANSPARENT).foreground(tok(t, "vr-finder")).padding(Insets::symmetric(5.0, 0.0)));
    rule("icon_button", "vr_close", none, StylePatch::new().background(Color::TRANSPARENT).border(hex("#53654e")).border_width(1.0).radius(999.0).foreground(tok(t, "vr-finder")));
    rule("icon_button", "vr_close", States::HOVER, StylePatch::new().background(hex("#e0d2e8")));
    for w in ["vr_finder_primary", "vr_finder_secondary", "vr_text", "vr_small"] {
        rule("button", w, States::FOCUS_VISIBLE, StylePatch::new().outline(hex("#a48bb9")).outline_width(3.0).outline_offset(4.0));
    }

    // Every focusable control gets coach.css's ring; the page's three disclosures are muted.
    let ring = StylePatch::new().outline(hex("#a48bb9")).outline_width(3.0).outline_offset(4.0);
    for w in ["button", "icon_button", "disclosure_head", "check"] {
        s.rule(w, None, States::FOCUS_VISIBLE, ring.clone());
    }
    // The only disclosures are the page's own three.
    s.rule("disclosure_head", None, none, text(11.0).foreground(muted));
    // Field labels: coach.css `label` text, 12px and regular.
    s.rule("field", None, none, text(12.0).foreground(muted));
    // Progress: a thin lavender line.
    s.rule("progress", None, none, StylePatch::new().foreground(tok(t, "vr-progress")).background(hex("#e9e3ec")).radius(2.0));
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
