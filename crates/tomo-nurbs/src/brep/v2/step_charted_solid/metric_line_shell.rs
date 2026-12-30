//! Actual line incidence for the authored skew-L prism, open-mouth sleeve,
//! and the affine adjacent-opening material boundary.
use super::*;

const TOL: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    Offset,
    Sleeve,
    Adjacent,
}

impl Family {
    pub(super) fn hint(self, b: &BrepBodyV2) -> bool {
        let (v, e, f, loops) = match self {
            Self::Offset => (12, 18, 8, 8),
            Self::Sleeve => (24, 36, 15, 16),
            Self::Adjacent => (16, 24, 10, 10),
        };
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
        ) == (v, e, f, loops)
            && matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
            && b.faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
            && b.edges
                .iter()
                .all(|e| e.domain == UNIT && matches!(e.curve, Curve3D::Line { .. }))
            && b.coedges
                .iter()
                .all(|c| matches!(c.pcurve, PCurve2D::Line { domain, .. } if domain == UNIT))
    }

    pub(super) fn certify(self, b: &BrepBodyV2) -> R<()> {
        check(
            self.hint(b),
            "unexpected closed metric line shell incidence",
        )?;
        validate::validate_planar_outer_records(b, TOL)?;
        let r = Records::from_validated(b)?;
        match self {
            Self::Offset => r.offset(),
            Self::Sleeve => r.sleeve(),
            Self::Adjacent => r.adjacent(),
        }
    }
}

struct Ring<'a> {
    vertices: Vec<&'a VertexId>,
    edges: BTreeSet<&'a EdgeId>,
}

struct Support<'a> {
    frame: Plane,
    outward: Vec3,
    rings: Vec<Ring<'a>>,
}

struct Records<'a> {
    faces: Vec<Support<'a>>,
    points: BTreeMap<&'a VertexId, Vec3>,
    edges: BTreeMap<&'a EdgeId, &'a Edge>,
}

impl<'a> Records<'a> {
    fn from_validated(b: &'a BrepBodyV2) -> R<Self> {
        // The shared proof verifies unique IDs, complete ownership, directed
        // cycles, mutual twins, outward winding and actual affine lifts first.
        let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
        let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
        let uses: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
        let points = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
        let faces = b
            .faces
            .iter()
            .map(|face| {
                let Surface3D::Plane { frame } = face.surface else {
                    return Err(err("closed metric line shell contains a nonplanar face"));
                };
                let outward = if face.orientation == Orientation::Forward {
                    frame.normal
                } else {
                    -frame.normal
                };
                let rings = face
                    .outer_loop
                    .iter()
                    .chain(&face.inner_loops)
                    .map(|id| {
                        let mut ring = Ring {
                            vertices: Vec::new(),
                            edges: BTreeSet::new(),
                        };
                        for cid in &loops[id].coedges {
                            let c = uses[cid];
                            let e = edges[&c.edge];
                            check(
                                ring.edges.insert(&c.edge),
                                "repeated rail on one metric face",
                            )?;
                            ring.vertices
                                .push(if c.orientation == Orientation::Forward {
                                    &e.start
                                } else {
                                    &e.end
                                });
                        }
                        Ok(ring)
                    })
                    .collect::<R<Vec<_>>>()?;
                check(!rings.is_empty(), "missing bounded metric face")?;
                Ok(Support {
                    frame,
                    outward,
                    rings,
                })
            })
            .collect::<R<Vec<_>>>()?;
        Ok(Self {
            faces,
            points,
            edges,
        })
    }

    fn l_ring(&self, f: &Support<'a>, r: &Ring<'a>) -> R<()> {
        check(
            r.vertices.len() == 6,
            "expected a real six-sided L footprint",
        )?;
        let p: Vec<_> = r.vertices.iter().map(|v| self.points[v]).collect();
        let edges: Vec<_> = (0..6).map(|j| p[(j + 1) % 6] - p[j]).collect();
        let mut ccw = 0;
        for j in 0..6 {
            let a = edges[j];
            let z = edges[(j + 1) % 6];
            check(
                a.dot(z).abs() <= TOL * a.length().max(z.length()),
                "L boundary does not meet at a right angle",
            )?;
            let turn = a.cross(z).dot(f.frame.normal);
            check(
                turn.abs() > TOL * a.length().max(z.length()),
                "collapsed L boundary corner",
            )?;
            ccw += usize::from(turn > 0.);
        }
        check(
            matches!(ccw, 1 | 5),
            "L footprint must have exactly one reflex corner",
        )
    }

    /// Pair two translated six-vertex boundaries through the actual material
    /// rails. The third dimension may shear relative to either cap chart.
    fn l_rails(&self, a: &Ring<'a>, z: &Ring<'a>, normal: Vec3) -> R<BTreeSet<usize>> {
        let low: BTreeSet<_> = a.vertices.iter().copied().collect();
        let high: BTreeSet<_> = z.vertices.iter().copied().collect();
        check(
            low.len() == 6 && high.len() == 6 && low.is_disjoint(&high),
            "cap rings alias or collapse",
        )?;
        let mut rails = BTreeSet::new();
        let mut seen_low = BTreeSet::new();
        let mut seen_high = BTreeSet::new();
        let mut translation = None::<Vec3>;
        for e in self.edges.values() {
            let (p, q) = if low.contains(&e.start) {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            };
            if low.contains(p) && high.contains(q) {
                let d = self.points[q] - self.points[p];
                let expected = *translation.get_or_insert(d);
                check(
                    d.distance(expected) <= TOL && seen_low.insert(p) && seen_high.insert(q),
                    "bad translated metric L rail",
                )?;
                rails.insert(&e.id);
            }
        }
        check(rails.len() == 6, "incomplete actual metric L rails")?;
        let d = translation.ok_or_else(|| err("missing metric L translation"))?;
        check(
            d.dot(normal).abs() > TOL && d.cross(normal).length() > TOL,
            "L prism does not have real skew height",
        )?;
        let mut sides = BTreeSet::new();
        for (i, f) in self.faces.iter().enumerate() {
            let [r] = f.rings.as_slice() else {
                continue;
            };
            if r.edges.len() != 4
                || r.vertices
                    .iter()
                    .any(|v| !low.contains(v) && !high.contains(v))
            {
                continue;
            }
            check(
                r.edges.intersection(&a.edges).count() == 1
                    && r.edges.intersection(&z.edges).count() == 1
                    && r.edges.intersection(&rails).count() == 2,
                "L side lacks both actual cap-edge and rail owners",
            )?;
            sides.insert(i);
        }
        check(sides.len() == 6, "missing metric L side faces")?;
        Ok(sides)
    }

    fn offset(&self) -> R<()> {
        let caps: Vec<_> = self
            .faces
            .iter()
            .filter(|f| f.rings.len() == 1 && f.rings[0].edges.len() == 6)
            .collect();
        let [a, z] = caps.as_slice() else {
            return Err(err("metric offset lacks its two bounded cap rings"));
        };
        self.l_ring(a, &a.rings[0])?;
        self.l_ring(z, &z.rings[0])?;
        self.l_rails(&a.rings[0], &z.rings[0], a.frame.normal)?;
        Ok(())
    }

    fn sleeve(&self) -> R<()> {
        let mouths: Vec<_> = self.faces.iter().filter(|f| f.rings.len() == 2).collect();
        let [mouth] = mouths.as_slice() else {
            return Err(err("sleeve requires one actual annular mouth"));
        };
        self.l_ring(mouth, &mouth.rings[0])?;
        self.l_ring(mouth, &mouth.rings[1])?;
        let caps: Vec<_> = self
            .faces
            .iter()
            .filter(|f| f.rings.len() == 1 && f.rings[0].edges.len() == 6)
            .collect();
        let plane_side = |p: Vec3| (p - mouth.frame.origin).dot(mouth.outward);
        let [a, z] = caps.as_slice() else {
            return Err(err("sleeve lacks actual outer bottom and inner floor"));
        };
        let (bottom, floor) = if plane_side(a.frame.origin) < plane_side(z.frame.origin) {
            (a, z)
        } else {
            (z, a)
        };
        let low = plane_side(bottom.frame.origin);
        let high = plane_side(floor.frame.origin);
        check(
            low + TOL < high
                && high < -TOL
                && bottom.outward.dot(mouth.outward) < 0.
                && floor.outward.dot(mouth.outward) > 0.,
            "sleeve floor and bottom do not bound material beneath the mouth",
        )?;
        self.l_ring(bottom, &bottom.rings[0])?;
        self.l_ring(floor, &floor.rings[0])?;
        let outer = self.l_rails(&bottom.rings[0], &mouth.rings[0], mouth.frame.normal)?;
        let inner = self.l_rails(&floor.rings[0], &mouth.rings[1], mouth.frame.normal)?;
        check(
            outer.is_disjoint(&inner),
            "sleeve aliases outer and liner faces",
        )
    }

    fn adjacent(&self) -> R<()> {
        check(
            self.faces.iter().all(|f| f.rings.len() == 1),
            "adjacent notch is not an annular bound",
        )?;
        let rims: Vec<_> = self
            .faces
            .iter()
            .filter(|f| f.rings[0].edges.len() == 8)
            .collect();
        let [a, z] = rims.as_slice() else {
            return Err(err("expected two actual adjacent notch faces"));
        };
        check(
            a.rings[0].edges.intersection(&z.rings[0].edges).count() == 2,
            "adjacent notches lack their two shared cut rails",
        )?;
        let quads: Vec<_> = self
            .faces
            .iter()
            .filter(|f| f.rings[0].edges.len() == 4)
            .collect();
        check(
            quads.len() == 8,
            "adjacent opening lacks outer and inner four-face groups",
        )?;
        let mut side = [BTreeSet::new(), BTreeSet::new()];
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            if side[0].insert(i) {
                for j in 0..quads.len() {
                    if i != j
                        && quads[i].rings[0]
                            .edges
                            .intersection(&quads[j].rings[0].edges)
                            .next()
                            .is_some()
                    {
                        stack.push(j);
                    }
                }
            }
        }
        side[1] = (0..quads.len()).filter(|j| !side[0].contains(j)).collect();
        check(
            side[0].len() == 4 && side[1].len() == 4,
            "adjacent notches do not separate two real wall groups",
        )?;
        let supports = |f: &Support<'_>| {
            self.points
                .values()
                .all(|p| (*p - f.frame.origin).dot(f.outward) <= TOL)
        };
        let (outer, inner) = if side[0].iter().all(|&i| supports(quads[i])) {
            (&side[0], &side[1])
        } else {
            (&side[1], &side[0])
        };
        check(
            outer.iter().all(|&i| supports(quads[i])) && supports(a) && supports(z),
            "outer affine supports do not enclose the actual vertices",
        )?;
        let span = self
            .points
            .values()
            .map(|&p| p.distance(a.frame.origin))
            .fold(0., f64::max);
        let mut paired = BTreeSet::new();
        for &i in outer {
            let o = quads[i];
            let candidates: Vec<_> = inner
                .iter()
                .copied()
                .filter(|&j| {
                    let n = quads[j];
                    (n.outward + o.outward).length() * span <= TOL
                        && (n.frame.origin - o.frame.origin).dot(o.outward) < -TOL
                })
                .collect();
            let [j] = candidates.as_slice() else {
                return Err(err("affine liner lacks one actual inward parallel support"));
            };
            check(paired.insert(*j), "affine liner support paired twice")?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "metric_line_shell_tests.rs"]
mod tests;
