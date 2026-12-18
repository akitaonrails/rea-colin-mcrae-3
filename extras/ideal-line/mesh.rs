//! Read just the centre markers and collision mesh from a player's BGX.
use super::Result;
use std::collections::HashMap;
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default)]
pub struct V(pub f64, pub f64);
impl Add for V {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        V(self.0 + r.0, self.1 + r.1)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        V(self.0 - r.0, self.1 - r.1)
    }
}
impl Mul<f64> for V {
    type Output = Self;
    fn mul(self, r: f64) -> Self {
        V(self.0 * r, self.1 * r)
    }
}
impl V {
    pub fn cross(self, r: Self) -> f64 {
        self.0 * r.1 - self.1 * r.0
    }
    pub fn dot(self, r: Self) -> f64 {
        self.0 * r.0 + self.1 * r.1
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn normal(self) -> Self {
        V(-self.1, self.0) * (1. / self.len().max(1e-8))
    }
}
fn word(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes([b[i], b[i + 1]]) as usize
}
fn long(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize
}
fn coord(b: &[u8], i: usize) -> Result<f64> {
    let v = f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    if v.abs() > 100_000. || !v.is_finite() {
        return Err("invalid map coordinate".into());
    }
    Ok(v as f64)
}
fn entry<'a>(b: &'a [u8], ext: &str) -> Result<&'a [u8]> {
    if b.len() < 36 || !b.starts_with(b"BIGF") {
        return Err("invalid BIGF header".into());
    }
    let n = long(b, 4);
    let base = long(b, 8);
    if n > (b.len() - 36) / 24 || base < 36 + n * 24 {
        return Err("invalid directory".into());
    }
    for item in b[36..][..n * 24].chunks_exact(24) {
        let name = item[..16].split(|v| *v == 0).next().unwrap();
        if name
            .rsplit(|v| *v == b'.')
            .next()
            .unwrap()
            .eq_ignore_ascii_case(ext.as_bytes())
        {
            let start = base.checked_add(long(item, 20)).ok_or("bad offset")?;
            return Ok(b
                .get(start..)
                .and_then(|t| t.get(..long(item, 16)))
                .ok_or("short member")?);
        }
    }
    Err(format!("missing {ext}").into())
}
#[derive(Clone, Copy)]
struct Face {
    p: V,
    u: V,
    v: V,
    y: f64,
    dy: f64,
    dz: f64,
    det: f64,
    mat: usize,
}
fn cell(x: f64) -> i32 {
    (x / 8.).floor() as i32
}
#[derive(Default)]
pub struct Mesh {
    grid: HashMap<(i32, i32), Vec<usize>>,
    faces: Vec<Face>,
}
impl Mesh {
    pub fn read(b: &[u8]) -> Result<(Self, Vec<V>)> {
        let ca = entry(b, "CA2")?;
        if !ca.len().is_multiple_of(48) || !(4..=4096).contains(&(ca.len() / 48)) {
            return Err("invalid markers".into());
        }
        let mut path = Vec::new();
        for a in ca.chunks_exact(48) {
            let p = V(coord(a, 0)?, coord(a, 8)?);
            if path.last().is_none_or(|&q: &V| (p - q).len() > 0.03) {
                path.push(p)
            }
        }
        let nv = entry(b, "HLI")?.len() / 16;
        let hp = entry(b, "HP2")?;
        if !(3..=65535).contains(&nv) {
            return Err("invalid vertex count".into());
        }
        let tag = ((nv as u32) | 0xfcfc0000).to_le_bytes();
        let start = hp
            .windows(4)
            .position(|x| x == tag)
            .ok_or("missing vertices")?
            + 4;
        let end = start + 16 * nv;
        if hp.len() < end + 4 || word(hp, end + 2) != 0xfcfc {
            return Err("missing faces".into());
        }
        let mut vertices = Vec::new();
        for v in hp[start..end].chunks_exact(16) {
            vertices.push((V(coord(v, 0)?, coord(v, 8)?), coord(v, 4)?));
        }
        let faces = hp
            .get(end + 4..end + 4 + 8 * word(hp, end))
            .ok_or("short face list")?;
        let mut mesh = Mesh::default();
        let mut budget = 2_000_000usize;
        for face in faces.chunks_exact(8) {
            let at = |i| {
                vertices
                    .get(word(face, i))
                    .copied()
                    .ok_or("bad triangle index")
            };
            let (p, y) = at(0)?;
            let (q, h) = at(2)?;
            let (r, k) = at(4)?;
            let u = q - p;
            let v = r - p;
            let det = u.cross(v);
            if det.abs() < 1e-5 {
                continue;
            }
            let id = mesh.faces.len();
            mesh.faces.push(Face {
                p,
                u,
                v,
                det,
                y,
                dy: h - y,
                dz: k - y,
                mat: word(face, 6),
            });
            for x in cell(p.0.min(q.0).min(r.0))..=cell(p.0.max(q.0).max(r.0)) {
                for z in cell(p.1.min(q.1).min(r.1))..=cell(p.1.max(q.1).max(r.1)) {
                    budget = budget.checked_sub(1).ok_or("oversized mesh")?;
                    mesh.grid.entry((x, z)).or_default().push(id)
                }
            }
        }
        Ok((mesh, path))
    }
    pub fn hits(&self, p: V) -> impl Iterator<Item = (f64, usize)> + '_ {
        self.grid
            .get(&(cell(p.0), cell(p.1)))
            .into_iter()
            .flatten()
            .filter_map(move |&id| {
                let f = self.faces[id];
                let d = p - f.p;
                let a = d.cross(f.v) / f.det;
                let b = f.u.cross(d) / f.det;
                (a >= -1e-5 && b >= -1e-5 && a + b <= 1.00001)
                    .then_some((f.y + f.dy * a + f.dz * b, f.mat))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_files_fail_cleanly() {
        for len in 0..130 {
            let mut data = vec![255; len];
            if len >= 4 {
                data[..4].copy_from_slice(b"BIGF")
            }
            assert!(Mesh::read(&data).is_err());
        }
    }
    #[test]
    fn slope_and_boundary() {
        let mut mesh = Mesh::default();
        mesh.faces.push(Face {
            p: V(0., 0.),
            u: V(2., 0.),
            v: V(0., 2.),
            det: 4.,
            y: 1.,
            dy: 2.,
            dz: 4.,
            mat: 1,
        });
        mesh.grid.insert((0, 0), vec![0]);
        assert_eq!(mesh.hits(V(1., 1.)).next(), Some((4., 1)));
        assert_eq!(mesh.hits(V(2., 2.)).next(), None);
    }
}
