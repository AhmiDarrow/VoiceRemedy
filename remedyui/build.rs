//! Builds the shipped coach clips (`../public/coach/*.wav`) into the program.

use std::fmt::Write;
use std::path::PathBuf;

fn main() {
    let clips = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../public/coach");
    println!("cargo:rerun-if-changed={}", clips.display());
    let mut names: Vec<PathBuf> = std::fs::read_dir(&clips)
        .expect("public/coach")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "wav"))
        .collect();
    names.sort();
    let mut out = String::from("pub fn clip_bytes(key: &str) -> Option<&'static [u8]> {\n    Some(match key {\n");
    for path in names {
        let key = path.file_stem().unwrap().to_str().unwrap();
        writeln!(out, "        {key:?} => include_bytes!({:?}),", path.to_str().unwrap()).unwrap();
    }
    out.push_str("        _ => return None,\n    })\n}\n");
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("clips.rs"), out).unwrap();
}
