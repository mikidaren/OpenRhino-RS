//! Narrow atomic definition-local station spacing edit. This does not infer
//! assembly intent or structural capacity, nor support arbitrary affine edits.
use super::*;
use crate::brep::v2::{
    spatial_bounds::{body_bounds, WorldAabb},
    BrepBodyV2,
};

const GRID_MM: i64 = 125;
const MAX_MM: i64 = 1 << 26;
const MAX_STATIONS: usize = 64;
const MAX_DIRECT_OCCURRENCES: usize = 16;
const MAX_WORLD_BODIES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionAxisV2 {
    X,
    Y,
    Z,
}
impl DefinitionAxisV2 {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

fn grid_coordinate(m: f64) -> Result<i64> {
    let ticks = m * 8.;
    if !ticks.is_finite()
        || ticks.abs() > (MAX_MM / GRID_MM) as f64
        || ticks.round() != ticks
        || ticks / 8. != m
    {
        return Err(refuse(
            "station coordinate is not on the bounded 125 mm grid",
        ));
    }
    Ok(ticks as i64 * GRID_MM)
}
fn origin(body: &BrepBodyV2) -> Result<[i64; 3]> {
    let p = body.placement.frame().origin;
    Ok([
        grid_coordinate(p.x)?,
        grid_coordinate(p.y)?,
        grid_coordinate(p.z)?,
    ])
}
fn bound(body: &BrepBodyV2) -> Result<(WorldAabb, bool)> {
    // Exact material contact is admitted only with the existing six-support
    // closed cardinal-box certificate. Other bounded bodies are obstacles
    // for broad-phase separation, never presumed to fill their envelopes.
    if let Ok([min, max]) =
        crate::brep::v2::edit::certified_box_local_extents(body, GEOMETRY_TOLERANCE)
    {
        let f = body.placement.frame();
        let m = [
            [f.x_axis.x, f.y_axis.x, f.normal.x, f.origin.x],
            [f.x_axis.y, f.y_axis.y, f.normal.y, f.origin.y],
            [f.x_axis.z, f.y_axis.z, f.normal.z, f.origin.z],
            [0., 0., 0., 1.],
        ];
        if let Ok(exact) = occurrence_bound(WorldAabb { min, max }, m) {
            return Ok((exact, true));
        }
    }
    body_bounds(body)
        .filter(|b| b.valid() && (0..3).all(|i| b.min[i] < b.max[i]))
        .map(|b| (b, false))
        .ok_or_else(|| refuse("station edit requires bounded closed-body envelopes"))
}
fn occurrence_bound(b: WorldAabb, m: [[f64; 4]; 4]) -> Result<WorldAabb> {
    cardinal(m)?;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for x in [b.min[0], b.max[0]] {
        for y in [b.min[1], b.max[1]] {
            for z in [b.min[2], b.max[2]] {
                let p = exact_point(m, Vec3::new(x, y, z))?;
                for (i, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                    lo[i] = lo[i].min(v);
                    hi[i] = hi[i].max(v);
                }
            }
        }
    }
    let result = WorldAabb { min: lo, max: hi };
    if !result.valid() {
        return Err(refuse("occurrence envelope not representable"));
    }
    Ok(result)
}

struct Row {
    bounds: WorldAabb,
    selected: bool,
    certified_box: bool,
}
type Inventory = BTreeMap<(String, String), Row>;
fn inventory(
    session: &KernelSessionV2,
    g: &DocumentGraphV2,
    definition: &DocumentIdV2,
    selected: &BTreeSet<DocumentIdV2>,
) -> Result<Inventory> {
    let mut out = Inventory::new();
    // Include unattached live root geometry rather than silently ignoring it.
    for (id, e) in session.entities() {
        let Some(body) = e.body() else {
            return Err(refuse(
                "station spacing scope requires closed body-only scene",
            ));
        };
        if out.len() == MAX_WORLD_BODIES {
            return Err(refuse("station envelope budget"));
        }
        let (bounds, certified_box) = bound(body)?;
        out.insert(
            ("root".into(), id.0.clone()),
            Row {
                bounds,
                selected: false,
                certified_box,
            },
        );
    }
    for i in &g.instances {
        if i.owner != DocumentOwnerV2::Model {
            return Err(refuse("nested occurrence spacing is unsupported"));
        }
        cardinal(i.metre_transform)?;
        let target = g
            .definitions
            .iter()
            .find(|d| d.id == i.definition)
            .ok_or_else(|| refuse("instance definition missing"))?;
        for id in &target.members {
            let row = g
                .objects
                .iter()
                .find(|o| o.id == *id)
                .ok_or_else(|| refuse("nested or missing definition member"))?;
            if row.owner
                != (DocumentOwnerV2::Definition {
                    id: target.id.clone(),
                })
                || row.mode != DocumentObjectModeV2::DefinitionMember
            {
                return Err(refuse("foreign definition member"));
            }
            let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry else {
                return Err(refuse("definition member is not embedded"));
            };
            let Some(body) = entity.body() else {
                return Err(refuse(
                    "station spacing scope requires closed body-only scene",
                ));
            };
            if out.len() == MAX_WORLD_BODIES {
                return Err(refuse("station envelope budget"));
            }
            let (bounds, certified_box) = bound(body)?;
            let old = out.insert(
                (i.id.0.clone(), row.id.0.clone()),
                Row {
                    bounds: occurrence_bound(bounds, i.metre_transform)?,
                    selected: i.definition == *definition && selected.contains(id),
                    certified_box,
                },
            );
            if old.is_some() {
                return Err(refuse("duplicate occurrence envelope"));
            }
        }
    }
    Ok(out)
}
#[derive(PartialEq)]
enum Relation {
    Separated,
    Contact { side: [i8; 3], span: [f64; 3] },
    PositiveOverlap,
}
fn relation(a: WorldAabb, b: WorldAabb) -> Result<Relation> {
    if (0..3).any(|i| a.max[i] < b.min[i] || b.max[i] < a.min[i]) {
        return Ok(Relation::Separated);
    }
    let mut side = [0; 3];
    let mut span = [0.; 3];
    for i in 0..3 {
        span[i] = Dyadic::from_f64(a.max[i].min(b.max[i]))?
            .sub(Dyadic::from_f64(a.min[i].max(b.min[i]))?)?
            .to_f64()?;
        if !span[i].is_finite() || span[i] < 0. {
            return Err(refuse("invalid envelope relation"));
        }
        if span[i] == 0. {
            side[i] = if a.max[i] == b.min[i] {
                1
            } else if b.max[i] == a.min[i] {
                -1
            } else {
                return Err(refuse("ambiguous envelope contact"));
            };
        }
    }
    if side == [0; 3] {
        Ok(Relation::PositiveOverlap)
    } else {
        Ok(Relation::Contact { side, span })
    }
}
fn preserve_relations(before: &Inventory, after: &Inventory) -> Result<()> {
    if before.keys().ne(after.keys()) {
        return Err(refuse("occurrence identities changed"));
    }
    let rows: Vec<_> = before.iter().collect();
    for (i, (key, a)) in rows.iter().enumerate() {
        let p = &after[*key];
        if p.selected != a.selected {
            return Err(refuse("station membership changed"));
        }
        for (key2, b) in &rows[i + 1..] {
            if !a.selected && !b.selected {
                continue;
            }
            let q = &after[*key2];
            let old = relation(a.bounds, b.bounds)?;
            let new = relation(p.bounds, q.bounds)?;
            // The envelope relation is a conservative geometric gate. It
            // cannot prove intended connection or bearing/capacity.
            if matches!(&old, Relation::Contact { .. }) || matches!(&new, Relation::Contact { .. })
            {
                if !(a.certified_box && b.certified_box && p.certified_box && q.certified_box) {
                    return Err(refuse("station contact requires two certified solid boxes"));
                }
            }
            if old == Relation::PositiveOverlap || new == Relation::PositiveOverlap || old != new {
                return Err(refuse(
                    "station spacing changes conservative occurrence envelope contact or overlap",
                ));
            }
        }
    }
    Ok(())
}
pub(super) fn stage(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definition: &DocumentIdV2,
    ordered: &[DocumentIdV2],
    axis: DefinitionAxisV2,
    from: i64,
    to: i64,
) -> Result<()> {
    if !g.source_omissions.is_empty()
        || ordered.len() < 2
        || ordered.len() > MAX_STATIONS
        || from == to
        || !(GRID_MM..=MAX_MM).contains(&from)
        || !(GRID_MM..=MAX_MM).contains(&to)
        || from % GRID_MM != 0
        || to % GRID_MM != 0
    {
        return Err(refuse(
            "station spacing requires bounded fixed-count 125 mm pitch change and complete graph",
        ));
    }
    let selected: BTreeSet<_> = ordered.iter().cloned().collect();
    if selected.len() != ordered.len() {
        return Err(refuse("duplicate station"));
    }
    let def = g
        .definitions
        .iter()
        .find(|d| d.id == *definition)
        .ok_or_else(|| refuse("station definition missing"))?;
    if !ordered.iter().all(|id| def.members.contains(id)) {
        return Err(refuse("station not a direct definition member"));
    }
    let direct: Vec<_> = g
        .instances
        .iter()
        .filter(|i| i.definition == *definition)
        .collect();
    if direct.is_empty() || direct.len() > MAX_DIRECT_OCCURRENCES {
        return Err(refuse("bounded instantiated definition required"));
    }
    for i in direct {
        check_model(i.mode, &i.owner, i.material_source)?;
        check_layer(g, &i.layer)?;
        cardinal(i.metre_transform)?;
    }
    let before = inventory(session, g, definition, &selected)?;
    let a = axis.index();
    let mut replacements = Vec::new();
    let mut anchor = None;
    let mut anchor_frame = None;
    let mut extents = None;
    for (i, id) in ordered.iter().enumerate() {
        let index = g
            .objects
            .iter()
            .position(|o| o.id == *id)
            .ok_or_else(|| refuse("station missing"))?;
        let row = &g.objects[index];
        check_layer(g, &row.layer)?;
        if row.owner
            != (DocumentOwnerV2::Definition {
                id: definition.clone(),
            })
            || row.mode != DocumentObjectModeV2::DefinitionMember
        {
            return Err(refuse("foreign station member"));
        }
        let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry else {
            return Err(refuse("station must be embedded"));
        };
        let Some(body) = entity.body() else {
            return Err(refuse("station must be a closed body"));
        };
        let o = origin(body)?;
        let f = body.placement.frame();
        let orientation = [f.x_axis, f.y_axis, f.normal];
        let anchor = *anchor.get_or_insert(o);
        let axes = *anchor_frame.get_or_insert(orientation);
        if orientation != axes {
            return Err(refuse("stations must share orientation"));
        }
        let (b, certified_box) = bound(body)?;
        if !certified_box {
            return Err(refuse("station body must be a certified solid box"));
        }
        let size = std::array::from_fn::<_, 3, _>(|k| b.max[k] - b.min[k]);
        if size != *extents.get_or_insert(size) {
            return Err(refuse("stations must share envelope dimensions"));
        }
        let mut expected = anchor;
        expected[a] = anchor[a]
            .checked_add(
                (i as i64)
                    .checked_mul(from)
                    .ok_or_else(|| refuse("station arithmetic exceeded"))?,
            )
            .ok_or_else(|| refuse("station arithmetic exceeded"))?;
        if o != expected {
            return Err(refuse("stale or nonuniform ordered station pitch"));
        }
        let mut displacement = [0; 3];
        displacement[a] = (i as i64)
            .checked_mul(to - from)
            .ok_or_else(|| refuse("station arithmetic exceeded"))?;
        // The existing whole-mm editor proves the body is a supported
        // cardinal planar native archive and preserves all geometry IDs.
        let after = transform::move_body_mm(body, displacement, GEOMETRY_TOLERANCE)?.body;
        let mut target = anchor;
        target[a] = anchor[a]
            .checked_add(
                (i as i64)
                    .checked_mul(to)
                    .ok_or_else(|| refuse("station arithmetic exceeded"))?,
            )
            .ok_or_else(|| refuse("station arithmetic exceeded"))?;
        if origin(&after)? != target {
            return Err(refuse("station destination not exact"));
        }
        let replacement = KernelEntityV2::Body { body: after };
        check_leaf_replacement(entity, &replacement)?;
        if i != 0 {
            replacements.push((index, replacement));
        }
    }
    for (index, entity) in replacements {
        g.objects[index].geometry = DocumentGeometryV2::DefinitionEntity { entity: entity.into() };
    }
    let after = inventory(session, g, definition, &selected)?;
    preserve_relations(&before, &after)?;
    Ok(())
}
