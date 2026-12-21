use super::*;

fn box_at(x: f64, y: f64, z: f64) -> SceneAabb {
    SceneAabb::new([x, y, z], [x + 2., y + 3., z + 1.]).unwrap()
}
fn expected(
    rows: &[(usize, Option<SceneAabb>)],
    mut predicate: impl FnMut(SceneAabb) -> bool,
) -> Vec<usize> {
    let mut out: Vec<_> = rows
        .iter()
        .filter(|(_, a)| a.is_none_or(&mut predicate))
        .map(|(k, _)| *k)
        .collect();
    out.sort();
    out
}
fn brute_ray(b: SceneAabb, o: [f64; 3], d: [f64; 3]) -> bool {
    // Independently evaluate the time interval using ordinary divisions.
    // Bounded integer inputs separate distinct rational endpoints by at
    // least 1/25; exact ties yield identical correctly rounded quotients.
    let mut t0: f64 = 0.;
    let mut t1: f64 = f64::INFINITY;
    for i in 0..3 {
        if d[i] == 0. {
            if o[i] < b.min()[i] || o[i] > b.max()[i] {
                return false;
            }
        } else {
            let a = (b.min()[i] - o[i]) / d[i];
            let z = (b.max()[i] - o[i]) / d[i];
            t0 = t0.max(a.min(z));
            t1 = t1.min(a.max(z));
        }
    }
    t0 <= t1
}
fn next(n: &mut u64, max: u64) -> f64 {
    *n = n
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*n >> 32) % max) as f64
}

#[test]
fn scene_bvh_1000_independent_query_sets_and_pruning() {
    let mut rows = Vec::new();
    for i in 0..1000 {
        let x = (i % 20) as f64 * 10.;
        let y = (i / 20 % 10) as f64 * 10.;
        let z = (i / 200) as f64 * 10.;
        rows.push((i, Some(box_at(x, y, z))));
    }
    rows.push((1001, None));
    rows.push((1002, None));
    let tree = SceneBvh::build(rows.clone()).unwrap();
    let reverse = SceneBvh::build(rows.iter().rev().cloned()).unwrap();
    assert_eq!(tree.node_count(), 1999);
    assert_eq!(tree.unknown_count(), 2);
    assert_eq!(
        tree.all_candidates().candidates,
        rows.iter().map(|(k, _)| *k).collect::<Vec<_>>()
    );
    let mut seed = 0x1537908a;
    let mut visits = 0;
    for i in 0..1000 {
        let p = [
            next(&mut seed, 205) - 2.,
            next(&mut seed, 105) - 2.,
            next(&mut seed, 55) - 2.,
        ];
        let high = [
            p[0] + next(&mut seed, 7),
            p[1] + next(&mut seed, 7),
            p[2] + next(&mut seed, 7),
        ];
        let q = SceneAabb::new(p, high).unwrap();
        let overlap = tree.query_overlap(q);
        assert_eq!(
            overlap.candidates,
            expected(&rows, |b| (0..3)
                .all(|j| b.min()[j] <= high[j] && b.max()[j] >= p[j]))
        );
        assert_eq!(overlap, reverse.query_overlap(q));
        visits += overlap.visited_nodes;
        let d = match i % 7 {
            0 => [1., 0., 0.],
            1 => [0., -1., 2.],
            2 => [1., -2., 1.],
            3 => [-2., 1., 0.],
            4 => [2., 2., -1.],
            5 => [3., -5., 2.],
            _ => [-3., 5., -2.],
        };
        let ray = tree.query_ray(p, d).unwrap();
        assert_eq!(ray.candidates, expected(&rows, |b| brute_ray(b, p, d)));
        assert_eq!(ray, reverse.query_ray(p, d).unwrap());
        let radius = next(&mut seed, 9);
        let point = tree.query_point_radius(p, radius).unwrap();
        assert_eq!(
            point.candidates,
            expected(&rows, |b| {
                let q = std::array::from_fn::<_, 3, _>(|j| p[j].clamp(b.min()[j], b.max()[j]));
                (0..3).map(|j| (q[j] - p[j]).powi(2)).sum::<f64>() <= radius * radius
            })
        );
        assert_eq!(point, reverse.query_point_radius(p, radius).unwrap());
        let axes = match i % 3 {
            0 => [0, 1],
            1 => [2, 0],
            _ => [1, 2],
        };
        let min = axes.map(|j| p[j]);
        let max = axes.map(|j| high[j]);
        let screen = tree.query_screen_box(axes, min, max).unwrap();
        assert_eq!(
            screen.candidates,
            expected(&rows, |b| {
                (0..2).all(|j| b.min()[axes[j]] <= max[j] && b.max()[axes[j]] >= min[j])
            })
        );
        assert_eq!(screen, reverse.query_screen_box(axes, min, max).unwrap());
        assert!(overlap.tested_leaves <= overlap.visited_nodes);
        assert_eq!(overlap.unknown_bounds, 2);
    }
    assert!(
        visits < 100_000,
        "1000 small box queries visited {visits} total nodes"
    );
}

#[test]
fn scene_bvh_refits_insert_remove_unknown_transition_and_periodic_balance() {
    let mut tree =
        SceneBvh::build((0..100).map(|i| (i, Some(box_at(i as f64 * 10., 0., 0.))))).unwrap();
    let origin = SceneAabb::new([0., 0., 0.], [2., 3., 1.]).unwrap();
    assert_eq!(tree.query_overlap(origin).candidates, vec![0]);
    tree.upsert(0, Some(box_at(1000., 0., 0.)));
    tree.upsert(99, Some(origin));
    assert_eq!(tree.query_overlap(origin).candidates, vec![99]);
    assert_eq!(tree.refits, 2);
    tree.upsert(0, None);
    assert_eq!(tree.query_overlap(origin).candidates, vec![0, 99]);
    assert_eq!(tree.refits, 0);
    assert_eq!(tree.node_count(), 197);
    tree.upsert(100, Some(origin));
    assert_eq!(tree.query_overlap(origin).candidates, vec![0, 99, 100]);
    assert!(tree.remove(&99));
    assert!(!tree.remove(&99));
    assert_eq!(tree.query_overlap(origin).candidates, vec![0, 100]);
    for i in 0..64 {
        tree.upsert(100, Some(box_at(i as f64 + 1., 0., 0.)));
    }
    assert_eq!(tree.refits, 0);
    assert_eq!(tree.query_overlap(origin).candidates, vec![0]);
    tree.upsert(0, Some(origin));
    assert_eq!(tree.unknown_count(), 0);
    assert_eq!(tree.query_overlap(origin).candidates, vec![0]);
}
#[test]
fn scene_bvh_boundaries_arithmetic_fallback_and_invalid_input() {
    let b = SceneAabb::new([1., 2., 3.], [2., 3., 4.]).unwrap();
    let tree = SceneBvh::build([(1, Some(b)), (2, None)]).unwrap();
    assert_eq!(
        tree.query_ray([0., 1., 2.], [1., 1., 1.])
            .unwrap()
            .candidates,
        vec![1, 2]
    ); // corner
    assert_eq!(
        tree.query_ray([1., 2., 3.], [-1., 0., 0.])
            .unwrap()
            .candidates,
        vec![1, 2]
    ); // t=0 on face
    assert_eq!(
        tree.query_ray([0., 2., 3.], [-1., 0., 0.])
            .unwrap()
            .candidates,
        vec![2]
    );
    assert_eq!(
        tree.query_point_radius([0., 2., 3.], 1.)
            .unwrap()
            .candidates,
        vec![1, 2]
    ); // tangent
    assert_eq!(
        tree.query_point_radius([0., 2., 3.], 0.5)
            .unwrap()
            .candidates,
        vec![2]
    );
    assert!(tree.query_ray([0.; 3], [0.; 3]).is_err());
    assert!(tree.query_point_radius([0.; 3], f64::NAN).is_err());
    assert!(tree.query_point_radius([0.; 3], -1.).is_err());
    assert!(tree.query_screen_box([1, 1], [0.; 2], [1.; 2]).is_err());
    assert!(SceneAabb::new([1.; 3], [0.; 3]).is_err());
    assert!(SceneAabb::new([0.; 3], [f64::INFINITY; 3]).is_err());
    assert!(SceneBvh::build([(1, Some(b)), (1, None)]).is_err());
    let empty = SceneBvh::<u8>::build([]).unwrap();
    assert!(empty.query_overlap(b).candidates.is_empty());
    assert_eq!(empty.query_overlap(b).visited_nodes, 0);
    let unknown = SceneBvh::build([(0, None)]).unwrap();
    assert_eq!(unknown.query_overlap(b).candidates, vec![0]);
    // Difference exponent span cannot fit the exact bounded i128 dyadic.
    // Conservative candidate remains, even when mathematically no hit.
    let extreme = SceneAabb::new([f64::MAX, 0., 0.], [f64::MAX, 1., 1.]).unwrap();
    let t = SceneBvh::build([(1, Some(extreme))]).unwrap();
    assert_eq!(
        t.query_ray([f64::MIN_POSITIVE, 0., 0.], [-1., 1., 0.])
            .unwrap()
            .candidates,
        vec![1]
    );
    // Cardinal sign comparisons can prove even this extreme disjoint case.
    assert!(t
        .query_ray([f64::MIN_POSITIVE, 0., 0.], [-1., 0., 0.])
        .unwrap()
        .candidates
        .is_empty());
    assert_eq!(
        t.query_point_radius([f64::MIN_POSITIVE, 0., 0.], 1.)
            .unwrap()
            .candidates,
        vec![1]
    );
    // Exact parallel disjoint slab can still reject extreme x.
    assert!(t
        .query_ray([0., 2., 0.], [-1., 0., 0.])
        .unwrap()
        .candidates
        .is_empty());
}

#[test]
fn cardinal_ray_nonunit_forward_sign_and_exact_boundary() {
    let above = SceneAabb::new([2., 0., 0.], [4., 2., 2.]).unwrap();
    let below = SceneAabb::new([-4., 0., 0.], [-2., 2., 2.]).unwrap();
    let grazing = SceneAabb::new([-1., 1., 1.], [1., 3., 3.]).unwrap();
    let off = SceneAabb::new([2., 2., 2.], [4., 4., 4.]).unwrap();
    let t = SceneBvh::build([
        (0, Some(above)),
        (1, Some(below)),
        (2, Some(grazing)),
        (3, Some(off)),
        (4, None),
    ])
    .unwrap();
    for d in [f64::from_bits(1), 0.25, 2., f64::MAX] {
        assert_eq!(
            t.query_ray([0., 1., 1.], [d, 0., -0.]).unwrap().candidates,
            vec![0, 2, 4]
        );
        assert_eq!(
            t.query_ray([0., 1., 1.], [-d, 0., 0.]).unwrap().candidates,
            vec![1, 2, 4]
        );
    }
    // One ULP outside an exact parallel slab must not become a candidate.
    let y = f64::from_bits(1.0f64.to_bits() - 1);
    assert_eq!(
        t.query_ray([0., y, 1.], [1., 0., 0.]).unwrap().candidates,
        vec![0, 4]
    );
}
