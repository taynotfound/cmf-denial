//! The Markdown that notes are written in: what the format bar's buttons do to the text, continuing a list on
//! Enter, and reading a note into blocks of styled text for the reading view. Only what a note needs: headings,
//! bold, italic, strikethrough, code, bullet and check lists, quotes and rules.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Heading,
    Bold,
    Italic,
    Strike,
    List,
    Check,
}

/// Put `text` in place of `range`, then select `select` (counted from the start of `range`, in the new text).
#[derive(Debug, PartialEq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub select: Range<usize>,
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |i| at + i)
}

/// A line's list or heading mark: "- ", "- [ ] ", "- [x] ", "# ", "## ", "### ".
fn prefix(line: &str) -> &str {
    for p in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "### ", "## ", "# "] {
        if line.starts_with(p) {
            return &line[..p.len()];
        }
    }
    ""
}

/// What the button does to a line's mark.
fn next_prefix(old: &str, mark: Mark) -> &'static str {
    match mark {
        Mark::Heading => match old {
            "# " => "## ",
            "## " => "",
            _ => "# ",
        },
        Mark::List => {
            if old == "- " || old == "* " {
                ""
            } else {
                "- "
            }
        }
        _ => {
            if old.starts_with("- [") {
                ""
            } else {
                "- [ ] "
            }
        }
    }
}

/// What a button does with the text and its selection `sel` (byte offsets).
pub fn apply(text: &str, sel: Range<usize>, mark: Mark) -> Edit {
    match mark {
        Mark::Bold => inline(text, sel, "**"),
        Mark::Italic => inline(text, sel, "_"),
        Mark::Strike => inline(text, sel, "~~"),
        _ => lines(text, sel, mark),
    }
}

/// Wraps the selection (or the word at the cursor) in `m`, or takes `m` away if it is already wrapped.
fn inline(text: &str, sel: Range<usize>, m: &str) -> Edit {
    let n = m.len();
    let wrapped = |r: &Range<usize>| r.start >= n && text[..r.start].ends_with(m) && text[r.end..].starts_with(m);
    if sel.is_empty() {
        let word = |c: char| c.is_alphanumeric() || c == '\'';
        let start = text[..sel.start].rfind(|c: char| !word(c)).map_or(0, |i| i + text[i..].chars().next().unwrap().len_utf8());
        let end = text[sel.start..].find(|c: char| !word(c)).map_or(text.len(), |i| sel.start + i);
        let w = start..end;
        if w.is_empty() {
            // No word: the marks, with the cursor between them.
            return Edit { range: sel.clone(), text: format!("{m}{m}"), select: n..n };
        }
        let cursor = sel.start - start;
        if wrapped(&w) {
            return Edit { range: start - n..end + n, text: text[w].to_string(), select: cursor..cursor };
        }
        return Edit { range: w.clone(), text: format!("{m}{}{m}", &text[w]), select: cursor + n..cursor + n };
    }
    let inner = &text[sel.clone()];
    if wrapped(&sel) {
        return Edit { range: sel.start - n..sel.end + n, text: inner.to_string(), select: 0..inner.len() };
    }
    Edit { range: sel, text: format!("{m}{inner}{m}"), select: n..n + inner.len() }
}

/// Changes the mark of every line the selection touches, as the first line's mark says.
fn lines(text: &str, sel: Range<usize>, mark: Mark) -> Edit {
    let (start, end) = (line_start(text, sel.start), line_end(text, sel.end));
    let block = &text[start..end];
    let new_prefix = next_prefix(prefix(block), mark);
    let mut out = String::new();
    let mut cursor = sel.start - start;
    let mut at = 0;
    for (i, line) in block.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let old = prefix(line);
        // The new mark takes the place of any old one (a heading of a list item, a list of a heading).
        let p = new_prefix;
        if sel.is_empty() && at <= cursor && cursor <= at + line.len() {
            cursor = (out.len() + cursor.saturating_sub(at).saturating_sub(old.len()) + p.len()).max(out.len() + p.len());
        }
        out.push_str(p);
        out.push_str(&line[old.len()..]);
        at += line.len() + 1;
    }
    let select = if sel.is_empty() { cursor..cursor } else { 0..out.len() };
    Edit { range: start..end, text: out, select }
}

/// After Enter at `cursor` (just past the new line break): the next item's mark, or, on an empty item, the end of
/// the list (its mark taken away).
pub fn continue_list(text: &str, cursor: usize) -> Option<Edit> {
    if cursor == 0 || !text[..cursor].ends_with('\n') {
        return None;
    }
    let prev_start = line_start(text, cursor - 1);
    let prev = &text[prev_start..cursor - 1];
    let p = prefix(prev);
    if p.is_empty() || p.starts_with('#') {
        return None;
    }
    if prev.len() == p.len() {
        // Enter on an empty item: the list ends there.
        return Some(Edit { range: prev_start..cursor, text: String::new(), select: 0..0 });
    }
    let next = if p.starts_with("- [") { "- [ ] " } else { p };
    Some(Edit { range: cursor..cursor, text: next.to_string(), select: next.len()..next.len() })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

/// Text without its marks, and the style of each part of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Styled {
    pub text: String,
    pub runs: Vec<(Range<usize>, Style)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Styled),
    Para(Styled),
    Bullet(Styled),
    /// Done or not, the item, and the byte where its `[ ]` starts in the note (for ticking it).
    Check(bool, Styled, usize),
    Quote(Styled),
    Rule,
    Gap,
}

/// The marks in a line made into styles: `**`, `__`, `_`, `*`, `~~` and `` ` ``. A mark with no partner later in
/// the line is only text.
pub fn styled(line: &str) -> Styled {
    let mut out = Styled::default();
    let mut style = Style::default();
    let mut run_start = 0;
    let mut i = 0;
    let push = |out: &mut Styled, from: usize, style: Style| {
        if out.text.len() > from {
            out.runs.push((from..out.text.len(), style));
        }
    };
    while i < line.len() {
        let rest = &line[i..];
        let mark = ["`", "**", "__", "~~", "*", "_"].into_iter().find(|m| rest.starts_with(m));
        if let Some(m) = mark.filter(|_| !style.code || rest.starts_with('`')) {
            let on = match m {
                "`" => style.code,
                "**" | "__" => style.bold,
                "~~" => style.strike,
                _ => style.italic,
            };
            // Opens only with a partner later on, and not inside a word for _ (snake_case stays).
            let partner = line[i + m.len()..].contains(m);
            let mid_word = m == "_" && !on && i > 0 && line[..i].ends_with(|c: char| c.is_alphanumeric());
            if on || (partner && !mid_word) {
                push(&mut out, run_start, style);
                match m {
                    "`" => style.code = !on,
                    "**" | "__" => style.bold = !on,
                    "~~" => style.strike = !on,
                    _ => style.italic = !on,
                }
                run_start = out.text.len();
                i += m.len();
                continue;
            }
        }
        let c = rest.chars().next().unwrap();
        out.text.push(c);
        i += c.len_utf8();
    }
    push(&mut out, run_start, style);
    out
}

/// The note as blocks; blank lines between paragraphs become one gap.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = vec![];
    let mut at = 0;
    for line in text.split('\n') {
        let start = at;
        at += line.len() + 1;
        let t = line.trim_end();
        let b = if t.trim().is_empty() {
            if matches!(out.last(), None | Some(Block::Gap)) {
                continue;
            }
            Block::Gap
        } else if let Some(h) = ["### ", "## ", "# "].iter().position(|p| t.starts_with(p)) {
            Block::Heading(3 - h as u8, styled(&t[4 - h..]))
        } else if t.starts_with("- [ ] ") || t.starts_with("- [x] ") || t.starts_with("- [X] ") {
            Block::Check(!t.starts_with("- [ ]"), styled(&t[6..]), start + 2)
        } else if t.starts_with("- ") || t.starts_with("* ") {
            Block::Bullet(styled(&t[2..]))
        } else if let Some(q) = t.strip_prefix("> ") {
            Block::Quote(styled(q))
        } else if t == "---" || t == "***" {
            Block::Rule
        } else {
            Block::Para(styled(t))
        };
        out.push(b);
    }
    while out.last() == Some(&Block::Gap) {
        out.pop();
    }
    out
}

/// Ticks or unticks the check item whose `[` is at `at`.
pub fn toggle_check(text: &str, at: usize) -> Option<String> {
    let mark = text.get(at..at + 3)?;
    let new = match mark {
        "[ ]" => "[x]",
        "[x]" | "[X]" => "[ ]",
        _ => return None,
    };
    Some(format!("{}{new}{}", &text[..at], &text[at + 3..]))
}

pub fn utf16_to_byte(text: &str, utf16: usize) -> usize {
    let mut n = 0;
    for (i, c) in text.char_indices() {
        if n >= utf16 {
            return i;
        }
        n += c.len_utf16();
    }
    text.len()
}

pub fn byte_to_utf16(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].encode_utf16().count()
}

pub fn selftest() {
    let done = |text: &str, sel: Range<usize>, mark| {
        let e = apply(text, sel, mark);
        let new = format!("{}{}{}", &text[..e.range.start], e.text, &text[e.range.end..]);
        (new, e.range.start + e.select.start..e.range.start + e.select.end)
    };
    // Inline: a selection, the word at the cursor, nothing, and back off again.
    assert_eq!(done("buy milk", 4..8, Mark::Bold), ("buy **milk**".into(), 6..10));
    assert_eq!(done("buy **milk**", 6..10, Mark::Bold), ("buy milk".into(), 4..8));
    assert_eq!(done("buy milk", 5..5, Mark::Italic), ("buy _milk_".into(), 6..6));
    assert_eq!(done("buy _milk_", 6..6, Mark::Italic), ("buy milk".into(), 5..5));
    assert_eq!(done("buy ", 4..4, Mark::Strike), ("buy ~~~~".into(), 6..6));
    // Lines: heading cycles, list and check toggle, the cursor stays on its letter.
    assert_eq!(done("Title\nx", 2..2, Mark::Heading), ("# Title\nx".into(), 4..4));
    assert_eq!(done("# Title", 4..4, Mark::Heading), ("## Title".into(), 5..5));
    assert_eq!(done("## Title", 5..5, Mark::Heading), ("Title".into(), 2..2));
    assert_eq!(done("a\nb", 0..3, Mark::List), ("- a\n- b".into(), 0..7));
    assert_eq!(done("- a", 3..3, Mark::List), ("a".into(), 1..1));
    assert_eq!(done("- a", 3..3, Mark::Check), ("- [ ] a".into(), 7..7));
    assert_eq!(done("- [x] a", 7..7, Mark::Check), ("a".into(), 1..1));
    assert_eq!(done("", 0..0, Mark::List), ("- ".into(), 2..2));
    // Enter in a list.
    let next = |text: &str| {
        let e = continue_list(text, text.len())?;
        Some(format!("{}{}{}", &text[..e.range.start], e.text, &text[e.range.end..]))
    };
    assert_eq!(next("- milk\n").as_deref(), Some("- milk\n- "));
    assert_eq!(next("- [x] milk\n").as_deref(), Some("- [x] milk\n- [ ] "));
    assert_eq!(next("- milk\n- \n").as_deref(), Some("- milk\n"));
    assert_eq!(next("milk\n"), None);
    assert_eq!(next("# Title\n"), None);
    // Reading.
    let s = styled("a **b** _c_ ~~d~~ `e*` snake_case 2*3");
    assert_eq!(s.text, "a b c d e* snake_case 2*3");
    assert!(s.runs.contains(&(2..3, Style { bold: true, ..Style::default() })));
    assert!(s.runs.contains(&(4..5, Style { italic: true, ..Style::default() })));
    assert!(s.runs.contains(&(6..7, Style { strike: true, ..Style::default() })));
    assert!(s.runs.contains(&(8..10, Style { code: true, ..Style::default() })));
    let note = "# Shop\n\n\n- [ ] milk\n- eggs\n> quote\n---\ntext\n\n";
    let b = blocks(note);
    assert_eq!(b.len(), 7);
    assert!(matches!(&b[0], Block::Heading(1, s) if s.text == "Shop"));
    assert_eq!(b[1], Block::Gap);
    assert!(matches!(&b[2], Block::Check(false, s, 11) if s.text == "milk"));
    assert_eq!(toggle_check(note, 11).unwrap(), note.replacen("[ ]", "[x]", 1));
    assert!(toggle_check(note, 0).is_none());
    assert_eq!(utf16_to_byte("ä😀b", 3), "ä😀".len());
    assert_eq!(byte_to_utf16("ä😀b", "ä😀".len()), 3);
}
