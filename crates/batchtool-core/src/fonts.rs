//! Text widths as CAD programs compute them for TrueType fonts.
//!
//! An aligned text (centred, right-aligned) has two points: the alignment
//! point it hangs from, and the insertion point at the left end of the
//! baseline, which the program derives from it and stores in the drawing.
//! Other programs draw the text from the stored insertion point. Whoever
//! changes the value therefore has to compute it again, or the new text
//! starts where the old one started.
//!
//! In TrueType fonts the capital "H" has the text height: width = height ×
//! width factor × sum of advances ÷ height of "H" (in font units). Measured
//! on 405 centred and right-aligned attributes saved by a CAD program:
//! deviation below 0.01 %.
//!
//! Taken over from openCirt (same author).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Outline of a glyph, in parts of the text height, from its origin.
#[derive(Clone, Copy, Debug)]
pub struct Outline {
    pub x_min: f64,
    pub x_max: f64,
}

/// Metrics of a font, in parts of the text height.
#[derive(Clone)]
pub struct Font {
    /// Advance per character ÷ height of "H".
    advance: HashMap<char, f64>,
    /// Outline per character; characters without one (space) are missing.
    outline: HashMap<char, Outline>,
    fallback: f64,
}

impl Font {
    fn from_bytes(bytes: &[u8]) -> Option<Font> {
        let face = ttf_parser::Face::parse(bytes, 0).ok()?;
        let h = face
            .glyph_index('H')
            .and_then(|g| face.glyph_bounding_box(g))?;
        let h_height = f64::from(h.y_max);
        if h_height <= 0.0 {
            return None;
        }
        let mut advance = HashMap::new();
        let mut outline = HashMap::new();
        if let Some(table) = face.tables().cmap {
            for sub in table.subtables.into_iter().filter(|s| s.is_unicode()) {
                sub.codepoints(|cp| {
                    let (Some(ch), Some(g)) = (char::from_u32(cp), sub.glyph_index(cp)) else {
                        return;
                    };
                    if let Some(a) = face.glyph_hor_advance(g) {
                        advance.entry(ch).or_insert(f64::from(a) / h_height);
                    }
                    if let Some(b) = face.glyph_bounding_box(g) {
                        outline.entry(ch).or_insert(Outline {
                            x_min: f64::from(b.x_min) / h_height,
                            x_max: f64::from(b.x_max) / h_height,
                        });
                    }
                });
            }
        }
        let fallback = face
            .glyph_hor_advance(ttf_parser::GlyphId(0))
            .map_or(0.0, |a| f64::from(a) / h_height);
        Some(Font {
            advance,
            outline,
            fallback,
        })
    }

    /// Left edge of the text box at text height 1: the ink edge of the first
    /// character when it lies left of the origin (3 font units for "A" in
    /// Arial), otherwise 0. CAD programs centre over this box up to the end of
    /// the last advance; right alignment only counts the advance.
    pub fn left(&self, text: &str) -> f64 {
        visible_text(text)
            .chars()
            .next()
            .and_then(|c| self.outline.get(&c))
            .map_or(0.0, |u| u.x_min.min(0.0))
    }

    /// Width of `text` at text height 1 and width factor 1.
    pub fn width(&self, text: &str) -> f64 {
        visible_text(text)
            .chars()
            .map(|ch| self.advance.get(&ch).copied().unwrap_or(self.fallback))
            .sum()
    }
}

/// The text a program measures: `%%` control codes resolved (`%%c` Ø, `%%d`
/// °, `%%p` ±, `%%%` %), underline and overline removed.
fn visible_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("%%") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let mut chars = after.chars();
        match chars.next().map(|c| c.to_ascii_lowercase()) {
            Some('c') => out.push('Ø'),
            Some('d') => out.push('°'),
            Some('p') => out.push('±'),
            Some('%') => out.push('%'),
            Some('u' | 'o') => {}
            Some(_) | None => {
                out.push_str("%%");
                rest = after;
                continue;
            }
        }
        rest = chars.as_str();
    }
    out.push_str(rest);
    out
}

/// Folders searched for font files.
fn font_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(own) = std::env::var_os("BATCHTOOL_FONTS") {
        folders.extend(std::env::split_paths(&own));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        folders.push(home.join(".fonts"));
        folders.push(home.join(".local/share/fonts"));
    }
    folders.push(PathBuf::from("/usr/share/fonts"));
    folders.push(PathBuf::from("/usr/local/share/fonts"));
    folders.push(PathBuf::from("/Library/Fonts"));
    folders.push(PathBuf::from("/System/Library/Fonts"));
    if let Some(windir) = std::env::var_os("WINDIR") {
        folders.push(PathBuf::from(windir).join("Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        folders.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
    }
    folders
}

/// All font files of the font folders by file name in lower case.
fn directory() -> &'static HashMap<String, PathBuf> {
    static DIRECTORY: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    DIRECTORY.get_or_init(|| {
        let mut all = HashMap::new();
        for root in font_folders() {
            let mut open = vec![root];
            while let Some(o) = open.pop() {
                for e in std::fs::read_dir(&o).into_iter().flatten().flatten() {
                    let path = e.path();
                    if path.is_dir() {
                        open.push(path);
                    } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        all.entry(name.to_lowercase()).or_insert(path);
                    }
                }
            }
        }
        all
    })
}

/// Like [`load`], with the face from the TrueType flags of the text style
/// (bold 0x2000000, italic 0x1000000): CAD programs then take the file of
/// that face ("arial.ttf" bold → "arialbd.ttf"). Without it, the named file.
pub fn load_with_style(file: &str, flags: i32) -> Option<Arc<Font>> {
    let bold = flags & 0x0200_0000 != 0;
    let italic = flags & 0x0100_0000 != 0;
    if bold || italic {
        let p = Path::new(file.trim());
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("ttf")
            .to_lowercase();
        let suffixes: &[&str] = match (bold, italic) {
            (true, true) => &["bi", "z", "-bolditalic", "_bold_italic"],
            (true, false) => &["bd", "b", "-bold", "_bold"],
            _ => &["i", "-italic", "_italic"],
        };
        for s in suffixes {
            if let Some(f) = load(&format!("{stem}{s}.{ext}")) {
                return Some(f);
            }
        }
    }
    load(file)
}

/// The font of a font file (`arial.ttf`, also with a path); `None` for SHX
/// fonts and files that are not installed here.
pub fn load(file: &str) -> Option<Arc<Font>> {
    static LOADED: OnceLock<Mutex<HashMap<String, Option<Arc<Font>>>>> = OnceLock::new();
    let name = Path::new(file.trim())
        .file_name()?
        .to_str()?
        .to_lowercase();
    let name = if Path::new(&name).extension().is_none() {
        format!("{name}.ttf")
    } else {
        name
    };
    let mut loaded = LOADED
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    loaded
        .entry(name.clone())
        .or_insert_with(|| {
            let truetype = name.ends_with(".ttf") || name.ends_with(".otf");
            let path = directory().get(&name).filter(|_| truetype)?;
            Font::from_bytes(&std::fs::read(path).ok()?).map(Arc::new)
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_codes_resolved() {
        assert_eq!(
            visible_text("%%c20 %%d %%p1 100%%% %%uA%%u"),
            "Ø20 ° ±1 100% A"
        );
        assert_eq!(visible_text("50%"), "50%");
    }

    /// With Arial (if installed): values as a CAD program stored them.
    #[test]
    fn arial_measures_like_cad() {
        let Some(arial) = load("arial.ttf") else {
            eprintln!("arial.ttf not installed - skipped");
            return;
        };
        assert!((arial.width("H") - 1479.0 / 1466.0).abs() < 1e-9);
        assert!((arial.width(" ") - 569.0 / 1466.0).abs() < 1e-9);
    }
}
