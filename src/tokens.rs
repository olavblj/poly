//! Design tokens: one JSON source (colours with light and dark values, a type scale, radii and
//! spacing) generated as code for each target, so one app's look is the same everywhere.
//!
//! ```json
//! {
//!   "colors": {"ink": {"light": "#1D1B16", "dark": "#F3EFE6"}, "accent": "#D0643C"},
//!   "type": {"title": {"size": 22, "weight": "semibold"}, "body": {"size": 13}},
//!   "radius": {"card": 10},
//!   "space": {"s": 4, "m": 8, "l": 16}
//! }
//! ```
use crate::Result;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    #[serde(default)]
    colors: BTreeMap<String, Color>,
    #[serde(default, rename = "type")]
    type_scale: BTreeMap<String, TextStyle>,
    #[serde(default)]
    radius: BTreeMap<String, f64>,
    #[serde(default)]
    space: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Color {
    Same(String),
    Themed { light: String, dark: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextStyle {
    size: f64,
    #[serde(default = "regular")]
    weight: String,
}

fn regular() -> String {
    "regular".into()
}

const WEIGHTS: [(&str, u32); 6] = [
    ("light", 300),
    ("regular", 400),
    ("medium", 500),
    ("semibold", 600),
    ("bold", 700),
    ("heavy", 800),
];

/// "#RRGGBB" or "#RRGGBBAA" as 0xRRGGBBAA.
fn rgba(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(value << 8 | 0xff),
        8 => Some(value),
        _ => None,
    }
}

fn token_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// `card-raised` -> `cardRaised` (Swift), `CardRaised` (C#), `card_raised` (Rust).
fn camel(s: &str, upper: bool) -> String {
    let mut out = String::new();
    let mut up = upper;
    for c in s.chars() {
        if c == '-' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

impl Tokens {
    pub fn parse(json: &[u8], path: &str) -> Result<Tokens> {
        let tokens: Tokens = serde_json::from_slice(json).map_err(|e| format!("{path}: {e}"))?;
        let names = tokens
            .colors
            .keys()
            .chain(tokens.type_scale.keys())
            .chain(tokens.radius.keys())
            .chain(tokens.space.keys());
        for name in names {
            if !token_name(name) {
                return Err(
                    format!("{path}: token name {name:?} must be lowercase-with-hyphens").into(),
                );
            }
        }
        for (name, color) in &tokens.colors {
            let values = match color {
                Color::Same(c) => vec![c],
                Color::Themed { light, dark } => vec![light, dark],
            };
            if let Some(bad) = values.into_iter().find(|v| rgba(v).is_none()) {
                return Err(
                    format!("{path}: colors.{name}: {bad:?} is not #RRGGBB or #RRGGBBAA").into(),
                );
            }
        }
        for (name, style) in &tokens.type_scale {
            if !WEIGHTS.iter().any(|(w, _)| *w == style.weight) {
                return Err(format!(
                    "{path}: type.{name}: weight {:?} is not one of {}",
                    style.weight,
                    WEIGHTS.map(|w| w.0).join(", ")
                )
                .into());
            }
        }
        let sizes = tokens
            .type_scale
            .iter()
            .map(|(n, s)| (format!("type.{n}"), s.size));
        let lengths = tokens
            .radius
            .iter()
            .map(|(n, v)| (format!("radius.{n}"), *v));
        let spaces = tokens.space.iter().map(|(n, v)| (format!("space.{n}"), *v));
        if let Some((name, _)) = sizes
            .chain(lengths)
            .chain(spaces)
            .find(|(_, v)| !(v.is_finite() && *v >= 0.0))
        {
            return Err(format!("{path}: {name} must be a non-negative number").into());
        }
        Ok(tokens)
    }

    fn pairs(&self) -> impl Iterator<Item = (&String, u32, u32)> {
        self.colors.iter().map(|(n, c)| match c {
            Color::Same(v) => (n, rgba(v).unwrap(), rgba(v).unwrap()),
            Color::Themed { light, dark } => (n, rgba(light).unwrap(), rgba(dark).unwrap()),
        })
    }

    /// The generated file for a target's extension, if tokens apply to it.
    pub fn generate(&self, ext: &str) -> Option<String> {
        match ext {
            "swift" => Some(self.swift()),
            "cs" => Some(self.csharp()),
            "rs" => Some(self.rust()),
            "html" => Some(self.css()),
            _ => None,
        }
    }

    fn swift(&self) -> String {
        let mut s = String::from(
            "// Generated by poly from the project's design tokens. Edit the tokens file, not this.\n\
             import SwiftUI\n\n\
             enum Tokens {\n    enum Colors {\n",
        );
        for (name, light, dark) in self.pairs() {
            let _ = writeln!(
                s,
                "        static let {} = Color(tokenLight: 0x{light:08X}, dark: 0x{dark:08X})",
                camel(name, false)
            );
        }
        s.push_str("    }\n    enum Fonts {\n");
        for (name, style) in &self.type_scale {
            let _ = writeln!(
                s,
                "        static let {} = Font.system(size: {}, weight: .{})",
                camel(name, false),
                style.size,
                style.weight
            );
        }
        s.push_str("    }\n    enum Radius {\n");
        for (name, v) in &self.radius {
            let _ = writeln!(
                s,
                "        static let {}: CGFloat = {v}",
                camel(name, false)
            );
        }
        s.push_str("    }\n    enum Space {\n");
        for (name, v) in &self.space {
            let _ = writeln!(
                s,
                "        static let {}: CGFloat = {v}",
                camel(name, false)
            );
        }
        s.push_str(
            "    }\n}\n\n\
             extension Color {\n\
             \x20   /// A colour that follows light and dark appearance.\n\
             \x20   init(tokenLight light: UInt32, dark: UInt32) {\n\
             \x20       func parts(_ v: UInt32) -> (CGFloat, CGFloat, CGFloat, CGFloat) {\n\
             \x20           (CGFloat((v >> 24) & 0xff) / 255, CGFloat((v >> 16) & 0xff) / 255, CGFloat((v >> 8) & 0xff) / 255, CGFloat(v & 0xff) / 255)\n\
             \x20       }\n\
             \x20       let (lr, lg, lb, la) = parts(light), (dr, dg, db, da) = parts(dark)\n\
             #if os(macOS)\n\
             \x20       self.init(nsColor: NSColor(name: nil) { appearance in\n\
             \x20           appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua\n\
             \x20               ? NSColor(srgbRed: dr, green: dg, blue: db, alpha: da)\n\
             \x20               : NSColor(srgbRed: lr, green: lg, blue: lb, alpha: la)\n\
             \x20       })\n\
             #else\n\
             \x20       self.init(uiColor: UIColor { traits in\n\
             \x20           traits.userInterfaceStyle == .dark\n\
             \x20               ? UIColor(red: dr, green: dg, blue: db, alpha: da)\n\
             \x20               : UIColor(red: lr, green: lg, blue: lb, alpha: la)\n\
             \x20       })\n\
             #endif\n\
             \x20   }\n}\n",
        );
        s
    }

    fn csharp(&self) -> String {
        let mut s = String::from(
            "// Generated by poly from the project's design tokens. Edit the tokens file, not this.\n\
             using Microsoft.UI.Text;\n\
             using Microsoft.UI.Xaml;\n\
             using Microsoft.UI.Xaml.Media;\n\
             using Windows.UI;\n\n\
             public static class Tokens\n{\n\
             \x20   /// Adds every colour as a theme brush (\"Token<Name>\", e.g. TokenInk) to the app's\n\
             \x20   /// resources, so {ThemeResource TokenInk} and Tokens.Brush(\"ink\") follow light/dark.\n\
             \x20   public static void Install(Application app)\n\
             \x20   {\n\
             \x20       var light = new ResourceDictionary();\n\
             \x20       var dark = new ResourceDictionary();\n",
        );
        for (name, light, dark) in self.pairs() {
            let key = format!("Token{}", camel(name, true));
            let _ = writeln!(
                s,
                "        light[\"{key}\"] = new SolidColorBrush(C(0x{light:08X}));"
            );
            let _ = writeln!(
                s,
                "        dark[\"{key}\"] = new SolidColorBrush(C(0x{dark:08X}));"
            );
        }
        s.push_str(
            "        app.Resources.ThemeDictionaries[\"Light\"] = light;\n\
             \x20       app.Resources.ThemeDictionaries[\"Dark\"] = dark;\n\
             \x20   }\n\n\
             \x20   /// The theme brush for a colour token, for code that builds its UI without XAML.\n\
             \x20   public static Brush Brush(string name, ElementTheme theme) =>\n\
             \x20       new SolidColorBrush(theme == ElementTheme.Dark ? Colors.Dark(name) : Colors.Light(name));\n\n\
             \x20   static Color C(uint v) => Color.FromArgb((byte)(v & 0xff), (byte)(v >> 24), (byte)(v >> 16), (byte)(v >> 8));\n\n\
             \x20   public static class Colors\n\
             \x20   {\n",
        );
        for (name, light, dark) in self.pairs() {
            let n = camel(name, true);
            let _ = writeln!(
                s,
                "        public static readonly Color {n}Light = C(0x{light:08X});"
            );
            let _ = writeln!(
                s,
                "        public static readonly Color {n}Dark = C(0x{dark:08X});"
            );
        }
        s.push_str("        public static Color Light(string name) => name switch\n        {\n");
        for (name, _, _) in self.pairs() {
            let _ = writeln!(s, "            \"{name}\" => {}Light,", camel(name, true));
        }
        s.push_str("            _ => throw new System.ArgumentException(\"no colour token \" + name),\n        };\n");
        s.push_str("        public static Color Dark(string name) => name switch\n        {\n");
        for (name, _, _) in self.pairs() {
            let _ = writeln!(s, "            \"{name}\" => {}Dark,", camel(name, true));
        }
        s.push_str("            _ => throw new System.ArgumentException(\"no colour token \" + name),\n        };\n    }\n\n");
        s.push_str("    public static class Fonts\n    {\n");
        for (name, style) in &self.type_scale {
            let weight = WEIGHTS.iter().find(|w| w.0 == style.weight).unwrap().1;
            let n = camel(name, true);
            let _ = writeln!(s, "        public const double {n}Size = {};", style.size);
            let _ = writeln!(s, "        public static readonly Windows.UI.Text.FontWeight {n}Weight = new() {{ Weight = {weight} }};");
        }
        s.push_str("    }\n\n    public static class Radius\n    {\n");
        for (name, v) in &self.radius {
            let _ = writeln!(
                s,
                "        public const double {} = {v};",
                camel(name, true)
            );
        }
        s.push_str("    }\n\n    public static class Space\n    {\n");
        for (name, v) in &self.space {
            let _ = writeln!(
                s,
                "        public const double {} = {v};",
                camel(name, true)
            );
        }
        s.push_str("    }\n}\n");
        s
    }

    /// CSS for GTK (and the web): colours as @define-color / custom properties, a class per text
    /// style (`.token-title`), plus Rust constants for lengths.
    fn rust(&self) -> String {
        let mut s = String::from(
            "// Generated by poly from the project's design tokens. Edit the tokens file, not this.\n\
             //! Design tokens for GTK. `install()` loads them as CSS for the default display and keeps\n\
             //! light/dark current; use `@ink` etc. in your own CSS, `.token-title` for text styles,\n\
             //! and the constants below for lengths.\n\n",
        );
        for (name, v) in &self.radius {
            let _ = writeln!(
                s,
                "pub const RADIUS_{}: i32 = {};",
                name.replace('-', "_").to_uppercase(),
                v.round()
            );
        }
        for (name, v) in &self.space {
            let _ = writeln!(
                s,
                "pub const SPACE_{}: i32 = {};",
                name.replace('-', "_").to_uppercase(),
                v.round()
            );
        }
        let css = |dark: bool| {
            let mut c = String::new();
            for (name, light, darkv) in self.pairs() {
                let v = if dark { darkv } else { light };
                let _ = writeln!(
                    c,
                    "@define-color {} {};",
                    name.replace('-', "_"),
                    css_color(v)
                );
            }
            for (name, style) in &self.type_scale {
                let weight = WEIGHTS.iter().find(|w| w.0 == style.weight).unwrap().1;
                let _ = writeln!(
                    c,
                    ".token-{name} {{ font-size: {}px; font-weight: {weight}; }}",
                    style.size
                );
            }
            c
        };
        let _ = write!(
            s,
            "\npub const LIGHT_CSS: &str = {:?};\npub const DARK_CSS: &str = {:?};\n",
            css(false),
            css(true)
        );
        s.push_str(
            "\n/// Loads the tokens for the default display and follows the dark-theme setting.\n\
             #[allow(deprecated)]\n\
             pub fn install() {\n\
             \x20   let Some(display) = gtk4::gdk::Display::default() else { return };\n\
             \x20   let provider = gtk4::CssProvider::new();\n\
             \x20   gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);\n\
             \x20   let settings = gtk4::Settings::for_display(&display);\n\
             \x20   let apply = move |settings: &gtk4::Settings| {\n\
             \x20       provider.load_from_data(if settings.is_gtk_application_prefer_dark_theme() { DARK_CSS } else { LIGHT_CSS });\n\
             \x20   };\n\
             \x20   apply(&settings);\n\
             \x20   settings.connect_gtk_application_prefer_dark_theme_notify(apply);\n\
             }\n",
        );
        s
    }

    fn css(&self) -> String {
        let mut s = String::from(
            "/* Generated by poly from the project's design tokens. Edit the tokens file, not this. */\n:root {\n",
        );
        for (name, light, _) in self.pairs() {
            let _ = writeln!(s, "  --{name}: {};", css_color(light));
        }
        for (name, v) in &self.radius {
            let _ = writeln!(s, "  --radius-{name}: {v}px;");
        }
        for (name, v) in &self.space {
            let _ = writeln!(s, "  --space-{name}: {v}px;");
        }
        s.push_str("}\n@media (prefers-color-scheme: dark) {\n  :root {\n");
        for (name, _, dark) in self.pairs() {
            let _ = writeln!(s, "    --{name}: {};", css_color(dark));
        }
        s.push_str("  }\n}\n");
        for (name, style) in &self.type_scale {
            let weight = WEIGHTS.iter().find(|w| w.0 == style.weight).unwrap().1;
            let _ = writeln!(
                s,
                ".token-{name} {{ font-size: {}px; font-weight: {weight}; }}",
                style.size
            );
        }
        s
    }
}

fn css_color(v: u32) -> String {
    if v & 0xff == 0xff {
        format!("#{:06x}", v >> 8)
    } else {
        format!(
            "rgba({}, {}, {}, {:.3})",
            v >> 24,
            (v >> 16) & 0xff,
            (v >> 8) & 0xff,
            f64::from(v & 0xff) / 255.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_each_platform_and_rejects_bad_tokens() {
        let json =
            br##"{"colors":{"ink":{"light":"#1D1B16","dark":"#F3EFE6"},"accent":"#D0643C80"},
            "type":{"title":{"size":22,"weight":"semibold"},"body":{"size":13}},
            "radius":{"card-raised":10},"space":{"m":8}}"##;
        let t = Tokens::parse(json, "tokens.json").unwrap();
        let swift = t.generate("swift").unwrap();
        assert!(swift.contains("static let ink = Color(tokenLight: 0x1D1B16FF, dark: 0xF3EFE6FF)"));
        assert!(swift.contains("static let title = Font.system(size: 22, weight: .semibold)"));
        assert!(swift.contains("static let cardRaised: CGFloat = 10"));
        let cs = t.generate("cs").unwrap();
        assert!(
            cs.contains("light[\"TokenInk\"]")
                && cs.contains("public const double CardRaised = 10;")
        );
        let rs = t.generate("rs").unwrap();
        assert!(rs.contains("pub const RADIUS_CARD_RAISED: i32 = 10;"));
        assert!(rs.contains("@define-color accent rgba(208, 100, 60, 0.502)"));
        let css = t.generate("html").unwrap();
        assert!(css.contains("--ink: #1d1b16;") && css.contains("--ink: #f3efe6;"));
        for (bad, message) in [
            (r##"{"colors":{"ink":"red"}}"##, "is not #RRGGBB"),
            (
                r##"{"colors":{"Ink":"#000000"}}"##,
                "lowercase-with-hyphens",
            ),
            (
                r##"{"type":{"t":{"size":12,"weight":"thin"}}}"##,
                "weight \"thin\"",
            ),
            (
                r##"{"space":{"m":-1}}"##,
                "space.m must be a non-negative number",
            ),
            (r##"{"shadows":{}}"##, "unknown field"),
        ] {
            let err = Tokens::parse(bad.as_bytes(), "t.json")
                .err()
                .unwrap()
                .to_string();
            assert!(err.contains(message), "{bad}: {err}");
        }
    }
}
