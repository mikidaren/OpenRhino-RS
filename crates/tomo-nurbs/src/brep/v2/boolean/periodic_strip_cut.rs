//! Exact constant-V split of a certified periodic rational strip by a
//! finite planar cutter. Both strips keep the original angular chart
//! masters and both cutter pieces own the same rational section.
use super::super::*;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;

#[path = "periodic_planar_rim.rs"]
mod planar;
pub(crate) use planar::{is_planar_product, verify_planar_product};

type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const OP: &str = "boolean.periodic_strip_cut";

pub(crate) fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}

pub(crate) fn exact_add(a: f64, b: f64) -> R<f64> {
    let sum = a + b;
    let x = sum - a;
    if sum.is_finite() && (a - (sum - x)) + (b - x) == 0. {
        Ok(sum)
    } else {
        Err(unsupported(
            "periodic cut coordinate is not exactly representable",
        ))
    }
}

pub(crate) fn exact_sub(a: f64, b: f64) -> R<f64> {
    exact_add(a, -b)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Location {
    Bottom,
    Top,
    Ruling,
}
impl Location {
    fn owns(self, side: usize) -> bool {
        self == Self::Ruling
            || (side == 0 && self == Self::Bottom)
            || (side == 1 && self == Self::Top)
    }
}

struct Strip<'a> {
    body: &'a BrepBodyV2,
    ends: [f64; 2],
    rim_ids: [[EdgeId; 4]; 2],
    locations: BTreeMap<EdgeId, Location>,
}

fn level(z: f64, ends: [f64; 2]) -> R<Location> {
    if z == ends[0] {
        Ok(Location::Bottom)
    } else if z == ends[1] {
        Ok(Location::Top)
    } else {
        Err(unsupported(
            "NURBS ruling does not reach its actual axial rim",
        ))
    }
}

fn record<'a, T>(rows: &'a [T], mut equal: impl FnMut(&T) -> bool) -> R<&'a T> {
    rows.iter()
        .find(|v| equal(v))
        .ok_or_else(|| unsupported("missing actual periodic owner"))
}

pub(crate) fn candidate(b: &BrepBodyV2) -> bool {
    super::super::sweep_extrude::wall_candidate(b)
        && b.faces.len() == 4
        && b.vertices.len() == 8
        && b.edges.len() == 12
}

impl<'a> Strip<'a> {
    fn read(body: &'a BrepBodyV2, selected: &FaceId, t: f64) -> R<Self> {
        if !candidate(body) || !body.faces.iter().any(|f| &f.id == selected) {
            return Err(unsupported(
                "select a face of one certified four-chart periodic strip",
            ));
        }
        validate::validate(body, t)?;
        // The generic validator has earlier dispatch lanes. This operation
        // needs the specific original translated-strip reconstruction proof.
        super::super::sweep_extrude::certify_wall(body, t)?;
        let d = super::super::sweep_extrude::certified_wall_delta(body)?;
        if d.x != 0. || d.y != 0. || d.z <= t {
            return Err(unsupported(
                "this axial split needs the strip's local +Z ruling",
            ));
        }

        // These are existing authored boundary edge records, not regenerated
        // isocurves from a fitted cylinder.
        let mut bottom = Vec::new();
        let mut top = Vec::new();
        for f in &body.faces {
            let Surface3D::NurbsSurface { surface } = &f.surface else {
                return Err(unsupported("missing literal rational strip surface"));
            };
            if (
                surface.degree_u,
                surface.num_u,
                surface.degree_v,
                surface.num_v,
            ) != (2, 3, 1, 2)
                || surface.knots_v != [0., 0., 1., 1.]
                || f.domain.v != UNIT
                || f.orientation != Orientation::Forward
            {
                return Err(unsupported(
                    "expected four complete natural rational quadrants",
                ));
            }
            let lid = f
                .outer_loop
                .as_ref()
                .ok_or_else(|| unsupported("missing natural strip loop"))?;
            let ring = record(&body.loops, |r| &r.id == lid)?;
            for i in 0..=1 {
                let v = i as f64;
                let boundary = ring
                    .coedges
                    .iter()
                    .find_map(|id| {
                        let c = body.coedges.iter().find(|c| &c.id == id)?;
                        matches!(c.pcurve, PCurve2D::Line { start, end, .. }
                        if start[1] == v && end[1] == v && start[0] != end[0])
                        .then_some(c)
                    })
                    .ok_or_else(|| unsupported("missing owned constant-V curve"))?;
                let e = record(&body.edges, |e| e.id == boundary.edge)?;
                let Curve3D::NurbsCurve { curve } = &e.curve else {
                    return Err(unsupported(
                        "the two rims must retain their literal NURBS masters",
                    ));
                };
                if curve.degree != 2 || curve.control_points.len() != 3 {
                    return Err(unsupported(
                        "one full rational quadratic master per quadrant",
                    ));
                }
                if i == 0 {
                    bottom.push(e)
                } else {
                    top.push(e)
                }
            }
        }
        let z = |es: &[&Edge]| -> R<f64> {
            let Curve3D::NurbsCurve { curve } = &es[0].curve else {
                return Err(unsupported("missing first owned rational span"));
            };
            let z = curve.control_points[0].pos.z;
            if !es.iter().all(|e| {
                matches!(&e.curve, Curve3D::NurbsCurve { curve }
                    if curve.control_points.iter().all(|p| p.pos.z == z))
            }) {
                return Err(unsupported(
                    "the four tensor rims are not constant axial heights",
                ));
            }
            Ok(z)
        };
        let ends = [z(&bottom)?, z(&top)?];
        if exact_sub(ends[1], ends[0])? != d.z {
            return Err(unsupported("the source height and its exact ruling differ"));
        }
        let mut locations = BTreeMap::new();
        let v = |id| record(&body.vertices, |v| &v.id == id).map(|v| v.position.z);
        for e in &body.edges {
            let loc = match &e.curve {
                Curve3D::NurbsCurve { .. } if bottom.iter().any(|x| x.id == e.id) => {
                    Location::Bottom
                }
                Curve3D::NurbsCurve { .. } if top.iter().any(|x| x.id == e.id) => Location::Top,
                Curve3D::Line { start, end }
                    if start.z == ends[0]
                        && end.z == ends[1]
                        && start.x == end.x
                        && start.y == end.y
                        && e.domain == UNIT =>
                {
                    Location::Ruling
                }
                _ => return Err(unsupported("unproved edge in periodic strip ownership")),
            };
            let sorted = [level(v(&e.start)?, ends)?, level(v(&e.end)?, ends)?];
            if match loc {
                Location::Bottom => sorted != [Location::Bottom, Location::Bottom],
                Location::Top => sorted != [Location::Top, Location::Top],
                Location::Ruling => sorted != [Location::Bottom, Location::Top],
            } {
                return Err(unsupported("invalid endpoint lineage on actual strip edge"));
            }
            locations.insert(e.id.clone(), loc);
        }
        for ring in [&bottom, &top] {
            if !(0..4).all(|i| ring[i].end == ring[(i + 1) % 4].start) {
                return Err(unsupported(
                    "periodic natural rim does not close by its original vertices",
                ));
            }
        }
        let ids = |es: Vec<&Edge>| -> R<[EdgeId; 4]> {
            es.into_iter()
                .map(|e| e.id.clone())
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| unsupported("expected four owned chart boundaries"))
        };
        Ok(Self {
            body,
            ends,
            rim_ids: [ids(bottom)?, ids(top)?],
            locations,
        })
    }

    fn crop(&self, id: BodyId, side: usize, z: f64, t: f64) -> R<BrepBodyV2> {
        // Exact affine restriction along V. The u basis, homogeneous XY
        // controls, rational weights, side domains, and all owner/twin links
        // remain literally the source records.
        let endpoint = 1 - side;
        let old = self.ends[endpoint];
        let replace = |x: &mut Vec3| {
            if x.z == old {
                x.z = z;
            }
        };
        let mut b = self.body.clone();
        b.id = id;
        for v in &mut b.vertices {
            replace(&mut v.position);
        }
        for e in &mut b.edges {
            match &mut e.curve {
                Curve3D::Line { start, end } => {
                    replace(start);
                    replace(end);
                }
                Curve3D::NurbsCurve { curve } => {
                    for p in &mut curve.control_points {
                        replace(&mut p.pos);
                    }
                }
                _ => {
                    return Err(unsupported(
                        "unexpected source master in tensor restriction",
                    ))
                }
            }
        }
        for f in &mut b.faces {
            let Surface3D::NurbsSurface { surface } = &mut f.surface else {
                return Err(unsupported("unexpected carrier in tensor restriction"));
            };
            for p in &mut surface.control_points {
                replace(&mut p.pos);
            }
        }
        validate::validate(&b, t)?;
        Ok(b)
    }

    fn seam(&self, b: &BrepBodyV2, cap: usize) -> R<Vec<crate::NurbsCurve>> {
        self.rim_ids[cap]
            .iter()
            .map(|id| {
                let e = record(&b.edges, |e| &e.id == id)?;
                let Curve3D::NurbsCurve { curve } = &e.curve else {
                    return Err(unsupported("split section master lost its rational basis"));
                };
                if e.domain.min != curve.domain().0 || e.domain.max != curve.domain().1 {
                    return Err(unsupported(
                        "split changed a finite original section parameter range",
                    ));
                }
                Ok(curve.clone())
            })
            .collect()
    }
}

fn same_master(a: &crate::NurbsCurve, b: &crate::NurbsCurve) -> bool {
    a.degree == b.degree
        && a.closed == b.closed
        && a.knots
            .iter()
            .map(|x| x.to_bits())
            .eq(b.knots.iter().map(|x| x.to_bits()))
        && a.control_points
            .iter()
            .map(|q| {
                [
                    q.pos.x.to_bits(),
                    q.pos.y.to_bits(),
                    q.pos.z.to_bits(),
                    q.weight.to_bits(),
                ]
            })
            .eq(b.control_points.iter().map(|q| {
                [
                    q.pos.x.to_bits(),
                    q.pos.y.to_bits(),
                    q.pos.z.to_bits(),
                    q.weight.to_bits(),
                ]
            }))
}

pub(crate) fn area_section(body: &BrepBodyV2, t: f64) -> R<(f64, f64, f64)> {
    // Reuse the actual source certificate and original angular lower
    // rim, not an inferred radius or a display fit.
    let face = body
        .faces
        .first()
        .ok_or_else(|| unsupported("missing periodic area face"))?;
    let strip = Strip::read(body, &face.id, t)?;
    let masters = strip.seam(body, 0)?;
    let (radius, weight) = planar::quadrant_dimensions(&masters, t)?;
    Ok((radius, weight, exact_sub(strip.ends[1], strip.ends[0])?))
}

pub(crate) struct PeriodicCut {
    pub(crate) sheets: [[BrepBodyV2; 2]; 2],
    pub(crate) evolution: TopologyEvolution,
}

pub(crate) fn split_periodic_ruled_plane(
    body: &BrepBodyV2,
    selected: &FaceId,
    cutter: &BrepBodyV2,
    cutter_face: &FaceId,
    output: [[BodyId; 2]; 2],
    t: f64,
) -> R<PeriodicCut> {
    if body.placement != cutter.placement {
        return Err(unsupported(
            "periodic strip and finite cutter need the same authored frame",
        ));
    }
    let mut ids = BTreeSet::from([&body.id, &cutter.id]);
    if output
        .iter()
        .flatten()
        .any(|id| id.0.trim().is_empty() || !ids.insert(id))
    {
        return Err(unsupported(
            "four distinct original periodic output names are required",
        ));
    }
    let strip = Strip::read(body, selected, t)?;
    let plane = planar::Rectangle::read(cutter, cutter_face, t)?;
    let station = plane.frame.origin.z;
    if !(exact_sub(station, strip.ends[0])? > t && exact_sub(strip.ends[1], station)? > t) {
        return Err(unsupported(
            "section must be strictly inside the physical strip height",
        ));
    }
    let [[lo, hi], [inside, outside]] = output;
    let below = strip.crop(lo, 0, station, t)?;
    let above = strip.crop(hi, 1, station, t)?;
    let masters = strip.seam(&below, 1)?;
    let upper_masters = strip.seam(&above, 0)?;
    if !masters
        .iter()
        .zip(&upper_masters)
        .all(|(a, b)| same_master(a, b))
    {
        return Err(unsupported(
            "opposite native sides no longer share the literal section masters",
        ));
    }
    let [disk, surround] = plane.products([inside, outside], &masters, t)?;
    for planar in [&disk, &surround] {
        let rim = verify_planar_product(planar, t)?;
        if !masters
            .iter()
            .zip(&rim.curves)
            .all(|(a, b)| same_master(a, b))
        {
            return Err(unsupported(
                "planar trim no longer owns the identical periodic section masters",
            ));
        }
    }
    let sheets = [[below, above], [disk, surround]];
    let evolution = lineage(&strip, &plane, &sheets)?;
    Ok(PeriodicCut { sheets, evolution })
}

fn topology(b: &BrepBodyV2) -> Vec<TopologyId> {
    let mut ids = vec![TopologyId::Body(b.id.clone())];
    macro_rules! add {
        ($table:ident,$kind:ident) => {
            ids.extend(b.$table.iter().map(|x| TopologyId::$kind(x.id.clone())));
        };
    }
    add!(shells, Shell);
    add!(faces, Face);
    add!(loops, Loop);
    add!(coedges, Coedge);
    add!(edges, Edge);
    add!(vertices, Vertex);
    ids
}
fn reference(b: &BrepBodyV2, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity,
    }
}
fn link(e: &mut TopologyEvolution, source: TopologyRef, into: Vec<TopologyRef>) {
    if let [to] = into.as_slice() {
        e.preserved.push(PreservedTopology {
            from: source,
            to: to.clone(),
        });
    } else {
        e.split.push(SplitTopology { from: source, into });
    }
}

fn lineage(
    strip: &Strip<'_>,
    plane: &planar::Rectangle<'_>,
    s: &[[BrepBodyV2; 2]; 2],
) -> R<TopologyEvolution> {
    let mut out = TopologyEvolution::default();
    let b = strip.body;
    let mut retained = BTreeSet::new();
    for id in topology(b) {
        let location = match &id {
            TopologyId::Edge(e) => strip.locations[e],
            TopologyId::Vertex(id) => {
                level(record(&b.vertices, |v| &v.id == id)?.position.z, strip.ends)?
            }
            TopologyId::Coedge(id) => strip.locations[&record(&b.coedges, |c| &c.id == id)?.edge],
            _ => Location::Ruling,
        };
        let mut next = Vec::new();
        for (side, child) in s[0].iter().enumerate() {
            if !location.owns(side) {
                continue;
            }
            let to = match &id {
                TopologyId::Body(_) => TopologyId::Body(child.id.clone()),
                other => other.clone(),
            };
            retained.insert((child.id.clone(), to.clone()));
            next.push(reference(child, to));
        }
        link(&mut out, reference(b, id), next);
    }
    for id in topology(plane.body) {
        let mut next = Vec::new();
        for (side, b) in s[1].iter().enumerate() {
            if side == 0
                && !matches!(
                    &id,
                    TopologyId::Body(_) | TopologyId::Shell(_) | TopologyId::Face(_)
                )
            {
                continue;
            }
            let to = match &id {
                TopologyId::Body(_) => TopologyId::Body(b.id.clone()),
                other => other.clone(),
            };
            retained.insert((b.id.clone(), to.clone()));
            next.push(reference(b, to));
        }
        link(&mut out, reference(plane.body, id), next);
    }
    for b in s.iter().flatten() {
        for id in topology(b) {
            if !retained.contains(&(b.id.clone(), id.clone())) {
                out.created.push(reference(b, id));
            }
        }
    }
    Ok(out)
}
