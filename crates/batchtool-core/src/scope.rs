//! Where in a drawing batchTool looks: model space, the paper space layouts,
//! the block definitions.

use std::collections::HashSet;

use document::{EntityType, Handle};
use serde::{Deserialize, Serialize};

use crate::drawing::Drawing;

/// The parts of a drawing a tab works on. batchTool 2 only knew model space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scope {
    pub model_space: bool,
    /// The paper space layouts (title blocks often sit there).
    pub layouts: bool,
    /// The block definitions (what every reference of a block shows).
    pub block_definitions: bool,
}

impl Default for Scope {
    fn default() -> Self {
        Scope {
            model_space: true,
            layouts: false,
            block_definitions: false,
        }
    }
}

impl Scope {
    pub fn is_empty(&self) -> bool {
        !self.model_space && !self.layouts && !self.block_definitions
    }

    /// The handles of the entities in scope, model space first, then the
    /// layouts, then the block definitions, each in drawing order.
    pub fn entities(&self, d: &Drawing) -> Vec<Handle> {
        let mut out = Vec::new();
        let model = d.doc.header.model_space_block_handle;
        let mut records: Vec<_> = d.doc.block_records.iter().collect();
        // Model space first.
        records.sort_by_key(|r| {
            (
                r.handle != model && !r.name.eq_ignore_ascii_case("*Model_Space"),
                r.handle.value(),
            )
        });
        for r in records {
            let is_model = r.handle == model || r.name.eq_ignore_ascii_case("*Model_Space");
            let take = if is_model {
                self.model_space
            } else if r.is_layout() {
                self.layouts
            } else {
                self.block_definitions
                    && !r.flags.is_xref
                    && !r.flags.is_xref_overlay
                    && !r.flags.is_external
                    && !r.name.contains('|')
            };
            if take {
                out.extend(r.entity_handles.iter().copied());
            }
        }
        out
    }
}

/// Names of the locked layers of a drawing, in lower case. Objects on them
/// are left alone, as the editor would.
pub fn locked_layers(d: &Drawing) -> HashSet<String> {
    d.doc
        .layers
        .iter()
        .filter(|l| l.flags.locked)
        .map(|l| l.name.to_lowercase())
        .collect()
}

/// Whether an entity lies on one of `locked`.
pub fn on_locked_layer(e: &EntityType, locked: &HashSet<String>) -> bool {
    !locked.is_empty() && locked.contains(&e.common().layer.to_lowercase())
}
