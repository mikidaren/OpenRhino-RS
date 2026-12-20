//! Exact self-visibility of one certified capped circular cylinder.
//! This is not the planar occluder path, nor an admission of mixed scenes.
use super::{
    boolean::classify::CertifiedSolid,
    projection::{project_curve_exact, ProjectedCurve, ProjectedPoint, ProjectionFrame},
    projection_hlr::Visibility,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, EdgeId, Face, FaceId, PCurve2D, ParameterRange,
    Surface3D,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::Vec3;

type Result<T> = std::result::Result<T, BrepV2Error>;
const OP: &str = "projection.isolated_circular_cylinder";

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratorBranch {
    LowerTransverse,
    UpperTransverse,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CylinderDrawingSource {
    Rim(EdgeId),
    WallSilhouette {
        face: FaceId,
        branch: GeneratorBranch,
        /// The native increasing V domain of the wall. The generated LINE
        /// support itself has normalized t in [0,1], not V.
        source_v: ParameterRange,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CylinderDrawingPiece {
    pub source: CylinderDrawingSource,
    pub curve: ProjectedCurve,
    /// Rim domain is in original unwrapped model radians; generator t is
    /// normalized. Adjacent spans classify their open interiors.
    pub domain: ParameterRange,
    pub visibility: Visibility,
    pub occluding_face: Option<FaceId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IsolatedCylinderDrawing {
    body: BodyId,
    wall: FaceId,
    pieces: Vec<CylinderDrawingPiece>,
}

impl IsolatedCylinderDrawing {
    pub fn body(&self) -> &BodyId {
        &self.body
    }

    pub fn wall(&self) -> &FaceId {
        &self.wall
    }

    pub fn pieces(&self) -> &[CylinderDrawingPiece] {
        &self.pieces
    }
}

fn cardinal(v: Vec3) -> bool {
    let a = [v.x, v.y, v.z];
    a.iter().filter(|&&x| x == 1. || x == -1.).count() == 1
        && a.iter().filter(|&&x| x == 0.).count() == 2
}

// Error-free addition of two finite binary64 values. This one operation is
// enough to lift each silhouette generator from its two authored rim centers.
fn sum_exact(a: f64, b: f64) -> Result<f64> {
    let s = a + b;
    if !s.is_finite() {
        return Err(unsupported("silhouette coefficient is out of range"));
    }
    let bv = s - a;
    if (a - (s - bv)) + (b - bv) != 0. {
        return Err(unsupported(
            "silhouette endpoint is not exactly representable",
        ));
    }
    Ok(if s == 0. { 0. } else { s })
}

fn shifted(p: ProjectedPoint, v: ProjectedPoint, sign: f64) -> Result<ProjectedPoint> {
    Ok([
        sum_exact(p[0], sign * v[0])?,
        sum_exact(p[1], sign * v[1])?,
        sum_exact(p[2], sign * v[2])?,
    ])
}

fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}

struct Rim {
    id: EdgeId,
    cap: FaceId,
    center: ProjectedPoint,
    cosine: ProjectedPoint,
    sine: ProjectedPoint,
}

impl Rim {
    fn piece(
        &self,
        domain: ParameterRange,
        occluding_face: Option<FaceId>,
    ) -> CylinderDrawingPiece {
        CylinderDrawingPiece {
            source: CylinderDrawingSource::Rim(self.id.clone()),
            curve: ProjectedCurve::Conic {
                center: self.center,
                cosine: self.cosine,
                sine: self.sine,
            },
            domain,
            visibility: if occluding_face.is_some() {
                Visibility::Hidden
            } else {
                Visibility::Visible
            },
            occluding_face,
        }
    }
}

// The caller has already run CertifiedSolid. Use its authored seam/boundary
// topology to locate the true cap edges, never project the periodic seam.
fn find_rim(body: &BrepBodyV2, wall: &Face, view: &ProjectionFrame, lower: bool) -> Result<Rim> {
    let not_rim = || unsupported("certified cylindrical rim lookup is inconsistent");
    let (u0, u1) = (wall.domain.u.min, wall.domain.u.max);
    let v = if lower {
        wall.domain.v.min
    } else {
        wall.domain.v.max
    };
    let (a, z) = if lower {
        ([u0, v], [u1, v])
    } else {
        ([u1, v], [u0, v])
    };
    let ring = wall
        .outer_loop
        .as_ref()
        .and_then(|id| body.loops.iter().find(|r| r.id == *id))
        .ok_or_else(not_rim)?;
    let rim_use = ring
        .coedges
        .iter()
        .filter_map(|id| body.coedges.iter().find(|c| c.id == *id))
        .find(|co| matches!(co.pcurve, PCurve2D::Line { start, end, .. } if start == a && end == z))
        .ok_or_else(not_rim)?;
    let e = body
        .edges
        .iter()
        .find(|e| e.id == rim_use.edge)
        .ok_or_else(not_rim)?;
    let twin = rim_use.twin.as_ref().ok_or_else(not_rim)?;
    let cap = body
        .faces
        .iter()
        .filter(|f| f.id != wall.id)
        .find(|f| {
            f.outer_loop
                .as_ref()
                .and_then(|id| body.loops.iter().find(|l| l.id == *id))
                .is_some_and(|l| l.coedges.as_slice() == std::slice::from_ref(twin))
        })
        .ok_or_else(not_rim)?;

    if !matches!(e.curve, Curve3D::Circle { .. }) || e.domain != range(0., TAU) {
        return Err(not_rim());
    }
    let ProjectedCurve::Conic {
        center,
        cosine,
        sine,
    } = project_curve_exact(&e.curve, &body.placement, view)?
    else {
        return Err(not_rim());
    };
    Ok(Rim {
        id: e.id.clone(),
        cap: cap.id.clone(),
        center,
        cosine,
        sine,
    })
}

fn side_view(wall: &Face, rims: &[Rim; 2]) -> Result<Vec<CylinderDrawingPiece>> {
    let [a, b] = rims;
    let cos_d = a.cosine[2];
    let sin_d = a.sine[2];
    let (transverse, regions): (ProjectedPoint, &[(f64, f64, bool)]) =
        match (cos_d == 0., sin_d == 0.) {
            (true, false) if a.sine[..2] == [0., 0.] => {
                // cos(t) moves on paper; only the sine coefficient varies
                // the position towards or away from the viewer.
                if sin_d > 0. {
                    (a.cosine, &[(0., PI, true), (PI, TAU, false)])
                } else {
                    (a.cosine, &[(0., PI, false), (PI, TAU, true)])
                }
            }
            (false, true) if a.cosine[..2] == [0., 0.] => {
                // sin(t) moves on paper; only the cosine coefficient varies
                // depth. The original parameter interval crosses its seam.
                if cos_d > 0. {
                    (
                        a.sine,
                        &[
                            (0., FRAC_PI_2, true),
                            (FRAC_PI_2, 3. * FRAC_PI_2, false),
                            (3. * FRAC_PI_2, TAU, true),
                        ],
                    )
                } else {
                    (
                        a.sine,
                        &[
                            (0., FRAC_PI_2, false),
                            (FRAC_PI_2, 3. * FRAC_PI_2, true),
                            (3. * FRAC_PI_2, TAU, false),
                        ],
                    )
                }
            }
            _ => return Err(unsupported("view is not exactly radial")),
        };

    if a.center[2] != b.center[2]
        || (transverse[0] == 0.) == (transverse[1] == 0.)
        || transverse[2] != 0.
    {
        return Err(unsupported(
            "no exactly cardinal transverse generator direction",
        ));
    }
    let axis = usize::from(transverse[0] == 0.);
    let cylinder_axis = 1 - axis;
    if a.center[axis] != b.center[axis] || a.center[cylinder_axis] == b.center[cylinder_axis] {
        return Err(unsupported(
            "projected cap centers lack distinct axial endpoints",
        ));
    }
    let increase = if transverse[axis] > 0. { 1. } else { -1. };
    let mut result = Vec::with_capacity(2 + 2 * regions.len());
    for (branch, sign) in [
        (GeneratorBranch::LowerTransverse, -increase),
        (GeneratorBranch::UpperTransverse, increase),
    ] {
        let start = shifted(a.center, transverse, sign)?;
        let end = shifted(b.center, transverse, sign)?;
        result.push(CylinderDrawingPiece {
            source: CylinderDrawingSource::WallSilhouette {
                face: wall.id.clone(),
                branch,
                source_v: wall.domain.v,
            },
            curve: ProjectedCurve::Line { start, end },
            domain: range(0., 1.),
            visibility: Visibility::Visible,
            occluding_face: None,
        });
    }
    // Each interior fiber of a side view meets two radial wall points
    // of opposite signed depth from the cap center; both have identical
    // projected coordinates. One covers the other. At their shared
    // extrema the strictly closer point no longer exists.
    for rim in rims {
        for &(lo, hi, near) in regions {
            result.push(rim.piece(range(lo, hi), (!near).then(|| wall.id.clone())));
        }
    }
    Ok(result)
}

/// Make a complete analytic drawing of a single capped round cylinder in
/// a cardinal orthographic view. Pass the *entire* occluding scene, not
/// just selected objects. Extra objects, unsupported placements, tilted
/// views or uncertified cylinder topology return typed errors.
///
/// In an axial view exactly one physical rim is visible. In a side view
/// the two true smooth wall generators and the nearer half of each cap
/// rim are visible. The opposite rim portions are retained as hidden with
/// their original edge and parameter. No seam or fictitious edge is drawn.
pub fn make_2d_isolated_cylinder(
    scene: &[BrepBodyV2],
    view: &ProjectionFrame,
    tolerance: f64,
) -> Result<IsolatedCylinderDrawing> {
    let [body] = scene else {
        return Err(unsupported(
            "requires the complete scene to contain exactly one cylinder",
        ));
    };
    let f = body.placement.frame();
    if ![
        view.right(),
        view.up(),
        view.toward_viewer(),
        f.x_axis,
        f.y_axis,
        f.normal,
    ]
    .into_iter()
    .all(cardinal)
    {
        return Err(unsupported(
            "requires an exactly cardinal view and placement",
        ));
    }
    // Compose with the existing strict full-cylinder topology/geometry
    // proof. Convex planar bodies also pass that API but have no cylinder
    // wall and are not admitted below.
    let _cert = CertifiedSolid::from_body(body, tolerance)?;
    let wall = body
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .ok_or_else(|| unsupported("no certified full cylinder wall"))?;
    let [a, b] = [
        find_rim(body, wall, view, true)?,
        find_rim(body, wall, view, false)?,
    ];
    if a.id == b.id || a.cap == b.cap || a.cosine != b.cosine || a.sine != b.sine {
        return Err(unsupported("cylinder rim relationship is inconsistent"));
    }
    let pieces = if a.cosine[2] == 0. && a.sine[2] == 0. {
        if a.center[..2] != b.center[..2] || a.center[2] == b.center[2] {
            return Err(unsupported("no exact axial separation of circular rims"));
        }
        let (near, far) = if a.center[2] > b.center[2] {
            (&a, &b)
        } else {
            (&b, &a)
        };
        vec![
            near.piece(range(0., TAU), None),
            far.piece(range(0., TAU), Some(near.cap.clone())),
        ]
    } else {
        side_view(wall, &[a, b])?
    };
    Ok(IsolatedCylinderDrawing {
        body: body.id.clone(),
        wall: wall.id.clone(),
        pieces,
    })
}

/// Drawable exact planar geometry. The native source interval belongs to
/// the original rim angle (or generator), not to a new LINE parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum CylinderStrokeGeometry2D {
    Segment {
        start: [f64; 2],
        end: [f64; 2],
    },
    /// Original signed cardinal basis, retaining phase and orientation.
    Circle {
        center: [f64; 2],
        cosine: [f64; 2],
        sine: [f64; 2],
    },
}

/// The exact opposite-visibility stroke on the same paper locus. The
/// partner can be a separate back rim (axial view) or a second angular
/// interval of the *same* rim master (side view).
#[derive(Clone, Debug, PartialEq)]
pub struct CylinderCoincidentStroke {
    pub source: CylinderDrawingSource,
    pub source_interval: ParameterRange,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CylinderStroke2D {
    pub source: CylinderDrawingSource,
    pub source_interval: ParameterRange,
    pub geometry: CylinderStrokeGeometry2D,
    pub visibility: Visibility,
    pub occluding_face: Option<FaceId>,
    pub coincident_opposite: Option<CylinderCoincidentStroke>,
}

/// Immutable stroke inventory produced by the exact cylinder certificate.
/// Stroke coordinates are in metres: only unit cardinal charts are admitted.
#[derive(Clone, Debug, PartialEq)]
pub struct CylinderDrawing2D {
    body: BodyId,
    wall: FaceId,
    strokes: Vec<CylinderStroke2D>,
}

impl CylinderDrawing2D {
    pub fn body(&self) -> &BodyId {
        &self.body
    }

    pub fn wall(&self) -> &FaceId {
        &self.wall
    }

    pub fn strokes(&self) -> &[CylinderStroke2D] {
        &self.strokes
    }
}

const RIM_ANGLES: [f64; 5] = [0., FRAC_PI_2, PI, 3. * FRAC_PI_2, TAU];
const MAX_CYLINDER_STROKES: usize = 10;

fn stroke_point(p: ProjectedPoint) -> Result<[f64; 2]> {
    if !p.into_iter().all(f64::is_finite) {
        return Err(unsupported(
            "nonfinite combined cylinder stroke coefficient",
        ));
    }
    Ok([p[0], p[1]])
}

fn angle_token(t: f64) -> Result<usize> {
    RIM_ANGLES
        .iter()
        .position(|q| *q == t)
        .ok_or_else(|| unsupported("cylinder stroke requires an exact cardinal angle endpoint"))
}

fn rim_point(
    center: ProjectedPoint,
    a: ProjectedPoint,
    b: ProjectedPoint,
    q: usize,
) -> Result<[f64; 2]> {
    let p = match q % 4 {
        0 => shifted(center, a, 1.)?,
        1 => shifted(center, b, 1.)?,
        2 => shifted(center, a, -1.)?,
        _ => shifted(center, b, -1.)?,
    };
    stroke_point(p)
}

fn stroke(
    piece: &CylinderDrawingPiece,
    interval: ParameterRange,
    geometry: CylinderStrokeGeometry2D,
) -> CylinderStroke2D {
    CylinderStroke2D {
        source: piece.source.clone(),
        source_interval: interval,
        geometry,
        visibility: piece.visibility,
        occluding_face: piece.occluding_face.clone(),
        coincident_opposite: None,
    }
}

fn rim_strokes(
    piece: &CylinderDrawingPiece,
    center: ProjectedPoint,
    a: ProjectedPoint,
    b: ProjectedPoint,
    out: &mut Vec<CylinderStroke2D>,
) -> Result<()> {
    let lo = angle_token(piece.domain.min)?;
    let hi = angle_token(piece.domain.max)?;
    if lo >= hi {
        return Err(unsupported(
            "cylinder rim stroke has an empty angular interval",
        ));
    }

    let c2 = stroke_point(center)?;
    let a2 = stroke_point(a)?;
    let b2 = stroke_point(b)?;
    let axis = |p: [f64; 2]| match p {
        [x, 0.] if x != 0. => Some((0, x.abs())),
        [0., y] if y != 0. => Some((1, y.abs())),
        _ => None,
    };
    if a[2] == 0. && b[2] == 0. {
        let ((ia, ra), (ib, rb)) = axis(a2)
            .zip(axis(b2))
            .ok_or_else(|| unsupported("axial rim lacks signed cardinal circle coordinates"))?;
        if ia == ib || ra != rb || lo != 0 || hi != 4 {
            return Err(unsupported("axial rim is not a complete exact circle"));
        }
        out.push(stroke(
            piece,
            piece.domain,
            CylinderStrokeGeometry2D::Circle {
                center: c2,
                cosine: a2,
                sine: b2,
            },
        ));
        return Ok(());
    }

    let (extrema, cuts): (&[usize], &[usize]) =
        if a[2] == 0. && b[2] != 0. && b2 == [0., 0.] && axis(a2).is_some() {
            // cos(t) is the only planar coordinate: extrema at 0, pi, TAU.
            (&[0, 2, 4], &[])
        } else if b[2] == 0. && a[2] != 0. && a2 == [0., 0.] && axis(b2).is_some() {
            // sin(t) has extrema at quarters 1 and 3. A model seam
            // already splits the other half at t=0/TAU. At t=pi put an
            // equivalent *paper* break into the opposite half for pairing;
            // neither of these breakpoints is a new model vertex.
            (&[1, 3], &[2])
        } else {
            return Err(unsupported("side rim has no certified cardinal line image"));
        };
    if extrema.iter().any(|&q| lo < q && q < hi) {
        return Err(unsupported("side rim stroke passes an interior reversal"));
    }
    let mut from = lo;
    for to in cuts
        .iter()
        .copied()
        .filter(|&q| lo < q && q < hi)
        .chain(std::iter::once(hi))
    {
        let start = rim_point(center, a, b, from)?;
        let end = rim_point(center, a, b, to)?;
        if start == end {
            return Err(unsupported("projected side rim stroke collapses"));
        }
        out.push(stroke(
            piece,
            range(RIM_ANGLES[from], RIM_ANGLES[to]),
            CylinderStrokeGeometry2D::Segment { start, end },
        ));
        from = to;
    }
    Ok(())
}

fn same_locus(a: &CylinderStrokeGeometry2D, b: &CylinderStrokeGeometry2D) -> bool {
    match (a, b) {
        (
            CylinderStrokeGeometry2D::Segment { start: a, end: b },
            CylinderStrokeGeometry2D::Segment { start: c, end: d },
        ) => (a == c && b == d) || (a == d && b == c),
        // The isolated axial certificate requires matching authored rim
        // frames, so equality in the full signed basis is sufficient here.
        (CylinderStrokeGeometry2D::Circle { .. }, CylinderStrokeGeometry2D::Circle { .. }) => {
            a == b
        }
        _ => false,
    }
}

fn opposite_rim_locus(a: &CylinderStroke2D, b: &CylinderStroke2D) -> bool {
    let (CylinderDrawingSource::Rim(id_a), CylinderDrawingSource::Rim(id_b)) =
        (&a.source, &b.source)
    else {
        return false;
    };
    let valid_partner = match (&a.geometry, &b.geometry) {
        (CylinderStrokeGeometry2D::Segment { .. }, CylinderStrokeGeometry2D::Segment { .. }) => {
            id_a == id_b && a.source_interval != b.source_interval
        }
        (CylinderStrokeGeometry2D::Circle { .. }, CylinderStrokeGeometry2D::Circle { .. }) => {
            id_a != id_b
        }
        _ => false,
    };
    valid_partner && a.visibility != b.visibility && same_locus(&a.geometry, &b.geometry)
}

impl IsolatedCylinderDrawing {
    /// Convert this kernel-certified drawing to drawable analytic strokes.
    /// No hidden stroke is deleted. Coincidence is exact and independently
    /// proven on the resulting 2D loci. Consume this as projected drawing
    /// geometry; the angular source interval is never a LINE's linear t.
    pub fn to_strokes_2d(&self) -> Result<CylinderDrawing2D> {
        if self.pieces.is_empty() || self.pieces.len() > 8 {
            return Err(unsupported(
                "cylinder projection exceeds exact stroke input bounds",
            ));
        }
        let mut strokes = Vec::with_capacity(MAX_CYLINDER_STROKES);
        for piece in &self.pieces {
            if (piece.visibility == Visibility::Hidden) != piece.occluding_face.is_some() {
                return Err(unsupported(
                    "cylinder visibility disagrees with its occluding face",
                ));
            }
            match (&piece.source, &piece.curve) {
                (
                    CylinderDrawingSource::WallSilhouette { face, .. },
                    ProjectedCurve::Line { start, end },
                ) => {
                    if face != &self.wall
                        || piece.domain != range(0., 1.)
                        || piece.visibility != Visibility::Visible
                    {
                        return Err(unsupported("invalid certified wall silhouette source"));
                    }
                    let start = stroke_point(*start)?;
                    let end = stroke_point(*end)?;
                    if start == end {
                        return Err(unsupported("wall silhouette projects to a point"));
                    }
                    strokes.push(stroke(
                        piece,
                        piece.domain,
                        CylinderStrokeGeometry2D::Segment { start, end },
                    ));
                }
                (
                    CylinderDrawingSource::Rim(_),
                    ProjectedCurve::Conic {
                        center,
                        cosine,
                        sine,
                    },
                ) => {
                    rim_strokes(piece, *center, *cosine, *sine, &mut strokes)?;
                }
                _ => {
                    return Err(unsupported(
                        "cylinder stroke does not match its source geometry",
                    ))
                }
            }
            if strokes.len() > MAX_CYLINDER_STROKES {
                return Err(unsupported(
                    "cylinder projection exceeds exact stroke output bounds",
                ));
            }
        }
        for i in 0..strokes.len() {
            if !matches!(strokes[i].source, CylinderDrawingSource::Rim(_)) {
                continue;
            }
            let partner = {
                let current = &strokes[i];
                let mut matches = strokes.iter().filter(|p| opposite_rim_locus(current, p));
                let other = matches.next().ok_or_else(|| {
                    unsupported("no exactly coincident opposite-visibility rim stroke")
                })?;
                if matches.next().is_some() {
                    return Err(unsupported("ambiguous opposite-visibility rim stroke"));
                }
                CylinderCoincidentStroke {
                    source: other.source.clone(),
                    source_interval: other.source_interval,
                }
            };
            strokes[i].coincident_opposite = Some(partner);
        }
        Ok(CylinderDrawing2D {
            body: self.body.clone(),
            wall: self.wall.clone(),
            strokes,
        })
    }
}

#[cfg(test)]
#[path = "projection_cylinder_tests.rs"]
mod tests;
