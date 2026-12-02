//! Small synthetic drawings for tests and for trying the plugin out.
//!
//! Everything here is made up: no drawing of a real project is needed to test
//! batchTool, and none belongs in this repository.

use document::entities::{
    AttributeDefinition, AttributeEntity, EntityType, Insert, Line, MText, Text,
};
use document::tables::{BlockRecord, Layer};
use document::types::{Color, DxfVersion, Vector3};
use document::{Document, DwgWriter, Handle};

/// Size of the block definitions made here (a title block frame).
const BLOCK_W: f64 = 70.0;
const BLOCK_H: f64 = 25.0;

/// Where attribute `i` of such a block sits, from its base point.
fn attribute_offset(i: usize) -> Vector3 {
    Vector3::new(3.0, BLOCK_H - 7.5 * (i as f64 + 1.0), 0.0)
}

fn line(
    doc: &mut Document,
    from: (f64, f64),
    to: (f64, f64),
    layer: &str,
    owner: Option<Handle>,
) -> Handle {
    let mut l = Line::from_points(
        Vector3::new(from.0, from.1, 0.0),
        Vector3::new(to.0, to.1, 0.0),
    );
    l.common.layer = layer.to_owned();
    if let Some(o) = owner {
        l.common.owner_handle = o;
    }
    doc.add_entity(EntityType::Line(l)).expect("line")
}

fn rectangle(doc: &mut Document, w: f64, h: f64, layer: &str, owner: Option<Handle>) {
    let c = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    for i in 0..4 {
        line(doc, c[i], c[(i + 1) % 4], layer, owner);
    }
}

/// Add a block definition `name`: a frame and the given attribute
/// definitions `(tag, default, invisible, constant)`.
pub fn add_block(doc: &mut Document, name: &str, attdefs: &[(&str, &str, bool, bool)]) -> Handle {
    let mut record = BlockRecord::new(name);
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let owner = record.handle;
    doc.block_records.add(record).expect("new block");
    rectangle(doc, BLOCK_W, BLOCK_H, "0", Some(owner));
    for (i, (tag, default, invisible, constant)) in attdefs.iter().enumerate() {
        let mut d = AttributeDefinition::simple(*tag);
        d.default_value = (*default).to_owned();
        d.flags.invisible = *invisible;
        d.flags.constant = *constant;
        d.insertion_point = attribute_offset(i);
        d.height = 3.5;
        d.common.owner_handle = owner;
        doc.add_entity(EntityType::AttributeDefinition(d))
            .expect("attdef");
    }
    owner
}

/// Insert block `name` in model space with attributes `(tag, value,
/// invisible)`, placed as in [`add_block`].
pub fn insert(
    doc: &mut Document,
    name: &str,
    at: Vector3,
    attributes: &[(&str, &str, bool)],
) -> Handle {
    let mut ins = Insert::new(name, at);
    for (i, (tag, value, invisible)) in attributes.iter().enumerate() {
        let mut a = AttributeEntity::simple(*tag, *value);
        a.flags.invisible = *invisible;
        let o = attribute_offset(i);
        a.insertion_point = Vector3::new(at.x + o.x, at.y + o.y, at.z);
        a.alignment_point = a.insertion_point;
        a.height = 3.5;
        ins.attributes.push(a);
    }
    doc.add_entity(EntityType::Insert(ins)).expect("insert")
}

pub fn text(doc: &mut Document, value: &str, layer: &str, at: Vector3, height: f64) -> Handle {
    let mut t = Text::new();
    t.value = value.to_owned();
    t.insertion_point = at;
    t.height = height;
    t.common.layer = layer.to_owned();
    doc.add_entity(EntityType::Text(t)).expect("text")
}

pub fn mtext(
    doc: &mut Document,
    value: &str,
    layer: &str,
    at: Vector3,
    height: f64,
    width: f64,
) -> Handle {
    let mut m = MText::new();
    m.value = value.to_owned();
    m.insertion_point = at;
    m.height = height;
    m.rectangle_width = width;
    m.common.layer = layer.to_owned();
    doc.add_entity(EntityType::MText(Box::new(m)))
        .expect("mtext")
}

pub fn layer(doc: &mut Document, name: &str, color: u8) {
    let mut l = Layer::new(name);
    l.color = Color::Index(color);
    l.handle = doc.allocate_handle();
    doc.layers.add(l).expect("new layer");
}

/// A drawing with a bit of everything batchTool works on: a small floor
/// plan (six wall lines on WALLS), two texts and a heading on TEXTS, an
/// empty layer and a title block with three attributes (one invisible).
pub fn drawing() -> Document {
    let mut doc = Document::with_version(DxfVersion::AC1032);
    layer(&mut doc, "WALLS", 1);
    layer(&mut doc, "TEXTS", 3);
    layer(&mut doc, "EMPTY", 5);
    rectangle(&mut doc, 160.0, 100.0, "WALLS", None);
    line(&mut doc, (80.0, 0.0), (80.0, 100.0), "WALLS", None);
    line(&mut doc, (80.0, 50.0), (160.0, 50.0), "WALLS", None);
    text(
        &mut doc,
        "Room 101",
        "TEXTS",
        Vector3::new(22.0, 47.0, 0.0),
        5.0,
    );
    text(
        &mut doc,
        "room 102 and Room 103",
        "TEXTS",
        Vector3::new(86.0, 73.0, 0.0),
        3.5,
    );
    mtext(
        &mut doc,
        "Plan {\\fArial|b1;Room} overview",
        "TEXTS",
        Vector3::new(0.0, 118.0, 0.0),
        6.0,
        160.0,
    );
    add_block(
        &mut doc,
        "TITLE",
        &[
            ("PROJECT", "", false, false),
            ("DATE", "", false, false),
            ("HIDDEN", "", true, false),
        ],
    );
    insert(
        &mut doc,
        "TITLE",
        Vector3::new(175.0, 0.0, 0.0),
        &[
            ("PROJECT", "Sample project", false),
            ("DATE", "2026-01-01", false),
            ("HIDDEN", "secret", true),
        ],
    );
    doc
}

/// Write [`drawing`] as DWG to `path`.
pub fn write_drawing(path: &std::path::Path) -> Result<(), String> {
    let bytes = DwgWriter::write_to_vec(&drawing()).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Drawing;

    #[test]
    fn sample_drawing_survives_a_dwg_round_trip() {
        let dir = std::env::temp_dir().join(format!("batchtool-sample-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.dwg");
        write_drawing(&path).unwrap();
        let d = Drawing::read(&path).unwrap();
        let texts: Vec<String> = d
            .doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Text(t) => Some(t.value.clone()),
                EntityType::MText(m) => Some(m.value.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.len(), 3, "{texts:?}");
        let ins = d
            .doc
            .entities()
            .find_map(|e| match e {
                EntityType::Insert(i) => Some(i.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(ins.block_name, "TITLE");
        assert_eq!(ins.attributes.len(), 3);
        assert!(ins.attributes[2].flags.invisible);
        assert!(d.doc.layers.get("EMPTY").is_some());
        let block = d.doc.block_records.get("TITLE").unwrap();
        assert_eq!(block.entity_handles.len(), 7);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
