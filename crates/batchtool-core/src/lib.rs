//! batchTool: batch processing of DWG files without a CAD user interface.
//!
//! The work for each drawing (texts, attribute values, layers) happens here,
//! on the drawing model of Open CAD Studio; the plugin crate only asks, starts
//! and reports. Everything here can run and be tested without the editor.

pub mod i18n;

pub mod attributes;
pub mod bricscad;
pub mod drawing;
pub mod files;
pub mod fonts;
pub mod job;
pub mod layers;
pub mod mtext;
pub mod pattern;
pub mod replace;
pub mod sample;
pub mod scope;
pub mod scripts;
pub mod text;
