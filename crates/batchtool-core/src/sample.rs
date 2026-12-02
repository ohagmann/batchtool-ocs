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

/// Add a block definition `name` with a line and the given attribute
/// definitions `(tag, default, invisible, constant)`.
pub fn add_block(doc: &mut Document, name: &str, attdefs: &[(&str, &str, bool, bool)]) -> Handle {
    let mut record = BlockRecord::new(name);
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let owner = record.handle;
    doc.block_records.add(record).expect("new block");
    let mut line = Line::from_points(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    line.common.owner_handle = owner;
    let mut handles = vec![doc.add_entity(EntityType::Line(line)).expect("line")];
    for (i, (tag, default, invisible, constant)) in attdefs.iter().enumerate() {
        let mut d = AttributeDefinition::simple(*tag);
        d.default_value = (*default).to_owned();
        d.flags.invisible = *invisible;
        d.flags.constant = *constant;
        d.insertion_point = Vector3::new(0.0, -5.0 * (i as f64 + 1.0), 0.0);
        d.common.owner_handle = owner;
        handles.push(
            doc.add_entity(EntityType::AttributeDefinition(d))
                .expect("attdef"),
        );
    }
    let _ = handles;
    owner
}

/// Insert block `name` in model space with attributes `(tag, value, invisible)`.
pub fn insert(
    doc: &mut Document,
    name: &str,
    at: Vector3,
    attributes: &[(&str, &str, bool)],
) -> Handle {
    let mut ins = Insert::new(name, at);
    for (tag, value, invisible) in attributes {
        let mut a = AttributeEntity::simple(*tag, *value);
        a.flags.invisible = *invisible;
        ins.attributes.push(a);
    }
    doc.add_entity(EntityType::Insert(ins)).expect("insert")
}

pub fn text(doc: &mut Document, value: &str, layer: &str, at: Vector3) -> Handle {
    let mut t = Text::new();
    t.value = value.to_owned();
    t.insertion_point = at;
    t.height = 2.5;
    t.common.layer = layer.to_owned();
    doc.add_entity(EntityType::Text(t)).expect("text")
}

pub fn mtext(doc: &mut Document, value: &str, layer: &str, at: Vector3) -> Handle {
    let mut m = MText::new();
    m.value = value.to_owned();
    m.insertion_point = at;
    m.height = 2.5;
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

/// A drawing with a bit of everything batchTool works on.
pub fn drawing() -> Document {
    let mut doc = Document::with_version(DxfVersion::AC1032);
    layer(&mut doc, "WALLS", 1);
    layer(&mut doc, "TEXTS", 3);
    layer(&mut doc, "EMPTY", 5);
    text(&mut doc, "Room 101", "TEXTS", Vector3::new(0.0, 0.0, 0.0));
    text(
        &mut doc,
        "room 102 and Room 103",
        "TEXTS",
        Vector3::new(0.0, 10.0, 0.0),
    );
    mtext(
        &mut doc,
        "Plan {\\fArial|b1;Room} overview",
        "TEXTS",
        Vector3::new(0.0, 20.0, 0.0),
    );
    let mut wall = Line::from_points(Vector3::ZERO, Vector3::new(100.0, 0.0, 0.0));
    wall.common.layer = "WALLS".into();
    doc.add_entity(EntityType::Line(wall)).expect("wall");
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
        Vector3::new(200.0, 0.0, 0.0),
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
        assert_eq!(block.entity_handles.len(), 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
