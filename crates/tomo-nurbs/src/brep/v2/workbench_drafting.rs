//! Read-only engineering drawings from the native model. Coordinates in the drawing
//! chart are physical metres; in perspective they measure the target plane.
use super::{BrepBodyV2, BrepV2Error, Curve3D, Orientation, ParameterRange, Surface3D};
use serde::{Deserialize, Serialize};
use tomo_geom::{Plane, Vec3};
pub type DrawingTransform = [[f64; 4]; 4];
type R<T> = Result<T, BrepV2Error>;
type P = [f64; 2];
const EPS: f64 = 1e-9;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawingLayer {
    Visible,
    Hidden,
    Section,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingStroke {
    pub source: String,
    pub edge: Option<String>,
    pub layer: DrawingLayer,
    pub points: Vec<P>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingView {
    pub name: String,
    pub strokes: Vec<DrawingStroke>,
}
#[derive(Debug, Clone, Copy)]
pub struct DrawingCamera {
    pub origin: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub toward_viewer: Vec3,
    pub focal_distance: Option<f64>,
}
impl DrawingCamera {
    fn ortho(right: Vec3, up: Vec3) -> Self {
        Self {
            origin: Vec3::zero(),
            right,
            up,
            toward_viewer: right.cross(up).normalize(),
            focal_distance: None,
        }
    }
    pub fn top() -> Self {
        Self::ortho(Vec3::unit_x(), Vec3::unit_y())
    }
    pub fn front() -> Self {
        Self::ortho(Vec3::unit_x(), Vec3::unit_z())
    }
    pub fn right() -> Self {
        Self::ortho(Vec3::unit_y(), Vec3::unit_z())
    }
    pub fn isometric() -> Self {
        Self::ortho(
            Vec3::new(1., 1., 0.).normalize(),
            Vec3::new(-1., 1., 2.).normalize(),
        )
    }
}

mod curved;
mod geometry;
mod nurbs_stroke;
mod planar;
mod support_extent;
mod tangents;
use super::Face;
use curved::CurvedFace;
use geometry::*;
use planar::PlanarMask;
use std::collections::BTreeMap;

fn invalid(s: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "Make2D",
        reason: s.into(),
    }
}
fn finite3(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
impl DrawingCamera {
    fn normalized(self) -> R<Self> {
        let n = self.toward_viewer.normalize();
        let x = (self.right - n * self.right.dot(n)).normalize();
        let y = n.cross(x).normalize();
        if !finite3(self.origin)
            || n.length() == 0.
            || x.length() == 0.
            || y.dot(self.up) <= 0.
            || self
                .focal_distance
                .is_some_and(|f| !f.is_finite() || f <= 0.)
        {
            return Err(invalid(
                "Choose a finite view with nonparallel camera axes and a positive target distance.",
            ));
        }
        Ok(Self {
            right: x,
            up: y,
            toward_viewer: n,
            ..self
        })
    }
    pub fn eye(self) -> Option<Vec3> {
        self.focal_distance
            .map(|f| self.origin + self.toward_viewer * f)
    }
    fn depth(self, p: Vec3) -> f64 {
        (p - self.origin).dot(self.toward_viewer)
    }
    fn near_margin(self, p: Vec3) -> f64 {
        self.focal_distance
            .map_or(1., |f| f - self.depth(p) - (f * 1e-9).max(1e-9))
    }
    pub fn project(self, p: Vec3) -> P {
        let q = p - self.origin;
        let k = self
            .focal_distance
            .map_or(1., |f| f / (f - q.dot(self.toward_viewer)));
        [k * q.dot(self.right), k * q.dot(self.up)]
    }
    fn world_fraction(self, a: Vec3, b: Vec3, s: f64) -> f64 {
        self.focal_distance.map_or(s, |f| {
            let u = f - self.depth(a);
            let v = f - self.depth(b);
            s * u / (v * (1. - s) + s * u)
        })
    }
    fn screen_fraction(self, a: Vec3, b: Vec3, t: f64) -> f64 {
        self.focal_distance.map_or(t, |f| {
            let u = f - self.depth(a);
            let v = f - self.depth(b);
            t * v / (u * (1. - t) + v * t)
        })
    }
}
pub fn project_scene(
    name: &str,
    camera: DrawingCamera,
    bodies: &[&BrepBodyV2],
    curves: &[(&str, &Curve3D)],
    section: Option<Plane>,
) -> R<DrawingView> {
    let bs: Vec<_> = bodies
        .iter()
        .map(|b| (b.id.0.as_str(), *b, from_pose(b.placement.frame())))
        .collect();
    let cs: Vec<_> = curves.iter().map(|&(id, c)| (id, c, ID)).collect();
    project_placed_scene(name, camera, &bs, &cs, section)
}
pub fn project_placed_scene(
    name: &str,
    camera: DrawingCamera,
    bodies: &[(&str, &BrepBodyV2, DrawingTransform)],
    curves: &[(&str, &Curve3D, DrawingTransform)],
    section: Option<Plane>,
) -> R<DrawingView> {
    project_placed_scene_with_options(name, camera, bodies, curves, section, false)
}
struct Candidate<'a> {
    source: &'a str,
    edge: Option<&'a str>,
    points: Vec<Vec3>,
    section: bool,
    owner: Option<usize>,
    master: Option<(&'a Curve3D, DrawingTransform, Vec<f64>)>,
}
struct CurvedMask<'a> {
    face: CurvedFace<'a>,
    source: &'a str,
    support: &'a Surface3D,
    borders: Vec<Vec<P>>,
    bounds: Option<Bounds>,
}
fn clip_plane3(
    p: Vec3,
    q: Vec3,
    cam: DrawingCamera,
    section: Option<Plane>,
) -> Option<(Vec3, Vec3)> {
    let (a, b) = if let Some(s) = section {
        clip_segment(p, q, |r| {
            let h = (s.origin - r).dot(s.normal);
            if h.abs() <= EPS {
                0.
            } else {
                h
            }
        })?
    } else {
        (p, q)
    };
    if cam.focal_distance.is_some() {
        clip_segment(a, b, |r| cam.near_margin(r))
    } else {
        Some((a, b))
    }
}
pub fn project_placed_scene_with_options(
    name: &str,
    camera: DrawingCamera,
    bodies: &[(&str, &BrepBodyV2, DrawingTransform)],
    curves: &[(&str, &Curve3D, DrawingTransform)],
    section: Option<Plane>,
    include_tangents: bool,
) -> R<DrawingView> {
    let cam = camera.normalized()?;
    let section = match section {
        Some(s) if finite3(s.origin) && s.normal.length() > 0. && s.normal.length().is_finite() => {
            Some(Plane {
                normal: s.normal.normalize(),
                ..s
            })
        }
        None => None,
        _ => {
            return Err(invalid(
                "The section plane has no normal; pick a plane before sectioning.",
            ))
        }
    };
    let mut candidates = vec![];
    let mut flat = vec![];
    let mut curved = vec![];
    for &(source, b, m) in bodies {
        if super::native_subd::candidate(b){return Err(invalid("Convert native SubD with ToNURBS before B-Rep line drawing."));}
        let pts: BTreeMap<_, _> = b
            .edges
            .iter()
            .map(|e| (e.id.0.as_str(), curve_points(&e.curve, e.domain, &m)))
            .collect();
        let mut owners: BTreeMap<&str, Vec<(&Face, &super::Coedge)>> = BTreeMap::new();
        for face in &b.faces {
            let mut rings = vec![];
            let mut boundary = Vec::new();
            for lid in face.outer_loop.iter().chain(face.inner_loops.iter()) {
                rings.push(loop_points(b, lid, &pts)?);
                let l = b
                    .loops
                    .iter()
                    .find(|l| &l.id == lid)
                    .ok_or_else(|| invalid("Missing native trim loop."))?;
                for cid in &l.coedges {
                    let co = b
                        .coedges
                        .iter()
                        .find(|co| &co.id == cid)
                        .ok_or_else(|| invalid("Missing native coedge."))?;
                    owners
                        .entry(co.edge.0.as_str())
                        .or_default()
                        .push((face, co));
                    boundary.push(co.edge.0.as_str());
                }
            }
            if let Surface3D::Plane { frame } = &face.surface {
                let o = world(&m, frame.origin);
                let u = world(&m, frame.origin + frame.x_axis) - o;
                let v = world(&m, frame.origin + frame.y_axis) - o;
                let n = u.cross(v).normalize();
                if let Some(s) = section {
                    for points in planar::section_lines(&rings, o, n, s) {
                        candidates.push(Candidate {
                            source,
                            edge: None,
                            points,
                            section: true,
                            owner: None,
                            master: None,
                        });
                    }
                }
                flat.push(PlanarMask::new(&rings, o, n, cam, section));
            } else {
                let owner = curved.len();
                let mask = CurvedFace::new(b, face, m, cam, section)?;
                let mut borders: Vec<Vec<P>> = vec![];
                let mut add_border = |ps: &[Vec3]| {
                    for q in ps.windows(2) {
                        if let Some((a, b)) = clip_plane3(q[0], q[1], cam, None) {
                            borders.push(vec![cam.project(a), cam.project(b)]);
                        }
                    }
                };
                for id in boundary {
                    if let Some(p) = pts.get(id) {
                        add_border(p);
                    }
                }
                for points in mask.contours() {
                    add_border(&points);
                    candidates.push(Candidate {
                        source,
                        edge: None,
                        points,
                        section: false,
                        owner: Some(owner),
                        master: None,
                    });
                }
                for points in mask.sections() {
                    add_border(&points);
                    candidates.push(Candidate {
                        source,
                        edge: None,
                        points,
                        section: true,
                        owner: Some(owner),
                        master: None,
                    });
                }
                let bounds = support_extent::projected(face, &m, cam);
                curved.push(CurvedMask {
                    face: mask,
                    source,
                    support: &face.surface,
                    borders,
                    bounds,
                });
            }
        }
        for e in &b.edges {
            let adjacent = owners
                .get(e.id.0.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let parametric_seam = adjacent.len() == 2 && adjacent[0].0.id == adjacent[1].0.id;
            if parametric_seam
                || (!include_tangents
                    && adjacent.len() == 2
                    && tangents::shared_tangent(e, adjacent[0], adjacent[1]))
            {
                continue;
            }
            candidates.push(Candidate {
                source,
                edge: Some(e.id.0.as_str()),
                points: pts[e.id.0.as_str()].clone(),
                section: false,
                owner: None,
                master: (!matches!(e.curve, Curve3D::Line { .. })).then(|| {
                    (
                        &e.curve,
                        m,
                        curve_samples(&e.curve, e.domain, &m)
                            .into_iter()
                            .map(|(t, _)| t)
                            .collect(),
                    )
                }),
            })
        }
    }
    for &(source, c, m) in curves {
        let (ts, points): (Vec<_>, Vec<_>) = curve_samples(c, domain(c), &m).into_iter().unzip();
        candidates.push(Candidate {
            source,
            edge: None,
            points,
            section: false,
            owner: None,
            master: (!matches!(c, Curve3D::Line { .. })).then_some((c, m, ts)),
        });
    }
    let mut strokes = vec![];
    let mut seen_contours = std::collections::BTreeSet::new();
    for path in candidates {
        let start_index = strokes.len();
        let mut current: Option<DrawingStroke> = None;
        let flush = |v: &mut Option<DrawingStroke>, out: &mut Vec<_>| {
            if let Some(s) = v.take() {
                out.push(s);
            }
        };
        for (j, seg) in path.points.windows(2).enumerate() {
            let Some((a, b)) = clip_plane3(
                seg[0],
                seg[1],
                cam,
                if path.section { None } else { section },
            ) else {
                flush(&mut current, &mut strokes);
                continue;
            };
            let qa = cam.project(a);
            let qb = cam.project(b);
            let d = sub(qb, qa);
            if !qa.into_iter().chain(qb).all(f64::is_finite) {
                return Err(invalid(
                    "The camera projection overflowed; move the eye away from the drawing.",
                ));
            }
            if dot(d, d) <= EPS * EPS {
                continue;
            }
            let bbox = Bounds::from([qa, qb].into_iter());
            let mut events = vec![0., 1.];
            let masks: Vec<_> = flat
                .iter()
                .filter(|m| !path.section && m.bbox.intersects(&bbox))
                .collect();
            let cm: Vec<_> = curved
                .iter()
                .enumerate()
                .filter(|(i, m)| {
                    !path.section
                        && path.owner.is_none_or(|k| {
                            k != *i
                                && (m.source != curved[k].source || m.support != curved[k].support)
                        })
                        && m.bounds.as_ref().is_none_or(|v| v.intersects(&bbox))
                })
                .map(|(_, m)| m)
                .collect();
            for m in &masks {
                m.events(a, b, qa, qb, cam, &mut events);
            }
            for m in &cm {
                let mut ts = vec![];
                m.face.events(a, b, &mut ts);
                events.extend(
                    ts.into_iter()
                        .filter(|&t| t > 0. && t < 1.)
                        .map(|t| cam.screen_fraction(a, b, t)),
                );
                for s in &m.borders {
                    line_crossings(qa, qb, s[0], s[1], &mut events);
                }
            }
            events.retain(|s| s.is_finite() && (0. ..=1.).contains(s));
            events.sort_by(f64::total_cmp);
            events.dedup_by(|x, y| (*x - *y).abs() < 1e-13);
            // Adjacent projected faces can report 1 - a few ULPs. Dedup
            // keeps the smaller value: restore the exact path endpoints so
            // a continuous analytic rim cannot fragment into hundreds of pens.
            events[0] = 0.;
            *events.last_mut().unwrap() = 1.;
            for w in events.windows(2) {
                let l = w[0];
                let h = w[1];
                let t = cam.world_fraction(a, b, (l + h) * 0.5);
                let mut p = a.lerp(b, t);
                if let Some((curve, m, ts)) = &path.master {
                    let d = seg[1] - seg[0];
                    let f = ((p - seg[0]).dot(d) / d.dot(d)).clamp(0., 1.);
                    p = world(m, eval(curve, ts[j] + (ts[j + 1] - ts[j]) * f));
                }
                // Use the coincident vector chart for planar trims (e.g. the back rim
                // of a cylinder under its own cap). Depth and curved ray hits
                // still use the evaluated source master rather than an inscribed chord.
                let q = mix(qa, qb, (l + h) * 0.5);
                let kind = if path.section {
                    DrawingLayer::Section
                } else if masks.iter().any(|m| m.hides(q, p, cam))
                    || cm.iter().any(|m| m.face.occludes(p))
                {
                    DrawingLayer::Hidden
                } else {
                    DrawingLayer::Visible
                };
                let start = mix(qa, qb, l);
                let end = mix(qa, qb, h);
                if let Some(s) = &mut current {
                    if s.layer == kind && s.points.last() == Some(&start) {
                        // Adjacent interval events on the same straight master leave no artificial vertex.
                        if l > 0. {
                            s.points.pop();
                        }
                        s.points.push(end);
                        continue;
                    }
                }
                flush(&mut current, &mut strokes);
                current = Some(DrawingStroke {
                    source: path.source.into(),
                    edge: path.edge.map(str::to_owned),
                    layer: kind,
                    points: vec![start, end],
                });
            }
        }
        flush(&mut current, &mut strokes);
        if path.owner.is_some() && !path.section {
            let tail = strokes.split_off(start_index);
            strokes.extend(tail.into_iter().filter(|s| {
                seen_contours.insert((
                    s.source.clone(),
                    s.layer == DrawingLayer::Hidden,
                    stroke_key(&s.points),
                ))
            }));
        }
    }
    deduplicate_sections(&mut strokes);
    Ok(DrawingView {
        name: name.into(),
        strokes,
    })
}

#[cfg(test)]
#[path = "workbench_drafting/tests.rs"]
mod tests;

fn deduplicate_sections(strokes: &mut Vec<DrawingStroke>) {
    // A cut through an existing edge or coplanar face can be generated by
    // both incident faces. Only coalesce actual cut ink of the same object.
    // Distinct authored front/back edges keep their provenance and visibility.
    let mut seen = std::collections::BTreeSet::new();
    strokes.retain(|stroke| {
        if stroke.layer != DrawingLayer::Section {
            return true;
        }
        seen.insert((stroke.source.clone(), stroke_key(&stroke.points)))
    });
}

fn stroke_key(points: &[P]) -> Vec<(u64, u64)> {
    let key = |x: f64| {
        let q = (x / EPS).round();
        if q == 0. {
            0
        } else {
            q.to_bits()
        }
    };
    let mut seq: Vec<_> = points.iter().map(|p| (key(p[0]), key(p[1]))).collect();
    seq.dedup();
    if seq.len() > 1 && seq.first() == seq.last() {
        seq.pop();
        let rotate = |v: &mut Vec<(u64, u64)>| {
            if let Some((i, _)) = v.iter().enumerate().min_by_key(|(_, p)| *p) {
                v.rotate_left(i);
            }
        };
        let mut rev = seq.iter().rev().copied().collect();
        rotate(&mut seq);
        rotate(&mut rev);
        seq.min(rev)
    } else {
        let rev = seq.iter().rev().copied().collect();
        seq.min(rev)
    }
}
