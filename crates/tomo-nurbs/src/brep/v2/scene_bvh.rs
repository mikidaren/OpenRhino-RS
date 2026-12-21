//! Deterministic conservative broad-phase index over certified world AABBs.
//! Missing bounds are always included. A candidate is NOT a surface hit,
//! visibility result, exact nearest geometry, or collision certificate.
use super::projection::Dyadic;
use std::{cmp::Ordering, collections::BTreeMap};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneAabb {
    min: [f64; 3],
    max: [f64; 3],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SceneBvhError {
    #[error("invalid finite ordered bounds")]
    InvalidBounds,
    #[error("invalid broad-phase query")]
    InvalidQuery,
    #[error("duplicate scene index key")]
    DuplicateKey,
}

impl SceneAabb {
    pub fn new(min: [f64; 3], max: [f64; 3]) -> Result<Self, SceneBvhError> {
        if (0..3).all(|i| min[i].is_finite() && max[i].is_finite() && min[i] <= max[i]) {
            Ok(Self { min, max })
        } else {
            Err(SceneBvhError::InvalidBounds)
        }
    }
    pub fn min(self) -> [f64; 3] {
        self.min
    }
    pub fn max(self) -> [f64; 3] {
        self.max
    }
    fn union(self, other: Self) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(other.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(other.max[i])),
        }
    }
    fn intersects(self, other: Self) -> bool {
        (0..3).all(|i| self.max[i] >= other.min[i] && self.min[i] <= other.max[i])
    }
    // Approximate centroids affect tree order only, never admission or pruning.
    fn center_key(self, axis: usize) -> f64 {
        0.5 * self.min[axis] + 0.5 * self.max[axis]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneBvhQuery<K> {
    pub candidates: Vec<K>,
    pub visited_nodes: usize,
    pub tested_leaves: usize,
    pub unknown_bounds: usize,
}

enum Kind<K> {
    Leaf(K),
    Branch { left: usize, right: usize },
}
struct Node<K> {
    bounds: SceneAabb,
    parent: Option<usize>,
    kind: Kind<K>,
}

/// Balanced deterministic median tree over known bounds. Leaf-only changes
/// refit ancestor bounds; after 64 such changes the tree is rebuilt to recover
/// spatial partition quality. Membership and unknown-bound transitions rebuild.
/// Keys need not encode geometry identity, but must be unique and ordered.
pub struct SceneBvh<K: Ord + Clone> {
    entries: BTreeMap<K, Option<SceneAabb>>,
    nodes: Vec<Node<K>>,
    leaves: BTreeMap<K, usize>,
    unknown: Vec<K>,
    root: Option<usize>,
    refits: usize,
}
impl<K: Ord + Clone> SceneBvh<K> {
    pub fn build(
        entries: impl IntoIterator<Item = (K, Option<SceneAabb>)>,
    ) -> Result<Self, SceneBvhError> {
        let mut map = BTreeMap::new();
        for (key, bounds) in entries {
            if map.insert(key, bounds).is_some() {
                return Err(SceneBvhError::DuplicateKey);
            }
        }
        let mut this = Self {
            entries: map,
            nodes: Vec::new(),
            leaves: BTreeMap::new(),
            unknown: Vec::new(),
            root: None,
            refits: 0,
        };
        this.rebuild();
        Ok(this)
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// Number of incremental leaf refits since the last full rebuild.
    pub fn refits_since_rebuild(&self) -> usize {
        self.refits
    }
    pub fn unknown_count(&self) -> usize {
        self.unknown.len()
    }

    /// Insert a new key or replace its certified bounds. Passing None denotes
    /// unknown bounds, never an empty object.
    pub fn upsert(&mut self, key: K, bounds: Option<SceneAabb>) {
        let previous = self.entries.insert(key.clone(), bounds);
        if previous == Some(bounds) {
            return;
        }
        if let (Some(Some(_)), Some(bounds)) = (previous, bounds) {
            let leaf = self.leaves[&key];
            self.nodes[leaf].bounds = bounds;
            let mut parent = self.nodes[leaf].parent;
            while let Some(p) = parent {
                let Kind::Branch { left, right } = self.nodes[p].kind else {
                    unreachable!()
                };
                self.nodes[p].bounds = self.nodes[left].bounds.union(self.nodes[right].bounds);
                parent = self.nodes[p].parent;
            }
            self.refits += 1;
            if self.refits >= 64 {
                self.rebuild();
            }
        } else {
            self.rebuild();
        }
    }
    pub fn remove(&mut self, key: &K) -> bool {
        if self.entries.remove(key).is_some() {
            self.rebuild();
            true
        } else {
            false
        }
    }

    fn rebuild(&mut self) {
        self.nodes.clear();
        self.leaves.clear();
        self.unknown.clear();
        let mut known = Vec::new();
        for (key, bounds) in &self.entries {
            if let Some(bounds) = bounds {
                known.push((key.clone(), *bounds));
            } else {
                self.unknown.push(key.clone());
            }
        }
        self.root = if known.is_empty() {
            None
        } else {
            Some(self.build_node(&mut known, None))
        };
        self.refits = 0;
    }
    fn build_node(&mut self, rows: &mut [(K, SceneAabb)], parent: Option<usize>) -> usize {
        let bounds = rows
            .iter()
            .map(|r| r.1)
            .reduce(SceneAabb::union)
            .expect("nonempty subtree");
        let idx = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            parent,
            kind: Kind::Leaf(rows[0].0.clone()),
        });
        if rows.len() == 1 {
            self.leaves.insert(rows[0].0.clone(), idx);
            return idx;
        }
        let extent = |axis: usize| bounds.max[axis] - bounds.min[axis];
        let mut axis = 0;
        for i in 1..3 {
            if extent(i) > extent(axis) {
                axis = i;
            }
        }
        let mid = rows.len() / 2;
        rows.select_nth_unstable_by(mid, |a, b| {
            a.1.center_key(axis)
                .total_cmp(&b.1.center_key(axis))
                .then_with(|| a.0.cmp(&b.0))
        });
        let (left, right) = rows.split_at_mut(mid);
        let left = self.build_node(left, Some(idx));
        let right = self.build_node(right, Some(idx));
        self.nodes[idx].kind = Kind::Branch { left, right };
        idx
    }

    fn query(&self, mut possible: impl FnMut(SceneAabb) -> bool) -> SceneBvhQuery<K> {
        let mut result = SceneBvhQuery {
            candidates: self.unknown.clone(),
            visited_nodes: 0,
            tested_leaves: 0,
            unknown_bounds: self.unknown.len(),
        };
        let mut stack = self.root.into_iter().collect::<Vec<_>>();
        while let Some(idx) = stack.pop() {
            result.visited_nodes += 1;
            let node = &self.nodes[idx];
            if matches!(node.kind, Kind::Leaf(_)) {
                result.tested_leaves += 1;
            }
            if !possible(node.bounds) {
                continue;
            }
            match &node.kind {
                Kind::Leaf(key) => result.candidates.push(key.clone()),
                Kind::Branch { left, right } => {
                    stack.push(*right);
                    stack.push(*left);
                }
            }
        }
        result.candidates.sort();
        result
    }

    /// Unpruned starting set, e.g. nearest search without a certified upper
    /// bound. No AABB traversal or leaf predicate was performed.
    pub fn all_candidates(&self) -> SceneBvhQuery<K> {
        SceneBvhQuery {
            candidates: self.entries.keys().cloned().collect(),
            visited_nodes: 0,
            tested_leaves: 0,
            unknown_bounds: self.unknown.len(),
        }
    }

    pub fn query_overlap(&self, bounds: SceneAabb) -> SceneBvhQuery<K> {
        self.query(|a| a.intersects(bounds))
    }

    /// Forward ray t>=0. The exact slab predicate compares rational dyadics
    /// by cross multiplication, never rounds a quotient. If arithmetic exceeds
    /// the certificate range, retain the candidate rather than pruning it.
    pub fn query_ray(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
    ) -> Result<SceneBvhQuery<K>, SceneBvhError> {
        if !finite(&origin) || !finite(&direction) || direction.iter().all(|x| *x == 0.) {
            return Err(SceneBvhError::InvalidQuery);
        }
        // Cardinal rays are the ordinary orthographic picking workload.
        // Their exact forward intersection needs only interval comparisons:
        // direction magnitude cancels, including subnormal finite magnitudes.
        // Avoid costly dyadic ratios unless at least two components are nonzero.
        let mut active = direction.iter().enumerate().filter(|(_, d)| **d != 0.);
        if let Some((axis, &d)) = active.next() {
            if active.next().is_none() {
                return Ok(self.query(|a| {
                    (0..3).all(|i| i == axis || (a.min[i] <= origin[i] && origin[i] <= a.max[i]))
                        && if d > 0. {
                            a.max[axis] >= origin[axis]
                        } else {
                            a.min[axis] <= origin[axis]
                        }
                }));
            }
        }
        Ok(self.query(|a| ray_exact(a, origin, direction).unwrap_or(true)))
    }

    /// Candidates whose AABB may be within the caller's nonnegative distance
    /// bound. For nearest-geometry search the radius must come from a verified
    /// hit/upper bound. If no verified bound exists, use `all_candidates`.
    pub fn query_point_radius(
        &self,
        point: [f64; 3],
        radius: f64,
    ) -> Result<SceneBvhQuery<K>, SceneBvhError> {
        if !finite(&point) || !radius.is_finite() || radius < 0. {
            return Err(SceneBvhError::InvalidQuery);
        }
        Ok(self.query(|a| within_exact(a, point, radius).unwrap_or(true)))
    }

    /// Orthographic cardinal window; axes select two world components. For
    /// signed cardinal cameras the caller unprojects/reorders window bounds.
    /// This is projected box overlap, not perspective or hidden-line removal.
    pub fn query_screen_box(
        &self,
        axes: [usize; 2],
        min: [f64; 2],
        max: [f64; 2],
    ) -> Result<SceneBvhQuery<K>, SceneBvhError> {
        if axes[0] >= 3
            || axes[1] >= 3
            || axes[0] == axes[1]
            || !finite(&min)
            || !finite(&max)
            || (0..2).any(|i| min[i] > max[i])
        {
            return Err(SceneBvhError::InvalidQuery);
        }
        Ok(self.query(|a| (0..2).all(|i| a.max[axes[i]] >= min[i] && a.min[axes[i]] <= max[i])))
    }
}
fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

#[derive(Clone, Copy)]
struct Ratio {
    num: Dyadic,
    den: Dyadic,
}
impl Ratio {
    fn compare(self, other: Self) -> Option<Ordering> {
        Some(
            self.num
                .mul(other.den)
                .ok()?
                .sub(other.num.mul(self.den).ok()?)
                .ok()?
                .significand
                .cmp(&0),
        )
    }
}

fn ray_exact(a: SceneAabb, o: [f64; 3], d: [f64; 3]) -> Option<bool> {
    // Parallel disjoint slabs can be decided without any arithmetic.
    if (0..3).any(|i| d[i] == 0. && (o[i] < a.min[i] || o[i] > a.max[i])) {
        return Some(false);
    }
    let mut low = Ratio {
        num: Dyadic::ZERO,
        den: Dyadic::from_f64(1.).ok()?,
    };
    let mut high: Option<Ratio> = None;
    for i in 0..3 {
        if d[i] == 0. {
            continue;
        }
        let origin = Dyadic::from_f64(o[i]).ok()?;
        let mn = Dyadic::from_f64(a.min[i]).ok()?;
        let mx = Dyadic::from_f64(a.max[i]).ok()?;
        let den = Dyadic::from_f64(d[i].abs()).ok()?;
        let (near, far) = if d[i] > 0. {
            (mn.sub(origin).ok()?, mx.sub(origin).ok()?)
        } else {
            (origin.sub(mx).ok()?, origin.sub(mn).ok()?)
        };
        let near = Ratio { num: near, den };
        let far = Ratio { num: far, den };
        if near.compare(low)? == Ordering::Greater {
            low = near;
        }
        high = Some(match high {
            Some(h) if h.compare(far)? != Ordering::Greater => h,
            _ => far,
        });
        if low.compare(high?)? == Ordering::Greater {
            return Some(false);
        }
    }
    Some(true)
}
fn within_exact(a: SceneAabb, p: [f64; 3], radius: f64) -> Option<bool> {
    let mut sum = Dyadic::ZERO;
    for i in 0..3 {
        let edge = if p[i] < a.min[i] {
            a.min[i]
        } else if p[i] > a.max[i] {
            a.max[i]
        } else {
            continue;
        };
        let delta = Dyadic::from_f64(edge)
            .ok()?
            .sub(Dyadic::from_f64(p[i]).ok()?)
            .ok()?;
        sum = sum.add(delta.mul(delta).ok()?).ok()?;
    }
    let r = Dyadic::from_f64(radius).ok()?;
    Some(sum.sub(r.mul(r).ok()?).ok()?.significand <= 0)
}

#[cfg(test)]
#[path = "scene_bvh_tests.rs"]
mod tests;
