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

fn run(src: &Path, dst: &Path) -> Result<()> {
    let src = fs::canonicalize(src)?;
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

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let (Some(src), Some(dst), None) = (args.next(), args.next(), args.next()) else {
        return Err("usage: generate TRACKS NEW_OUTPUT_FOLDER".into());
    };
    run(Path::new(&src), Path::new(&dst))
}
#[test]
fn excludes_cutscenes() {
    assert_eq!(country("UK21"), Some("UK"));
    assert_eq!(country("AUSSSS"), Some("AUS"));
    assert_eq!(country("SWESHK"), Some("SWE"));
    assert_eq!(country("SPAINT"), None);
    assert_eq!(country("../SPA11"), None);
}
#[test]
fn synthetic_bgx_round_trip_and_output_guard() {
    let mut ca2 = Vec::new();
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    let steps = 50usize;
    for i in 0..=steps {
        let s = i as f32 * 5.0;
        let (x, z, nx, nz) = if i <= 25 {
            (s, 0.0f32, 0.0f32, 1.0f32)
        } else {
            (125.0f32, s - 125.0, -1.0f32, 0.0f32)
        };
        let mut marker = [0u8; 48];
        marker[0..4].copy_from_slice(&x.to_le_bytes());
        marker[8..12].copy_from_slice(&z.to_le_bytes());
        ca2.extend_from_slice(&marker);
        for side in [-5.0f32, 5.0f32] {
            let mut v = [0u8; 16];
            v[0..4].copy_from_slice(&(x + nx * side).to_le_bytes());
            v[4..8].copy_from_slice(&0.0f32.to_le_bytes());
            v[8..12].copy_from_slice(&(z + nz * side).to_le_bytes());
            verts.extend_from_slice(&v);
        }
        if i > 0 {
            let b = ((i - 1) * 2) as u16;
            for tri in [[b, b + 1, b + 2], [b + 1, b + 3, b + 2]] {
                faces.extend_from_slice(&tri[0].to_le_bytes());
                faces.extend_from_slice(&tri[1].to_le_bytes());
                faces.extend_from_slice(&tri[2].to_le_bytes());
                faces.extend_from_slice(&114u16.to_le_bytes());
            }
        }
    }
    let nv = (verts.len() / 16) as u32;
    let nf = (faces.len() / 8) as u16;
    let hli = vec![0u8; nv as usize * 16];
    let mut hp2 = Vec::new();
    hp2.extend_from_slice(&(nv | 0xfcfc_0000).to_le_bytes());
    hp2.extend_from_slice(&verts);
    hp2.extend_from_slice(&nf.to_le_bytes());
    hp2.extend_from_slice(&0xfcfcu16.to_le_bytes());
    hp2.extend_from_slice(&faces);

    let members: [(&[u8], &[u8]); 3] = [
        (b"track.CA2", &ca2),
        (b"track.HLI", &hli),
        (b"track.HP2", &hp2),
    ];
    let base = 36 + members.len() * 24;
    let mut bgx = Vec::new();
    bgx.extend_from_slice(b"BIGF");
    bgx.extend_from_slice(&(members.len() as u32).to_le_bytes());
    bgx.extend_from_slice(&(base as u32).to_le_bytes());
    bgx.resize(36, 0);
    let mut offset = 0usize;
    for (name, body) in members {
        let mut entry = [0u8; 24];
        entry[..name.len()].copy_from_slice(name);
        entry[16..20].copy_from_slice(&(body.len() as u32).to_le_bytes());
        entry[20..24].copy_from_slice(&(offset as u32).to_le_bytes());
        bgx.extend_from_slice(&entry);
        offset += body.len();
    }
    for (_, body) in members {
        bgx.extend_from_slice(body);
    }

    let root = env::temp_dir().join(format!("cmr3-ideal-line-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let tracks = root.join("game/Data/Tracks");
    fs::create_dir_all(tracks.join("UK")).unwrap();
    fs::write(tracks.join("UK/UK21.bgx"), &bgx).unwrap();
    assert!(
        run(&tracks, &root.join("game/Lines")).is_err(),
        "must refuse writing inside the game folder"
    );
    let out = root.join("out/Lines");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    run(&tracks, &out).unwrap();
    let bin_len = fs::metadata(out.join("UK21.bin")).unwrap().len();
    let bank_len = fs::metadata(out.join("UK21.bank")).unwrap().len();
    assert!(bin_len >= 200 * 16 && bin_len == bank_len * 2);
    fs::remove_dir_all(&root).unwrap();
}
