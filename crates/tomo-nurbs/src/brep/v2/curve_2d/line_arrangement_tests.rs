use super::*;

fn ring(points: &[Point2]) -> Vec<[Point2; 2]> {
    points.iter().copied().zip(points.iter().copied().cycle().skip(1))
        .map(|(a,b)| [a,b]).collect()
}
fn rect(a: Point2, b: Point2) -> Vec<[Point2; 2]> {
    ring(&[a, [b[0],a[1]],b,[a[0],b[1]]])
}
fn region_areas(regions: &[LineRegion]) -> Vec<f64> {
    let mut result = regions.iter().map(|r| {
        (signed_area(&r.outer) + r.holes.iter().map(|h| signed_area(h)).sum::<f64>()) / 2.
    }).collect::<Vec<_>>();
    result.sort_by(f64::total_cmp);
    result
}

#[test]
fn crossing_rectangles_provide_three_pickable_cells() {
    let mut inputs = rect([0.,0.],[5.,4.]);
    inputs.extend(rect([3.,2.],[7.,6.]));
    let graph = arrange_lines(&inputs).unwrap();
    assert_eq!(region_areas(&graph.regions), vec![4.,12.,16.]);
    let mut sel = BTreeSet::new();
    let left = graph.toggle(&mut sel, [1.,1.]).unwrap();
    let cross = graph.toggle(&mut sel, [4.,3.]).unwrap();
    let right = graph.toggle(&mut sel, [6.,5.]).unwrap();
    assert_eq!(sel, BTreeSet::from([left,cross,right]));
    assert_eq!(graph.toggle(&mut sel, [4.,3.]), Some(cross));
    assert_eq!(sel, BTreeSet::from([left,right]));
    assert_eq!(graph.region_at([0.,1.]), None);
    assert_eq!(graph.region_at([20.,20.]), None);
    for edge in &graph.regions[cross].outer {
        for owner in &edge.sources {
            let [a,b] = inputs[owner.source];
            assert!(length(trim_line_point(a,b,owner.from,OP).unwrap(),edge.start) <= LINE_EDIT_TOLERANCE);
            assert!(length(trim_line_point(a,b,owner.to,OP).unwrap(),edge.end) <= LINE_EDIT_TOLERANCE);
        }
    }
}

#[test]
fn four_open_overshooting_lines_form_only_the_bounded_face() {
    let inputs = [
        [[-1.,0.],[5.,0.]], [[-1.,3.],[5.,3.]],
        [[0.,-1.],[0.,4.]], [[4.,-1.],[4.,4.]],
        [[1.,1.],[2.,1.]],
    ];
    let graph = arrange_lines(&inputs).unwrap();
    assert_eq!(region_areas(&graph.regions), vec![12.]);
    assert_eq!(graph.regions[0].outer.len(), 4);
    assert_eq!(graph.region_at([1.5,1.]), Some(0));
    assert_eq!(graph.region_at([4.5,1.5]), None);
}

#[test]
fn concave_region_and_nested_island_keep_their_own_faces() {
    let mut inputs = ring(&[[0.,0.],[5.,0.],[5.,2.],[2.,2.],[2.,5.],[0.,5.]]);
    inputs.extend(rect([0.5,0.5],[1.5,1.5]));
    let graph = arrange_lines(&inputs).unwrap();
    assert_eq!(region_areas(&graph.regions), vec![1.,15.]);
    let outer = graph.region_at([1.,4.]).unwrap();
    let inner = graph.region_at([1.,1.]).unwrap();
    assert_ne!(outer,inner);
    assert_eq!(graph.regions[outer].holes.len(),1);
    assert_eq!(graph.region_at([3.,3.]),None);
}

#[test]
fn collinear_shared_boundary_keeps_both_authored_spans() {
    let mut inputs = rect([0.,0.],[4.,2.]);
    inputs.extend(rect([1.,2.],[3.,4.]));
    let graph = arrange_lines(&inputs).unwrap();
    assert_eq!(region_areas(&graph.regions), vec![4.,8.]);
    let shared = graph.regions.iter().flat_map(|r| &r.outer)
        .filter(|e| e.sources.len()==2).collect::<Vec<_>>();
    assert_eq!(shared.len(),2); // opposite uses of the same finite rail
    assert_eq!(shared[0].start, shared[1].end);
    assert_eq!(shared[0].end, shared[1].start);
}

#[test]
fn near_parallel_intersection_uses_the_real_finite_parameters() {
    let hits = intersections(
        [[0.,-1.],[10.,1.]],
        [[0.,-1.0000000000000002],[10.,1.0000000000000004]],
    ).unwrap();
    assert_eq!(hits.len(),1);
    assert!((hits[0].2[0] - 10./3.).abs() < LINE_EDIT_TOLERANCE);
    assert!((hits[0].0 - 1./3.).abs() < 1e-15);
}

fn closed(ring: &[BoundaryEdge]) -> bool {
    !ring.is_empty() && ring.iter().zip(ring.iter().cycle().skip(1))
        .all(|(a, b)| a.end == b.start)
}

#[test]
fn combine_removes_only_the_used_internal_seam() {
    let mut inputs = rect([0., 0.], [6., 4.]);
    inputs.push([[3., -2.], [3., 6.]]);
    let graph = arrange_lines(&inputs).unwrap();
    let selected = BTreeSet::from([
        graph.region_at([1., 1.]).unwrap(),
        graph.region_at([5., 1.]).unwrap(),
    ]);
    let separate = graph.selected_regions(&selected, false);
    assert_eq!(region_areas(&separate.regions), [12., 12.]);
    assert!(separate.regions.iter().all(|r| closed(&r.outer)));
    assert!(separate.used_spans.contains(&SourceSpan { source: 4, from: 0.25, to: 0.75 }));
    let combined = graph.selected_regions(&selected, true);
    assert_eq!(region_areas(&combined.regions), [24.]);
    assert!(closed(&combined.regions[0].outer));
    assert_eq!(combined.used_spans, (0..4).map(|source| SourceSpan {
        source, from: 0., to: 1.,
    }).collect::<Vec<_>>());
    let one = graph.selected_regions(&BTreeSet::from([graph.region_at([1., 1.]).unwrap()]), true);
    assert!(one.used_spans.contains(&SourceSpan { source: 4, from: 0.25, to: 0.75 }));
    assert!(one.used_spans.contains(&SourceSpan { source: 0, from: 0., to: 0.5 }));
}

#[test]
fn combine_keeps_disconnected_outputs_and_only_unfilled_holes() {
    let mut inputs = rect([0., 0.], [10., 10.]);
    inputs.extend(rect([2., 2.], [5., 5.]));
    inputs.extend(rect([12., 0.], [16., 3.]));
    let graph = arrange_lines(&inputs).unwrap();
    let mut selected = BTreeSet::from([
        graph.region_at([1., 1.]).unwrap(),
        graph.region_at([14., 1.]).unwrap(),
    ]);
    let ring_and_island = graph.selected_regions(&selected, true);
    assert_eq!(region_areas(&ring_and_island.regions), [12., 91.]);
    assert_eq!(ring_and_island.used_spans.len(), 12);
    assert_eq!(ring_and_island.regions.iter().flat_map(|r| &r.holes).filter(|h| closed(h)).count(), 1);
    selected.insert(graph.region_at([3., 3.]).unwrap());
    let filled = graph.selected_regions(&selected, true);
    assert_eq!(region_areas(&filled.regions), [12., 100.]);
    assert!(filled.regions.iter().all(|r| r.holes.is_empty() && closed(&r.outer)));
    assert_eq!(filled.used_spans.iter().map(|s| s.source).collect::<Vec<_>>(), [0,1,2,3,8,9,10,11]);
}

#[test]
fn parity_overlay_preserves_a_nested_opening_and_coincident_boundaries() {
    let square=|lo:[f64;2],hi:[f64;2]|[
        [lo,[hi[0],lo[1]]],[[hi[0],lo[1]],hi],[hi,[lo[0],hi[1]]],[[lo[0],hi[1]],lo],
    ];
    let mut input=Vec::new();input.extend(square([0.,0.],[4.,3.]));input.extend(square([1.,1.],[2.,2.]));
    input.extend(square([0.,0.],[4.,3.]));
    let result=arrange_lines(&input).unwrap().parity_regions(&[1,1,1,1,1,1,1,1,2,2,2,2],3).unwrap();
    assert_eq!(result.len(),1);
    assert_eq!(result[0].outer.len(),4);
    assert_eq!(result[0].holes.len(),1);
    assert_eq!(signed_area(&result[0].outer)+signed_area(&result[0].holes[0]),22.);
}
