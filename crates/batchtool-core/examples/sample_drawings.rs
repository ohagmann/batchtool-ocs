//! Write a folder of made-up drawings to try batchTool on:
//! `cargo run -p batchtool-core --example sample_drawings -- <folder> [count]`.

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next() else {
        eprintln!("usage: sample_drawings <folder> [count]");
        std::process::exit(2);
    };
    let count: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(5);
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).expect("folder");
    for i in 1..=count {
        let path = folder.join(format!("Sample {i:02}.dwg"));
        batchtool_core::sample::write_drawing(&path).expect("write");
        println!("{}", path.display());
    }
}
