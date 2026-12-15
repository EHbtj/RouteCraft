//! STL（押出し材の短い切れ端）から断面の輪郭を取り出す。
//! docs/aluminum-frame.md「STL取り込みの詳細設計案」の手順1〜8。

use std::collections::HashMap;

/// 座標の一致判定の許容差（mm）。
const TOL: f64 = 0.001;
/// 輪郭をつなぐときに頂点を同一視する格子（mm）。
const GRID: f64 = 1e-4;
/// 外形中心を原点へ移す閾値（mm）。
const CENTER_TOL: f64 = 0.01;
/// 断面積の照合の許容（相対）。
const AREA_TOL: f64 = 0.001;

pub type P2 = [f64; 2];

#[derive(Debug)]
pub struct Section {
    pub format: &'static str,
    pub triangles: usize,
    /// 押出し方向の軸（"X" / "Y" / "Z"）と長さ。
    pub axis: &'static str,
    pub length: f64,
    /// 外形が先頭。原点へ移動済み、余分な頂点を除去済み。
    pub loops: Vec<Vec<P2>>,
    pub vertices_before: usize,
    pub vertices_after: usize,
    pub width: f64,
    pub height: f64,
    /// 原点に合わせるために加えた移動量。
    pub offset: P2,
    pub area_loops: f64,
    pub area_volume: f64,
}

pub fn parse(bytes: &[u8]) -> Result<Section, String> {
    let (tris, format) = read_triangles(bytes)?;
    analyze(tris, format)
}

/// 三角形の並び（文書に挿入したメッシュボディなど）から断面を求める。
pub fn analyze(tris: Vec<Tri>, format: &'static str) -> Result<Section, String> {
    if tris.is_empty() {
        return Err("三角形が1枚もありません".into());
    }
    // 2. 外接範囲の最長辺を押出し方向とする。
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for t in &tris {
        for p in t {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let axis = (0..3).max_by(|&a, &b| ext[a].partial_cmp(&ext[b]).unwrap()).unwrap();
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    // 3. 押出し方向の座標は両端のどちらかだけ。
    for t in &tris {
        for p in t {
            let w = p[axis];
            if (w - lo[axis]).abs() > TOL && (hi[axis] - w).abs() > TOL {
                return Err(format!(
                    "押出し方向の途中（{:.3} mm）に頂点があります。端部加工のある形状や、軸が斜めの形状は取り込めません",
                    w - lo[axis]
                ));
            }
        }
    }
    let length = ext[axis];
    if length <= TOL {
        return Err("厚みのない形状です".into());
    }
    // 4. 一方の端面（最大側）の三角形から境界の辺を取り出し、輪郭をつなぐ。
    let key = |p: P2| ((p[0] / GRID).round() as i64, (p[1] / GRID).round() as i64);
    let mut edges: HashMap<((i64, i64), (i64, i64)), (usize, P2, P2)> = HashMap::new();
    for t in &tris {
        if t.iter().all(|p| (hi[axis] - p[axis]).abs() <= TOL) {
            let q: Vec<P2> = t.iter().map(|p| [p[u], p[v]]).collect();
            for i in 0..3 {
                let (a, b) = (q[i], q[(i + 1) % 3]);
                let (ka, kb) = (key(a), key(b));
                if ka == kb {
                    continue;
                }
                let k = if ka < kb { (ka, kb) } else { (kb, ka) };
                let (pa, pb) = if ka < kb { (a, b) } else { (b, a) };
                edges.entry(k).and_modify(|e| e.0 += 1).or_insert((1, pa, pb));
            }
        }
    }
    let mut adj: HashMap<(i64, i64), Vec<((i64, i64), P2)>> = HashMap::new();
    let mut points: HashMap<(i64, i64), P2> = HashMap::new();
    for ((ka, kb), (n, a, b)) in &edges {
        if *n == 1 {
            adj.entry(*ka).or_default().push((*kb, *b));
            adj.entry(*kb).or_default().push((*ka, *a));
            points.insert(*ka, *a);
            points.insert(*kb, *b);
        }
    }
    if adj.is_empty() {
        return Err("端面の輪郭が見つかりません".into());
    }
    if adj.values().any(|n| n.len() != 2) {
        return Err("端面の輪郭が分岐しているか、閉じていません".into());
    }
    let mut keys: Vec<(i64, i64)> = adj.keys().copied().collect();
    keys.sort();
    let mut seen = std::collections::HashSet::new();
    let mut loops: Vec<Vec<P2>> = Vec::new();
    for start in keys {
        if seen.contains(&start) {
            continue;
        }
        let mut lp = vec![points[&start]];
        seen.insert(start);
        let (mut prev, mut cur) = (start, adj[&start][0].0);
        while cur != start {
            if !seen.insert(cur) {
                return Err("端面の輪郭が自分自身と交わっています".into());
            }
            lp.push(points[&cur]);
            let next = adj[&cur].iter().map(|n| n.0).find(|n| *n != prev).unwrap_or(prev);
            prev = cur;
            cur = next;
        }
        if lp.len() < 3 {
            return Err("3点未満の輪郭があります".into());
        }
        loops.push(lp);
    }
    // 5. 面積最大を外形とし、他は外形の内側の中空・穴（1段のみ）。
    loops.sort_by(|a, b| area(b).abs().partial_cmp(&area(a).abs()).unwrap());
    let outer = loops[0].clone();
    for (i, l) in loops.iter().enumerate().skip(1) {
        if !inside(&outer, l[0]) {
            return Err("外形の外に出る輪郭があります".into());
        }
        if loops.iter().enumerate().skip(1).any(|(j, o)| j != i && inside(o, l[0])) {
            return Err("穴の中にさらに輪郭がある断面は、試作版では取り込めません".into());
        }
    }
    // 6. 断面積の照合：輪郭から求めた値と、体積÷長さ。
    let area_loops = area(&outer).abs() - loops[1..].iter().map(|l| area(l).abs()).sum::<f64>();
    let volume: f64 = tris
        .iter()
        .map(|t| {
            let (a, b, c) = (t[0], t[1], t[2]);
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        .abs()
        / 6.0;
    let area_volume = volume / length;
    if area_loops <= 0.0 || ((area_loops - area_volume) / area_loops).abs() > AREA_TOL {
        return Err(format!(
            "断面積が一致しません（輪郭から {area_loops:.3} mm²、体積÷長さから {area_volume:.3} mm²）。メッシュが閉じていない可能性があります"
        ));
    }
    // 7. 外形の外接範囲の中心を原点へ（平行移動のみ）。
    let (mut ox, mut oy) = ([f64::MAX, f64::MIN], [f64::MAX, f64::MIN]);
    for p in &outer {
        ox = [ox[0].min(p[0]), ox[1].max(p[0])];
        oy = [oy[0].min(p[1]), oy[1].max(p[1])];
    }
    let center = [(ox[0] + ox[1]) / 2.0, (oy[0] + oy[1]) / 2.0];
    let offset = if center[0].abs() > CENTER_TOL || center[1].abs() > CENTER_TOL { [-center[0], -center[1]] } else { [0.0, 0.0] };
    // 8. 一直線上の余分な頂点を除く。
    let vertices_before = loops.iter().map(Vec::len).sum();
    let loops: Vec<Vec<P2>> = loops
        .into_iter()
        .map(|l| simplify(l.iter().map(|p| [round4(p[0] + offset[0]), round4(p[1] + offset[1])]).collect()))
        .collect();
    let vertices_after = loops.iter().map(Vec::len).sum();
    Ok(Section {
        format,
        triangles: tris.len(),
        axis: ["X", "Y", "Z"][axis],
        length,
        loops,
        vertices_before,
        vertices_after,
        width: ox[1] - ox[0],
        height: oy[1] - oy[0],
        offset: [round4(offset[0]), round4(offset[1])],
        area_loops,
        area_volume,
    })
}

pub type Tri = [[f64; 3]; 3];

fn read_triangles(b: &[u8]) -> Result<(Vec<Tri>, &'static str), String> {
    if b.len() >= 84 {
        let n = u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize;
        if b.len() == 84 + n * 50 {
            let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as f64;
            let tris = (0..n)
                .map(|i| {
                    let o = 84 + i * 50 + 12;
                    let p = |k: usize| [f(o + k * 12), f(o + k * 12 + 4), f(o + k * 12 + 8)];
                    [p(0), p(1), p(2)]
                })
                .collect();
            return Ok((tris, "binary"));
        }
    }
    let text = std::str::from_utf8(b).map_err(|_| "STLとして読めません（バイナリの長さが合わず、テキストでもありません）".to_string())?;
    if !text.trim_start().starts_with("solid") {
        return Err("STLとして読めません".into());
    }
    let mut verts = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some("vertex") {
            let xyz: Vec<f64> = it.filter_map(|s| s.parse().ok()).collect();
            if xyz.len() != 3 {
                return Err(format!("頂点の行が読めません: {line}"));
            }
            verts.push([xyz[0], xyz[1], xyz[2]]);
        }
    }
    if verts.len() % 3 != 0 {
        return Err("頂点の数が3の倍数ではありません".into());
    }
    Ok((verts.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(), "ascii"))
}

pub fn area(l: &[P2]) -> f64 {
    let n = l.len();
    (0..n).map(|i| l[i][0] * l[(i + 1) % n][1] - l[(i + 1) % n][0] * l[i][1]).sum::<f64>() / 2.0
}

fn inside(poly: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

/// 前後の頂点を結ぶ直線から TOL 未満しか離れていない頂点を除く。
fn simplify(mut l: Vec<P2>) -> Vec<P2> {
    loop {
        let n = l.len();
        if n <= 3 {
            return l;
        }
        let drop = (0..n).find(|&i| {
            let (a, p, b) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dy * dy).sqrt();
            len > 0.0 && ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len < TOL
        });
        match drop {
            Some(i) => {
                l.remove(i);
            }
            None => return l,
        }
    }
}

fn round4(x: f64) -> f64 {
    let r = (x * 1e4).round() / 1e4;
    if r == 0.0 { 0.0 } else { r }
}

/// 取込元を記録するための簡易ハッシュ（FNV-1a 64bit、16進）。改ざん検出用ではない。
pub fn fnv64(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for x in b {
        h ^= *x as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
