//! Print what batchTool works on in a drawing (texts, attributes, layers):
//! `cargo run -p batchtool-core --example dump -- <drawing.dwg>…`.

use document::EntityType;

fn main() {
    for path in std::env::args().skip(1) {
        let d = match batchtool_core::drawing::Drawing::read(std::path::Path::new(&path)) {
            Ok(d) => d,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        println!("== {path} ({:?})", d.doc.version);
        let mut circles = 0;
        for e in d.doc.entities() {
            match e {
                EntityType::Text(t) => println!("TEXT  [{}] {}", t.common.layer, t.value),
                EntityType::MText(m) => println!("MTEXT [{}] {}", m.common.layer, m.value),
                EntityType::Insert(i) => {
                    for a in &i.attributes {
                        println!("ATTR  {} {}={}", i.block_name, a.tag, a.value);
                    }
                }
                EntityType::Circle(_) => circles += 1,
                _ => {}
            }
        }
        println!("CIRCLES {circles}");
        for l in d.doc.layers.iter() {
            println!(
                "LAYER {} color={:?} frozen={} off={} locked={} lt={} tr={:?}",
                l.name,
                l.color,
                l.flags.frozen,
                l.flags.off,
                l.flags.locked,
                l.line_type,
                l.transparency
            );
        }
    }
}
