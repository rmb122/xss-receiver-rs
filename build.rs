use std::{env, error::Error, fs::File, io, path::PathBuf};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=skills/xss-receiver");

    let output = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"))
        .join("xss-receiver-skill.zip");
    let mut archive = ZipWriter::new(File::create(output)?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for name in ["SKILL.md", "admin-api.md", "script-engine.md"] {
        archive.start_file(format!("xss-receiver/{name}"), options)?;
        let mut source = File::open(format!("skills/xss-receiver/{name}"))?;
        io::copy(&mut source, &mut archive)?;
    }
    archive.finish()?;
    Ok(())
}
