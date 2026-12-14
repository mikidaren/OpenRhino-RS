//! A constant local-Z section of the certified straight-extrusion family.
//! Each half is graph-isomorphic to the input. This is not a general boolean.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Half {
    Lower,
    Upper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Entity {
    Vertex,
    Edge,
    Coedge,
    Loop,
    Face,
    Shell,
}

/// A split has no preferred selection, even when one descendant is larger.
#[derive(Debug, PartialEq, Eq)]
pub enum Successors {
    Preserved(Half),
    Split { lower: Id, upper: Id },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Origin {
    Preserved,
    Fragment { source: Id },
    Created,
}

/// Operation-local history. Input and output IDs are unique across kinds.
/// No history, parameters or derived meshes are added to the body archive.
#[derive(Debug, PartialEq, Eq)]
pub struct SplitHistory {
    pub before: BTreeMap<Id, Successors>,
    pub after: BTreeMap<Id, (Half, Entity, Origin)>,
}

#[derive(Debug)]
pub struct ThicknessSplit {
    pub lower: BrepBody,
    pub upper: BrepBody,
    pub history: SplitHistory,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Span {
    Base,
    Top,
    Both,
}
impl Span {
    fn join(self, other: Self) -> Self {
        if self == other {
            self
        } else {
            Self::Both
        }
    }
}

// Called only on a certified graph. Membership propagates from topological
// references, independent of row order, loop seams, ID spelling or coordinates.
pub(super) fn classify<'a>(
    a: &'a Archive,
    top: &BTreeSet<&str>,
) -> BTreeMap<&'a str, (Entity, Span)> {
    let mut spans = BTreeMap::new();
    for v in &a.vertices {
        let layer = if top.contains(v.id.as_str()) {
            Span::Top
        } else {
            Span::Base
        };
        spans.insert(v.id.as_str(), (Entity::Vertex, layer));
    }
    for e in &a.edges {
        let span = spans[e.start.as_str()].1.join(spans[e.end.as_str()].1);
        spans.insert(&e.id, (Entity::Edge, span));
    }
    let mut links = BTreeMap::new();
    for c in &a.coedges {
        spans.insert(&c.id, (Entity::Coedge, spans[c.edge.as_str()].1));
        links.insert(c.id.as_str(), c.next.as_str());
    }
    for r in &a.loops {
        let start = r.first.as_str();
        let mut layer = spans[start].1;
        let mut next = links[start];
        while next != start {
            layer = layer.join(spans[next].1);
            next = links[next];
        }
        spans.insert(&r.id, (Entity::Loop, layer));
    }
    for f in &a.faces {
        let mut layer = spans[f.loops[0].as_str()].1;
        for r in &f.loops[1..] {
            layer = layer.join(spans[r.as_str()].1);
        }
        spans.insert(&f.id, (Entity::Face, layer));
    }
    spans.insert(&a.shell.id, (Entity::Shell, Span::Both));
    spans
}

impl BrepBody {
    /// Split at a distance in metres from the local base. The caller reserves
    /// two new document-wide shell namespaces. Neither may own any input ID.
    pub fn split_at_height(
        &self,
        z: f64,
        lower_id: &str,
        upper_id: &str,
    ) -> Result<ThicknessSplit> {
        if z < 0. {
            return Err(PrismError::InvalidDistance);
        }
        if lower_id == upper_id || !valid_shell_id(lower_id) || !valid_shell_id(upper_id) {
            return Err(PrismError::InvalidShellId);
        }
        let trace = self.trace()?;
        let height = crate::brep::profile::checked_height(trace.height, -z)?;
        let pose = self.placement();
        let shifted = self.translated(pose.frame().normal * z)?.placement();
        let spans = classify(&self.0, &trace.vertices);
        for id in [lower_id, upper_id] {
            let namespace = format!("{id}/");
            if spans.contains_key(id) || spans.keys().any(|key| key.starts_with(&namespace)) {
                return Err(PrismError::InvalidShellId);
            }
        }

        let mut history = SplitHistory {
            before: BTreeMap::new(),
            after: BTreeMap::new(),
        };
        let mut lower = BTreeMap::new();
        let mut upper = BTreeMap::new();
        // Mint once, ordered by opaque input ID, never by geometry or array slot.
        for (n, (source, (kind, span))) in spans.into_iter().enumerate() {
            let fresh = |id: &str| {
                if kind == Entity::Shell {
                    id.to_owned()
                } else {
                    format!("{id}/cut/{n}")
                }
            };
            let lo = if span == Span::Base {
                source.to_owned()
            } else {
                fresh(lower_id)
            };
            let hi = if span == Span::Top {
                source.to_owned()
            } else {
                fresh(upper_id)
            };
            let (successors, a, b) = match span {
                Span::Base => (
                    Successors::Preserved(Half::Lower),
                    Origin::Preserved,
                    Origin::Created,
                ),
                Span::Top => (
                    Successors::Preserved(Half::Upper),
                    Origin::Created,
                    Origin::Preserved,
                ),
                Span::Both => (
                    Successors::Split {
                        lower: lo.clone(),
                        upper: hi.clone(),
                    },
                    Origin::Fragment {
                        source: source.to_owned(),
                    },
                    Origin::Fragment {
                        source: source.to_owned(),
                    },
                ),
            };
            history.before.insert(source.to_owned(), successors);
            history.after.insert(lo.clone(), (Half::Lower, kind, a));
            history.after.insert(hi.clone(), (Half::Upper, kind, b));
            lower.insert(source, lo);
            upper.insert(source, hi);
        }
        // The two new caps have distinct IDs and opposite inherited winding.
        // Validate both outputs before exposing either one or the history.
        Ok(ThicknessSplit {
            lower: self.section(&trace.vertices, z, pose, lower)?,
            upper: self.section(&trace.vertices, height, shifted, upper)?,
            history,
        })
    }

    pub(super) fn section(
        &self,
        top: &BTreeSet<&str>,
        height: f64,
        pose: RigidPlacement,
        ids: BTreeMap<&str, Id>,
    ) -> Result<Self> {
        let mut a = self.0.clone();
        let remap = |id: &mut Id| id.clone_from(&ids[id.as_str()]);
        a.placement = pose;
        remap(&mut a.shell.id);
        remap(&mut a.shell.top_face);
        a.shell.faces.iter_mut().for_each(remap);
        for v in &mut a.vertices {
            if top.contains(v.id.as_str()) {
                v.point[2] = height;
            }
            remap(&mut v.id);
        }
        for e in &mut a.edges {
            remap(&mut e.id);
            remap(&mut e.start);
            remap(&mut e.end);
        }
        for c in &mut a.coedges {
            remap(&mut c.id);
            remap(&mut c.edge);
            remap(&mut c.next);
            remap(&mut c.twin);
        }
        for r in &mut a.loops {
            remap(&mut r.id);
            remap(&mut r.first);
        }
        for f in &mut a.faces {
            remap(&mut f.id);
            f.loops.iter_mut().for_each(remap);
        }
        a.try_into()
    }
}
