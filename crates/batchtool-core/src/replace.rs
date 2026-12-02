//! Search and replace in a text value: plain text, whole words or a regular
//! expression, with or without regard to case.
//!
//! - **Plain** replaces every occurrence of the search text, left to right.
//! - **Whole words** does the same, but only where the occurrence is not part
//!   of a longer word: no letter, digit or underscore continues it before or
//!   after. Letters include umlauts and ß, so `Raum` is not found in `Räume`,
//!   and `-01` is found in `RLT-01` as a word of its own, not in `RLT-011`.
//! - **Regular expression** uses the search text as a pattern. In the
//!   replacement `\1` … `\99` stand for the groups of the match (as in
//!   batchTool 2); everything else, also `$`, is taken literally.
//!
//! Case is ignored unless asked for. Inserted text is never searched again.

use regex::{Regex, RegexBuilder};

use crate::tr;

/// How to search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub regex: bool,
}

/// One search text and its replacement, ready to apply.
#[derive(Clone, Debug)]
struct Rule {
    pattern: Regex,
    replacement: Replacement,
    whole_words: bool,
}

#[derive(Clone, Debug)]
enum Replacement {
    Literal(String),
    /// Literal pieces and group numbers, in order.
    Groups(Vec<Piece>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(String),
    Group(usize),
}

/// A list of search/replace pairs, applied one after the other (the output
/// of one pair is the input of the next).
#[derive(Clone, Debug, Default)]
pub struct Replacer {
    rules: Vec<Rule>,
    /// Empty search: the whole value becomes the replacement (attributes).
    overwrite: Option<String>,
}

impl Replacer {
    /// Pairs with an empty search text are left out. An invalid regular
    /// expression is an error, named with its text.
    pub fn new(pairs: &[(String, String)], mode: Mode) -> Result<Replacer, String> {
        let mut rules = Vec::new();
        for (search, replace) in pairs {
            if search.is_empty() {
                continue;
            }
            let source = if mode.regex {
                search.clone()
            } else {
                regex::escape(search)
            };
            let pattern = RegexBuilder::new(&source)
                .case_insensitive(!mode.case_sensitive)
                .build()
                .map_err(|e| {
                    tr!(
                        "Ungültiger regulärer Ausdruck \"{search}\": {e}",
                        "Invalid regular expression \"{search}\": {e}"
                    )
                })?;
            let replacement = if mode.regex {
                Replacement::Groups(pieces(replace, pattern.captures_len()))
            } else {
                Replacement::Literal(replace.clone())
            };
            rules.push(Rule {
                pattern,
                replacement,
                whole_words: mode.whole_words && !mode.regex,
            });
        }
        Ok(Replacer {
            rules,
            overwrite: None,
        })
    }

    /// A replacer that sets every value to `value` (empty search text in the
    /// attribute tab).
    pub fn overwrite(value: &str) -> Replacer {
        Replacer {
            rules: Vec::new(),
            overwrite: Some(value.to_owned()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.overwrite.is_none()
    }

    /// The value after all replacements; `None` when nothing changed.
    pub fn apply(&self, value: &str) -> Option<String> {
        if let Some(v) = &self.overwrite {
            return (v != value).then(|| v.clone());
        }
        let mut current = value.to_owned();
        for rule in &self.rules {
            if let Some(next) = rule.apply(&current) {
                current = next;
            }
        }
        (current != value).then_some(current)
    }
}

impl Rule {
    fn apply(&self, text: &str) -> Option<String> {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        let mut at = 0;
        let mut changed = false;
        while at <= text.len() {
            let Some(caps) = self.pattern.captures_at(text, at) else {
                break;
            };
            let m = caps.get(0).expect("group 0");
            if self.whole_words && !is_whole_word(text, m.start(), m.end()) {
                // Try again one character further on.
                at = next_char(text, m.start());
                continue;
            }
            out.push_str(&text[last..m.start()]);
            match &self.replacement {
                Replacement::Literal(r) => out.push_str(r),
                Replacement::Groups(pieces) => {
                    for p in pieces {
                        match p {
                            Piece::Text(t) => out.push_str(t),
                            Piece::Group(g) => {
                                out.push_str(caps.get(*g).map_or("", |c| c.as_str()))
                            }
                        }
                    }
                }
            }
            changed = true;
            last = m.end();
            at = if m.end() > m.start() {
                m.end()
            } else {
                // An empty match: copy one character and go on.
                let n = next_char(text, m.end());
                out.push_str(&text[m.end()..n.min(text.len())]);
                last = n.min(text.len());
                n
            };
        }
        if !changed {
            return None;
        }
        if last < text.len() {
            out.push_str(&text[last..]);
        }
        Some(out)
    }
}

fn next_char(text: &str, i: usize) -> usize {
    text[i..]
        .chars()
        .next()
        .map_or(text.len() + 1, |c| i + c.len_utf8())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The occurrence `start..end` is a word of its own: where it begins with a
/// word character, none stands directly before it, and where it ends with
/// one, none follows. (`-01` thus stands alone in `RLT-01`, not in `RLT-011`.)
fn is_whole_word(text: &str, start: usize, end: usize) -> bool {
    let first = text[start..end].chars().next();
    let last = text[start..end].chars().next_back();
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    let open = !first.is_some_and(is_word_char) || !before.is_some_and(is_word_char);
    let close = !last.is_some_and(is_word_char) || !after.is_some_and(is_word_char);
    open && close
}

/// The replacement of a regular expression: `\1` … `\99` are groups (only
/// groups the pattern has; `\0` and higher numbers stay as written).
fn pieces(replace: &str, groups: usize) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut chars = replace.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if c == '\\' {
            // Up to two digits.
            let mut digits = String::new();
            while digits.len() < 2 {
                match chars.peek() {
                    Some((_, d)) if d.is_ascii_digit() => {
                        digits.push(*d);
                        chars.next();
                    }
                    _ => break,
                }
            }
            // Take the longest number that names a group.
            let mut taken = None;
            for len in (1..=digits.len()).rev() {
                let n: usize = digits[..len].parse().unwrap_or(0);
                if n >= 1 && n < groups {
                    taken = Some((n, len));
                    break;
                }
            }
            match taken {
                Some((n, len)) => {
                    if !text.is_empty() {
                        out.push(Piece::Text(std::mem::take(&mut text)));
                    }
                    out.push(Piece::Group(n));
                    text.push_str(&digits[len..]);
                }
                None => {
                    text.push('\\');
                    text.push_str(&digits);
                }
            }
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        out.push(Piece::Text(text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(search: &str, replace: &str, mode: Mode) -> Replacer {
        Replacer::new(&[(search.into(), replace.into())], mode).unwrap()
    }

    #[test]
    fn plain_ignores_case_by_default_and_replaces_all() {
        let x = r("room", "Space", Mode::default());
        assert_eq!(
            x.apply("Room 1, ROOM 2, room"),
            Some("Space 1, Space 2, Space".into())
        );
        assert_eq!(x.apply("Hall"), None);
        let x = r(
            "room",
            "Space",
            Mode {
                case_sensitive: true,
                ..Mode::default()
            },
        );
        assert_eq!(x.apply("Room room"), Some("Room Space".into()));
    }

    #[test]
    fn replacement_is_not_searched_again() {
        let x = r("a", "aa", Mode::default());
        assert_eq!(x.apply("aba"), Some("aabaa".into()));
    }

    #[test]
    fn whole_words_know_umlauts_and_signs() {
        let m = Mode {
            whole_words: true,
            ..Mode::default()
        };
        assert_eq!(
            r("Raum", "X", m).apply("Raum Räume Raum1 Raum."),
            Some("X Räume Raum1 X.".into())
        );
        assert_eq!(r("ume", "X", m).apply("Räume"), None);
        assert_eq!(
            r("-01", "-02", m).apply("RLT-01 RLT-011"),
            Some("RLT-02 RLT-011".into())
        );
        // A rejected occurrence does not hide the next one.
        assert_eq!(r("ab", "X", m).apply("aab ab"), Some("aab X".into()));
    }

    #[test]
    fn regex_with_back_references_like_batchtool_2() {
        let m = Mode {
            regex: true,
            ..Mode::default()
        };
        assert_eq!(
            r(r"(\w+)-(\d+)", r"\2_\1", m).apply("RLT-01 und WRG-2"),
            Some("01_RLT und 2_WRG".into())
        );
        // `$` is literal, `\0` and unknown groups stay as written.
        assert_eq!(r("(a)", r"$1\0\3\1", m).apply("a"), Some(r"$1\0\3a".into()));
        // `\12` with one group: group 1, then "2".
        assert_eq!(r("(a)", r"\12", m).apply("a"), Some("a2".into()));
        assert!(Replacer::new(&[("(".into(), "x".into())], m).is_err());
    }

    #[test]
    fn pairs_are_chained_and_empty_searches_left_out() {
        let x = Replacer::new(
            &[
                ("A".into(), "B".into()),
                ("".into(), "Z".into()),
                ("B".into(), "C".into()),
            ],
            Mode {
                case_sensitive: true,
                ..Mode::default()
            },
        )
        .unwrap();
        assert_eq!(x.apply("A"), Some("C".into()));
        assert!(Replacer::new(&[], Mode::default()).unwrap().is_empty());
    }

    #[test]
    fn overwrite_sets_the_whole_value() {
        let x = Replacer::overwrite("new");
        assert_eq!(x.apply("old"), Some("new".into()));
        assert_eq!(x.apply("new"), None);
        assert_eq!(Replacer::overwrite("").apply("old"), Some("".into()));
    }

    #[test]
    fn empty_regex_matches_do_not_loop() {
        let m = Mode {
            regex: true,
            ..Mode::default()
        };
        assert_eq!(r("x*", "-", m).apply("ab"), Some("-a-b-".into()));
    }
}
