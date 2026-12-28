use super::*;
use crate::SubDDisplayMode;
use std::collections::{BTreeMap, BTreeSet};

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "{a} != {b}");
}
// Verify manifold edge directions and vertex links, not merely face count.
fn topology(m: &SubDMesh, closed: bool, euler: isize) {
    m.validate().unwrap();
    assert_eq!(m.is_closed(), closed);
    let mut edges: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    let mut links = vec![BTreeMap::<usize, Vec<usize>>::new(); m.vertices.len()];
    for f in &m.faces {
        assert_eq!(f.len(), 4);
        assert_eq!(f.iter().collect::<BTreeSet<_>>().len(), 4);
        let p: Vec<_> = f.iter().map(|&i| m.vertices[i]).collect();
        assert!(
            (p[1] - p[0]).cross(p[3] - p[0]).length() + (p[2] - p[1]).cross(p[0] - p[1]).length()
                > 1e-12
        );
        for i in 0..4 {
            let a = f[i];
            let b = f[(i + 1) % 4];
            let prev = f[(i + 3) % 4];
            edges.entry(edge_key(a, b)).or_default().push((a, b));
            links[a].entry(prev).or_default().push(b);
            links[a].entry(b).or_default().push(prev);
        }
    }
    for uses in edges.values() {
        assert!(uses.len() == 1 && !closed || uses.len() == 2 && uses[0] == (uses[1].1, uses[1].0));
    }
    for link in links {
        assert!(!link.is_empty());
        let endpoints = link.values().filter(|n| n.len() == 1).count();
        assert!(endpoints == 0 || !closed && endpoints == 2);
        assert!(link.values().all(|n| n.len() <= 2));
        let mut stack = vec![*link.keys().next().unwrap()];
        let mut seen = BTreeSet::new();
        while let Some(v) = stack.pop() {
            if seen.insert(v) {
                stack.extend(link[&v].iter().copied());
            }
        }
        assert_eq!(seen.len(), link.len());
    }
    assert_eq!(
        m.vertices.len() as isize - edges.len() as isize + m.faces.len() as isize,
        euler
    );
}
fn bounds(m: &SubDMesh) -> (Vec3, Vec3) {
    let min = Vec3::new(
        m.vertices.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
        m.vertices.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
        m.vertices.iter().map(|p| p.z).fold(f64::INFINITY, f64::min),
    );
    let max = Vec3::new(
        m.vertices
            .iter()
            .map(|p| p.x)
            .fold(f64::NEG_INFINITY, f64::max),
        m.vertices
            .iter()
            .map(|p| p.y)
            .fold(f64::NEG_INFINITY, f64::max),
        m.vertices
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max),
    );
    (min, max)
}
fn outward(m: &SubDMesh, center: Vec3) {
    for f in &m.faces {
        let a = m.vertices[f[0]];
        let b = m.vertices[f[1]];
        let c = m.vertices[f[2]];
        let d = m.vertices[f[3]];
        let n = (b - a).cross(c - a) + (c - a).cross(d - a);
        let p = (a + b + c + d) * 0.25;
        assert!(n.dot(p - center) > 0., "inward quad {f:?}");
    }
}
#[test]
fn native_plane_non_square_signed_decimal_origin_and_normal() {
    let m = native_plane(-2.35, 1.17, 3, 2).unwrap();
    topology(&m, false, 1);
    assert_eq!(m.vertices.len(), 12);
    assert_eq!(m.faces.len(), 6);
    assert!(m.creases.is_empty());
    let (min, max) = bounds(&m);
    assert_eq!(min, Vec3::new(-2.35, 0., 0.));
    assert_eq!(max, Vec3::new(0., 1.17, 0.));
    for f in &m.faces {
        assert!(
            (m.vertices[f[1]] - m.vertices[f[0]])
                .cross(m.vertices[f[2]] - m.vertices[f[0]])
                .z
                > 0.
        );
    }
}
#[test]
fn native_box_welded_signed_segments_and_crease_counts() {
    let m = native_box(2.15, -3.23, -4.17, 2, 3, 4).unwrap();
    topology(&m, true, 2);
    assert_eq!(m.faces.len(), 52);
    assert_eq!(m.vertices.len(), 54);
    assert_eq!(m.creases.len(), 36);
    assert!(m.creases.values().all(|&v| v == 1.));
    let (min, max) = bounds(&m);
    assert_eq!(min, Vec3::new(0., -3.23, -4.17));
    assert_eq!(max, Vec3::new(2.15, 0., 0.));
    outward(&m, (min + max) * 0.5);
}
#[test]
fn native_sphere_segmented_cube_no_poles_and_true_smooth_display() {
    for n in [1, 3, 5] {
        let m = native_sphere(2.35, n).unwrap();
        topology(&m, true, 2);
        assert_eq!(m.faces.len(), 6 * n * n);
        assert_eq!(m.vertices.len(), 6 * n * n + 2);
        assert!(m.creases.is_empty());
        for p in &m.vertices {
            approx(p.length(), 2.35);
        }
        outward(&m, Vec3::zero());
        let old = m.clone();
        let flat = m.to_trimesh(SubDDisplayMode::BoxMode, 2);
        let smooth = m.to_trimesh(SubDDisplayMode::Smooth, 2);
        assert_eq!(flat.triangle_count(), 2 * m.faces.len());
        assert_eq!(smooth.triangle_count(), 32 * m.faces.len());
        assert_eq!(m, old);
    }
}
#[test]
fn native_cylinder_even_odd_and_four_radial_caps_are_manifold() {
    for (requested, n) in [(4, 4), (6, 6), (5, 10), (8, 8), (3, 6)] {
        for height in [-2.17, 2.17] {
            let m = native_cylinder(1.35, height, requested, 3, true).unwrap();
            topology(&m, true, 2);
            let cap_faces = if n == 4 { 2 } else { n };
            assert_eq!(m.faces.len(), 3 * n + cap_faces);
            assert_eq!(m.vertices.len(), 4 * n + if n == 4 { 0 } else { 2 });
            assert_eq!(m.creases.len(), 2 * n);
            outward(&m, Vec3::new(0., 0., height * 0.5));
            for p in m.vertices.iter().take(4 * n) {
                approx((p.x * p.x + p.y * p.y).sqrt(), 1.35);
            }
        }
    }
}
#[test]
fn native_cylinder_open_odd_segments_not_refined_and_smooth_boundary() {
    let m = native_cylinder(0.85, -1.23, 5, 2, false).unwrap();
    topology(&m, false, 0);
    assert_eq!(m.faces.len(), 10);
    assert_eq!(m.vertices.len(), 15);
    assert_eq!(m.creases.len(), 10);
    outward(&m, Vec3::new(0., 0., -0.615));
    let s = m.subdivide(1);
    topology(&s, false, 0);
    assert_eq!(s.faces.len(), 40);
}
