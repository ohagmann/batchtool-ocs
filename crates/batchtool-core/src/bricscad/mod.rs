//! What batchTool needs from the objects of parametric blocks: the name of
//! the block an anonymous copy (`*U…`) was made from.
//!
//! BricsCAD keeps the parameters of a block in objects of its own under
//! `BDM_DATABASE` in the block's extension dictionary. The
//! `BdmDbPersIdManager` (`PERSIDMANAGER`) of a copy names the block it was
//! made from (`original.block`). Dynamic blocks of other programs are
//! recognised by the drawing model itself. Taken over from openCirt.

use document::objects::ObjectType;
use document::{Document, EntityType, Handle};

mod record;

/// The name the property "EffectiveName" of a block reference shows: for an
/// anonymous copy of a parametric or dynamic block the name of the block it
/// was made from, otherwise its own.
pub fn effective_name(doc: &Document, insert: Handle) -> Option<String> {
    let Some(EntityType::Insert(ins)) = doc.get_entity(insert) else {
        return None;
    };
    Some(effective_block_name(doc, &ins.block_name))
}

/// [`effective_name`] for a block name.
pub fn effective_block_name(doc: &Document, block_name: &str) -> String {
    if !block_name.starts_with('*') {
        return block_name.to_owned();
    }
    let Some(block) = doc.block_records.get(block_name).map(|r| r.handle) else {
        return block_name.to_owned();
    };
    let origin = origin_block(doc, block).or_else(|| {
        doc.dynamic_block_definition(block)
            .filter(|&definition| definition != block)
    });
    origin
        .and_then(|h| doc.block_records.iter().find(|r| r.handle == h))
        .map(|r| r.name.clone())
        .unwrap_or_else(|| block_name.to_owned())
}

/// The block BricsCAD made the copy `block` from.
fn origin_block(doc: &Document, block: Handle) -> Option<Handle> {
    let manager = database_entry(doc, block, "PERSIDMANAGER")?;
    let origin = properties(doc, manager)?.get("original.block")?.object()?;
    (!origin.is_null() && origin != block).then_some(origin)
}

fn database_entry(doc: &Document, owner: Handle, key: &str) -> Option<Handle> {
    let dictionary = |h: Handle| match doc.objects.get(&h)? {
        ObjectType::Dictionary(w) => Some(w),
        _ => None,
    };
    let extension = dictionary(doc.extension_dictionary_handle(owner)?)?;
    dictionary(extension.get("BDM_DATABASE")?)?.get(key)
}

fn properties(doc: &Document, h: Handle) -> Option<record::Properties> {
    let ObjectType::Unknown {
        type_name,
        raw_dwg_data: Some(data),
        raw_dwg_handle_bits,
        raw_dwg_version: Some(version),
        ..
    } = doc.objects.get(&h)?
    else {
        return None;
    };
    match record::decode(type_name, data, *raw_dwg_handle_bits, *version)?.body {
        record::Body::Properties(p) => Some(p),
        _ => None,
    }
}
