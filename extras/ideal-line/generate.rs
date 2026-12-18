//! Standalone, optional generator. Never write into the source game.
mod mesh;
mod plan;
use std::{env, fs, io::Write, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn country(id: &str) -> Option<&str> {
    for c in ["AUS", "JAP", "FIN", "GRE", "UK", "USA", "SWE", "SPA"] {
        if let Some(t) = id.strip_prefix(c) {
            if matches!(t.as_bytes(), [b'1'..=b'3', b'1'..=b'6'] | b"SSS" | b"SHK") {
                return Some(c);
            }
        }
    }
    None
}

fn write<const N: usize>(path: &Path, rows: &[[f32; N]]) -> Result<()> {
    let mut file = std::io::BufWriter::new(fs::File::create_new(path)?);
    for value in rows.iter().flatten() {
        file.write_all(&value.to_le_bytes())?
    }
    file.flush()?;
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let (Some(src), Some(dst), None) = (args.next(), args.next(), args.next()) else {
        return Err("usage: generate TRACKS NEW_OUTPUT_FOLDER".into());
    };
    let src = fs::canonicalize(src)?;
    let dst = Path::new(&dst);
    let parent = fs::canonicalize(
        dst.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let game = src
        .parent()
        .and_then(Path::parent)
        .ok_or("pass the game's Data/Tracks directory")?;
    if parent.starts_with(game) {
        return Err("choose an output folder outside the game".into());
    }
    let mut items = Vec::new();
    for folder in fs::read_dir(&src)? {
        let folder = folder?;
        if !folder.file_type()?.is_dir() {
            continue;
        }
        for file in fs::read_dir(folder.path())? {
            let file = file?;
            if !file.file_type()?.is_file() {
                continue;
            }
            let path = file.path();
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bgx"))
            {
                continue;
            }
            let id = path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .to_ascii_uppercase();
            if country(&id).is_some() {
                items.push((id, path))
            }
        }
    }
    if items.is_empty() {
        return Err("no numbered, shakedown or super special stages found".into());
    }
    items.sort();
    fs::create_dir(dst)?;
    for (id, path) in &items {
        if fs::metadata(path)?.len() > 64 * 1024 * 1024 {
            return Err("unexpected BGX size".into());
        }
        let data = fs::read(path)?;
        let (mesh, markers) = mesh::Mesh::read(&data).map_err(|e| format!("{id}: {e}"))?;
        let r = plan::generate(&mesh, &markers, country(id).unwrap(), id.ends_with("SSS"))
            .map_err(|e| format!("{id}: {e}"))?;
        write(&dst.join(format!("{id}.bin")), &r.points)?;
        write(&dst.join(format!("{id}.bank")), &r.bank)?;
        println!("{id} {}", r.points.len());
    }
    println!("Generated {} routes.", items.len());
    Ok(())
}
#[test]
fn excludes_cutscenes() {
    assert_eq!(country("UK21"), Some("UK"));
    assert_eq!(country("AUSSSS"), Some("AUS"));
    assert_eq!(country("SWESHK"), Some("SWE"));
    assert_eq!(country("SPAINT"), None);
    assert_eq!(country("../SPA11"), None);
}
