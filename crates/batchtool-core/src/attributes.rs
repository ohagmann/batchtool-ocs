//! The attribute tab: change attribute values of block references.

use serde::{Deserialize, Serialize};

use document::EntityType;

use crate::bricscad::effective_block_name;
use crate::drawing::{place_attribute, Drawing};
use crate::replace::{Mode, Replacer};
use crate::scope::{locked_layers, on_locked_layer, Scope};
use crate::{pattern, tr};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttributeOptions {
    pub enabled: bool,
    /// Block names separated by `;`; empty = all blocks. A name without `*`
    /// or `?` is found as part of the block name (as in batchTool 2), with
    /// them it is a pattern for the whole name. Case does not matter.
    pub blocks: String,
    /// Attribute tags separated by `;`; empty = all. Exact or a pattern with
    /// `*`/`?`, case does not matter.
    pub tags: String,
    /// Empty: the whole value becomes the replacement.
    pub search: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub regex: bool,
    pub invisible: bool,
    /// Constant attributes live in the block definition: change their value
    /// there (it changes every reference of that block).
    pub constant: bool,
    /// Block references inside block definitions.
    pub nested: bool,
    /// Model space and layouts; block definitions are `nested`.
    pub scope: Scope,
}

impl Default for AttributeOptions {
    fn default() -> Self {
        AttributeOptions {
            enabled: false,
            blocks: String::new(),
            tags: String::new(),
            search: String::new(),
            replace: String::new(),
            case_sensitive: false,
            whole_words: false,
            regex: false,
            invisible: false,
            constant: false,
            nested: false,
            scope: Scope::default(),
        }
    }
}

fn list(text: &str) -> Vec<String> {
    text.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

impl AttributeOptions {
    pub fn replacer(&self) -> Result<Replacer, String> {
        if self.search.is_empty() {
            return Ok(Replacer::overwrite(&self.replace));
        }
        Replacer::new(
            &[(self.search.clone(), self.replace.clone())],
            Mode {
                case_sensitive: self.case_sensitive,
                whole_words: self.whole_words,
                regex: self.regex,
            },
        )
    }

    /// The tab overwrites whole values of every block and tag.
    pub fn overwrites_everything(&self) -> bool {
        self.search.is_empty() && list(&self.blocks).is_empty() && list(&self.tags).is_empty()
    }

    pub fn problem(&self) -> Option<String> {
        if !self.scope.model_space && !self.scope.layouts && !self.nested {
            return Some(tr!(
                "Attribute: kein Bereich gewählt.",
                "Attributes: no part of the drawing chosen."
            ));
        }
        self.replacer().err()
    }

    fn block_matches(&self, blocks: &[String], name: &str) -> bool {
        blocks.is_empty()
            || blocks.iter().any(|b| {
                if pattern::has_wildcards(b) {
                    pattern::matches(b, name)
                } else {
                    name.to_lowercase().contains(&b.to_lowercase())
                }
            })
    }

    fn tag_matches(tags: &[String], tag: &str) -> bool {
        tags.is_empty() || tags.iter().any(|t| pattern::matches(t, tag))
    }
}

/// What the attribute tab did in one drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttributeResult {
    /// Attribute values changed (constant ones in block definitions included).
    pub changed: usize,
    /// Attributes of the references whose block passed the filter.
    pub attributes: usize,
    pub locked: usize,
    pub unplaced: usize,
}

impl AttributeResult {
    pub fn note(&self) -> String {
        let mut s = tr!(
            " | Attribute: {} von {} ersetzt",
            " | Attributes: {} of {} replaced",
            self.changed,
            self.attributes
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

pub fn replace_attributes(d: &mut Drawing, o: &AttributeOptions, r: &Replacer) -> AttributeResult {
    let mut result = AttributeResult::default();
    let blocks = list(&o.blocks);
    let tags = list(&o.tags);
    let locked = locked_layers(d);
    let scope = Scope {
        block_definitions: o.nested,
        ..o.scope
    };
    let mut matched_blocks: Vec<String> = Vec::new();
    for h in scope.entities(d) {
        let Some(EntityType::Insert(ins)) = d.doc.get_entity(h) else {
            continue;
        };
        let name = effective_block_name(&d.doc, &ins.block_name);
        if !o.block_matches(&blocks, &name) {
            continue;
        }
        if !matched_blocks.contains(&ins.block_name) {
            matched_blocks.push(ins.block_name.clone());
        }
        result.attributes += ins.attributes.len();
        let insert_locked = on_locked_layer(d.doc.get_entity(h).expect("insert"), &locked);
        // New values per attribute, with its style for realigning.
        let mut new: Vec<Option<(String, String)>> = Vec::new();
        for a in &ins.attributes {
            let take = AttributeOptions::tag_matches(&tags, &a.tag)
                && (o.invisible || !a.flags.invisible)
                && (o.constant || !a.flags.constant);
            new.push(
                take.then(|| r.apply(a.get_value()))
                    .flatten()
                    .map(|v| (v, a.text_style.clone())),
            );
        }
        if new.iter().all(Option::is_none) {
            continue;
        }
        let attribute_layers: Vec<String> = ins.attributes.iter().map(|a| a.common.layer.to_lowercase()).collect();
        let fonts: Vec<_> = new
            .iter()
            .map(|n| n.as_ref().and_then(|(_, style)| d.font_of(style)))
            .collect();
        let Some(EntityType::Insert(ins)) = d.doc.get_entity_mut(h) else {
            continue;
        };
        for (k, a) in ins.attributes.iter_mut().enumerate() {
            let Some((value, _)) = new[k].take() else { continue };
            if insert_locked || locked.contains(&attribute_layers[k]) {
                result.locked += 1;
                continue;
            }
            a.set_value(value);
            if !place_attribute(a, fonts[k].as_deref()) {
                result.unplaced += 1;
            }
            result.changed += 1;
        }
    }
    if o.constant {
        result.changed += replace_constant_definitions(d, &matched_blocks, &tags, r);
    }
    result
}

/// Constant attributes are no part of a reference; their value is the
/// definition's. Change it in the definitions of the blocks found.
fn replace_constant_definitions(d: &mut Drawing, blocks: &[String], tags: &[String], r: &Replacer) -> usize {
    let mut handles = Vec::new();
    for name in blocks {
        if let Some(rec) = d.doc.block_records.get(name) {
            handles.extend(rec.entity_handles.iter().copied());
        }
    }
    let mut changed = 0;
    for h in handles {
        let new = match d.doc.get_entity(h) {
            Some(EntityType::AttributeDefinition(a))
                if a.flags.constant && AttributeOptions::tag_matches(tags, &a.tag) =>
            {
                r.apply(&a.default_value)
            }
            _ => None,
        };
        let Some(new) = new else { continue };
        if let Some(EntityType::AttributeDefinition(a)) = d.doc.get_entity_mut(h) {
            a.default_value = new;
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use document::types::Vector3;

    fn values(d: &Drawing) -> Vec<(String, String)> {
        d.doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Insert(i) => Some(i),
                _ => None,
            })
            .flat_map(|i| i.attributes.iter().map(|a| (a.tag.clone(), a.value.clone())))
            .collect()
    }

    fn run(d: &mut Drawing, o: &AttributeOptions) -> AttributeResult {
        replace_attributes(d, o, &o.replacer().unwrap())
    }

    #[test]
    fn empty_search_overwrites_visible_values_of_the_tag() {
        let mut d = Drawing::from_document(sample::drawing());
        let o = AttributeOptions {
            enabled: true,
            tags: "project".into(),
            replace: "New".into(),
            ..AttributeOptions::default()
        };
        let res = run(&mut d, &o);
        assert_eq!(res, AttributeResult { changed: 1, attributes: 3, ..AttributeResult::default() });
        assert_eq!(values(&d)[0], ("PROJECT".into(), "New".into()));
    }

    #[test]
    fn invisible_only_on_request_and_block_filter() {
        let mut d = Drawing::from_document(sample::drawing());
        let mut o = AttributeOptions {
            enabled: true,
            search: "e".into(),
            replace: "E".into(),
            ..AttributeOptions::default()
        };
        assert_eq!(run(&mut d, &o).changed, 1); // "Sample project"; HIDDEN invisible, DATE has no e
        o.invisible = true;
        assert_eq!(run(&mut d, &o).changed, 1); // "secret"
        assert_eq!(values(&d)[2].1, "sEcrEt");
        o.blocks = "OTHER;ITL".into(); // part of TITLE
        o.search = "E".into();
        o.replace = "e".into();
        o.case_sensitive = true;
        assert_eq!(run(&mut d, &o).changed, 2);
        o.blocks = "T?TLE".into();
        assert_eq!(run(&mut d, &o).changed, 0);
        o.blocks = "XYZ".into();
        assert_eq!(run(&mut d, &o).attributes, 0);
    }

    #[test]
    fn nested_and_layouts_only_on_request() {
        let mut d = Drawing::from_document(sample::drawing());
        // A reference of TITLE inside another block.
        sample::add_block(&mut d.doc, "FRAME", &[]);
        let frame = d.doc.block_records.get("FRAME").unwrap().handle;
        let mut ins = document::entities::Insert::new("TITLE", Vector3::ZERO);
        ins.attributes.push(document::entities::AttributeEntity::simple("PROJECT", "Inner"));
        ins.common.owner_handle = frame;
        d.doc.add_entity(EntityType::Insert(ins)).unwrap();
        let mut o = AttributeOptions {
            enabled: true,
            tags: "PROJECT".into(),
            replace: "X".into(),
            ..AttributeOptions::default()
        };
        assert_eq!(run(&mut d, &o).changed, 1);
        o.nested = true;
        o.replace = "Y".into();
        assert_eq!(run(&mut d, &o).changed, 2);
    }

    #[test]
    fn constant_attributes_change_in_the_definition() {
        let mut d = Drawing::from_document(sample::drawing());
        sample::add_block(&mut d.doc, "LOGO", &[("FIRM", "Old Ltd", false, true)]);
        sample::insert(&mut d.doc, "LOGO", Vector3::ZERO, &[]);
        let mut o = AttributeOptions {
            enabled: true,
            search: "Old".into(),
            replace: "New".into(),
            ..AttributeOptions::default()
        };
        assert_eq!(run(&mut d, &o).changed, 0);
        o.constant = true;
        assert_eq!(run(&mut d, &o).changed, 1);
        let def = d
            .doc
            .entities()
            .find_map(|e| match e {
                EntityType::AttributeDefinition(a) if a.tag == "FIRM" => Some(a.default_value.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(def, "New Ltd");
    }
}
