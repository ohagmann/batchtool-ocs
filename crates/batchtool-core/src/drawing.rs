//! Read, change and write one drawing file – without the editor.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use document::entities::{AttributeEntity, HorizontalAlignment, Text, TextHorizontalAlignment};
use document::types::Vector3;
use document::{Document, DwgReader, DwgWriter, Handle};

use crate::fonts::{self, Font};

pub struct Drawing {
    pub doc: Document,
    pub path: PathBuf,
    fonts: HashMap<String, Option<Arc<Font>>>,
}

impl Drawing {
    pub fn read(path: &Path) -> Result<Drawing, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let doc = DwgReader::from_stream(std::io::Cursor::new(bytes))
            .read()
            .map_err(|e| e.to_string())?;
        Ok(Drawing {
            doc,
            path: path.to_path_buf(),
            fonts: HashMap::new(),
        })
    }

    /// A drawing that is not read from a file (tests, samples).
    pub fn from_document(doc: Document) -> Drawing {
        Drawing {
            doc,
            path: PathBuf::new(),
            fonts: HashMap::new(),
        }
    }

    /// Write; first into a file next to it, then rename, so a half-written
    /// drawing is never left behind.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let bytes = DwgWriter::write_to_vec(&self.doc).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("dwg.batchtool-tmp");
        std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
    }

    /// Entities of all layouts (model space and paper space).
    pub fn layout_entities(&self) -> Vec<Handle> {
        self.doc
            .block_records
            .iter()
            .filter(|r| r.is_layout())
            .flat_map(|r| r.entity_handles.iter().copied())
            .collect()
    }

    /// Entities of the block definitions, without layouts, external
    /// references and blocks that depend on them.
    pub fn block_entities(&self) -> Vec<Handle> {
        self.doc
            .block_records
            .iter()
            .filter(|r| {
                !r.is_layout()
                    && !r.flags.is_xref
                    && !r.flags.is_xref_overlay
                    && !r.flags.is_external
                    && !r.name.contains('|')
            })
            .flat_map(|r| r.entity_handles.iter().copied())
            .collect()
    }

    /// The font of a text style; empty name = "Standard".
    pub fn font_of(&mut self, style: &str) -> Option<Arc<Font>> {
        let style = if style.is_empty() { "Standard" } else { style };
        if let Some(f) = self.fonts.get(style) {
            return f.clone();
        }
        let f = self
            .doc
            .text_styles
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(style))
            .and_then(|s| {
                fonts::load_with_style(&s.font_file, s.true_type_font_flags).or_else(|| {
                    (!s.true_type_font.is_empty())
                        .then(|| fonts::load_with_style(&s.true_type_font, s.true_type_font_flags))
                        .flatten()
                })
            });
        self.fonts.insert(style.to_owned(), f.clone());
        f
    }
}

/// How far the alignment point lies from the insertion point along the
/// baseline, as a share of the text width: 0.5 centred, 1 right-aligned;
/// `None` for left, aligned and fit (there the insertion point does not
/// depend on the width).
fn share(horizontal: u8) -> Option<f64> {
    match horizontal {
        1 | 4 => Some(0.5),
        2 => Some(1.0),
        _ => None,
    }
}

/// Insertion point from alignment point, rotation and text box (left edge
/// `left` ≤ 0, right edge `width`, both in drawing units): along the baseline
/// new, across it (depends only on font and height) as stored.
fn insertion_point(
    p: Vector3,
    q: Vector3,
    rotation: f64,
    share: f64,
    left: f64,
    width: f64,
) -> Vector3 {
    let (sin, cos) = rotation.sin_cos();
    let across = -(p.x - q.x) * sin + (p.y - q.y) * cos;
    let along = -(share * width + (1.0 - share) * left);
    Vector3::new(
        q.x + along * cos - across * sin,
        q.y + along * sin + across * cos,
        p.z,
    )
}

/// Compute the insertion point of an attribute again after its value
/// changed. `false` when it was needed but could not be computed (no
/// TrueType font).
pub fn place_attribute(a: &mut AttributeEntity, font: Option<&Font>) -> bool {
    let h = match a.horizontal_alignment {
        HorizontalAlignment::Center => 1,
        HorizontalAlignment::Right => 2,
        HorizontalAlignment::Middle => 4,
        _ => 0,
    };
    let Some(share) = share(h) else { return true };
    if a.is_multiline || a.embedded_mtext.is_some() {
        return true;
    }
    let Some(font) = font else { return false };
    let scale = a.height * a.width_factor.abs().max(1e-9);
    let (left, width) = (scale * font.left(&a.value), scale * font.width(&a.value));
    a.insertion_point = insertion_point(
        a.insertion_point,
        a.alignment_point,
        a.rotation,
        share,
        left,
        width,
    );
    true
}

/// Compute the insertion point of a TEXT again, like [`place_attribute`].
pub fn place_text(t: &mut Text, font: Option<&Font>) -> bool {
    let h = match t.horizontal_alignment {
        TextHorizontalAlignment::Center => 1,
        TextHorizontalAlignment::Right => 2,
        TextHorizontalAlignment::Middle => 4,
        _ => 0,
    };
    let (Some(share), Some(q)) = (share(h), t.alignment_point) else {
        return true;
    };
    let Some(font) = font else { return false };
    let scale = t.height * t.width_factor.abs().max(1e-9);
    let (left, width) = (scale * font.left(&t.value), scale * font.width(&t.value));
    t.insertion_point = insertion_point(t.insertion_point, q, t.rotation, share, left, width);
    true
}
