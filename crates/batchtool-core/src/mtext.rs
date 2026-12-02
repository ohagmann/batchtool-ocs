//! Replace in the visible text of an MTEXT value without touching its format
//! codes.
//!
//! An MTEXT value mixes text with codes: `\P` (new paragraph), `{` … `}`
//! (groups), `\fArial|b1;` (font), `\H2.5;` (height), `\S1^2;` (stacking) and
//! more. batchTool 2 replaced in the raw value, so a search for `p` also hit
//! the `P` of `\P`. Here the value is cut into text runs between the codes;
//! only the runs are searched, the codes stay as they are. A text that runs
//! across a code (`Ro{\b1;om}`) is therefore not found as `Room`.
//!
//! In a run `\\`, `\{`, `\}` stand for `\`, `{`, `}` and `\U+00E4` for `ä`;
//! they are searched as the character they stand for. A run that changes is
//! written back with `\`, `{`, `}` escaped; unchanged runs stay byte for byte.

/// A piece of an MTEXT value.
#[derive(Debug, PartialEq)]
enum Piece<'a> {
    /// A code, written back unchanged.
    Code(&'a str),
    /// A text run: as written and as read.
    Text(&'a str, String),
}

/// Codes followed by a value up to `;`.
const WITH_VALUE: &[char] = &['A', 'C', 'c', 'F', 'f', 'H', 'Q', 'T', 'W', 'p', 'S'];
/// Codes without a value.
const WITHOUT_VALUE: &[char] = &['P', 'L', 'l', 'O', 'o', 'K', 'k', 'N', 'X', '~'];

fn pieces(value: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let bytes = value.as_bytes();
    let mut i = 0;
    let mut run_start = 0;
    let mut run = String::new();
    while i < bytes.len() {
        let c = value[i..].chars().next().expect("char");
        match c {
            '{' | '}' => {
                flush(&mut out, &mut run, value, run_start, i);
                out.push(Piece::Code(&value[i..i + 1]));
                i += 1;
                run_start = i;
            }
            '\\' => {
                let next = value[i + 1..].chars().next();
                match next {
                    Some(e @ ('\\' | '{' | '}')) => {
                        run.push(e);
                        i += 2;
                    }
                    Some('U') if value[i + 2..].starts_with('+') => {
                        let hex: String = value[i + 3..].chars().take(4).collect();
                        match (hex.len() == 4)
                            .then(|| u32::from_str_radix(&hex, 16).ok())
                            .flatten()
                            .and_then(char::from_u32)
                        {
                            Some(ch) => {
                                run.push(ch);
                                i += 7;
                            }
                            None => {
                                flush(&mut out, &mut run, value, run_start, i);
                                out.push(Piece::Code(&value[i..i + 2]));
                                i += 2;
                                run_start = i;
                            }
                        }
                    }
                    Some(k) if WITH_VALUE.contains(&k) => {
                        flush(&mut out, &mut run, value, run_start, i);
                        let end = value[i..].find(';').map_or(value.len(), |e| i + e + 1);
                        out.push(Piece::Code(&value[i..end]));
                        i = end;
                        run_start = i;
                    }
                    Some(k) if WITHOUT_VALUE.contains(&k) => {
                        flush(&mut out, &mut run, value, run_start, i);
                        let end = i + 1 + k.len_utf8();
                        out.push(Piece::Code(&value[i..end]));
                        i = end;
                        run_start = i;
                    }
                    Some(k) => {
                        // An unknown code: the backslash and its letter.
                        flush(&mut out, &mut run, value, run_start, i);
                        let end = i + 1 + k.len_utf8();
                        out.push(Piece::Code(&value[i..end]));
                        i = end;
                        run_start = i;
                    }
                    None => {
                        // A backslash at the very end.
                        flush(&mut out, &mut run, value, run_start, i);
                        out.push(Piece::Code(&value[i..]));
                        i = value.len();
                        run_start = i;
                    }
                }
            }
            _ => {
                run.push(c);
                i += c.len_utf8();
            }
        }
    }
    flush(&mut out, &mut run, value, run_start, bytes.len());
    out
}

/// End the text run `start..end` (both char boundaries), if there is one.
fn flush<'a>(out: &mut Vec<Piece<'a>>, run: &mut String, value: &'a str, start: usize, end: usize) {
    if end > start {
        out.push(Piece::Text(&value[start..end], std::mem::take(run)));
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The value with `replace` applied to every text run; `None` when nothing
/// changed. `replace` returns `None` for an unchanged run.
pub fn replace_runs(
    value: &str,
    mut replace: impl FnMut(&str) -> Option<String>,
) -> Option<String> {
    let mut changed = false;
    let mut out = String::with_capacity(value.len());
    for p in pieces(value) {
        match p {
            Piece::Code(c) => out.push_str(c),
            Piece::Text(raw, text) => match replace(&text) {
                Some(new) if new != text => {
                    changed = true;
                    out.push_str(&escape(&new));
                }
                _ => out.push_str(raw),
            },
        }
    }
    changed.then_some(out)
}

/// The visible text of an MTEXT value (runs joined, `\P` as a line break),
/// for messages and tests.
pub fn plain(value: &str) -> String {
    let mut out = String::new();
    for p in pieces(value) {
        match p {
            Piece::Code("\\P") => out.push('\n'),
            Piece::Code(_) => {}
            Piece::Text(_, t) => out.push_str(&t),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upper_p(t: &str) -> Option<String> {
        t.contains('p').then(|| t.replace('p', "P"))
    }

    #[test]
    fn codes_stay_and_text_is_replaced() {
        let v = r"Plan {\fArial|b1;Room} overview\Pplace";
        assert_eq!(plain(v), "Plan Room overview\nplace");
        assert_eq!(
            replace_runs(v, |t| t
                .contains("Room")
                .then(|| t.replace("Room", "Space"))),
            Some(r"Plan {\fArial|b1;Space} overview\Pplace".into())
        );
        // The P of \P is a code, not text.
        assert_eq!(
            replace_runs(v, upper_p),
            Some(r"Plan {\fArial|b1;Room} overview\PPlace".into())
        );
    }

    #[test]
    fn escapes_are_read_and_written() {
        let v = r"a\\b \{x\} \U+00E4";
        assert_eq!(plain(v), r"a\b {x} ä");
        assert_eq!(
            replace_runs(v, |t| Some(t.replace('ä', "{ö}"))),
            Some(r"a\\b \{x\} \{ö\}".into())
        );
        assert_eq!(replace_runs(v, |_| None), None);
    }

    #[test]
    fn stacking_and_unknown_codes() {
        let v = r"1\S1^2; Zoll \Q15;schräg \zabc";
        assert_eq!(plain(v), "1 Zoll schräg abc");
        assert_eq!(
            replace_runs(v, |t| t.contains("Zoll").then(|| t.replace("Zoll", "inch"))),
            Some(r"1\S1^2; inch \Q15;schräg \zabc".into())
        );
    }
}
