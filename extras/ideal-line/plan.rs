use super::{
    Result,
    mesh::{Mesh, V},
};
const STEP: f64 = 0.75;
type Hit = (f64, usize);
pub struct Route {
    pub points: Vec<[f32; 4]>,
    pub bank: Vec<[f32; 2]>,
}
fn road(country: &str, m: usize) -> bool {
    if matches!(m, 132 | 133 | 118 | 119 | 150) {
        return true;
    }
    match country {
        "AUS" => matches!(m, 161..=163 | 181 | 189 | 131 | 152 | 141 | 155 | 138),
        "FIN" => matches!(m, 127 | 128 | 154 | 155 | 141 | 153 | 147),
        "GRE" => matches!(m, 164..=169 | 131 | 141 | 152),
        "JAP" => matches!(m, 115 | 116 | 141),
        "UK" => matches!(m, 114 | 115 | 127 | 129 | 141 | 152 | 125),
        "SWE" => matches!(m, 100..=103 | 105 | 107 | 109 | 141 | 188),
        "USA" => matches!(m, 115 | 125 | 129 | 131 | 140 | 152 | 166 | 178),
        "SPA" => matches!(m, 152 | 178 | 181 | 182 | 131 | 138 | 140),
        _ => false,
    }
}
fn grip(country: &str, m: usize) -> f64 {
    match (country, m) {
        ("UK" | "USA", 115) => 0.94,
        ("UK", _) => 0.75,
        ("USA", _) => 0.80,
        ("SPA", 181 | 182) => 0.81,
        ("SPA", _) => 1.,
        ("JAP", 141) => 0.72,
        ("JAP", _) => 0.81,
        ("GRE", _) => 0.73,
        ("SWE", 105 | 107) => 0.53,
        ("SWE", _) => 0.59,
        ("FIN", _) => 0.79,
        _ => 0.78,
    }
}
fn smooth(x: &[f64], radius: usize) -> Vec<f64> {
    (0..x.len())
        .map(|i| {
            let a = i.saturating_sub(radius);
            let b = (i + radius + 1).min(x.len());
            x[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect()
}
// Use cubic Hermite interpolation at sparse markers, then re-sample the
// optimized line by distance so preview and braking use the same units.
fn sample(path: &[V], cubic: bool) -> Result<Vec<V>> {
    if path.len() < 3 {
        return Err("empty path".into());
    }
    let mut out = Vec::new();
    let mut dist = 0.;
    for i in 1..path.len() {
        let a = path[i - 1];
        let b = path[i];
        let len = (b - a).len();
        if len < 1e-7 {
            continue;
        }
        let before = path[i.saturating_sub(2)];
        let after = path[(i + 1).min(path.len() - 1)];
        let u = (b - before) * (len / (len + (a - before).len()));
        let v = (after - a) * (len / (len + (after - b).len()));
        while dist < len {
            let t = dist / len;
            out.push(if cubic {
                a + (b - a) * (t * t * (3. - 2. * t)) + u * (t * (1. - t).powi(2))
                    - v * (t * t * (1. - t))
            } else {
                a + (b - a) * t
            });
            if out.len() > 15800 {
                return Err("path too long".into());
            }
            dist += STEP;
        }
        dist -= len;
    }
    if out.len() < 200 {
        return Err("path too short".into());
    }
    Ok(out)
}
// A bridge and the road below can both intersect a vertical ray.
// Pick a continuous sequence of decks, then interpolate small mesh holes.
fn heights(rows: &[Vec<Hit>], country: &str) -> Result<Vec<f64>> {
    let mut last = None;
    let mut costs = Vec::<f64>::new();
    let mut links = Vec::new();
    for (i, hits) in rows.iter().enumerate() {
        if hits.is_empty() {
            continue;
        }
        let mut next = Vec::new();
        let mut links_here = Vec::new();
        for &(y, m) in hits {
            let (key, cost) = if let Some(j) = last {
                let prev: &Vec<Hit> = &rows[j];
                prev.iter()
                    .enumerate()
                    .map(|(k, &(h, _))| (k, costs[k] + (h - y).powi(2) / (i - j) as f64))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap()
            } else {
                (0, 0.)
            };
            links_here.push(key);
            next.push(cost + if road(country, m) { 0. } else { 0.1 });
        }
        links.push((i, links_here));
        last = Some(i);
        costs = next;
    }
    let mut k = costs
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .ok_or("no road")?
        .0;
    let mut y = vec![0.; rows.len()];
    let mut to = rows.len();
    for (i, prev) in links.into_iter().rev() {
        let h = rows[i][k].0;
        for j in i..to {
            y[j] = if to == rows.len() {
                h
            } else {
                h + (y[to] - h) * (j - i) as f64 / (to - i) as f64
            }
        }
        k = prev[k];
        to = i;
    }
    let first = y[to];
    y[..to].fill(first);
    Ok(y)
}
fn normal(p: &[V], i: usize) -> V {
    (p[(i + 4).min(p.len() - 1)] - p[i.saturating_sub(4)]).normal()
}
fn hit(mesh: &Mesh, c: &str, p: V, h: f64) -> Option<Hit> {
    mesh.hits(p)
        .filter(|&(y, m)| road(c, m) && (y - h).abs() < 0.6)
        .min_by(|a, b| (a.0 - h).abs().total_cmp(&(b.0 - h).abs()))
}
// Minimize bending energy with projected gradient steps. Each point moves
// along its own road normal and stays in the connected drivable band.
fn optimize(mesh: &Mesh, c: &str, p: &[V], h: &[f64], closed: bool) -> Vec<V> {
    let n = p.len();
    let mut bound = Vec::new();
    for i in 0..n {
        let side = normal(p, i);
        let width = |sign: f64| {
            let w = (1..=18)
                .take_while(|k| {
                    hit(mesh, c, p[i] + side * (sign * 0.25 * (*k as f64)), h[i]).is_some()
                })
                .count();
            (w as f64 * 0.25 - 1.88).clamp(0., 2.45)
        };
        bound.push((side, -width(-1.), width(1.)));
    }
    let mut line = p.to_vec();
    let mut velocity = vec![0.; n];
    let mut offset = vec![0.; n];
    for _ in 0..160 {
        for i in 2..n - 2 {
            let (side, left, right) = bound[i];
            let bend = line[i] * 6. - (line[i - 1] + line[i + 1]) * 4. + line[i - 2] + line[i + 2];
            let grad = bend.dot(side) + 0.00004 * offset[i];
            velocity[i] = 0.94 * velocity[i] - 0.10 * grad;
            offset[i] = (offset[i] + velocity[i]).clamp(left, right);
        }
        for i in 0..n {
            line[i] = p[i] + bound[i].0 * offset[i]
        }
    }
    let delta = smooth(&smooth(&offset, 3), 3);
    for i in 0..n {
        let (side, l, r) = bound[i];
        let scale = if closed {
            (i.min(n - 1 - i) as f64 / 26.).min(1.)
        } else {
            1.
        };
        line[i] = p[i] + side * (scale * delta[i].clamp(l, r));
    }
    line
}
// Speed squared makes the cost of climbing and the braking distance additive.
fn speed(p: &[V], h: &[f64], mu: &[f64], closed: bool) -> Vec<f64> {
    let n = p.len();
    let mu = smooth(mu, 7);
    let y = smooth(h, 4);
    let idx = |i: isize| {
        if closed {
            i.rem_euclid(n as isize) as usize
        } else {
            i.clamp(0, n as isize - 1) as usize
        }
    };
    let dir = |i: isize| (p[idx(i + 5)] - p[idx(i - 5)]).normal();
    let mut limits = Vec::new();
    for (i, &grip) in mu.iter().enumerate() {
        let a = dir(i as isize - 3);
        let b = dir(i as isize + 3);
        let curvature = a.cross(b).atan2(a.dot(b)).abs() / (6. * STEP);
        limits.push(20. * grip / curvature.max(0.0001));
    }
    let mut w: Vec<_> = limits.iter().map(|&s| s.min(54. * 54.)).collect();
    let end = if closed { n } else { n - 1 };
    for _ in 0..4 {
        let rem: Vec<_> = (0..n)
            .map(|i| 14. * mu[i] * (1. - (w[i] / limits[i]).powi(2)).max(0.12).sqrt())
            .collect();
        for i in (0..end).rev() {
            let j = (i + 1) % n;
            w[i] = w[i]
                .min(w[j] + 2. * (STEP * rem[j] + 9.81 * (y[j] - y[i])))
                .max(1.);
        }
        for i in 0..end {
            let j = (i + 1) % n;
            let v = w[i].sqrt();
            let drive = (8.6 - 0.157 * v + 1.3 * (12. - v).max(0.)).clamp(1.35, 14.);
            w[j] = w[j]
                .min(w[i] + 2. * (STEP * drive.min(rem[i]) - 9.81 * (y[i] - y[j])))
                .max(1.);
        }
    }
    w.iter().map(|v| v.sqrt()).collect()
}
pub fn generate(mesh: &Mesh, markers: &[V], country: &str, closed: bool) -> Result<Route> {
    let mut p = sample(markers, true)?;
    let rows: Vec<Vec<Hit>> = p.iter().map(|&v| mesh.hits(v).take(8).collect()).collect();
    let on = |r: &Vec<Hit>| r.iter().any(|&(_, m)| road(country, m));
    let start = rows.iter().position(on).ok_or("no road material")?;
    let mut end = rows.iter().rposition(on).unwrap() + 1;
    // Some post-finish markers run beyond the usable mesh and touch it
    // again briefly. Keep the continuous part of the run-out.
    if !closed {
        if end > start + 200 {
            let tail = end - 100;
            if let Some(gap) = rows[tail..end]
                .windows(4)
                .position(|r| r.iter().all(Vec::is_empty))
            {
                end = tail + gap;
            }
        }
    }
    if closed && (start != 0 || end != p.len()) {
        return Err("open circuit".into());
    }
    p = p[start..end].to_vec();
    if p.len() < 200 {
        return Err("no continuous path".into());
    }
    let h = heights(&rows[start..end], country)?;
    let mut q = optimize(mesh, country, &p, &h, closed);
    if closed {
        q.push(q[0])
    }
    let mut line = sample(&q, false)?;
    if closed && (line[0] - *line.last().unwrap()).len() < 0.375 {
        line.pop();
    }
    // End the preview before an open run-out narrows below the car width.
    if !closed && line.len() > 250 {
        let tail = line.len() - 40;
        for i in tail..line.len() {
            let side = normal(&line, i);
            if [-1.22, 0., 1.22].iter().any(|&offset| {
                !mesh
                    .hits(line[i] + side * offset)
                    .any(|(_, m)| road(country, m))
            }) {
                line.truncate(i);
                break;
            }
        }
    }
    let hits: Vec<Vec<_>> = line
        .iter()
        .map(|&v| mesh.hits(v).take(8).collect())
        .collect();
    let y = heights(&hits, country)?;
    let mut mu = Vec::new();
    let mut bank = Vec::new();
    for (i, &pt) in line.iter().enumerate() {
        let height = y[i];
        let mat = hit(mesh, country, pt, height).map_or(0, |a| a.1);
        mu.push(grip(country, mat));
        let side = normal(&line, i);
        bank.push([-0.5, 0.5].map(|x| {
            hit(mesh, country, pt + side * x, height).map_or(0., |a| (a.0 - height) as f32)
        }));
    }
    if y.windows(2).any(|w| (w[1] - w[0]).abs() > 0.65) {
        return Err("discontinuous road height".into());
    }
    let v = speed(&line, &y, &mu, closed);
    let points = line
        .iter()
        .zip(y)
        .zip(v)
        .map(|((&V(x, z), h), v)| [x as f32, h as f32, z as f32, v as f32])
        .collect();
    Ok(Route { points, bank })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_does_not_drop() {
        let r = vec![
            vec![(6., 115)],
            vec![(0., 115), (6., 115)],
            vec![],
            vec![(6., 115)],
        ];
        assert_eq!(heights(&r, "JAP").unwrap(), [6.; 4]);
    }
    #[test]
    fn brakes_before_turn() {
        let p: Vec<_> = (0..200)
            .map(|i| V(i.min(100) as f64 * STEP, (i - 100).max(0) as f64 * STEP))
            .collect();
        let v = speed(&p, &[0.; 200], &[0.8; 200], false);
        assert!(v[20] > v[70] && v[70] > v[100] && v[160] > v[100]);
    }
}
