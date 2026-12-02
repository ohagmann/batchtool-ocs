//! The text tab: search and replace in texts.

use serde::{Deserialize, Serialize};

use document::EntityType;

use crate::drawing::{place_text, Drawing};
use crate::replace::{Mode, Replacer};
use crate::scope::{locked_layers, on_locked_layer, Scope};
use crate::{mtext, tr};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextOptions {
    pub enabled: bool,
    pub search: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub regex: bool,
    /// TEXT.
    pub single_line: bool,
    /// MTEXT.
    pub multi_line: bool,
    /// The text of dimensions where it is written over the measurement.
    pub dimensions: bool,
    /// The text of multileaders (a classic leader's text is an MTEXT).
    pub leaders: bool,
    /// More pairs (search, replace), applied after the single pair, in order.
    pub table: Vec<(String, String)>,
    pub scope: Scope,
}

impl Default for TextOptions {
    fn default() -> Self {
        TextOptions {
            enabled: false,
            search: String::new(),
            replace: String::new(),
            case_sensitive: false,
            whole_words: false,
            regex: false,
            single_line: true,
            multi_line: true,
            dimensions: false,
            leaders: false,
            table: Vec::new(),
            scope: Scope::default(),
        }
    }
}

impl TextOptions {
    pub fn mode(&self) -> Mode {
        Mode {
            case_sensitive: self.case_sensitive,
            whole_words: self.whole_words,
            regex: self.regex,
        }
    }

    /// The single pair, then the table.
    pub fn pairs(&self) -> Vec<(String, String)> {
        let mut pairs = vec![(self.search.clone(), self.replace.clone())];
        pairs.extend(self.table.iter().cloned());
        pairs.retain(|(s, _)| !s.is_empty());
        pairs
    }

    pub fn replacer(&self) -> Result<Replacer, String> {
        Replacer::new(&self.pairs(), self.mode())
    }

    /// What keeps the tab from running, if anything.
    pub fn problem(&self) -> Option<String> {
        if self.pairs().is_empty() {
            return Some(tr!(
                "Text: kein Suchtext und keine Zeile in der Tabelle.",
                "Text: no search text and no row in the table."
            ));
        }
        if !(self.single_line || self.multi_line || self.dimensions || self.leaders) {
            return Some(tr!(
                "Text: keine Textart gewählt.",
                "Text: no kind of text chosen."
            ));
        }
        if self.scope.is_empty() {
            return Some(tr!(
                "Text: kein Bereich gewählt.",
                "Text: no part of the drawing chosen."
            ));
        }
        self.replacer().err()
    }
}

/// What the text tab did in one drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextResult {
    /// Texts whose value changed.
    pub changed: usize,
    /// Texts of the chosen kinds looked at.
    pub texts: usize,
    /// Texts of the chosen kinds on locked layers, left alone.
    pub locked: usize,
    /// Centred or right-aligned texts whose position could not be computed
    /// again (no TrueType font found); they keep their old insertion point.
    pub unplaced: usize,
}

impl TextResult {
    /// For the log: ` | Text: 1 von 10 Texten ersetzt`.
    pub fn note(&self) -> String {
        let mut s = tr!(
            " | Text: {} von {} Texten ersetzt",
            " | Text: {} of {} texts replaced",
            self.changed,
            self.texts
        );
        if self.locked > 0 {
            s += &tr!(
                ", {} auf gesperrten Layern übergangen",
                ", {} on locked layers left alone",
                self.locked
            );
        }
        if self.unplaced > 0 {
            s += &tr!(
                ", {} ausgerichtete ohne TrueType-Schrift nicht neu ausgerichtet",
                ", {} aligned without TrueType font not realigned",
                self.unplaced
            );
        }
        s
    }
}

/// Replace in the texts of a drawing.
pub fn replace_texts(d: &mut Drawing, o: &TextOptions, r: &Replacer) -> TextResult {
    let mut result = TextResult::default();
    let locked = locked_layers(d);
    for h in o.scope.entities(d) {
        let Some(e) = d.doc.get_entity(h) else {
            continue;
        };
        // The new value, and for TEXT its style (to realign it).
        let (new, style): (Option<String>, Option<String>) = match e {
            EntityType::Text(t) if o.single_line => (r.apply(&t.value), Some(t.style.clone())),
            EntityType::MText(m) if o.multi_line => {
                (mtext::replace_runs(&m.value, |t| r.apply(t)), None)
            }
            EntityType::Dimension(dim) if o.dimensions => {
                let b = dim.base();
                // Only text written over the measurement; `<>` (the
                // measurement itself) is a code and stays.
                if b.text.is_empty() || b.text == "<>" {
                    continue;
                }
                (
                    mtext::replace_runs(&b.text, |t| replace_keep_measurement(r, t)),
                    None,
                )
            }
            EntityType::MultiLeader(ml) if o.leaders => match ml.text() {
                Some(t) => (mtext::replace_runs(t, |t| r.apply(t)), None),
                None => continue,
            },
            _ => continue,
        };
        result.texts += 1;
        let Some(new) = new else { continue };
        if on_locked_layer(e, &locked) {
            result.locked += 1;
            continue;
        }
        let font = style.as_deref().and_then(|s| d.font_of(s));
        match d.doc.get_entity_mut(h) {
            Some(EntityType::Text(t)) => {
                t.value = new;
                if !place_text(t, font.as_deref()) {
                    result.unplaced += 1;
                }
            }
            Some(EntityType::MText(m)) => m.value = new,
            Some(EntityType::Dimension(dim)) => dim.base_mut().text = new,
            Some(EntityType::MultiLeader(ml)) => ml.set_text(&new),
            _ => continue,
        }
        result.changed += 1;
    }
    result
}

/// In a dimension text `<>` stands for the measurement: replace around it.
fn replace_keep_measurement(r: &Replacer, text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split("<>").collect();
    let mut changed = false;
    let new: Vec<String> = parts
        .iter()
        .map(|p| match r.apply(p) {
            Some(n) => {
                changed = true;
                n
            }
            None => (*p).to_owned(),
        })
        .collect();
    changed.then(|| new.join("<>"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use document::types::Vector3;

    fn drawing() -> Drawing {
        Drawing::from_document(sample::drawing())
    }

    fn values(d: &Drawing) -> Vec<String> {
        d.doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Text(t) => Some(t.value.clone()),
                EntityType::MText(m) => Some(m.value.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn replaces_in_text_and_mtext_of_model_space() {
        let mut d = drawing();
        let o = TextOptions {
            enabled: true,
            search: "room".into(),
            replace: "Space".into(),
            ..TextOptions::default()
        };
        let res = replace_texts(&mut d, &o, &o.replacer().unwrap());
        assert_eq!(
            res,
            TextResult {
                changed: 3,
                texts: 3,
                ..TextResult::default()
            }
        );
        assert_eq!(
            values(&d),
            [
                "Space 101",
                "Space 102 and Space 103",
                r"Plan {\fArial|b1;Space} overview"
            ]
        );
    }

    #[test]
    fn kinds_scope_and_locked_layers() {
        let mut d = drawing();
        let o = TextOptions {
            enabled: true,
            search: "Room".into(),
            replace: "X".into(),
            case_sensitive: true,
            multi_line: false,
            ..TextOptions::default()
        };
        d.doc.layers.get_mut("TEXTS").unwrap().flags.locked = true;
        let res = replace_texts(&mut d, &o, &o.replacer().unwrap());
        assert_eq!(
            res,
            TextResult {
                changed: 0,
                texts: 2,
                locked: 2,
                unplaced: 0
            }
        );
        d.doc.layers.get_mut("TEXTS").unwrap().flags.locked = false;
        // A text in a block definition is only found with that scope.
        let block = d.doc.block_records.get("TITLE").unwrap().handle;
        let mut t = document::entities::Text::new();
        t.value = "Room in block".into();
        t.common.owner_handle = block;
        t.insertion_point = Vector3::ZERO;
        d.doc.add_entity(EntityType::Text(t)).unwrap();
        let res = replace_texts(&mut d, &o, &o.replacer().unwrap());
        assert_eq!(res.changed, 2);
        let o = TextOptions {
            scope: Scope {
                model_space: false,
                layouts: false,
                block_definitions: true,
            },
            ..o
        };
        let res = replace_texts(&mut d, &o, &o.replacer().unwrap());
        assert_eq!(
            res,
            TextResult {
                changed: 1,
                texts: 1,
                ..TextResult::default()
            }
        );
        assert!(values(&d).contains(&"X in block".to_owned()));
    }

    #[test]
    fn dimension_text_keeps_the_measurement() {
        let r = Replacer::new(&[("ca.".into(), "approx.".into())], Mode::default()).unwrap();
        assert_eq!(
            replace_keep_measurement(&r, "ca. <> mm"),
            Some("approx. <> mm".into())
        );
        assert_eq!(replace_keep_measurement(&r, "<>"), None);
    }

    #[test]
    fn options_report_their_problems() {
        assert!(TextOptions::default().problem().is_some());
        let o = TextOptions {
            search: "a".into(),
            ..TextOptions::default()
        };
        assert!(o.problem().is_none());
        let o = TextOptions {
            search: "(".into(),
            regex: true,
            ..TextOptions::default()
        };
        assert!(o.problem().is_some());
        let o = TextOptions {
            table: vec![("x".into(), "".into())],
            ..TextOptions::default()
        };
        assert!(o.problem().is_none());
    }
}
