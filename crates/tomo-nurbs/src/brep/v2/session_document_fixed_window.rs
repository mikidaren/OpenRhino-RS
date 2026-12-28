//! Associative control for the existing two-definition rectangular hosted window.
//! Roles and current dimensions are derived from native members, not names or a stale recipe.
use super::*;
use crate::brep::v2::{architectural_mm, edit::certified_box_local_extents, BrepBodyV2};

type P = [i64; 3];
type Bounds = [P; 2];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedWindowMemberV1 {
    pub object: DocumentIdV2,
    pub body: BodyId,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionFixedWindowBindingV1 {
    pub host_definition: DocumentIdV2,
    pub window_definition: DocumentIdV2,
    /// Left, right, sill, head.
    pub host: [FixedWindowMemberV1; 4],
    /// Left jamb, right jamb, bottom, top, glass.
    pub window: [FixedWindowMemberV1; 5],
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedWindowOccurrencePairV1 {
    pub host: DocumentIdV2,
    pub window: DocumentIdV2,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionFixedWindowStateV1 {
    pub binding: DefinitionFixedWindowBindingV1,
    pub width_mm: i64,
    pub height_mm: i64,
    pub affected_pairs: Vec<FixedWindowOccurrencePairV1>,
}
#[derive(Clone)]
struct Member<'a> {
    key: FixedWindowMemberV1,
    body: &'a BrepBodyV2,
    bounds: Bounds,
    origin: P,
}
struct Family<'a> {
    state: DefinitionFixedWindowStateV1,
    host: [Member<'a>; 4],
    window: [Member<'a>; 5],
    wall_bounds: Bounds,
    aperture: Bounds,
}
fn fail() -> KernelSessionErrorV2 {
    refuse("requires the actual four-part rectangular host and five-part fixed window, with corresponding direct occurrences")
}
fn mm(x: f64) -> Result<i64> {
    Ok(architectural_mm::decode(x)?)
}
fn xyz(v: Vec3) -> Result<P> {
    Ok([mm(v.x)?, mm(v.y)?, mm(v.z)?])
}
fn plus(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] + b[i])
}
fn minus(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
fn place_bounds(b: Bounds, p: P) -> Bounds {
    [plus(b[0], p), plus(b[1], p)]
}
fn body_bounds(b: &BrepBodyV2) -> Result<(Bounds, P)> {
    let frame = b.placement.frame();
    let xy = Plane::xy();
    // The existing family generator uses canonical metre translations, in
    // either absolute endpoints or separate body-local placement factors.
    if frame.x_axis != xy.x_axis || frame.y_axis != xy.y_axis || frame.normal != xy.normal {
        return Err(fail());
    }
    let origin = xyz(frame.origin)?;
    let ext = certified_box_local_extents(b, GEOMETRY_TOLERANCE)?;
    let bounds = |p: [f64; 3]| -> Result<P> { Ok([mm(p[0])?, mm(p[1])?, mm(p[2])?]) };
    let lo = bounds(ext[0])?;
    let hi = bounds(ext[1])?;
    Ok((place_bounds([lo, hi], origin), origin))
}
fn members<'a>(
    g: &'a DocumentGraphV2,
    did: &DocumentIdV2,
    count: usize,
) -> Result<Vec<Member<'a>>> {
    let def = g
        .definitions
        .iter()
        .find(|d| &d.id == did)
        .ok_or_else(fail)?;
    if def.members.len() != count {
        return Err(fail());
    }
    def.members
        .iter()
        .map(|id| {
            let o = g.objects.iter().find(|o| &o.id == id).ok_or_else(fail)?;
            if o.owner != (DocumentOwnerV2::Definition { id: did.clone() })
                || o.mode != DocumentObjectModeV2::DefinitionMember
            {
                return Err(fail());
            }
            check_layer(g, &o.layer)?;
            let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
                return Err(fail());
            };
            let body = entity.body().ok_or_else(fail)?;
            let (bounds, origin) = body_bounds(body)?;
            Ok(Member {
                key: FixedWindowMemberV1 {
                    object: id.clone(),
                    body: body.id.clone(),
                },
                body,
                bounds,
                origin,
            })
        })
        .collect()
}
fn envelope(m: &[Member<'_>]) -> Bounds {
    let mut b = m[0].bounds;
    for row in m.iter().skip(1) {
        for i in 0..3 {
            b[0][i] = b[0][i].min(row.bounds[0][i]);
            b[1][i] = b[1][i].max(row.bounds[1][i]);
        }
    }
    b
}
fn take<'a>(m: &mut Vec<Member<'a>>, test: impl Fn(Bounds) -> bool) -> Result<Member<'a>> {
    let mut rows = m.iter().enumerate().filter(|(_, m)| test(m.bounds));
    let i = rows.next().ok_or_else(fail)?.0;
    if rows.next().is_some() {
        return Err(fail());
    }
    Ok(m.remove(i))
}
fn span(b: Bounds, e: Bounds, i: usize) -> bool {
    b[0][i] == e[0][i] && b[1][i] == e[1][i]
}
fn rails<'a>(m: &mut Vec<Member<'a>>, e: Bounds) -> Result<[Member<'a>; 4]> {
    let l = take(m, |b| span(b, e, 1) && span(b, e, 2) && b[0][0] == e[0][0])?;
    let r = take(m, |b| span(b, e, 1) && span(b, e, 2) && b[1][0] == e[1][0])?;
    let lx = l.bounds[1][0];
    let rx = r.bounds[0][0];
    if lx >= rx {
        return Err(fail());
    }
    let inner = |b: Bounds| span(b, e, 1) && b[0][0] == lx && b[1][0] == rx;
    let bottom = take(m, |b| inner(b) && b[0][2] == e[0][2])?;
    let top = take(m, |b| inner(b) && b[1][2] == e[1][2])?;
    if bottom.bounds[1][2] >= top.bounds[0][2] {
        return Err(fail());
    }
    Ok([l, r, bottom, top])
}
fn translation(i: &DocumentInstanceV2) -> Result<P> {
    let m = i.metre_transform;
    for r in 0..4 {
        for c in 0..4 {
            if c != 3 || r == 3 {
                if m[r][c] != if r == c { 1. } else { 0. } {
                    return Err(fail());
                }
            }
        }
    }
    Ok([mm(m[0][3])?, mm(m[1][3])?, mm(m[2][3])?])
}
fn roots<'a>(g: &'a DocumentGraphV2, d: &DocumentIdV2) -> Result<Vec<(&'a DocumentInstanceV2, P)>> {
    g.instances
        .iter()
        .filter(|i| &i.definition == d)
        .map(|i| {
            if i.owner != DocumentOwnerV2::Model || i.mode != DocumentObjectModeV2::Normal {
                return Err(fail());
            }
            check_layer(g, &i.layer)?;
            Ok((i, translation(i)?))
        })
        .collect()
}
fn pair(
    g: &DocumentGraphV2,
    host: &DocumentIdV2,
    window: &DocumentIdV2,
    aperture: Bounds,
    frame: Bounds,
) -> Result<Vec<FixedWindowOccurrencePairV1>> {
    let hs = roots(g, host)?;
    let mut ws = roots(g, window)?;
    if hs.is_empty() || hs.len() != ws.len() {
        return Err(fail());
    }
    let mut pairs = Vec::new();
    let mut recess = None;
    for (h, hp) in hs {
        let opening = place_bounds(aperture, hp);
        let mut candidates = ws.iter().enumerate().filter(|(_, (_, wp))| {
            let w = place_bounds(frame, *wp);
            span(w, opening, 0)
                && span(w, opening, 2)
                && opening[0][1] <= w[0][1]
                && w[1][1] <= opening[1][1]
        });
        let ix = candidates.next().ok_or_else(fail)?.0;
        if candidates.next().is_some() {
            return Err(fail());
        }
        let (w, wp) = ws.remove(ix);
        let inset = frame[0][1] + wp[1] - opening[0][1];
        if recess.is_some_and(|r| r != inset) {
            return Err(fail());
        }
        recess = Some(inset);
        pairs.push(FixedWindowOccurrencePairV1 {
            host: h.id.clone(),
            window: w.id.clone(),
        });
    }
    Ok(pairs)
}
fn inspect<'a>(
    g: &'a DocumentGraphV2,
    host: &DocumentIdV2,
    window: &DocumentIdV2,
) -> Result<Family<'a>> {
    if host == window {
        return Err(fail());
    }
    let mut h = members(g, host, 4)?;
    let wall_bounds = envelope(&h);
    let host_rows = rails(&mut h, wall_bounds)?;
    let [l, r, s, t] = &host_rows;
    let aperture = [
        [l.bounds[1][0], wall_bounds[0][1], s.bounds[1][2]],
        [r.bounds[0][0], wall_bounds[1][1], t.bounds[0][2]],
    ];
    let mut w = members(g, window, 5)?;
    let frame_bounds = envelope(&w);
    let [l, r, b, t] = rails(&mut w, frame_bounds)?;
    let glass = w.pop().ok_or_else(fail)?;
    if !w.is_empty()
        || glass.bounds[0][0] != l.bounds[1][0]
        || glass.bounds[1][0] != r.bounds[0][0]
        || glass.bounds[0][2] != b.bounds[1][2]
        || glass.bounds[1][2] != t.bounds[0][2]
        || glass.bounds[0][1] < frame_bounds[0][1]
        || glass.bounds[1][1] > frame_bounds[1][1]
    {
        return Err(fail());
    }
    let window_rows = [l, r, b, t, glass];
    let pairs = pair(g, host, window, aperture, frame_bounds)?;
    let state = DefinitionFixedWindowStateV1 {
        binding: DefinitionFixedWindowBindingV1 {
            host_definition: host.clone(),
            window_definition: window.clone(),
            host: std::array::from_fn(|i| host_rows[i].key.clone()),
            window: std::array::from_fn(|i| window_rows[i].key.clone()),
        },
        width_mm: aperture[1][0] - aperture[0][0],
        height_mm: aperture[1][2] - aperture[0][2],
        affected_pairs: pairs,
    };
    Ok(Family {
        state,
        host: host_rows,
        window: window_rows,
        wall_bounds,
        aperture,
    })
}
fn read<'a>(g: &'a DocumentGraphV2, b: &DefinitionFixedWindowBindingV1) -> Result<Family<'a>> {
    let f = inspect(g, &b.host_definition, &b.window_definition)?;
    if &f.state.binding != b {
        return Err(refuse(
            "window member relationship changed; rebind the actual family",
        ));
    }
    Ok(f)
}
fn replacement(m: &Member<'_>, target: Bounds) -> Result<KernelEntityV2> {
    if m.bounds == target {
        return Ok(KernelEntityV2::Body {
            body: m.body.clone(),
        });
    }
    // Keep the original certified translation factor and author exact target
    // endpoints in its local chart. No binary64 world matrix flattening.
    let local = [minus(target[0], m.origin), minus(target[1], m.origin)];
    let mut body =
        architectural_mm::box_bounds_mm(m.body.id.clone(), local[0], local[1], GEOMETRY_TOLERANCE)?;
    body.placement = m.body.placement;
    crate::brep::v2::validate::validate(&body, GEOMETRY_TOLERANCE)?;
    // A rectangular member can have noncanonical topology names after user
    // editing. Do not attach its previous identifiers to different corners.
    let old = m.body;
    let old_ext = certified_box_local_extents(old, GEOMETRY_TOLERANCE)?;
    let new_ext = certified_box_local_extents(&body, GEOMETRY_TOLERANCE)?;
    let corners = |b: &BrepBodyV2, e: [[f64; 3]; 2]| {
        b.vertices
            .iter()
            .map(|v| {
                (
                    v.id.clone(),
                    [
                        v.position.x == e[1][0],
                        v.position.y == e[1][1],
                        v.position.z == e[1][2],
                    ],
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    if corners(old, old_ext) != corners(&body, new_ext)
        || old.shells != body.shells
        || old.loops != body.loops
        || !old
            .edges
            .iter()
            .zip(&body.edges)
            .all(|(a, b)| a.id == b.id && a.start == b.start && a.end == b.end)
        || !old.coedges.iter().zip(&body.coedges).all(|(a, b)| {
            a.id == b.id && a.edge == b.edge && a.twin == b.twin && a.orientation == b.orientation
        })
        || !old.faces.iter().zip(&body.faces).all(|(a, b)| {
            a.id == b.id
                && a.outer_loop == b.outer_loop
                && a.inner_loops == b.inner_loops
                && a.orientation == b.orientation
        })
        || super::super::super::topology_refs(&body) != super::super::super::topology_refs(old)
    {
        return Err(refuse("native box topology correspondence differs"));
    }
    Ok(KernelEntityV2::Body { body })
}
fn edits<const N: usize>(
    g: &DocumentGraphV2,
    d: &DocumentIdV2,
    rows: &[Member<'_>; N],
    target: &[Bounds; N],
    expected_instances: Vec<DocumentIdV2>,
) -> Result<BlockDefinitionGeometryEditV2> {
    let def = g.definitions.iter().find(|x| &x.id == d).ok_or_else(fail)?;
    let members = def
        .members
        .iter()
        .map(|id| {
            let at = rows
                .iter()
                .position(|m| &m.key.object == id)
                .ok_or_else(fail)?;
            let replacement = replacement(&rows[at], target[at])?;
            Ok(BlockGeometryReplacementV2 {
                object: id.clone(),
                expected_entity: replacement.id(),
                replacement,
            })
        })
        .collect::<Result<_>>()?;
    Ok(BlockDefinitionGeometryEditV2 {
        definition: d.clone(),
        expected_instances,
        members,
    })
}
pub(super) fn stage(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    b: DefinitionFixedWindowBindingV1,
    expected_pairs: Vec<FixedWindowOccurrencePairV1>,
    width_mm: i64,
    height_mm: i64,
) -> Result<()> {
    let f = read(g, &b)?;
    if f.state.affected_pairs != expected_pairs {
        return Err(refuse("current window occurrence pairing changed"));
    }
    let [lo, hi] = f.aperture;
    let x = lo[0].checked_add(width_mm).ok_or_else(fail)?;
    let z = lo[2].checked_add(height_mm).ok_or_else(fail)?;
    if width_mm <= 0
        || height_mm <= 0
        || x >= f.wall_bounds[1][0]
        || z >= f.wall_bounds[1][2]
        || [width_mm, height_mm] == [f.state.width_mm, f.state.height_mm]
    {
        return Err(refuse(
            "choose a changed positive opening within the existing wall",
        ));
    }
    let dx = x - hi[0];
    let dz = z - hi[2];
    let mut h = f.host.each_ref().map(|m| m.bounds);
    h[1][0][0] = x;
    h[2][1][0] = x;
    h[3][1][0] = x;
    h[3][0][2] = z;
    let mut w = f.window.each_ref().map(|m| m.bounds);
    w[0][1][2] += dz;
    for a in 0..2 {
        w[1][a][0] += dx;
    }
    w[1][1][2] += dz;
    w[2][1][0] += dx;
    w[3][1][0] += dx;
    for a in 0..2 {
        w[3][a][2] += dz;
    }
    w[4][1][0] += dx;
    w[4][1][2] += dz;
    if h.iter()
        .chain(&w)
        .any(|b| (0..3).any(|i| b[0][i] >= b[1][i]))
    {
        return Err(refuse(
            "opening must leave positive frame, pane and wall members",
        ));
    }
    // The authored targets use only moved right and upper supports. All
    // unchanged members, body placements and paired root transforms survive.
    let hs = expected_pairs.iter().map(|p| p.host.clone()).collect();
    let ws = expected_pairs.iter().map(|p| p.window.clone()).collect();
    let changes = vec![
        edits(g, &b.host_definition, &f.host, &h, hs)?,
        edits(g, &b.window_definition, &f.window, &w, ws)?,
    ];
    edit_geometries::stage_many(session, g, changes)?;
    let candidate = read(g, &b)?;
    if candidate.state.width_mm != width_mm
        || candidate.state.height_mm != height_mm
        || candidate.state.affected_pairs != expected_pairs
    {
        return Err(refuse(
            "window candidate does not preserve the paired relation",
        ));
    }
    Ok(())
}
impl KernelSessionV2 {
    pub fn inspect_definition_fixed_window(
        &self,
        host: &DocumentIdV2,
        window: &DocumentIdV2,
    ) -> Result<DefinitionFixedWindowStateV1> {
        Ok(inspect(self.document_graph().ok_or_else(fail)?, host, window)?.state)
    }
    pub fn read_definition_fixed_window(
        &self,
        b: &DefinitionFixedWindowBindingV1,
    ) -> Result<DefinitionFixedWindowStateV1> {
        Ok(read(self.document_graph().ok_or_else(fail)?, b)?.state)
    }
    pub fn preview_definition_fixed_window(
        &self,
        b: &DefinitionFixedWindowBindingV1,
        expected_pairs: Vec<FixedWindowOccurrencePairV1>,
        width_mm: i64,
        height_mm: i64,
    ) -> Result<DefinitionFixedWindowStateV1> {
        let e = self
            .prepare(crate::brep::v2::command::KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Block(BlockEditV2::SetFixedWindowSize {
                    binding: b.clone(),
                    expected_pairs,
                    width_mm,
                    height_mm,
                }),
            })?
            .ok_or_else(fail)?;
        self.check_document_geometry_edit(&e)?;
        let g = e.document.as_deref().ok_or_else(fail)?.graph();
        Ok(read(g, b)?.state)
    }
}
