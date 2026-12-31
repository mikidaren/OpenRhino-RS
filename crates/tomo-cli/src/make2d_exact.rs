//! Exact headless drafting. The packet and native export share one certified
//! scene, projected masters, and HLR receipts. No mesh or legacy SceneDoc.
use crate::scene::CliResult;
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use tomo_cad::{
    exact_drafting_export::{export_exact_make2d_dxf, export_exact_make2d_svg, ExactDrawingError},
    CadUnits,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    projection::{
        project_body_edges_exact, ProjectedCurve, ProjectedEdge, ProjectionFrame, ProjectionView,
    },
    projection_cylinder::{
        make_2d_isolated_cylinder, CylinderDrawingSource, CylinderStrokeGeometry2D, GeneratorBranch,
    },
    projection_hlr::{classify_projected_edges, Visibility, VisibilitySpan},
    session::KernelSessionV2,
    validate::validate,
    BodyId, BrepBodyV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop, LoopId,
    Orientation, PCurve2D, ShellKind, Surface3D, TopologyId, TopologyRef, VertexId,
};

const TOL: f64 = 1e-9;
// These are kernel complete-occluder limits, not the size of a document
// that can be opened or retained. Removing them would either fail in HLR
// or allow an incomplete hidden-line proof that ignores real occluders.
const MAX_BODIES: usize = 32;
const MAX_EDGES: usize = 768;
const MAX_FACES: usize = 256;
const MAX_TOPOLOGY_ROWS: usize = 65_536;
const MAX_ID_BYTES: usize = 1 << 20;
const SCHEMA: &str = "tomo.make2d.exact/1";
const NATIVE_SCHEMA: &str = "tomo.make2d.native/1";
const MAX_NATIVE_BYTES: usize = 16 * 1024 * 1024;

type ExactResult<T> = Result<T, ExactMake2dError>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExactFailure {
    Usage,
    Selection,
    Ambiguity,
    Unsupported,
    Proof,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ExactMake2dError {
    pub kind: ExactFailure,
    pub detail: String,
}
impl std::fmt::Display for ExactMake2dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self.kind {
            ExactFailure::Usage => "usage",
            ExactFailure::Selection => "selection",
            ExactFailure::Ambiguity => "ambiguous_selection",
            ExactFailure::Unsupported => "unsupported_geometry",
            ExactFailure::Proof => "exact_proof",
        };
        write!(f, "make2d-exact [{label}]: {}", self.detail)
    }
}
fn err(kind: ExactFailure, reason: impl Into<String>) -> ExactMake2dError {
    ExactMake2dError {
        kind,
        detail: reason.into(),
    }
}
fn proof(reason: impl Into<String>) -> ExactMake2dError {
    err(ExactFailure::Proof, reason)
}
fn unsupported(reason: impl Into<String>) -> ExactMake2dError {
    err(ExactFailure::Unsupported, reason)
}
fn selection(reason: impl Into<String>) -> ExactMake2dError {
    err(ExactFailure::Selection, reason)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ExactView {
    #[default]
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
    Isometric,
}
impl ExactView {
    fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Front => "front",
            Self::Back => "back",
            Self::Right => "right",
            Self::Left => "left",
            Self::Isometric => "isometric",
        }
    }
    fn projection(self) -> ProjectionView {
        match self {
            Self::Top => ProjectionView::Top,
            Self::Bottom => ProjectionView::Bottom,
            Self::Front => ProjectionView::Front,
            Self::Back => ProjectionView::Back,
            Self::Right => ProjectionView::Right,
            Self::Left => ProjectionView::Left,
            Self::Isometric => ProjectionView::Isometric,
        }
    }
    fn parse(s: &str) -> ExactResult<Self> {
        match s {
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            "front" => Ok(Self::Front),
            "back" => Ok(Self::Back),
            "right" => Ok(Self::Right),
            "left" => Ok(Self::Left),
            "isometric" => Ok(Self::Isometric),
            _ => Err(err(
                ExactFailure::Usage,
                "view must be top|bottom|front|back|right|left|isometric",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SemanticRole {
    Top,
    Bottom,
    Vertical,
    OuterRim,
    InteriorOpening,
}
impl SemanticRole {
    fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Vertical => "vertical",
            Self::OuterRim => "outer_rim",
            Self::InteriorOpening => "interior_opening",
        }
    }
    fn parse(s: &str) -> ExactResult<Self> {
        match s {
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            "vertical" => Ok(Self::Vertical),
            "outer_rim" => Ok(Self::OuterRim),
            "interior_opening" => Ok(Self::InteriorOpening),
            _ => Err(err(
                ExactFailure::Usage,
                "select must be top|bottom|vertical|outer_rim|interior_opening",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemanticRequest {
    pub role: SemanticRole,
    pub body: BodyId,
    pub face: Option<FaceId>,
    pub inner_loop: Option<LoopId>,
    pub expect_count: Option<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemanticSelection {
    pub objects: Vec<TopologyRef>,
    pub drawing_edges: Vec<EdgeId>,
    pub owning_loop: Option<LoopId>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ExactMake2dOptions {
    pub view: ExactView,
    pub body: Option<BodyId>,
    pub selection: Option<SemanticRequest>,
    pub isolated_cylinder: bool,
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && s == s.trim() && !s.chars().any(char::is_control)
}
fn validate_request(r: &SemanticRequest) -> ExactResult<()> {
    let valid = valid_id(&r.body.0)
        && r.face.as_ref().is_none_or(|f| valid_id(&f.0))
        && r.inner_loop.as_ref().is_none_or(|l| valid_id(&l.0));
    if !valid {
        return Err(err(
            ExactFailure::Usage,
            "body, face and loop IDs must be exact, bounded persistent IDs",
        ));
    }
    if r.expect_count
        .is_some_and(|n| !(1..=MAX_EDGES).contains(&n))
    {
        return Err(err(
            ExactFailure::Usage,
            "--expect-count is outside the supported range",
        ));
    }
    if r.inner_loop.is_some() && r.role != SemanticRole::InteriorOpening {
        return Err(err(
            ExactFailure::Usage,
            "--loop-id only qualifies interior_opening",
        ));
    }
    if matches!(
        r.role,
        SemanticRole::OuterRim | SemanticRole::InteriorOpening
    ) && r.face.is_none()
    {
        return Err(err(
            ExactFailure::Usage,
            "rim and opening selectors require an explicit --face-id",
        ));
    }
    Ok(())
}

struct NativeOutput {
    path: PathBuf,
    format: NativeFormat,
}
#[derive(Clone, Copy)]
enum NativeFormat {
    Svg,
    Dxf,
}
impl NativeOutput {
    fn parse(path: PathBuf) -> ExactResult<Self> {
        let format = match path.extension().and_then(|v| v.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("svg") => NativeFormat::Svg,
            Some(ext) if ext.eq_ignore_ascii_case("dxf") => NativeFormat::Dxf,
            _ => {
                return Err(err(
                    ExactFailure::Usage,
                    "--out must name a new .svg or .dxf file",
                ))
            }
        };
        Ok(Self { path, format })
    }
}

fn parse(args: &[String]) -> ExactResult<(PathBuf, ExactMake2dOptions, Option<NativeOutput>)> {
    if args.len() > 20 {
        return Err(err(ExactFailure::Usage, "too many exact Make2D arguments"));
    }
    let mut opt = ExactMake2dOptions::default();
    let mut source = None;
    let mut output = None;
    let mut role = None;
    let mut face = None;
    let mut inner_loop = None;
    let mut expect_count = None;
    let mut used = BTreeSet::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if let Some(pair) = arg.strip_prefix("--") {
            let (key, inline) = pair
                .split_once('=')
                .map_or((pair, None), |(k, v)| (k, Some(v)));
            if !used.insert(key) {
                return Err(err(ExactFailure::Usage, format!("duplicate --{key}")));
            }
            if key == "json" || key == "isolated-cylinder" {
                if inline.is_some() {
                    return Err(err(ExactFailure::Usage, format!("--{key} takes no value")));
                }
                opt.isolated_cylinder = key == "isolated-cylinder" || opt.isolated_cylinder;
                continue;
            }
            if !matches!(
                key,
                "view" | "body-id" | "face-id" | "loop-id" | "select" | "expect-count" | "out"
            ) {
                return Err(err(
                    ExactFailure::Usage,
                    format!("unknown exact Make2D option --{key}"),
                ));
            }
            let value = inline
                .or_else(|| args.next().map(String::as_str))
                .filter(|s| !s.is_empty() && !s.starts_with("--"))
                .ok_or_else(|| err(ExactFailure::Usage, format!("--{key} requires a value")))?;
            match key {
                "view" => opt.view = ExactView::parse(value)?,
                "out" => output = Some(NativeOutput::parse(PathBuf::from(value))?),
                "body-id" => opt.body = Some(BodyId(value.into())),
                "face-id" => face = Some(FaceId(value.into())),
                "loop-id" => inner_loop = Some(LoopId(value.into())),
                "select" => role = Some(SemanticRole::parse(value)?),
                "expect-count" => {
                    expect_count = Some(value.parse::<usize>().map_err(|_| {
                        err(
                            ExactFailure::Usage,
                            "--expect-count requires a positive integer",
                        )
                    })?)
                }
                _ => return Err(err(ExactFailure::Usage, "unknown exact Make2D option")),
            }
        } else if arg.starts_with('-') {
            return Err(err(
                ExactFailure::Usage,
                format!("unknown exact Make2D argument {arg}"),
            ));
        } else if source.replace(PathBuf::from(arg)).is_some() {
            return Err(err(
                ExactFailure::Usage,
                "expected exactly one v2 checkpoint path",
            ));
        }
    }
    if opt.body.as_ref().is_some_and(|b| !valid_id(&b.0)) {
        return Err(err(ExactFailure::Usage, "invalid --body-id"));
    }
    if let Some(role) = role {
        let body = opt.body.clone().ok_or_else(|| {
            err(
                ExactFailure::Usage,
                "semantic selection requires an explicit --body-id",
            )
        })?;
        let request = SemanticRequest {
            role,
            body,
            face,
            inner_loop,
            expect_count,
        };
        validate_request(&request)?;
        opt.selection = Some(request);
    } else if face.is_some() || inner_loop.is_some() || expect_count.is_some() {
        return Err(err(
            ExactFailure::Usage,
            "face, loop, and match-count options require --select",
        ));
    }
    if opt.isolated_cylinder && (opt.body.is_some() || opt.selection.is_some()) {
        return Err(err(
            ExactFailure::Usage,
            "isolated cylinder requires the complete one-body scene, without selectors",
        ));
    }
    if output.is_some() && opt.isolated_cylinder {
        return Err(err(
            ExactFailure::Usage,
            "--out is unavailable for the isolated-cylinder profile; use its exact JSON packet",
        ));
    }
    Ok((
        source.ok_or_else(|| {
            err(
                ExactFailure::Usage,
                "a strict v2 checkpoint path is required",
            )
        })?,
        opt,
        output,
    ))
}

// Bounded binary64 dyadic exact arithmetic for selector proofs only.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Dy(i128, i32);
impl Dy {
    const ZERO: Self = Self(0, 0);
    fn fail() -> ExactMake2dError {
        proof("selector exceeds its checked exact dyadic budget")
    }
    fn normalize(m: i128, e: i32) -> Self {
        if m == 0 {
            return Self::ZERO;
        }
        let z = m.trailing_zeros();
        Self(m >> z, e + z as i32)
    }
    fn f(x: f64) -> ExactResult<Self> {
        if !x.is_finite() {
            return Err(Self::fail());
        }
        let bits = x.to_bits();
        let e = ((bits >> 52) & 0x7ff) as i32;
        let f = (bits & ((1u64 << 52) - 1)) as i128;
        let m = if e == 0 { f } else { f | (1i128 << 52) };
        Ok(Self::normalize(
            if bits >> 63 == 0 { m } else { -m },
            if e == 0 { -1074 } else { e - 1075 },
        ))
    }
    fn add(self, b: Self) -> ExactResult<Self> {
        if self == Self::ZERO {
            return Ok(b);
        }
        if b == Self::ZERO {
            return Ok(self);
        }
        let e = self.1.min(b.1);
        let scale = |v: Self| {
            let s = 1i128
                .checked_shl((v.1 - e) as u32)
                .filter(|v| *v > 0)
                .ok_or_else(Self::fail)?;
            v.0.checked_mul(s).ok_or_else(Self::fail)
        };
        Ok(Self::normalize(
            scale(self)?.checked_add(scale(b)?).ok_or_else(Self::fail)?,
            e,
        ))
    }
    fn sub(self, b: Self) -> ExactResult<Self> {
        self.add(Self(b.0.checked_neg().ok_or_else(Self::fail)?, b.1))
    }
    fn mul(self, b: Self) -> ExactResult<Self> {
        Ok(Self::normalize(
            self.0.checked_mul(b.0).ok_or_else(Self::fail)?,
            self.1 + b.1,
        ))
    }
    fn sign(self) -> Ordering {
        self.0.cmp(&0)
    }
}
fn d3(a: Vec3) -> ExactResult<[Dy; 3]> {
    Ok([Dy::f(a.x)?, Dy::f(a.y)?, Dy::f(a.z)?])
}

struct Index<'a> {
    body: &'a BrepBodyV2,
    faces: BTreeMap<&'a FaceId, &'a Face>,
    loops: BTreeMap<&'a LoopId, &'a Loop>,
    uses: BTreeMap<&'a CoedgeId, &'a Coedge>,
    edges: BTreeMap<&'a EdgeId, &'a Edge>,
    verts: BTreeMap<&'a VertexId, Vec3>,
    top: ProjectionFrame,
}
impl<'a> Index<'a> {
    fn new(body: &'a BrepBodyV2) -> ExactResult<Self> {
        checked_budget(&[body])?;
        validate(body, TOL)
            .map_err(|e| proof(format!("body '{}' did not validate: {e}", body.id.0)))?;
        Ok(Self {
            body,
            faces: body.faces.iter().map(|f| (&f.id, f)).collect(),
            loops: body.loops.iter().map(|r| (&r.id, r)).collect(),
            uses: body.coedges.iter().map(|c| (&c.id, c)).collect(),
            edges: body.edges.iter().map(|e| (&e.id, e)).collect(),
            verts: body.vertices.iter().map(|v| (&v.id, v.position)).collect(),
            top: ProjectionFrame::new(ProjectionView::Top).map_err(|e| proof(format!("{e}")))?,
        })
    }
    fn plane_point(&self, local: Vec3) -> ExactResult<[f64; 3]> {
        self.top
            .project_local_point(&self.body.placement, local)
            .map_err(|e| {
                proof(format!(
                    "world coordinates are not exactly representable: {e}"
                ))
            })
    }
    fn face(&self, id: &FaceId) -> ExactResult<&'a Face> {
        self.faces.get(id).copied().ok_or_else(|| {
            selection(format!(
                "face '{}' is not owned by body '{}'",
                id.0, self.body.id.0
            ))
        })
    }
    fn rail(&self, id: &EdgeId) -> ExactResult<&'a Edge> {
        self.edges
            .get(id)
            .copied()
            .ok_or_else(|| proof("missing edge ownership"))
    }
    fn loop_uses(&self, id: &LoopId) -> ExactResult<Vec<&'a Coedge>> {
        let l = self
            .loops
            .get(id)
            .ok_or_else(|| proof("missing B-Rep loop ownership"))?;
        l.coedges
            .iter()
            .map(|i| {
                self.uses
                    .get(i)
                    .copied()
                    .ok_or_else(|| proof("missing coedge ownership"))
            })
            .collect()
    }
    fn line_endpoints(&self, e: &Edge) -> ExactResult<[Vec3; 2]> {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported("selector requires a true linear master"));
        };
        let a = d3(start)?;
        let z = d3(end)?;
        let p = *self
            .verts
            .get(&e.start)
            .ok_or_else(|| proof("missing source vertex"))?;
        let q = *self
            .verts
            .get(&e.end)
            .ok_or_else(|| proof("missing destination vertex"))?;
        for (point, t) in [(p, e.domain.min), (q, e.domain.max)] {
            let v = d3(point)?;
            let t = Dy::f(t)?;
            for i in 0..3 {
                if a[i].add(z[i].sub(a[i])?.mul(t)?)? != v[i] {
                    return Err(proof(
                        "authored line endpoint is not exactly coincident with its B-Rep vertex",
                    ));
                }
            }
        }
        Ok([p, q])
    }
    fn check_lift(frame: Plane, uv: [f64; 2], p: Vec3) -> ExactResult<()> {
        let o = d3(frame.origin)?;
        let a = d3(frame.x_axis)?;
        let b = d3(frame.y_axis)?;
        let p = d3(p)?;
        let u = Dy::f(uv[0])?;
        let v = Dy::f(uv[1])?;
        for i in 0..3 {
            if o[i].add(a[i].mul(u)?)?.add(b[i].mul(v)?)? != p[i] {
                return Err(proof(
                    "planar UV edge is not the exact lift of its original master restriction",
                ));
            }
        }
        Ok(())
    }
    fn line_loop_points(&self, frame: Plane, id: &LoopId) -> ExactResult<Vec<[f64; 3]>> {
        let uses = self.loop_uses(id)?;
        let mut r = Vec::new();
        for c in uses {
            let [a, b] = self.line_endpoints(self.rail(&c.edge)?)?;
            let (p, q) = match c.orientation {
                Orientation::Forward => (a, b),
                Orientation::Reversed => (b, a),
            };
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                return Err(unsupported("world extrema require straight authored trims"));
            };
            Self::check_lift(frame, start, p)?;
            Self::check_lift(frame, end, q)?;
            r.push(self.plane_point(p)?);
        }
        if r.len() < 3 {
            return Err(unsupported(
                "extremum face needs a polygonal outer/inner ring",
            ));
        }
        Ok(r)
    }
    fn rings(&self, face: &Face) -> ExactResult<Vec<&'a LoopId>> {
        let f = self.face(&face.id)?;
        let Some(outer) = &f.outer_loop else {
            return Err(unsupported("face does not have an explicit outer ring"));
        };
        Ok(std::iter::once(outer).chain(&f.inner_loops).collect())
    }
    fn unique_ring(&self, id: &LoopId) -> ExactResult<BTreeSet<EdgeId>> {
        let mut seen = BTreeSet::new();
        for c in self.loop_uses(id)? {
            self.rail(&c.edge)?;
            if !seen.insert(c.edge.clone()) {
                return Err(unsupported(
                    "requested ring contains a repeated native seam or master",
                ));
            }
        }
        if seen.is_empty() {
            return Err(selection("requested loop has no authored edges"));
        }
        Ok(seen)
    }
    fn face_edges(&self, f: &Face) -> ExactResult<BTreeSet<EdgeId>> {
        let mut edges = BTreeSet::new();
        for l in self.rings(f)? {
            edges.extend(self.unique_ring(l)?);
        }
        Ok(edges)
    }
    fn extremum(&self, want_top: bool, scope: Option<&FaceId>) -> ExactResult<Vec<FaceId>> {
        if !matches!(self.body.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {
            return Err(unsupported(
                "top/bottom requires one sealed polygonal outer shell",
            ));
        }
        let mut highest = f64::NEG_INFINITY;
        let mut lowest = f64::INFINITY;
        for p in self.verts.values() {
            let z = self.plane_point(*p)?[2];
            highest = highest.max(z);
            lowest = lowest.min(z);
        }
        let height = if want_top { highest } else { lowest };
        let normal = if want_top {
            Ordering::Greater
        } else {
            Ordering::Less
        };
        let mut result = Vec::new();
        for f in self.faces.values() {
            let Surface3D::Plane { frame } = f.surface else {
                return Err(unsupported(
                    "top/bottom cannot certify extrema of nonplanar supports",
                ));
            };
            let mut rings = self.rings(f)?.into_iter();
            let lid = rings.next().ok_or_else(|| proof("missing extremum ring"))?;
            let outer = self.line_loop_points(frame, lid)?;
            let mut flat = outer.iter().all(|p| p[2] == height);
            for inner in rings {
                let q = self.line_loop_points(frame, inner)?;
                flat &= q.iter().all(|p| p[2] == height);
            }
            if flat && scope.is_none_or(|s| s == &f.id) && xy_winding(&outer)? == normal {
                result.push(f.id.clone());
            }
        }
        Ok(result)
    }
    fn vertical(&self, scope: Option<&FaceId>) -> ExactResult<BTreeSet<EdgeId>> {
        let mut scoped = BTreeSet::new();
        let mut seams = BTreeSet::new();
        for f in self.faces.values() {
            let mut once = BTreeSet::new();
            for l in f.outer_loop.iter().chain(&f.inner_loops) {
                for use_ in self.loop_uses(l)? {
                    if !once.insert(use_.edge.clone()) {
                        seams.insert(use_.edge.clone());
                    }
                }
            }
            if scope == Some(&f.id) {
                scoped = once;
            }
        }
        let mut selected = BTreeSet::new();
        for e in self.edges.values() {
            if (scope.is_some() && !scoped.contains(&e.id))
                || seams.contains(&e.id)
                || !matches!(e.curve, Curve3D::Line { .. })
            {
                continue;
            }
            let [a, b] = self.line_endpoints(e)?;
            let (a, b) = (self.plane_point(a)?, self.plane_point(b)?);
            if a[0] == b[0] && a[1] == b[1] && a[2] != b[2] {
                selected.insert(e.id.clone());
            }
        }
        Ok(selected)
    }
}
fn xy_winding(r: &[[f64; 3]]) -> ExactResult<Ordering> {
    let x = Dy::f(r[0][0])?;
    let y = Dy::f(r[0][1])?;
    let mut sum = Dy::ZERO;
    for i in 1..r.len() - 1 {
        let a = [Dy::f(r[i][0])?.sub(x)?, Dy::f(r[i][1])?.sub(y)?];
        let b = [Dy::f(r[i + 1][0])?.sub(x)?, Dy::f(r[i + 1][1])?.sub(y)?];
        sum = sum.add(a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?)?;
    }
    if sum == Dy::ZERO {
        return Err(proof("horizontal extremum ring has zero signed area"));
    }
    Ok(sum.sign())
}

fn count_check(r: &SemanticRequest, n: usize, unique_ring: bool) -> ExactResult<()> {
    if n == 0 {
        return Err(selection(format!(
            "{} found no certified match",
            r.role.name()
        )));
    }
    if let Some(want) = r.expect_count {
        if want != n {
            return Err(err(
                ExactFailure::Ambiguity,
                format!("{} matched {n}; --expect-count was {want}", r.role.name()),
            ));
        }
    } else if n != 1 && !unique_ring {
        return Err(err(
            ExactFailure::Ambiguity,
            format!(
                "{} matched {n}; specify a qualifying --face-id or --expect-count {n}",
                r.role.name()
            ),
        ));
    }
    Ok(())
}

/// Resolve only a single explicit body. Returned object IDs and edge IDs
/// are independent of array order; neither matching nor output guesses from
/// the text of an ID, view, mesh or tolerance.
pub(crate) fn resolve_semantic_selection(
    body: &BrepBodyV2,
    r: &SemanticRequest,
) -> ExactResult<SemanticSelection> {
    validate_request(r)?;
    if body.id != r.body {
        return Err(selection(
            "semantic request does not qualify the supplied body",
        ));
    }
    let ix = Index::new(body)?;
    let face = r.face.as_ref().map(|x| ix.face(x)).transpose()?;
    let mut owning_loop = None;
    let (objects, edges): (Vec<TopologyId>, BTreeSet<EdgeId>) = match r.role {
        SemanticRole::Top | SemanticRole::Bottom => {
            let ids = ix.extremum(r.role == SemanticRole::Top, r.face.as_ref())?;
            count_check(r, ids.len(), false)?;
            let mut e = BTreeSet::new();
            for id in &ids {
                e.extend(ix.face_edges(ix.face(id)?)?);
            }
            (ids.into_iter().map(TopologyId::Face).collect(), e)
        }
        SemanticRole::Vertical => {
            let e = ix.vertical(r.face.as_ref())?;
            count_check(r, e.len(), false)?;
            (e.iter().cloned().map(TopologyId::Edge).collect(), e)
        }
        SemanticRole::OuterRim | SemanticRole::InteriorOpening => {
            let face = face.ok_or_else(|| selection("missing certified face scope"))?;
            let id = if r.role == SemanticRole::OuterRim {
                face.outer_loop
                    .as_ref()
                    .ok_or_else(|| unsupported("face has no authored outer loop"))?
            } else if let Some(l) = &r.inner_loop {
                face.inner_loops.iter().find(|id| *id == l).ok_or_else(|| {
                    selection("the requested loop is not an inner opening of this face")
                })?
            } else {
                match face.inner_loops.as_slice(){
                    [id]=>id,
                    []=>return Err(unsupported("face has no authored inner-loop certificate; a faceted or partitioned opening is not inferred")),
                    _=>return Err(err(ExactFailure::Ambiguity,"face has multiple authored inner loops; specify --loop-id")),
                }
            };
            owning_loop = Some(id.clone());
            let e = ix.unique_ring(id)?;
            count_check(r, e.len(), true)?;
            (e.iter().cloned().map(TopologyId::Edge).collect(), e)
        }
    };
    Ok(SemanticSelection {
        objects: objects
            .into_iter()
            .map(|entity| TopologyRef {
                body: body.id.clone(),
                entity,
            })
            .collect(),
        drawing_edges: edges.into_iter().collect(),
        owning_loop,
    })
}

fn checked_budget(bodies: &[&BrepBodyV2]) -> ExactResult<()> {
    if bodies.is_empty() || bodies.len() > MAX_BODIES {
        return Err(unsupported(
            "exact hidden-line proof requires 1..=32 bodies in the complete occluder set",
        ));
    }
    let mut rows = 0usize;
    let mut edges = 0usize;
    let mut faces = 0usize;
    let mut id_bytes = 0usize;
    let mut ids = BTreeSet::new();
    for b in bodies {
        if !ids.insert(&b.id) {
            return Err(selection("duplicate body ID"));
        }
        for n in [
            b.shells.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len(),
            b.edges.len(),
            b.vertices.len(),
        ] {
            rows = rows.saturating_add(n);
        }
        for n in b
            .shells
            .iter()
            .map(|s| s.faces.len())
            .chain(b.faces.iter().map(|f| f.inner_loops.len()))
            .chain(b.loops.iter().map(|l| l.coedges.len()))
        {
            rows = rows.saturating_add(n);
        }
        edges = edges.saturating_add(b.edges.len());
        faces = faces.saturating_add(b.faces.len());
        id_bytes = id_bytes.saturating_add(b.id.0.len().saturating_mul(b.edges.len() + 1));
        for n in b
            .edges
            .iter()
            .map(|e| e.id.0.len())
            .chain(b.faces.iter().map(|f| f.id.0.len()))
            .chain(b.vertices.iter().map(|v| v.id.0.len()))
        {
            id_bytes = id_bytes.saturating_add(n);
        }
        if rows > MAX_TOPOLOGY_ROWS || edges > MAX_EDGES || faces > MAX_FACES || id_bytes > MAX_ID_BYTES {
            return Err(unsupported(
                "exact scene exceeds its topology or persistent ID budget",
            ));
        }
    }
    Ok(())
}

fn curve_packet(c: &ProjectedCurve) -> Value {
    match c {
        ProjectedCurve::Line { start, end } => {
            json!({"kind":"line","start":start,"end":end,"master_parameter":"affine_0_1"})
        }
        ProjectedCurve::Conic {
            center,
            cosine,
            sine,
        } => {
            json!({"kind":"conic","center":center,"cosine":cosine,"sine":sine,"master_parameter":"unwrapped_radians"})
        }
        ProjectedCurve::Nurbs {
            degree,
            knots,
            controls,
        } => json!({"kind":"nurbs","degree":degree,"knots":knots,
            "controls":controls.iter().map(|p|json!({"point":p.position,"weight":p.weight})).collect::<Vec<_>>()}),
    }
}
fn edge_packet(m: &ProjectedEdge, parts: &[&VisibilitySpan]) -> Value {
    json!({
        "source":{"body_id":m.body,"edge_id":m.edge,"start_vertex_id":m.start,"end_vertex_id":m.end},
        "domain":m.domain,"curve":curve_packet(&m.curve),
        "spans":parts.iter().map(|p|json!({
            "domain":p.interval,"visibility":if p.visibility==Visibility::Hidden{"hidden"}else{"visible"},
            "occluders":p.occluders.iter().map(|m|json!({"body_id":m.body,"face_id":m.face})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()
    })
}

fn cylinder_source(body: &BodyId, source: &CylinderDrawingSource) -> Value {
    match source {
        CylinderDrawingSource::Rim(edge) => json!({"kind":"rim","body_id":body,"edge_id":edge}),
        CylinderDrawingSource::WallSilhouette {
            face,
            branch,
            source_v,
        } => json!({
            "kind":"wall_silhouette","body_id":body,"face_id":face,
            "branch": match branch { GeneratorBranch::LowerTransverse => "lower_transverse", GeneratorBranch::UpperTransverse => "upper_transverse" },
            "wall_domain_v":source_v
        }),
    }
}

fn build_isolated_cylinder_packet(
    session: &KernelSessionV2,
    bodies: &[&BrepBodyV2],
    opt: &ExactMake2dOptions,
) -> ExactResult<Value> {
    if opt.body.is_some() || opt.selection.is_some() {
        return Err(err(
            ExactFailure::Usage,
            "isolated cylinder requires the complete one-body scene, without selectors",
        ));
    }
    checked_budget(bodies)?;
    let [body] = bodies else {
        return Err(unsupported(
            "isolated cylinder requires exactly one body in the complete scene",
        ));
    };
    // Reject unsupported containers and oversized nested geometry before
    // cloning; the actual admission proof remains in the Wave D kernel.
    if body.faces.len() != 3
        || body.edges.len() != 3
        || body.faces.iter().any(|f| {
            !matches!(
                f.surface,
                Surface3D::Plane { .. } | Surface3D::Cylinder { .. }
            )
        })
        || body
            .edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. } | Curve3D::Circle { .. }))
        || body
            .coedges
            .iter()
            .any(|c| !matches!(c.pcurve, PCurve2D::Line { .. } | PCurve2D::Arc { .. }))
    {
        return Err(unsupported(
            "isolated-cylinder packet requires genuine closed cylinder topology",
        ));
    }
    let frame = ProjectionFrame::new(opt.view.projection()).map_err(|e| proof(format!("{e}")))?;
    let drawing = make_2d_isolated_cylinder(std::slice::from_ref(*body), &frame, TOL)
        .and_then(|d| d.to_strokes_2d())
        .map_err(|e| unsupported(format!("could not certify the whole cylinder drawing: {e}")))?;
    let mut strokes = Vec::new();
    for s in drawing.strokes() {
        let geometry = match s.geometry {
            CylinderStrokeGeometry2D::Segment { start, end } => {
                json!({"kind":"line","start":start,"end":end})
            }
            CylinderStrokeGeometry2D::Circle {
                center,
                cosine,
                sine,
            } => json!({"kind":"circle","center":center,"cosine":cosine,"sine":sine}),
        };
        strokes.push(json!({
            "source":cylinder_source(drawing.body(),&s.source),
            "source_domain":s.source_interval,
            "curve":geometry,
            "visibility":if s.visibility==Visibility::Hidden {"hidden"} else {"visible"},
            "occluding_face":s.occluding_face.as_ref().map(|f|json!({"body_id":drawing.body(),"face_id":f})),
            "coincident_opposite":s.coincident_opposite.as_ref().map(|c|json!({
                "source":cylinder_source(drawing.body(),&c.source), "source_domain":c.source_interval
            })),
        }));
    }
    let visible = drawing
        .strokes()
        .iter()
        .filter(|s| s.visibility == Visibility::Visible)
        .count();
    Ok(json!({
        "ok":true,"command":"make2d-exact","schema":SCHEMA,"output_kind":"exact_curve_packet",
        "profile":"isolated_cylinder","revision":session.revision(),"view":opt.view.name(),
        "model_length_unit":"metre",
        "chart":{"point_coordinates":["u","v"],"axis_length_squared":frame.axis_length_squared()},
        "occluder_bodies":[drawing.body()],
        "wall_face_id":drawing.wall(),
        "visible_spans":visible,"hidden_spans":drawing.strokes().len()-visible,"strokes":strokes
    }))
}

fn exact_scene(session: &KernelSessionV2) -> ExactResult<Vec<&BrepBodyV2>> {
    // Native document ownership validation binds model-space loose objects to
    // session.entities(). Layers, groups, materials and unused definitions do
    // not add physical geometry to this complete committed-body scene.
    // Actual model Block occurrences, however, require occurrence transforms
    // and qualified provenance; never silently omit their occlusion.
    if session.document_graph().is_some_and(|graph| {
        graph.instances.iter().any(|instance| {
            instance.owner
                == tomo_nurbs::brep::v2::session_document::DocumentOwnerV2::Model
        })
    }) {
        return Err(unsupported(
            "model Block instances require an explicit complete-assembly view contract",
        ));
    }
    let mut bodies = Vec::new();
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return Err(unsupported(
                "exact drafting requires a complete B-Rep body scene, not standalone or display objects",
            ));
        };
        if bodies.len() >= MAX_BODIES {
            return Err(unsupported("exact hidden-line proof supports at most 32 complete-scene bodies"));
        }
        bodies.push(body);
    }
    Ok(bodies)
}

fn straight_planar(b: &BrepBodyV2) -> bool {
    b.faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        && b.coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
        && b.edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
}
struct PreparedDrawing {
    profile: &'static str,
    frame: ProjectionFrame,
    edges: Vec<ProjectedEdge>,
    spans: Vec<VisibilitySpan>,
    selection: Option<SemanticSelection>,
}

/// Restrict the source masters only. All committed bodies must still
/// participate as occluders, whatever the output format or selection.
fn prepare_drawing(
    bodies: &[&BrepBodyV2],
    opt: &ExactMake2dOptions,
) -> ExactResult<PreparedDrawing> {
    checked_budget(bodies)?;
    let source_scope = match (&opt.body, &opt.selection) {
        (Some(scope), Some(s)) if scope != &s.body => {
            return Err(selection("source body conflicts with the semantic request"))
        }
        (Some(scope), _) => Some(scope),
        (None, Some(s)) => Some(&s.body),
        _ => None,
    };
    let mut profile = "planar_hlr";
    for b in bodies {
        if straight_planar(b) {
            continue;
        }
        // Only an explicit planar source is admitted when curved geometry
        // participates as an occluder. A raw curved edge list may include
        // seams and omit silhouettes: never advertise it as a whole-scene
        // drawing. The classifier certifies every original background body.
        let axial_cylinder = b
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Cylinder { .. }));
        let curved_depth = b.faces.iter().any(|f| {
            matches!(
                f.surface,
                Surface3D::Sphere { .. } | Surface3D::NurbsSurface { .. }
            )
        });
        if opt.body.as_ref().is_none_or(|id| id == &b.id) || !(axial_cylinder || curved_depth) {
            return Err(unsupported("complete scene contains an unsupported curved source or occluder; curved backgrounds require an explicit planar --body-id"));
        }
        // Admission here is only coarse dispatch; bounded depth proof is
        // required later and any unsupported curved geometry refuses.
        if curved_depth {
            profile = "mixed_curved_hlr";
        } else if profile != "mixed_curved_hlr" {
            profile = "axial_disk_hlr";
        }
    }
    if source_scope.is_some_and(|scope| !bodies.iter().any(|b| &b.id == scope)) {
        return Err(selection("source body ID is not in this checkpoint"));
    }
    let selected = opt
        .selection
        .as_ref()
        .map(|r| {
            let b = bodies
                .iter()
                .copied()
                .find(|b| b.id == r.body)
                .ok_or_else(|| selection("unknown selection body"))?;
            resolve_semantic_selection(b, r)
        })
        .transpose()?;
    let frame = ProjectionFrame::new(opt.view.projection()).map_err(|e| proof(format!("{e}")))?;
    let mut edge_rows = Vec::new();
    for body in bodies {
        if source_scope.is_some_and(|id| id != &body.id) {
            continue;
        }
        let edges = project_body_edges_exact(body, &frame, TOL)
            .map_err(|e| proof(format!("projection of '{}': {e}", body.id.0)))?;
        edge_rows.extend(edges.into_iter().filter(|e| {
            selected
                .as_ref()
                .is_none_or(|s| s.drawing_edges.binary_search(&e.edge).is_ok())
        }));
    }
    edge_rows.sort_by(|a, b| (&a.body, &a.edge).cmp(&(&b.body, &b.edge)));
    if edge_rows.is_empty() {
        return Err(selection(
            "no exact projected masters match the source selection",
        ));
    }
    let occluders: Vec<_> = bodies.iter().map(|&b| b.clone()).collect();
    let spans = classify_projected_edges(&edge_rows, &occluders, &frame, TOL)
        .map_err(|e| unsupported(format!("could not classify complete scene: {e}")))?;
    Ok(PreparedDrawing {
        profile,
        frame,
        edges: edge_rows,
        spans,
        selection: selected,
    })
}

pub(crate) fn build_exact_packet(
    session: &KernelSessionV2,
    opt: &ExactMake2dOptions,
) -> ExactResult<Value> {
    let bodies = exact_scene(session)?;
    if opt.isolated_cylinder {
        return build_isolated_cylinder_packet(session, &bodies, opt);
    }
    let PreparedDrawing {
        profile,
        frame,
        edges: edge_rows,
        spans,
        selection: selected,
    } = prepare_drawing(&bodies, opt)?;
    const MAX_PACKET_PROVENANCE_BYTES: usize = 4 * 1024 * 1024;
    let mut id_budget = 0usize;
    for span in &spans {
        id_budget = id_budget
            .saturating_add(span.body.0.len())
            .saturating_add(span.edge.0.len());
        for face in &span.occluders {
            id_budget = id_budget
                .saturating_add(face.body.0.len())
                .saturating_add(face.face.0.len());
        }
        if id_budget > MAX_PACKET_PROVENANCE_BYTES {
            return Err(unsupported(
                "exact visibility packet exceeds its provenance byte budget",
            ));
        }
    }
    let mut buckets: BTreeMap<(&BodyId, &EdgeId), Vec<&VisibilitySpan>> = BTreeMap::new();
    for s in &spans {
        buckets.entry((&s.body, &s.edge)).or_default().push(s);
    }
    let mut packet = Vec::new();
    for edge in &edge_rows {
        let parts = buckets
            .remove(&(&edge.body, &edge.edge))
            .ok_or_else(|| proof("missing visibility receipt for a projected master"))?;
        let mut next = edge.domain.min;
        for s in &parts {
            if s.interval.min != next
                || s.interval.max <= s.interval.min
                || (s.visibility == Visibility::Hidden) == s.occluders.is_empty()
            {
                return Err(proof(
                    "visibility coverage or provenance violated its packet contract",
                ));
            }
            next = s.interval.max;
        }
        if next != edge.domain.max {
            return Err(proof("visibility does not cover its projected master"));
        }
        packet.push(edge_packet(edge, &parts));
    }
    if !buckets.is_empty() {
        return Err(proof("visibility reported an unowned projected master"));
    }
    Ok(json!({
        "ok":true,"command":"make2d-exact","schema":SCHEMA,"output_kind":"exact_curve_packet",
        "profile":profile,"revision":session.revision(),"view":opt.view.name(),"model_length_unit":"metre",
        "chart":{"point_coordinates":["u","v","depth_toward_viewer"],"axis_length_squared":frame.axis_length_squared()},
        "selection":selected.as_ref().zip(opt.selection.as_ref()).map(|(s,r)|json!({
            "role":r.role.name(),"objects":s.objects,"drawing_edges":s.drawing_edges,"owning_loop":s.owning_loop
        })),
        "occluder_bodies":bodies.iter().map(|b|&b.id).collect::<BTreeSet<_>>(),
        "visible_spans":spans.iter().filter(|s|s.visibility==Visibility::Visible).count(),
        "hidden_spans":spans.iter().filter(|s|s.visibility==Visibility::Hidden).count(),
        "edges":packet
    }))
}

fn encode_native_drawing(
    drawing: &PreparedDrawing,
    format: NativeFormat,
) -> CliResult<(&'static str, String)> {
    let (name, encoded) = match format {
        NativeFormat::Svg => (
            "svg",
            export_exact_make2d_svg(&drawing.frame, &drawing.edges, &drawing.spans),
        ),
        NativeFormat::Dxf => (
            "dxf",
            export_exact_make2d_dxf(
                &drawing.frame,
                &drawing.edges,
                &drawing.spans,
                CadUnits::Meters,
            ),
        ),
    };
    let encoded = encoded.map_err(|e| {
        let kind = match &e {
            ExactDrawingError::Unsupported { .. } | ExactDrawingError::ResourceLimit => {
                ExactFailure::Unsupported
            }
            ExactDrawingError::InvalidProof(_) | ExactDrawingError::Precision(_) => {
                ExactFailure::Proof
            }
        };
        err(kind, format!("native {name}: {e}")).to_string()
    })?;
    if encoded.len() > MAX_NATIVE_BYTES {
        return Err(unsupported("native drawing exceeds export byte budget").to_string());
    }
    Ok((name, encoded))
}

/// Both native artifacts share the very same complete-scene visibility proof.
pub(crate) fn batch_front_elevation(session: &KernelSessionV2) -> CliResult<(String, String)> {
    let bodies = exact_scene(session).map_err(|e| e.to_string())?;
    let options = ExactMake2dOptions {
        view: ExactView::Front,
        ..Default::default()
    };
    let drawing = prepare_drawing(&bodies, &options).map_err(|e| e.to_string())?;
    Ok((
        encode_native_drawing(&drawing, NativeFormat::Svg)?.1,
        encode_native_drawing(&drawing, NativeFormat::Dxf)?.1,
    ))
}

fn write_exact_native_drawing(
    session: &KernelSessionV2,
    opt: &ExactMake2dOptions,
    output: NativeOutput,
) -> CliResult<Value> {
    let bodies = exact_scene(session).map_err(|e| e.to_string())?;
    let drawing = prepare_drawing(&bodies, opt).map_err(|e| e.to_string())?;
    let (name, encoded) = encode_native_drawing(&drawing, output.format)?;
    let PreparedDrawing { profile, spans, .. } = drawing;
    // No output or sibling staging before complete certification and encoding.
    crate::exact_io::publish_new(&output.path, encoded.as_bytes())?;
    let visible = spans
        .iter()
        .filter(|s| s.visibility == Visibility::Visible)
        .count();
    Ok(json!({
        "ok":true,"command":"make2d-exact","schema":NATIVE_SCHEMA,"output_kind":"native_drawing",
        "profile":profile,"revision":session.revision(),"view":opt.view.name(),"model_length_unit":"metre",
        "format":name,"output":output.path,"bytes":encoded.len(),
        "visible_spans":visible,"hidden_spans":spans.len()-visible
    }))
}

pub(crate) fn run_make2d_exact(
    args: &[String],
    load: impl FnOnce(&Path) -> CliResult<KernelSessionV2>,
) -> CliResult<Value> {
    let (path, opt, output) = parse(args).map_err(|e| e.to_string())?;
    let session = load(&path)?;
    match output {
        None => build_exact_packet(&session, &opt).map_err(|e| e.to_string()),
        Some(output) => write_exact_native_drawing(&session, &opt, output),
    }
}

#[cfg(test)]
#[path = "make2d_exact_tests.rs"]
mod tests;
