//! The CMF style's switches for Contacts (Settings > Style (CMF), shared with Calls and Messages): flat keys under
//! `plugins` in Denial's settings.json. And the list's letters in 5×7 dots.

use denial_look::Look;
use gpui::{Bounds, Div, Hsla, canvas, div, fill, point, prelude::*, px, size};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Avatars {
    Mono,
    Accent,
    Colour,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    /// `tetris_apps.style`: one list island with the letters in a column beside it, monochrome avatars, larger rows.
    /// Off: an island per letter and accent-tinted avatars, as Contacts looked before.
    pub on: bool,
    /// `tetris_apps.dots`: the letters in dots.
    pub dots: bool,
    /// `tetris_apps.avatars`: mono, accent or colour.
    pub avatars: Avatars,
}

impl Style {
    pub fn from_settings(settings: &Value) -> Self {
        let plugins = &settings["plugins"];
        let on = plugins["tetris_apps.style"].as_bool().unwrap_or(true);
        Self {
            on,
            dots: on && plugins["tetris_apps.dots"].as_bool().unwrap_or(true),
            avatars: match plugins["tetris_apps.avatars"].as_str() {
                _ if !on => Avatars::Accent,
                Some("accent") => Avatars::Accent,
                Some("colour") => Avatars::Colour,
                _ => Avatars::Mono,
            },
        }
    }

    /// Read from `$XDG_CONFIG_HOME/denial/settings.json` (else ~/.config); all on without one.
    pub fn load() -> Self {
        let path = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
            .map(|d| d.join("denial/settings.json"));
        let settings = path
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        Self::from_settings(&settings)
    }

    /// An avatar's fill and the colour of its initials.
    pub fn avatar(&self, look: &Look, name: &str) -> (Hsla, Hsla) {
        let solid = denial_look_gpui::solid;
        match self.avatars {
            Avatars::Mono => (solid(look.palette.control), solid(look.palette.foreground)),
            Avatars::Accent => {
                let mut tint = solid(look.accent);
                tint.a = 0.22;
                (tint, solid(look.accent_text))
            }
            Avatars::Colour => {
                let fill = denial_look::palette::avatar(name);
                (solid(fill), solid(denial_look::on(fill)))
            }
        }
    }
}

/// `letter`'s 5×7 dots, `#` lit; None for one it has none for (then the letter is shown as text).
fn glyph(letter: &str) -> Option<[&'static str; 7]> {
    Some(match letter {
        "A" => [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        "B" => ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
        "C" => [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
        "D" => ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
        "E" => ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
        "F" => ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
        "G" => [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####"],
        "H" => ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        "I" => [".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
        "J" => ["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."],
        "K" => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
        "L" => ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
        "M" => ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
        "N" => ["#...#", "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#"],
        "O" => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        "P" => ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
        "Q" => [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
        "R" => ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        "S" => [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
        "T" => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
        "U" => ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        "V" => ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        "W" => ["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#."],
        "X" => ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
        "Y" => ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
        "Z" => ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
        "#" => [".#.#.", ".#.#.", "#####", ".#.#.", "#####", ".#.#.", ".#.#."],
        _ => return None,
    })
}

/// `letter` in dots `dot` across, lit in `ink`, the unlit ones faintly; None when it has no dots.
pub fn dot_letter(letter: &str, dot: f32, ink: Hsla) -> Option<Div> {
    let rows = glyph(letter)?;
    let step = dot * 1.4;
    let unlit = Hsla { a: ink.a * 0.1, ..ink };
    Some(div().flex_none().w(px(step * 5.)).h(px(step * 7.)).child(
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                for (r, row) in rows.iter().enumerate() {
                    for (c, lit) in row.chars().enumerate() {
                        let at = point(b.origin.x + px(c as f32 * step), b.origin.y + px(r as f32 * step));
                        let quad = fill(Bounds::new(at, size(px(dot), px(dot))), if lit == '#' { ink } else { unlit });
                        window.paint_quad(quad.corner_radii(px(dot / 2.)));
                    }
                }
            },
        )
        .size_full(),
    ))
}

pub fn selftest() {
    let style = |json: &str| Style::from_settings(&serde_json::from_str(json).unwrap());
    assert_eq!(style("{}"), Style { on: true, dots: true, avatars: Avatars::Mono });
    let off = style(r#"{"plugins": {"tetris_apps.style": false, "tetris_apps.avatars": "colour"}}"#);
    assert_eq!(off, Style { on: false, dots: false, avatars: Avatars::Accent });
    assert_eq!(style(r#"{"plugins": {"tetris_apps.avatars": "colour"}}"#).avatars, Avatars::Colour);
    for c in ('A'..='Z').map(String::from).chain(["#".into()]) {
        let rows = glyph(&c).unwrap();
        assert!(rows.iter().all(|r| r.len() == 5), "{c}");
    }
    assert!(glyph("Ä").is_none());
}
