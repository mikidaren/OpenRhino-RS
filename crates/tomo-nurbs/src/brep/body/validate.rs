use super::*;
use crate::brep::profile::pierced::MAX_HOLES;

// Exact cyclic signatures: allow a new loop seam, never reversed winding.
// Sorting only table rows is not enough to prove oriented edge adjacency.
type RingKey = Vec<[u64; 3]>;
fn ring_key(points: &[Point]) -> RingKey {
    let mut k: Vec<_> = points.iter().copied().map(key).collect();
    let seam = k.iter().enumerate().min_by_key(|(_, p)| *p).unwrap().0;
    k.rotate_left(seam);
    k
}

#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Rim<'a> {
    loop_id: &'a str,
    inner: bool,
    edge_ids: Vec<&'a str>,
    corners: Vec<Point>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FaceView<'a> {
    face_id: &'a str,
    loops: Vec<Rim<'a>>,
}

pub(super) struct Trace<'a> {
    pub vertices: BTreeSet<&'a str>,
    pub height: f64,
    top: Vec<Vec<[f64; 2]>>,
    faces: Vec<FaceView<'a>>,
    signatures: BTreeMap<Vec<RingKey>, &'a str>,
}

impl Trace<'_> {
    pub(super) fn singly_pierced_cap(&self) -> Option<(&[[f64; 2]], &[[f64; 2]])> {
        match self.top.as_slice() {
            [outer, hole] => Some((outer, hole)),
            _ => None,
        }
    }

    // Directed loop starts were resolved from oriented coedges by trace().
    pub(super) fn simple_rings(&self) -> impl Iterator<Item = (&str, Option<&[Point]>)> + '_ {
        self.faces.iter().map(|f| {
            let corners = match f.loops.as_slice() {
                [rim] if !rim.inner => Some(rim.corners.as_slice()),
                _ => None,
            };
            (f.face_id, corners)
        })
    }

    pub(super) fn top_rings(&self) -> &[Vec<[f64; 2]>] {
        &self.top
    }
}

fn require(test: bool) -> Result<()> {
    test.then_some(()).ok_or(InvalidShell)
}

impl BrepBody {
    pub(super) fn trace(&self) -> Result<Trace<'_>> {
        let a = &self.0;
        let shell = &a.shell;
        require(
            valid_shell_id(&shell.id)
                && a.vertices.len() <= 512
                && a.edges.len() <= 768
                && a.coedges.len() == 2 * a.edges.len()
                && a.faces.len() <= 258
                && a.loops.len() <= 258 + 2 * MAX_HOLES
                && shell.faces.len() == a.faces.len(),
        )?;
        let mut names = BTreeSet::from([shell.id.as_str()]);
        macro_rules! table {
            ($rows:expr) => {{
                let mut table = BTreeMap::new();
                for row in &$rows {
                    let id = row.id.as_str();
                    require(
                        !id.is_empty()
                            && id.len() <= 512
                            && !id.chars().any(char::is_control)
                            && names.insert(id),
                    )?;
                    table.insert(id, row);
                }
                table
            }};
        }
        let vertices = table!(a.vertices);
        let edges = table!(a.edges);
        let coedges = table!(a.coedges);
        let loops = table!(a.loops);
        let faces = table!(a.faces);
        let mut xyz = BTreeSet::new();
        for v in &a.vertices {
            require(v.point.iter().all(|x| x.is_finite()) && xyz.insert(key(v.point)))?;
        }
        let mut endpoints = BTreeSet::new();
        let mut used_vertices = BTreeSet::new();
        for e in &a.edges {
            let (u, v) = (e.start.as_str(), e.end.as_str());
            require(
                u != v
                    && vertices.contains_key(u)
                    && vertices.contains_key(v)
                    && endpoints.insert((u.min(v), u.max(v))),
            )?;
            used_vertices.extend([u, v]);
        }
        require(used_vertices.len() == vertices.len())?;
        let mut used_loops = BTreeSet::new();
        let mut used_coedges = BTreeSet::new();
        let mut directions = BTreeSet::new();
        let mut views = Vec::new();
        let mut signatures = BTreeMap::new();
        let mut top = Vec::new();
        let mut top_vertices = BTreeSet::new();
        let mut height = None;
        for fid in &shell.faces {
            let face = faces.get(fid.as_str()).ok_or(InvalidShell)?;
            require((1..=1 + MAX_HOLES).contains(&face.loops.len()))?;
            let mut rings = Vec::with_capacity(face.loops.len());
            for lid in &face.loops {
                let rim = loops.get(lid.as_str()).ok_or(InvalidShell)?;
                require(used_loops.insert(lid))?;
                let mut view = Rim::default();
                view.loop_id = lid;
                view.inner = rim.inner;
                let points = &mut view.corners;
                let mut next = rim.first.as_str();
                let mut previous = None;
                let mut first = None;
                loop {
                    let c = coedges.get(next).ok_or(InvalidShell)?;
                    let twin = coedges.get(c.twin.as_str()).ok_or(InvalidShell)?;
                    let e = edges.get(c.edge.as_str()).ok_or(InvalidShell)?;
                    require(
                        used_coedges.insert(next)
                            && directions.insert((&c.edge, c.reversed))
                            && twin.twin == c.id
                            && twin.edge == c.edge
                            && twin.reversed != c.reversed,
                    )?;
                    let (u, v) = if c.reversed {
                        (&e.end, &e.start)
                    } else {
                        (&e.start, &e.end)
                    };
                    if let Some(p) = previous {
                        require(p == u)?;
                    }
                    first.get_or_insert(u);
                    previous = Some(v);
                    let point = vertices[u.as_str()].point;
                    points.push(point);
                    view.edge_ids.push(&e.id);
                    if fid == &shell.top_face {
                        top_vertices.insert(u.as_str());
                        require(*height.get_or_insert(point[2]) == point[2])?;
                    }
                    next = c.next.as_str();
                    if next == rim.first {
                        break;
                    }
                }
                require(first == previous && (3..=128).contains(&points.len()))?;
                rings.push(view);
            }
            // Exactly one outer ring. Neither the storage order nor a changed
            // coedge seam can swap persistent identities between holes.
            rings.sort_by_key(|r| r.inner);
            require(!rings[0].inner && rings[1..].iter().all(|r| r.inner))?;
            let mut signature: Vec<_> = rings.iter().map(|r| ring_key(&r.corners)).collect();
            signature[1..].sort();
            require(signatures.insert(signature, fid.as_str()).is_none())?;
            if fid == &shell.top_face {
                top = rings
                    .iter()
                    .map(|r| r.corners.iter().map(|&[x, y, _]| [x, y]).collect())
                    .collect();
            }
            views.push(FaceView {
                face_id: fid,
                loops: rings,
            });
        }
        require(used_loops.len() == loops.len() && used_coedges.len() == coedges.len())?;
        Ok(Trace {
            faces: views,
            vertices: top_vertices,
            height: height.ok_or(InvalidShell)?,
            top,
            signatures,
        })
    }

    // Derive transient trimmed surfaces from the traced top. The existing
    // G2 certificate validates the section, hole containment and all walls.
    // Match EVERY oriented loop before using any derived geometry. Generated
    // face names are translated back to durable IDs, never persisted.
    pub(super) fn verify<'a, T>(
        &'a self,
        output: impl FnOnce(&Certified<'_>, BTreeMap<Id, Id>, Vec<FaceView<'a>>) -> Result<T>,
    ) -> Result<T> {
        let mut trace = self.trace()?;
        let id = self.shell_id();
        let check = |local: LocalSolid<'_>| {
            let t = local.certify()?;
            let mut owners = BTreeMap::new();
            for face in &t.faces {
                let mut signature: Vec<_> = face
                    .loops
                    .iter()
                    .map(|rim| ring_key(&rim.corners))
                    .collect();
                signature[1..].sort();
                let owner = trace.signatures.remove(&signature).ok_or(InvalidShell)?;
                owners.insert(face.face_id.clone(), owner.to_owned());
            }
            require(trace.signatures.is_empty())?;
            self.placement()
                .check_corners(&t)
                .map_err(|_| PrecisionLoss)?;
            output(&t, owners, trace.faces)
        };
        match trace.top.as_slice() {
            [outer] => check(
                (&ProfilePrism::create(id, outer, trace.height).map_err(|_| InvalidShell)?).into(),
            ),
            [outer, holes @ ..] => check(
                (&PiercedPrism::from_rings(
                    id,
                    outer,
                    &holes.iter().map(Vec::as_slice).collect::<Vec<_>>(),
                    trace.height,
                )
                .map_err(|_| InvalidShell)?)
                    .into(),
            ),
            _ => Err(UnsupportedGeometry),
        }
    }
}
