//! A vertical solid between two independently affine, identically partitioned height graphs.
//! Exact XY cells must be simple, disjoint in their interiors and connected
//! across the same edges. Every free boundary edge has exactly one wall.
use super::*;

fn turn(p: &[Point], a: usize, b: usize, c: usize) -> R<i128> {
    Ok(det(delta(p[b], p[a])?, delta(p[c], p[a])?, 0, 1)?.significand.signum())
}

fn within(raw: &[[f64; 3]], a: usize, b: usize, c: usize) -> bool {
    [0, 1].into_iter().all(|k| {
        raw[a][k].min(raw[b][k]) <= raw[c][k] && raw[c][k] <= raw[a][k].max(raw[b][k])
    })
}

fn bad_intersection(raw: &[[f64; 3]], p: &[Point], a: usize, b: usize, c: usize, d: usize) -> R<bool> {
    if edge(a, b) == edge(c, d) {
        return Ok(false);
    }
    let (s, t, u, v) = (turn(p,a,b,c)?,turn(p,a,b,d)?,turn(p,c,d,a)?,turn(p,c,d,b)?);
    Ok((s*t < 0 && u*v < 0)
        || (s == 0 && c != a && c != b && within(raw,a,b,c))
        || (t == 0 && d != a && d != b && within(raw,a,b,d))
        || (u == 0 && a != c && a != d && within(raw,c,d,a))
        || (v == 0 && b != c && b != d && within(raw,c,d,b)))
}

fn inside(raw: &[[f64; 3]], p: &[Point], ring: &[usize], c: usize) -> R<bool> {
    let mut winding = 0;
    for (a,b) in pairs(ring) {
        let q = turn(p,a,b,c)?;
        if q == 0 && within(raw,a,b,c) {
            return Ok(false);
        }
        match (raw[a][1] <= raw[c][1], raw[b][1] <= raw[c][1]) {
            (true,false) if q > 0 => winding += 1,
            (false,true) if q < 0 => winding -= 1,
            _ => {}
        }
    }
    Ok(winding != 0)
}

fn canonical(ring: &[usize], reverse: bool) -> Vec<usize> {
    let mut r = ring.to_vec();
    if reverse { r.reverse(); }
    let start = r.iter().enumerate().min_by_key(|(_, x)| *x).unwrap().0;
    r.rotate_left(start);
    r
}

pub(super) fn prove(raw: &[[f64; 3]], pos: &[Point], rings: &[Vec<usize>]) -> R<bool> {
    let mut order: Vec<_> = (0..raw.len()).collect();
    order.sort_unstable_by(|&a,&b| {
        raw[a][0].total_cmp(&raw[b][0])
            .then(raw[a][1].total_cmp(&raw[b][1]))
            .then(raw[a][2].total_cmp(&raw[b][2]))
    });
    if raw.len() % 2 != 0 || raw.len() < 8 { return Ok(false); }
    let mut upper = vec![None;raw.len()];
    let mut lower = vec![None;raw.len()];
    for (i, pair) in order.chunks_exact(2).enumerate() {
        let (a,b) = (pair[0], pair[1]);
        if raw[a][..2] != raw[b][..2] || raw[a][2] >= raw[b][2]
            || (i > 0 && raw[order[2*i-1]][..2] == raw[a][..2]) {
            return Ok(false);
        }
        // Each paired height is strictly positive in exact master
        // coordinates. On certified planar cells the difference of the
        // two height functions is affine, hence is positive throughout
        // the common polygon when positive at every vertex.
        upper[a] = Some(b);
        lower[b] = Some(a);
    }
    let mut base = Vec::new();
    let mut expected_top = BTreeSet::new();
    let mut top = BTreeSet::new();
    let mut sides = BTreeSet::new();
    let mut uses = BTreeMap::<_,(usize, i32)>::new();
    let mut seen_bottom = BTreeSet::new();
    for r in rings {
        if r.iter().all(|&v| upper[v].is_some()) {
            if !simple_cap(raw,pos,r,[0,1])? { return Ok(false); }
            let area = pairs(r).try_fold(D::from_f64(0.)?, |s,(a,b)| s.add(det(pos[a],pos[b],0,1)?))?;
            // Edge-loop order as authored must be clockwise on the underside.
            if area.significand >= 0 { return Ok(false); }
            for (a,b) in pairs(r) {
                let e = uses.entry(edge(a,b)).or_default();
                e.0 += 1;
                e.1 += if a < b { 1 } else { -1 };
                seen_bottom.extend([a,b]);
            }
            let mate: Vec<_> = r.iter().map(|&v| upper[v].unwrap()).collect();
            if !expected_top.insert(canonical(&mate,true)) { return Ok(false); }
            base.push(r);
        } else if r.iter().all(|&v| lower[v].is_some()) {
            if !top.insert(canonical(r,false)) { return Ok(false); }
        } else {
            if r.len() != 4 { return Ok(false); }
            let Some((a,b)) = pairs(r).find(|&(a,b)| upper[a].is_some() && upper[b].is_some()) else { return Ok(false); };
            let expected = [a,b,upper[b].unwrap(),upper[a].unwrap()];
            if canonical(r,false) != canonical(&expected,false) || !sides.insert(edge(a,b)) {
                return Ok(false);
            }
        }
    }
    if base.len() < 2 || seen_bottom.len()*2 != raw.len() || expected_top != top
        || uses.iter().any(|(_, &(n, o))| n > 2 || (n == 2 && o != 0))
        || uses.iter().filter(|(_, &(n,_))| n == 1).map(|(&e,_)|e).collect::<BTreeSet<_>>() != sides
    { return Ok(false); }
    for (i, a) in base.iter().enumerate() {
        for b in base.iter().skip(i+1) {
            for (i,j) in pairs(a) {
                for (m,n) in pairs(b) {
                    if bad_intersection(raw,pos,i,j,m,n)? { return Ok(false); }
                }
            }
            for &v in *a { if inside(raw,pos,b,v)? { return Ok(false); } }
            for &v in *b { if inside(raw,pos,a,v)? { return Ok(false); } }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(bottom: &[[f64;3]], parts: &[Vec<usize>]) -> (Vec<[f64;3]>, Vec<Point>, Vec<Vec<usize>>) {
        let n = bottom.len();
        let raw: Vec<_> = bottom.iter().copied().chain(bottom.iter().map(|&[x,y,z]| [x,y,z+1.])).collect();
        let pos = raw.iter().map(|&[x,y,z]| exact(Vec3::new(x,y,z)).unwrap()).collect();
        let mut faces = parts.to_vec();
        let mut uses = BTreeMap::<_, Vec<_>>::new();
        for ring in parts {
            faces.push(ring.iter().rev().map(|&v|v+n).collect());
            for (a,b) in pairs(ring) {
                uses.entry(edge(a,b)).or_default().push((a,b));
            }
        }
        for items in uses.values() {
            if let &[(a,b)] = items.as_slice() { faces.push(vec![b,a,a+n,b+n]); }
        }
        (raw,pos,faces)
    }

    #[test]
    fn continuous_folded_height_cells_require_a_complete_nonoverlapping_boundary() {
        let bottom = [[0.,0.,0.], [0.,1.,0.], [2.,1.,0.5], [2.,0.,0.5], [4.,1.,1.5], [4.,0.,1.5]];
        let parts = [vec![0,1,2,3],vec![3,2,4,5]];
        let (raw,pos,mut faces) = cells(&bottom,&parts);
        assert!(prove(&raw,&pos,&faces).unwrap());
        // Vary top height on the second cell, retaining affine support
        // and the same projected boundary. Equal translation is not
        // necessary to establish the positive material interval.
        let mut sloping = raw.clone();
        sloping[10][2] += 0.25;
        sloping[11][2] += 0.25;
        let sloping_pos = sloping.iter().map(|&[x,y,z]| exact(Vec3::new(x,y,z)).unwrap()).collect::<Vec<_>>();
        assert!(prove(&sloping,&sloping_pos,&faces).unwrap());
        faces.pop();
        assert!(!prove(&raw,&pos,&faces).unwrap());

        // Two individually simple clockwise cells with equal vertical
        // heights and their own complete boundaries, but one is inside
        // the other. The projected interiors must not overlap.
        let overlapping = [
            [0.,0.,0.], [0.,4.,0.], [4.,4.,1.], [4.,0.,1.],
            [1.,1.,0.], [1.,3.,0.], [3.,3.,1.], [3.,1.,1.],
        ];
        let (raw,pos,faces) = cells(&overlapping,&[vec![0,1,2,3],vec![4,5,6,7]]);
        assert!(!prove(&raw,&pos,&faces).unwrap());
    }
}
