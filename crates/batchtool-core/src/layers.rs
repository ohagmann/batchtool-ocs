//! The layer tab: a list of layer operations, run in order on every drawing.
//!
//! The layer of an operation is a name or a pattern with `*` and `?` (case
//! does not matter), so one operation can change many layers. A layer that a
//! drawing does not have is no error: the operation does nothing there, and
//! the other changes of the drawing are kept.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use document::tables::{Layer, LineType, LineTypeElement};
use document::types::{Color, Transparency};
use document::EntityType;

use crate::drawing::Drawing;
use crate::{pattern, tr};

/// A colour: an index of the AutoCAD colour index (1–255) or RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerColor {
    Index(u8),
    Rgb(u8, u8, u8),
}

impl LayerColor {
    /// `7`, `rot`/`red`, `255,128,0` (also with `;` or spaces).
    pub fn parse(text: &str) -> Option<LayerColor> {
        let t = text.trim().trim_end_matches(')');
        // "Red (1)" from batchTool 2: the number in brackets.
        let t = t.rsplit_once('(').map_or(t, |(_, n)| n).trim();
        if let Ok(i) = t.parse::<u16>() {
            return (1..=255).contains(&i).then_some(LayerColor::Index(i as u8));
        }
        let parts: Vec<&str> = t
            .split([',', ';', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() == 3 {
            let v: Vec<u8> = parts.iter().filter_map(|p| p.parse().ok()).collect();
            if v.len() == 3 {
                return Some(LayerColor::Rgb(v[0], v[1], v[2]));
            }
        }
        let lower = t.to_lowercase();
        STANDARD_COLORS
            .iter()
            .find(|(_, de, en)| *de == lower || *en == lower)
            .map(|(i, _, _)| LayerColor::Index(*i))
    }

    pub fn to_color(self) -> Color {
        match self {
            LayerColor::Index(i) => Color::Index(i),
            LayerColor::Rgb(r, g, b) => Color::Rgb { r, g, b },
        }
    }

    pub fn label(self) -> String {
        match self {
            LayerColor::Index(i) => match STANDARD_COLORS.iter().find(|(n, _, _)| *n == i) {
                Some((_, de, en)) => {
                    format!("{} ({i})", if crate::i18n::german() { de } else { en })
                }
                None => tr!("Farbe {i}", "Colour {i}"),
            },
            LayerColor::Rgb(r, g, b) => format!("RGB {r},{g},{b}"),
        }
    }
}

/// The first nine colours of the colour index, by name.
const STANDARD_COLORS: &[(u8, &str, &str)] = &[
    (1, "rot", "red"),
    (2, "gelb", "yellow"),
    (3, "grün", "green"),
    (4, "cyan", "cyan"),
    (5, "blau", "blue"),
    (6, "magenta", "magenta"),
    (7, "weiß", "white"),
    (8, "dunkelgrau", "dark gray"),
    (9, "hellgrau", "light gray"),
];

/// One operation of the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LayerOperation {
    /// A new layer; an existing one stays as it is.
    Create {
        name: String,
        color: Option<LayerColor>,
    },
    /// Delete layers and the objects on them in model space and the layouts.
    Delete {
        layer: String,
    },
    /// Delete layers nothing uses.
    DeleteEmpty {
        layer: String,
    },
    /// A new name for one layer.
    Rename {
        layer: String,
        new_name: String,
    },
    /// Replace a part of the names of the matching layers.
    RenameReplace {
        layer: String,
        search: String,
        replace: String,
    },
    Color {
        layer: String,
        color: LayerColor,
    },
    Freeze {
        layer: String,
        freeze: bool,
    },
    On {
        layer: String,
        on: bool,
    },
    Lock {
        layer: String,
        lock: bool,
    },
    Linetype {
        layer: String,
        linetype: String,
    },
    /// 0 (opaque) to 90 per cent.
    Transparency {
        layer: String,
        percent: u8,
    },
}

impl LayerOperation {
    /// The text of the operation in the list.
    pub fn describe(&self) -> String {
        match self {
            LayerOperation::Create { name, color } => match color {
                Some(c) => tr!(
                    "Layer anlegen: {name} [{}]",
                    "Create layer: {name} [{}]",
                    c.label()
                ),
                None => tr!("Layer anlegen: {name}", "Create layer: {name}"),
            },
            LayerOperation::Delete { layer } => {
                tr!(
                    "Layer löschen (mit Objekten): {layer}",
                    "Delete layer (with objects): {layer}"
                )
            }
            LayerOperation::DeleteEmpty { layer } => {
                tr!(
                    "Leere Layer löschen: {layer}",
                    "Delete empty layers: {layer}"
                )
            }
            LayerOperation::Rename { layer, new_name } => {
                tr!(
                    "Umbenennen: {layer} → {new_name}",
                    "Rename: {layer} → {new_name}"
                )
            }
            LayerOperation::RenameReplace {
                layer,
                search,
                replace,
            } => tr!(
                "Im Namen ersetzen: {layer}: „{search}“ → „{replace}“",
                "Replace in name: {layer}: \"{search}\" → \"{replace}\""
            ),
            LayerOperation::Color { layer, color } => {
                tr!("Farbe: {layer} → {}", "Colour: {layer} → {}", color.label())
            }
            LayerOperation::Freeze {
                layer,
                freeze: true,
            } => tr!("Frieren: {layer}", "Freeze: {layer}"),
            LayerOperation::Freeze {
                layer,
                freeze: false,
            } => tr!("Tauen: {layer}", "Thaw: {layer}"),
            LayerOperation::On { layer, on: true } => {
                tr!("Einschalten: {layer}", "Turn on: {layer}")
            }
            LayerOperation::On { layer, on: false } => {
                tr!("Ausschalten: {layer}", "Turn off: {layer}")
            }
            LayerOperation::Lock { layer, lock: true } => tr!("Sperren: {layer}", "Lock: {layer}"),
            LayerOperation::Lock { layer, lock: false } => {
                tr!("Entsperren: {layer}", "Unlock: {layer}")
            }
            LayerOperation::Linetype { layer, linetype } => {
                tr!(
                    "Linientyp: {layer} → {linetype}",
                    "Linetype: {layer} → {linetype}"
                )
            }
            LayerOperation::Transparency { layer, percent } => {
                tr!(
                    "Transparenz: {layer} → {percent} %",
                    "Transparency: {layer} → {percent} %"
                )
            }
        }
    }

    /// What is wrong with the operation itself, before any drawing is read.
    pub fn problem(&self) -> Option<String> {
        let empty = |s: &str| s.trim().is_empty();
        match self {
            LayerOperation::Create { name, .. } if empty(name) || pattern::has_wildcards(name) => {
                Some(tr!(
                    "Layer anlegen: bitte einen Namen ohne * und ? angeben.",
                    "Create layer: please give a name without * and ?."
                ))
            }
            LayerOperation::Rename { layer, new_name } if empty(layer) || empty(new_name) => {
                Some(tr!(
                    "Umbenennen: alter und neuer Name nötig.",
                    "Rename: old and new name needed."
                ))
            }
            LayerOperation::Rename { layer, new_name }
                if pattern::has_wildcards(layer) || pattern::has_wildcards(new_name) =>
            {
                Some(tr!(
                    "Umbenennen: ohne * und ? – für mehrere Layer \"Im Namen ersetzen\" nehmen.",
                    "Rename: no * or ? – for many layers use \"Replace in name\"."
                ))
            }
            LayerOperation::RenameReplace { search, .. } if search.is_empty() => Some(tr!(
                "Im Namen ersetzen: Suchtext fehlt.",
                "Replace in name: search text missing."
            )),
            LayerOperation::Linetype { linetype, .. } if empty(linetype) => {
                Some(tr!("Linientyp: Name fehlt.", "Linetype: name missing."))
            }
            LayerOperation::Transparency { percent, .. } if *percent > 90 => Some(tr!(
                "Transparenz: höchstens 90 %.",
                "Transparency: at most 90 %."
            )),
            _ => {
                let layer = self.layer();
                (layer.trim().is_empty()).then(|| tr!("Layername fehlt.", "Layer name missing."))
            }
        }
    }

    fn layer(&self) -> &str {
        match self {
            LayerOperation::Create { name, .. } => name,
            LayerOperation::Delete { layer }
            | LayerOperation::DeleteEmpty { layer }
            | LayerOperation::Rename { layer, .. }
            | LayerOperation::RenameReplace { layer, .. }
            | LayerOperation::Color { layer, .. }
            | LayerOperation::Freeze { layer, .. }
            | LayerOperation::On { layer, .. }
            | LayerOperation::Lock { layer, .. }
            | LayerOperation::Linetype { layer, .. }
            | LayerOperation::Transparency { layer, .. } => layer,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerOptions {
    pub enabled: bool,
    pub operations: Vec<LayerOperation>,
}

impl LayerOptions {
    pub fn problem(&self) -> Option<String> {
        if self.operations.is_empty() {
            return Some(tr!(
                "Layer: keine Operation in der Liste.",
                "Layers: no operation in the list."
            ));
        }
        self.operations.iter().find_map(LayerOperation::problem)
    }
}

/// What the layer tab did in one drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerResult {
    /// Layers changed, created, renamed or deleted (counted per operation).
    pub layers: usize,
    /// Objects deleted with their layer.
    pub objects_deleted: usize,
    /// Notes for operations that could not do everything.
    pub notes: Vec<String>,
}

impl LayerResult {
    pub fn changed(&self) -> bool {
        self.layers > 0 || self.objects_deleted > 0
    }

    pub fn note(&self) -> String {
        let mut s = tr!(
            " | Layer: {} geändert",
            " | Layers: {} changed",
            self.layers
        );
        if self.objects_deleted > 0 {
            s += &tr!(
                ", {} Objekte gelöscht",
                ", {} objects deleted",
                self.objects_deleted
            );
        }
        for n in &self.notes {
            s += "; ";
            s += n;
        }
        s
    }
}

/// Layers the operations never touch: `0`, `Defpoints` and layers of
/// external references (`XREF|LAYER`).
fn protected(layer: &Layer) -> bool {
    layer.name == "0"
        || layer.name.eq_ignore_ascii_case("Defpoints")
        || layer.name.contains('|')
        || layer.flags.xref_dependent
}

/// Names of the layers matching `pattern`, in table order.
fn matching(d: &Drawing, pattern: &str) -> Vec<String> {
    d.doc
        .layers
        .iter()
        .filter(|l| pattern::matches(pattern, &l.name))
        .map(|l| l.name.clone())
        .collect()
}

pub fn run_operations(d: &mut Drawing, ops: &[LayerOperation]) -> LayerResult {
    let mut res = LayerResult::default();
    for op in ops {
        run(d, op, &mut res);
    }
    res
}

fn run(d: &mut Drawing, op: &LayerOperation, res: &mut LayerResult) {
    let pattern = op.layer().trim().to_owned();
    match op {
        LayerOperation::Create { name, color } => {
            let name = name.trim();
            if d.doc.layers.get(name).is_some() {
                return;
            }
            let mut l = Layer::new(name);
            if let Some(c) = color {
                l.color = c.to_color();
            }
            l.handle = d.doc.allocate_handle();
            match d.doc.layers.add(l) {
                Ok(()) => res.layers += 1,
                Err(e) => res.notes.push(tr!(
                    "Layer {name} nicht angelegt: {e}",
                    "Layer {name} not created: {e}"
                )),
            }
        }
        LayerOperation::Delete { .. } => {
            for name in matching(d, &pattern) {
                delete(d, &name, true, res);
            }
        }
        LayerOperation::DeleteEmpty { .. } => {
            let used = used_layers(d);
            for name in matching(d, &pattern) {
                if !used.contains(&name.to_lowercase()) {
                    delete(d, &name, false, res);
                }
            }
        }
        LayerOperation::Rename { new_name, .. } => {
            let new_name = new_name.trim();
            let Some(layer) = d.doc.layers.get(&pattern) else {
                return;
            };
            if protected(layer) {
                res.notes.push(protected_note(&layer.name));
                return;
            }
            if d.doc
                .layers
                .get(new_name)
                .is_some_and(|l| !l.name.eq_ignore_ascii_case(&pattern))
            {
                res.notes.push(tr!(
                    "{pattern} nicht umbenannt: {new_name} gibt es schon",
                    "{pattern} not renamed: {new_name} exists already"
                ));
                return;
            }
            match d.doc.rename_layer(&pattern, new_name) {
                Ok(_) => res.layers += 1,
                Err(e) => res.notes.push(tr!(
                    "{pattern} nicht umbenannt: {e}",
                    "{pattern} not renamed: {e}"
                )),
            }
        }
        LayerOperation::RenameReplace {
            search, replace, ..
        } => {
            for name in matching(d, &pattern) {
                let Some(layer) = d.doc.layers.get(&name) else {
                    continue;
                };
                if protected(layer) {
                    continue;
                }
                let new_name = replace_ignoring_case(&name, search, replace);
                if new_name == name || new_name.trim().is_empty() {
                    continue;
                }
                if d.doc.layers.get(&new_name).is_some() && !new_name.eq_ignore_ascii_case(&name) {
                    res.notes.push(tr!(
                        "{name} nicht umbenannt: {new_name} gibt es schon",
                        "{name} not renamed: {new_name} exists already"
                    ));
                    continue;
                }
                match d.doc.rename_layer(&name, &new_name) {
                    Ok(_) => res.layers += 1,
                    Err(e) => res.notes.push(tr!(
                        "{name} nicht umbenannt: {e}",
                        "{name} not renamed: {e}"
                    )),
                }
            }
        }
        LayerOperation::Color { color, .. } => {
            change(d, &pattern, res, |l| {
                let c = color.to_color();
                let before = l.color;
                l.color = c;
                before != c
            });
        }
        LayerOperation::Freeze { freeze, .. } => {
            let current = d.doc.header.current_layer_name.to_lowercase();
            let mut skipped_current = false;
            change(d, &pattern, res, |l| {
                if *freeze && l.name.to_lowercase() == current {
                    skipped_current = true;
                    return false;
                }
                let before = l.flags.frozen;
                l.flags.frozen = *freeze;
                before != *freeze
            });
            if skipped_current {
                res.notes.push(tr!(
                    "der aktuelle Layer {} lässt sich nicht frieren",
                    "the current layer {} cannot be frozen",
                    d.doc.header.current_layer_name
                ));
            }
        }
        LayerOperation::On { on, .. } => {
            change(d, &pattern, res, |l| {
                let before = l.flags.off;
                l.flags.off = !*on;
                before != l.flags.off
            });
        }
        LayerOperation::Lock { lock, .. } => {
            change(d, &pattern, res, |l| {
                let before = l.flags.locked;
                l.flags.locked = *lock;
                before != *lock
            });
        }
        LayerOperation::Linetype { linetype, .. } => {
            if matching(d, &pattern).is_empty() {
                return;
            }
            let Some(name) = ensure_linetype(d, linetype.trim()) else {
                res.notes.push(tr!(
                    "Linientyp {linetype} fehlt in der Zeichnung",
                    "linetype {linetype} is missing in the drawing"
                ));
                return;
            };
            change(d, &pattern, res, |l| {
                let before = l.line_type.clone();
                l.line_type = name.clone();
                !before.eq_ignore_ascii_case(&name)
            });
        }
        LayerOperation::Transparency { percent, .. } => {
            let t = Transparency::from_percent(f64::from((*percent).min(90)) / 100.0);
            change(d, &pattern, res, |l| {
                let before = l.transparency;
                l.transparency = t;
                before != t
            });
        }
    }
}

fn protected_note(name: &str) -> String {
    tr!(
        "Layer {name} bleibt unverändert",
        "layer {name} is left as it is"
    )
}

/// Change the matching layers; `f` returns whether it changed something.
fn change(
    d: &mut Drawing,
    pattern: &str,
    res: &mut LayerResult,
    mut f: impl FnMut(&mut Layer) -> bool,
) {
    for name in matching(d, pattern) {
        if let Some(l) = d.doc.layers.get_mut(&name) {
            if l.name.contains('|') || l.flags.xref_dependent {
                continue;
            }
            if f(l) {
                res.layers += 1;
            }
        }
    }
}

/// Replace `search` in `name` without regard to case.
fn replace_ignoring_case(name: &str, search: &str, replace: &str) -> String {
    let lower = name.to_lowercase();
    let s = search.to_lowercase();
    if s.is_empty() || lower.len() != name.len() {
        return name.replace(search, replace);
    }
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in lower.match_indices(&s) {
        out.push_str(&name[last..i]);
        out.push_str(replace);
        last = i + s.len();
    }
    out.push_str(&name[last..]);
    out
}

/// Every layer name (lower case) something refers to: entities anywhere,
/// attributes, the current layer.
fn used_layers(d: &Drawing) -> HashSet<String> {
    let mut used: HashSet<String> = HashSet::new();
    for e in d.doc.entities() {
        used.insert(e.common().layer.to_lowercase());
        if let EntityType::Insert(i) = e {
            for a in &i.attributes {
                used.insert(a.common.layer.to_lowercase());
            }
        }
    }
    used.insert(d.doc.header.current_layer_name.to_lowercase());
    used
}

/// Delete a layer. With `objects`, first the objects on it in model space
/// and the layouts. A layer that is still used in a block definition (or by
/// an attribute) is kept: deleting it would leave objects without a layer.
fn delete(d: &mut Drawing, name: &str, objects: bool, res: &mut LayerResult) {
    let Some(layer) = d.doc.layers.get(name) else {
        return;
    };
    if protected(layer) {
        if objects {
            res.notes.push(protected_note(&layer.name));
        }
        return;
    }
    let key = name.to_lowercase();
    if layer.flags.locked && objects {
        res.notes.push(tr!(
            "{name} ist gesperrt und bleibt",
            "{name} is locked and stays"
        ));
        return;
    }
    if objects {
        let doomed: Vec<_> = d
            .doc
            .block_records
            .iter()
            .filter(|r| r.is_layout())
            .flat_map(|r| r.entity_handles.iter().copied())
            .filter(|h| {
                d.doc
                    .get_entity(*h)
                    .is_some_and(|e| e.common().layer.to_lowercase() == key)
            })
            .collect();
        for h in &doomed {
            if d.doc.remove_entity(*h).is_some() {
                res.objects_deleted += 1;
            }
        }
        if !doomed.is_empty() {
            let gone: HashSet<_> = doomed.iter().copied().collect();
            for r in d.doc.block_records.iter_mut() {
                r.entity_handles.retain(|h| !gone.contains(h));
            }
        }
    }
    if used_layers_without_current(d).contains(&key) {
        res.notes.push(tr!(
            "{name} wird noch in Blockdefinitionen benutzt und bleibt",
            "{name} is still used in block definitions and stays"
        ));
        return;
    }
    if d.doc.header.current_layer_name.eq_ignore_ascii_case(name) {
        let zero = d.doc.layers.get("0").map(|l| l.handle);
        d.doc.header.current_layer_name = "0".into();
        if let Some(h) = zero {
            d.doc.header.current_layer_handle = h;
        }
    }
    if d.doc.layers.remove(name).is_some() {
        res.layers += 1;
    }
}

fn used_layers_without_current(d: &Drawing) -> HashSet<String> {
    let mut used: HashSet<String> = HashSet::new();
    for e in d.doc.entities() {
        used.insert(e.common().layer.to_lowercase());
        if let EntityType::Insert(i) = e {
            for a in &i.attributes {
                used.insert(a.common.layer.to_lowercase());
            }
        }
    }
    used
}

/// The standard linetypes batchTool can add to a drawing that lacks them
/// (metric, as in the linetype file of Open CAD Studio).
const STANDARD_LINETYPES: &[(&str, &str, &[f64])] = &[
    ("Continuous", "Solid line", &[]),
    (
        "Dashed",
        "Dashed __ __ __ __ __ __ __ __ __ __ __ __ __ _",
        &[12.7, -6.35],
    ),
    (
        "Hidden",
        "Hidden __ __ __ __ __ __ __ __ __ __ __ __ __ __",
        &[6.35, -3.175],
    ),
    (
        "Center",
        "Center ____ _ ____ _ ____ _ ____ _ ____ _ ____",
        &[31.75, -6.35, 6.35, -6.35],
    ),
    (
        "Phantom",
        "Phantom ______  __  __  ______  __  __  ______",
        &[31.75, -6.35, 6.35, -6.35, 6.35, -6.35],
    ),
    (
        "Dot",
        "Dot . . . . . . . . . . . . . . . . . . . . . . . .",
        &[0.0, -6.35],
    ),
    (
        "DashDot",
        "Dash dot __ . __ . __ . __ . __ . __ . __ . __",
        &[12.7, -6.35, 0.0, -6.35],
    ),
    (
        "Border",
        "Border __ __ . __ __ . __ __ . __ __ . __ __ .",
        &[12.7, -6.35, 12.7, -6.35, 0.0, -6.35],
    ),
];

/// Names of the standard linetypes, for the dialog.
pub fn standard_linetypes() -> Vec<&'static str> {
    STANDARD_LINETYPES.iter().map(|(n, _, _)| *n).collect()
}

/// The name of the linetype in the drawing; a missing standard linetype is
/// added. `None` when the drawing lacks it and it is no standard one.
fn ensure_linetype(d: &mut Drawing, name: &str) -> Option<String> {
    if let Some(lt) = d
        .doc
        .line_types
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(name))
    {
        return Some(lt.name.clone());
    }
    let (std_name, description, pattern) = STANDARD_LINETYPES
        .iter()
        .find(|(n, _, _)| n.eq_ignore_ascii_case(name))?;
    let mut lt = LineType::new(*std_name);
    lt.description = (*description).to_owned();
    for &len in *pattern {
        lt.add_element(if len > 0.0 {
            LineTypeElement::dash(len)
        } else if len < 0.0 {
            LineTypeElement::space(-len)
        } else {
            LineTypeElement::dot()
        });
    }
    lt.pattern_length = pattern.iter().map(|v| v.abs()).sum();
    lt.handle = d.doc.allocate_handle();
    d.doc.line_types.add(lt).ok()?;
    Some((*std_name).to_owned())
}

/// Layer names found in drawings (the scan on the layer tab).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerScan {
    /// Name, number of drawings that have it, number of objects on it.
    pub layers: Vec<(String, usize, usize)>,
    pub drawings: usize,
    pub errors: Vec<String>,
}

impl LayerScan {
    pub fn add(&mut self, d: &Drawing) {
        self.drawings += 1;
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for e in d.doc.entities() {
            *counts.entry(e.common().layer.to_lowercase()).or_default() += 1;
        }
        for l in d.doc.layers.iter() {
            let n = counts.get(&l.name.to_lowercase()).copied().unwrap_or(0);
            match self
                .layers
                .iter_mut()
                .find(|(name, _, _)| name.eq_ignore_ascii_case(&l.name))
            {
                Some(entry) => {
                    entry.1 += 1;
                    entry.2 += n;
                }
                None => self.layers.push((l.name.clone(), 1, n)),
            }
        }
    }

    pub fn sort(&mut self) {
        self.layers.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then(a.0.cmp(&b.0))
        });
    }

    /// As CSV with `;` (opens in spreadsheet programs as columns).
    pub fn csv(&self) -> String {
        let mut s = tr!("Layer;Zeichnungen;Objekte\n", "Layer;Drawings;Objects\n");
        for (name, files, objects) in &self.layers {
            let name = if name.contains([';', '"']) {
                format!("\"{}\"", name.replace('"', "\"\""))
            } else {
                name.clone()
            };
            s += &format!("{name};{files};{objects}\n");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn d() -> Drawing {
        Drawing::from_document(sample::drawing())
    }

    fn op(json: &str) -> LayerOperation {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn colours_parse() {
        assert_eq!(LayerColor::parse("1"), Some(LayerColor::Index(1)));
        assert_eq!(LayerColor::parse("Red (1)"), Some(LayerColor::Index(1)));
        assert_eq!(LayerColor::parse("rot"), Some(LayerColor::Index(1)));
        assert_eq!(
            LayerColor::parse("255, 128,0"),
            Some(LayerColor::Rgb(255, 128, 0))
        );
        assert_eq!(LayerColor::parse("256"), None);
        assert_eq!(LayerColor::parse("lila"), None);
    }

    #[test]
    fn create_rename_colour_with_patterns() {
        let mut d = d();
        let ops = vec![
            op(r#"{"op":"create","name":"NEW","color":{"Index":2}}"#),
            op(r#"{"op":"create","name":"walls","color":null}"#),
            op(r#"{"op":"color","layer":"*S","color":{"Rgb":[1,2,3]}}"#),
            op(r#"{"op":"rename","layer":"walls","new_name":"GA-WALLS"}"#),
            op(r#"{"op":"freeze","layer":"text?","freeze":true}"#),
            op(r#"{"op":"on","layer":"NOPE","on":false}"#),
        ];
        let res = run_operations(&mut d, &ops);
        // NEW created; walls exists (WALLS); WALLS + TEXTS coloured; renamed; TEXTS frozen.
        assert_eq!(res.layers, 5, "{res:?}");
        assert!(res.notes.is_empty());
        let l = d.doc.layers.get("GA-WALLS").unwrap();
        assert_eq!(l.color, Color::Rgb { r: 1, g: 2, b: 3 });
        assert!(d.doc.layers.get("TEXTS").unwrap().flags.frozen);
        // The wall line moved with its layer.
        assert!(d.doc.entities().any(|e| e.common().layer == "GA-WALLS"));
        assert_eq!(d.doc.layers.get("NEW").unwrap().color, Color::Index(2));
    }

    #[test]
    fn delete_with_objects_and_empty_layers() {
        let mut d = d();
        let before = d.doc.entities().count();
        let res = run_operations(&mut d, &[op(r#"{"op":"delete","layer":"WALLS"}"#)]);
        assert_eq!((res.layers, res.objects_deleted), (1, 6));
        assert_eq!(d.doc.entities().count(), before - 6);
        assert!(d.doc.layers.get("WALLS").is_none());
        let res = run_operations(&mut d, &[op(r#"{"op":"delete_empty","layer":"*"}"#)]);
        // EMPTY goes; 0, TEXTS (used) stay.
        assert_eq!(res.layers, 1, "{res:?}");
        assert!(d.doc.layers.get("EMPTY").is_none());
        assert!(d.doc.layers.get("0").is_some());
        assert!(d.doc.layers.get("TEXTS").is_some());
        let res = run_operations(&mut d, &[op(r#"{"op":"delete","layer":"0"}"#)]);
        assert_eq!(res.layers, 0);
        assert_eq!(res.notes.len(), 1);
    }

    #[test]
    fn layer_used_in_a_block_definition_stays() {
        let mut d = d();
        let block = d.doc.block_records.get("TITLE").unwrap().handle;
        let mut line = document::entities::Line::from_points(
            document::types::Vector3::ZERO,
            document::types::Vector3::new(1.0, 0.0, 0.0),
        );
        line.common.layer = "EMPTY".into();
        line.common.owner_handle = block;
        d.doc.add_entity(EntityType::Line(line)).unwrap();
        let res = run_operations(&mut d, &[op(r#"{"op":"delete","layer":"EMPTY"}"#)]);
        assert_eq!(res.layers, 0);
        assert!(d.doc.layers.get("EMPTY").is_some());
        assert_eq!(res.notes.len(), 1);
    }

    #[test]
    fn linetype_transparency_and_replace_in_names() {
        let mut d = d();
        let res = run_operations(
            &mut d,
            &[
                op(r#"{"op":"linetype","layer":"WALLS","linetype":"dashed"}"#),
                op(r#"{"op":"linetype","layer":"WALLS","linetype":"FANCY"}"#),
                op(r#"{"op":"transparency","layer":"TEXTS","percent":50}"#),
                op(r#"{"op":"rename_replace","layer":"*","search":"s","replace":"Z"}"#),
            ],
        );
        assert_eq!(res.notes.len(), 1, "{res:?}"); // FANCY
        assert_eq!(d.doc.layers.get("WALLZ").unwrap().line_type, "Dashed");
        assert!(d.doc.line_types.iter().any(|l| l.name == "Dashed"));
        assert_eq!(
            d.doc.layers.get("TEXTZ").unwrap().transparency,
            Transparency::Explicit(128)
        );
    }

    #[test]
    fn problems_of_operations() {
        assert!(op(r#"{"op":"create","name":"A*","color":null}"#)
            .problem()
            .is_some());
        assert!(op(r#"{"op":"rename","layer":"A*","new_name":"B"}"#)
            .problem()
            .is_some());
        assert!(op(r#"{"op":"transparency","layer":"A","percent":95}"#)
            .problem()
            .is_some());
        assert!(op(r#"{"op":"freeze","layer":"","freeze":true}"#)
            .problem()
            .is_some());
        assert!(op(r#"{"op":"freeze","layer":"A","freeze":true}"#)
            .problem()
            .is_none());
    }

    #[test]
    fn scan_counts_drawings_and_objects() {
        let mut s = LayerScan::default();
        s.add(&d());
        s.add(&d());
        s.sort();
        let walls = s.layers.iter().find(|l| l.0 == "WALLS").unwrap();
        assert_eq!(walls, &("WALLS".to_owned(), 2, 12));
        assert!(s.csv().contains("WALLS;2;12"));
    }
}
