//! Bridge from sealed convex planar trim receipts to the exact closed-shell
//! stitcher. This adapter pairs agreed analytic rail uses; it does not
//! select fragments or infer matching from proximity. A long selected use is
//! partitioned only by exactly coincident certified endpoints on the same
//! body-qualified rail master.
use super::super::*;
use super::stitch::{
    StitchFace, StitchRail, StitchUse, StitchVertex, StitchedShell, stitch_selected_shell,
};
use super::trim_split::{
    ConvexPlanarFragment, DirectedInterval, LineMaster, RailKey, TrimUse, TrimVertex, VertexOrigin,
    restrict_authored_parameter_trim,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;

const OP: &str = "boolean.stitch_trimmed";
const LIMIT: usize = 16_384;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

type R<T> = Result<T, BrepV2Error>;
type Point = [u64; 3];

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}

fn unresolved(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentSense {
    SelectedAsAuthored,
    /// The material-side selector may retain an opposing cutter face.
    /// Reverses every traversal and face orientation together, not the support.
    ReversedForSelection,
}

#[derive(Debug, Clone, Copy)]
pub struct SelectedConvexFragment<'a> {
    pub fragment: &'a ConvexPlanarFragment,
    pub sense: FragmentSense,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OriginalRailUse {
    pub owner: TopologyRef,
    pub sense: FragmentSense,
    /// Atomic use in the original directed master/chart parameterizations.
    pub trim: TrimUse,
    /// Unmodified certified use from the originating selected fragment.
    pub authoring_trim: TrimUse,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdaptedRailReceipt {
    /// Derived output edge, exactly reparameterized to [0,1]. The original
    /// master/chart/interval live in the source receipts, not the stored edge.
    pub edge: TopologyRef,
    pub sources: [OriginalRailUse; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdaptedStitchedShell {
    pub stitched: StitchedShell,
    pub rails: Vec<AdaptedRailReceipt>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RefKey(BodyId, TopologyId);

impl From<&TopologyRef> for RefKey {
    fn from(r: &TopologyRef) -> Self {
        Self(r.body.clone(), r.entity.clone())
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum RailName {
    Authored(RefKey),
    /// Support order is the authoritative SSI receipt order, not arbitrarily sorted.
    Section(RefKey, RefKey, u32),
}

impl From<&RailKey> for RailName {
    fn from(k: &RailKey) -> Self {
        match k {
            RailKey::Authored(r) => Self::Authored(r.into()),
            RailKey::Section(k) => Self::Section((&k.first).into(), (&k.second).into(), k.branch),
        }
    }
}

fn point(p: Vec3) -> R<Point> {
    let xyz = [p.x, p.y, p.z];
    if xyz.iter().any(|x| !x.is_finite()) {
        return Err(unsupported("sealed trim endpoint is not finite"));
    }
    Ok(xyz.map(|x| if x == 0. { 0 } else { x.to_bits() }))
}

fn flip(o: Orientation) -> Orientation {
    match o {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

fn require_line(u: &TrimUse) -> R<([f64; 2], [f64; 2])> {
    let PCurve2D::Line { start, end, domain } = &u.pcurve else {
        return Err(unsupported("bridge supports only sealed affine line trims"));
    };
    if !domain.min.is_finite() || !domain.max.is_finite() || domain.min >= domain.max {
        return Err(unsupported(
            "sealed line trim interval is not finite and increasing",
        ));
    }
    Ok((*start, *end))
}

fn rail_sources(k: &RailKey) -> Vec<TopologyRef> {
    match k {
        RailKey::Authored(r) => vec![r.clone()],
        RailKey::Section(k) => vec![k.first.clone(), k.second.clone()],
    }
}

fn vertex_sources(o: &VertexOrigin) -> Vec<TopologyRef> {
    match o {
        VertexOrigin::Authored(r) => vec![r.clone()],
        VertexOrigin::OnRail { rail, .. } => rail_sources(rail),
    }
}

struct Use<'a> {
    parent: &'a TrimUse,
    raw: TrimUse,
    start: Point,
    end: Point,
    reversed: bool,
    uv: ([f64; 2], [f64; 2]),
}

impl Use<'_> {
    fn points(&self) -> (Vec3, Vec3) {
        if self.reversed {
            (self.raw.end.point, self.raw.start.point)
        } else {
            (self.raw.start.point, self.raw.end.point)
        }
    }
    fn origins(&self) -> (&VertexOrigin, &VertexOrigin) {
        if self.reversed {
            (&self.raw.end.origin, &self.raw.start.origin)
        } else {
            (&self.raw.start.origin, &self.raw.end.origin)
        }
    }
    fn params(&self) -> (f64, f64) {
        let t = self.raw.interval;
        if self.reversed {
            (t.end, t.start)
        } else {
            (t.start, t.end)
        }
    }
}

struct Face<'a> {
    input: SelectedConvexFragment<'a>,
    uses: Vec<Use<'a>>,
    slots: usize,
}

type FaceKey = (RefKey, Vec<Point>);
type SegmentKey = (RailName, Point, Point);

#[derive(Clone, Copy)]
struct Location {
    face: usize,
    edge: usize,
}

fn root(links: &mut [usize], mut node: usize) -> usize {
    while links[node] != node {
        links[node] = links[links[node]];
        node = links[node];
    }
    node
}
fn join(links: &mut [usize], a: usize, b: usize) {
    let a = root(links, a);
    let b = root(links, b);
    links[a.max(b)] = a.min(b);
}

fn start_slot(f: &Face<'_>, i: usize) -> usize {
    f.slots + i
}
fn end_slot(f: &Face<'_>, i: usize) -> usize {
    f.slots + (i + 1) % f.uses.len()
}

/// A parameter on one rail master. Only signed zero is normalized; adjacent
/// binary floating values are never identified.
#[derive(Clone, Copy, PartialEq)]
struct Param(f64);
impl Eq for Param {}
impl Ord for Param {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}
impl PartialOrd for Param {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Param {
    fn new(t: f64) -> Self {
        debug_assert!(t.is_finite());
        Self(if t == 0. { 0. } else { t })
    }
}

#[derive(Default)]
struct Event {
    point: Option<Vec3>,
    start: Vec<(usize, usize)>,
    end: Vec<(usize, usize)>,
}

struct RailEvents {
    master: LineMaster,
    boundaries: BTreeMap<Param, Event>,
}

/// No master evaluation supplies a vertex. The points already exist on
/// sealed incident trim endpoints. A restriction only proves and transfers
/// their parameters into the opposite use's original chart.
fn restrict_atom(parent: &TrimUse, start: (f64, Vec3), end: (f64, Vec3)) -> R<TrimUse> {
    if start.0 == parent.interval.start && end.0 == parent.interval.end {
        return Ok(parent.clone());
    }
    let (a, b) = require_line(parent)?;
    let PCurve2D::Line { domain: d, .. } = parent.pcurve else {
        return Err(unsupported("common rail restriction needs a line chart"));
    };
    let mut master_span = parent.interval.increasing();
    let forward = parent.interval.start < parent.interval.end;
    master_span.min = Param::new(master_span.min).0;
    master_span.max = Param::new(master_span.max).0;
    let interval = DirectedInterval {
        start: start.0,
        end: end.0,
    };
    let restrict = |p, q| {
        restrict_authored_parameter_trim(
            &PCurve2D::Line {
                start: p,
                end: q,
                domain: master_span,
            },
            interval,
        )
    };
    let PCurve2D::Line {
        start: uv0,
        end: uv1,
        ..
    } = (if forward {
        restrict(a, b)?
    } else {
        restrict(b, a)?
    })
    else {
        return Err(unsupported("common rail restriction did not return a line"));
    };
    let p = [d.min, 0.];
    let q = [d.max, 0.];
    let PCurve2D::Line {
        start: t0, end: t1, ..
    } = (if forward {
        restrict(p, q)?
    } else {
        restrict(q, p)?
    })
    else {
        return Err(unsupported(
            "common rail restriction did not return a parameter",
        ));
    };
    let endpoint = |t, position| {
        if t == parent.interval.start {
            parent.start.clone()
        } else if t == parent.interval.end {
            parent.end.clone()
        } else {
            TrimVertex {
                point: position,
                origin: VertexOrigin::OnRail {
                    rail: parent.rail.clone(),
                    parameter: t,
                },
            }
        }
    };
    let domain = ParameterRange {
        min: t0[0],
        max: t1[0],
    };
    if domain.min >= domain.max {
        return Err(unresolved(
            "common interval collapses the exact original chart span",
        ));
    }
    Ok(TrimUse {
        rail: parent.rail.clone(),
        authored_use: parent.authored_use.clone(),
        master: parent.master,
        interval,
        pcurve: PCurve2D::Line {
            start: uv0,
            end: uv1,
            domain,
        },
        start: endpoint(start.0, start.1),
        end: endpoint(end.0, end.1),
    })
}

fn segment_uses(faces: &mut [Face<'_>]) -> R<()> {
    type Piece = ((f64, Vec3), (f64, Vec3));
    let mut groups = BTreeMap::<RailName, RailEvents>::new();
    let mut pieces = BTreeMap::<(usize, usize), Vec<Piece>>::new();
    for (i, f) in faces.iter().enumerate() {
        for (j, u) in f.uses.iter().enumerate() {
            let c = &u.raw;
            let g = groups
                .entry((&c.rail).into())
                .or_insert_with(|| RailEvents {
                    master: c.master,
                    boundaries: BTreeMap::new(),
                });
            if g.master != c.master {
                return Err(unresolved(
                    "shared rail identity has another exact master and lacks its opposite certified use",
                ));
            }
            let forward = c.interval.start < c.interval.end;
            for (t, p, entering) in [
                (c.interval.start, c.start.point, forward),
                (c.interval.end, c.end.point, !forward),
            ] {
                let event = g.boundaries.entry(Param::new(t)).or_default();
                if let Some(q) = event.point {
                    if point(p)? != point(q)? {
                        return Err(unresolved(
                            "same rail parameter names disagree in their exact endpoint and lack opposite incidence",
                        ));
                    }
                } else {
                    event.point = Some(p);
                }
                if entering {
                    event.start.push((i, j));
                } else {
                    event.end.push((i, j));
                }
            }
        }
    }
    let mut count = 0usize;
    for g in groups.into_values() {
        let mut active = BTreeSet::new();
        let mut preceding = None;
        for (param, event) in g.boundaries {
            let p = event
                .point
                .ok_or_else(|| unresolved("rail event lacks certified endpoint"))?;
            if let Some((t0, p0)) = preceding {
                match active.len() {
                    0 => {}
                    2 => {
                        let mut pair = active.iter().copied();
                        let (ai, aj): (usize, usize) = pair.next().unwrap();
                        let (bi, bj) = pair.next().unwrap();
                        let (a, b) = (&faces[ai].uses[aj], &faces[bi].uses[bj]);
                        let up = |u: &Use<'_>| {
                            let (s, z) = u.params();
                            s < z
                        };
                        if ai == bi || up(a) == up(b) || point(p0)? == point(p)? {
                            return Err(unresolved(
                                "common rail atom must have two distinct opposite directed uses",
                            ));
                        }
                        count = count
                            .checked_add(2)
                            .filter(|&n| n <= LIMIT)
                            .ok_or_else(|| {
                                unsupported("common rail atoms exceed bounded bridge profile")
                            })?;
                        for location in [(ai, aj), (bi, bj)] {
                            pieces
                                .entry(location)
                                .or_default()
                                .push(((t0, p0), (param.0, p)));
                        }
                    }
                    _ => {
                        return Err(unresolved(
                            "an agreed exact rail subinterval lacks its opposite selected owner",
                        ));
                    }
                }
            }
            for key in event.end {
                if !active.remove(&key) {
                    return Err(unresolved("unbalanced rail interval end"));
                }
            }
            for key in event.start {
                if !active.insert(key) || active.len() > 2 {
                    return Err(unresolved(
                        "a source-authored incidence segment has more than two selected owners",
                    ));
                }
            }
            preceding = Some((param.0, p));
        }
        if !active.is_empty() {
            return Err(unresolved("unbalanced common rail endpoints"));
        }
    }

    for (i, f) in faces.iter_mut().enumerate() {
        let previous = std::mem::take(&mut f.uses);
        for (j, c) in previous.into_iter().enumerate() {
            let rows = pieces
                .remove(&(i, j))
                .ok_or_else(|| unresolved("selected trim has no covered common interval"))?;
            let up = c.raw.interval.start < c.raw.interval.end;
            for k in 0..rows.len() {
                let (s, z) = if up != c.reversed {
                    rows[k]
                } else {
                    rows[rows.len() - 1 - k]
                };
                let raw = if up {
                    restrict_atom(c.parent, s, z)?
                } else {
                    restrict_atom(c.parent, z, s)?
                };
                f.uses.push(make_use(c.parent, raw, c.reversed)?);
            }
        }
    }
    Ok(())
}

fn make_use<'a>(parent: &'a TrimUse, raw: TrimUse, reversed: bool) -> R<Use<'a>> {
    let uv = require_line(&raw)?;
    let a = point(raw.start.point)?;
    let b = point(raw.end.point)?;
    if a == b
        || !raw.interval.start.is_finite()
        || !raw.interval.end.is_finite()
        || raw.interval.start == raw.interval.end
    {
        return Err(unresolved(
            "collapsed geometric or master interval on selected trim",
        ));
    }
    Ok(Use {
        parent,
        raw,
        start: if reversed { b } else { a },
        end: if reversed { a } else { b },
        reversed,
        uv: if reversed { (uv.1, uv.0) } else { uv },
    })
}

/// Elected patches must already be classified. A raw rail can be partitioned
/// at finite endpoints of its own certified incident receipts only; two
/// distinct opposite owner uses must cover every resulting interval.
pub fn stitch_convex_fragments(
    output: BodyId,
    common: RigidPlacement,
    selected: &[SelectedConvexFragment<'_>],
    tolerance: f64,
) -> R<AdaptedStitchedShell> {
    if !(4..=LIMIT).contains(&selected.len()) {
        return Err(unsupported("closed shell needs a bounded face count"));
    }
    let mut ordered = BTreeMap::<FaceKey, Face<'_>>::new();
    let mut n = 0usize;
    for s in selected.iter().copied() {
        let p = s.fragment;
        if p.placement() != common {
            return Err(unsupported(
                "sealed fragment placement does not match the common output frame",
            ));
        }
        let row = p.uses();
        if row.len() < 3 {
            return Err(unresolved("sealed fragment has fewer than three uses"));
        }
        n = n
            .checked_add(row.len())
            .filter(|&x| x <= LIMIT)
            .ok_or_else(|| unsupported("selected trim incidence exceeds bounded bridge profile"))?;
        let mut uses = Vec::with_capacity(row.len());
        let reversed = s.sense == FragmentSense::ReversedForSelection;
        for u in if reversed {
            row.iter().rev().collect::<Vec<_>>()
        } else {
            row.iter().collect::<Vec<_>>()
        } {
            uses.push(make_use(u, u.clone(), reversed)?);
        }
        let first = uses
            .iter()
            .enumerate()
            .min_by_key(|(_, u)| u.start)
            .unwrap()
            .0;
        uses.rotate_left(first);
        let face_key = (p.owner().into(), uses.iter().map(|u| u.start).collect());
        if ordered
            .insert(
                face_key,
                Face {
                    input: s,
                    uses,
                    slots: 0,
                },
            )
            .is_some()
        {
            return Err(unresolved(
                "duplicate selected fragment for one authored face boundary",
            ));
        }
    }
    let mut faces = ordered.into_values().collect::<Vec<_>>();
    segment_uses(&mut faces)?;
    let mut seams = BTreeMap::<SegmentKey, Vec<Location>>::new();
    let mut slots = 0;
    for (i, f) in faces.iter_mut().enumerate() {
        f.slots = slots;
        slots += f.uses.len();
        for (j, u) in f.uses.iter().enumerate() {
            let key = ((&u.raw.rail).into(), u.start.min(u.end), u.start.max(u.end));
            let list = seams.entry(key).or_default();
            if list.len() == 2 {
                return Err(unresolved(
                    "a source-authored incidence segment has more than two selected owners",
                ));
            }
            list.push(Location { face: i, edge: j });
        }
    }
    let mut links = (0..slots).collect::<Vec<_>>();
    let mut use_names = vec![0; slots];
    let mut rail_receipts = Vec::with_capacity(seams.len());
    for (rank, locations) in seams.into_values().enumerate() {
        let [a, b] = locations.as_slice() else {
            return Err(unresolved(
                "an agreed exact rail subinterval lacks its opposite selected owner",
            ));
        };
        if a.face == b.face {
            return Err(unresolved(
                "one selected planar fragment cannot own both sides of a rail",
            ));
        }
        let fa = &faces[a.face];
        let fb = &faces[b.face];
        let ua = &fa.uses[a.edge];
        let ub = &fb.uses[b.edge];
        let (sa, za) = ua.params();
        let (sb, zb) = ub.params();
        if ua.start != ub.end
            || ua.end != ub.start
            || ua.raw.master != ub.raw.master
            || sa != zb
            || za != sb
        {
            return Err(unresolved(
                "rail master's exact shared interval or opposite traversal disagrees",
            ));
        }
        // This is the only inter-face vertex equivalence: an explicit
        // matching owner/rail/interval pair. XYZ is a consistency check,
        // never authorization to weld unrelated authored topology.
        let sa = start_slot(fa, a.edge);
        let za = end_slot(fa, a.edge);
        let sb = start_slot(fb, b.edge);
        let zb = end_slot(fb, b.edge);
        join(&mut links, sa, zb);
        join(&mut links, za, sb);
        use_names[sa] = rank;
        use_names[sb] = rank;
        rail_receipts.push(AdaptedRailReceipt {
            edge: TopologyRef {
                body: output.clone(),
                entity: TopologyId::Edge(EdgeId(format!("stitch-e:r{rank}"))),
            },
            sources: [(fa, ua), (fb, ub)].map(|(f, u)| OriginalRailUse {
                owner: f.input.fragment.owner().clone(),
                sense: f.input.sense,
                trim: u.raw.clone(),
                authoring_trim: u.parent.clone(),
            }),
        });
    }

    let mut selected = Vec::with_capacity(faces.len());
    for (i, f) in faces.iter().enumerate() {
        let p = f.input.fragment;
        let mut boundary = Vec::with_capacity(f.uses.len());
        for (j, u) in f.uses.iter().enumerate() {
            let (a, b) = u.points();
            let (o, z) = u.origins();
            let start = start_slot(f, j);
            let end = end_slot(f, j);
            let key_a = root(&mut links, start);
            let key_b = root(&mut links, end);
            boundary.push(StitchUse {
                rail: StitchRail {
                    key: format!("r{}", use_names[start]),
                    start: StitchVertex {
                        key: format!("v{key_a}"),
                        position: a,
                        sources: vertex_sources(o),
                    },
                    end: StitchVertex {
                        key: format!("v{key_b}"),
                        position: b,
                        sources: vertex_sources(z),
                    },
                    curve: Curve3D::Line { start: a, end: b },
                    domain: UNIT,
                    sources: rail_sources(&u.raw.rail),
                },
                orientation: Orientation::Forward,
                pcurve: PCurve2D::Line {
                    start: u.uv.0,
                    end: u.uv.1,
                    domain: UNIT,
                },
                sources: u.raw.authored_use.iter().cloned().collect(),
            });
        }
        selected.push(StitchFace {
            key: format!("f{i}"),
            surface: Surface3D::Plane { frame: p.frame() },
            domain: p.domain(),
            orientation: if f.input.sense == FragmentSense::ReversedForSelection {
                flip(p.orientation())
            } else {
                p.orientation()
            },
            boundary,
            sources: vec![p.owner().clone()],
            loop_sources: vec![TopologyRef {
                body: p.owner().body.clone(),
                entity: TopologyId::Loop(p.source_loop().clone()),
            }],
        });
    }
    let stitched = stitch_selected_shell(output, common, &selected, tolerance)?;
    let output_refs: BTreeSet<_> = stitched
        .lineage
        .iter()
        .map(|l| RefKey::from(&l.output))
        .collect();
    if !rail_receipts
        .iter()
        .all(|r| output_refs.contains(&RefKey::from(&r.edge)))
    {
        return Err(unresolved(
            "stitch output did not retain the promised analytic rail IDs",
        ));
    }
    Ok(AdaptedStitchedShell {
        stitched,
        rails: rail_receipts,
    })
}

#[cfg(test)]
#[path = "stitch_adapter_tests.rs"]
mod tests;
