//! Experimental AP214 subset: one certified planar straight extrusion.
//! Topological identity comes only from the archive, never rounded points.
//! No names from user input, render buffers, assembly or fallback shells.
use super::*;
use openrhino_geom::Vec3;

#[derive(Default)]
struct Part21 {
    entities: Vec<String>,
}

fn refs(ids: &[usize]) -> String {
    ids.iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(",")
}

impl Part21 {
    fn emit(&mut self, body: impl Into<String>) -> usize {
        let n = self.entities.len() + 1;
        self.entities.push(format!("#{n}={};\n", body.into()));
        n
    }

    fn vector(&mut self, kind: &str, v: Vec3) -> Result<usize> {
        if ![v.x, v.y, v.z].iter().all(|x| x.is_finite()) {
            return Err(PrecisionLoss);
        }
        Ok(self.emit(format!(
            "{kind}('',({:.16E},{:.16E},{:.16E}))",
            v.x, v.y, v.z
        )))
    }

    fn direction(&mut self, v: Vec3) -> Result<usize> {
        let d = v.normalize();
        if d == Vec3::zero() {
            return Err(PrecisionLoss);
        }
        self.vector("DIRECTION", d)
    }

    fn axes(&mut self, origin: usize, normal: Vec3, x: Vec3) -> Result<usize> {
        let n = self.direction(normal)?;
        let u = self.direction(x)?;
        Ok(self.emit(format!("AXIS2_PLACEMENT_3D('',#{origin},#{n},#{u})")))
    }

    fn finish(mut self, faces: &[usize]) -> Result<String> {
        let shell = self.emit(format!("CLOSED_SHELL('',({}))", refs(faces)));
        let solid = self.emit(format!("MANIFOLD_SOLID_BREP('',#{shell})"));
        let origin = self.vector("CARTESIAN_POINT", Vec3::zero())?;
        let axes = self.axes(origin, Vec3::unit_z(), Vec3::unit_x())?;
        let mm = self.emit("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))");
        let rad = self.emit("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))");
        let sr = self.emit("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())");
        let accuracy=self.emit(format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-6),#{mm},'distance_accuracy_value','')"));
        let context=self.emit(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{accuracy})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr})) REPRESENTATION_CONTEXT('','3D'))"));
        let rep = self.emit(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{axes},#{solid}),#{context})"
        ));
        let app = self
            .emit("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
        self.emit(format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"));
        let pc = self.emit(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
        let product = self.emit(format!("PRODUCT('part','part','',(#{pc}))"));
        self.emit(format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"
        ));
        let formation = self.emit(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let design = self.emit(format!(
            "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
        ));
        let def = self.emit(format!(
            "PRODUCT_DEFINITION('design','',#{formation},#{design})"
        ));
        let shape = self.emit(format!("PRODUCT_DEFINITION_SHAPE('','',#{def})"));
        self.emit(format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"));
        // Deterministic proof header. No wall clock, filenames or user metadata.
        Ok(format!(
            "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Planar solid'),'2;1');
FILE_NAME('part.step','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));
ENDSEC;
DATA;
{}ENDSEC;
END-ISO-10303-21;
",
            self.entities.concat()
        ))
    }
}

impl BrepBody {
    /// In-memory AP214 proof. Only the current certified planar family.
    /// Bake the f64 pose once and convert metres to STEP millimetres.
    pub fn planar_step_ap214(&self) -> Result<String> {
        self.verify(|_, _, _| Ok(()))?;
        let a = &self.0;
        let mut out = Part21::default();
        let mut vertices = BTreeMap::new();
        for v in &a.vertices {
            let [x, y, z] = v.point;
            let mm = a
                .placement
                .world_point(Vec3::new(x, y, z))
                .map_err(|_| PrecisionLoss)?
                * 1000.;
            // Leave rounding headroom within this writer's 1 nm uncertainty.
            if 32. * f64::EPSILON * mm.length() > 1e-6 {
                return Err(PrecisionLoss);
            }
            let point = out.vector("CARTESIAN_POINT", mm)?;
            let vertex = out.emit(format!("VERTEX_POINT('',#{point})"));
            vertices.insert(&v.id, (mm, point, vertex));
        }
        let mut edges = BTreeMap::new();
        for e in &a.edges {
            let (p, point, start) = vertices[&e.start];
            let (q, _, end) = vertices[&e.end];
            let dir = out.direction(q - p)?;
            let vector = out.emit(format!("VECTOR('',#{dir},1.)"));
            let line = out.emit(format!("LINE('',#{point},#{vector})"));
            let curve = out.emit(format!("EDGE_CURVE('',#{start},#{end},#{line},.T.)"));
            edges.insert(&e.id, (e, curve));
        }
        let uses: BTreeMap<_, _> = a.coedges.iter().map(|c| (&c.id, c)).collect();
        let loops: BTreeMap<_, _> = a.loops.iter().map(|r| (&r.id, r)).collect();
        let mut faces = Vec::new();
        for f in &a.faces {
            let mut bounds = Vec::new();
            let mut plane = None;
            let mut corners = Vec::new();
            for id in &f.loops {
                let r = loops[id];
                let mut oriented = Vec::new();
                let mut current = &r.first;
                let start = corners.len();
                loop {
                    let c = uses[current];
                    let (edge, curve) = edges[&c.edge];
                    let (v, flag) = if c.reversed {
                        (&edge.end, ".F.")
                    } else {
                        (&edge.start, ".T.")
                    };
                    oriented.push(out.emit(format!("ORIENTED_EDGE('',*,*,#{curve},{flag})")));
                    corners.push(vertices[v]);
                    current = &c.next;
                    if current == &r.first {
                        break;
                    }
                }
                let path = out.emit(format!("EDGE_LOOP('',({}))", refs(&oriented)));
                let kind = if r.inner {
                    "FACE_BOUND"
                } else {
                    "FACE_OUTER_BOUND"
                };
                bounds.push(out.emit(format!("{kind}('',#{path},.T.)")));
                if !r.inner {
                    // Signed area vector, not a local corner that may be reflex.
                    let rim = &corners[start..];
                    let (p, point, _) = rim[0];
                    let area = rim.windows(2).fold(Vec3::zero(), |s, pair| {
                        s + (pair[0].0 - p).cross(pair[1].0 - p)
                    });
                    plane = Some((p, point, area.normalize(), rim[1].0 - p));
                }
            }
            let (p, point, normal, x) = plane.ok_or(InvalidShell)?;
            if corners
                .iter()
                .any(|(q, _, _)| (*q - p).dot(normal).abs() > 1e-6)
            {
                return Err(PrecisionLoss);
            }
            let axes = out.axes(point, normal, x)?;
            let surface = out.emit(format!("PLANE('',#{axes})"));
            faces.push(out.emit(format!(
                "ADVANCED_FACE('',({}),#{surface},.T.)",
                refs(&bounds)
            )));
        }
        out.finish(&faces)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::Plane;

    fn slab() -> BrepBody {
        BrepBody::create_profile_rings(
            "private-handle",
            &[[0., 0.], [6., 0.], [6., 4.], [0., 4.]],
            &[&[[2., 1.], [4., 1.], [4., 2.], [2., 2.]]],
            0.2,
            RigidPlacement::try_from(Plane::xy()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn analytic_shared_edges_and_trimmed_faces_follow_graph_references() {
        let mut part = slab();
        part.0.vertices.reverse();
        part.0.edges.reverse();
        part.0.coedges.reverse();
        part.0.loops.reverse();
        for f in &mut part.0.faces {
            f.loops.reverse();
        }
        let text = part.planar_step_ap214().unwrap();
        assert_eq!(text, part.planar_step_ap214().unwrap());
        assert!(text.starts_with("ISO-10303-21;"));
        assert!(text.ends_with("END-ISO-10303-21;\n"));
        for (entity, n) in [
            ("VERTEX_POINT", 16),
            ("EDGE_CURVE", 24),
            ("LINE", 24),
            ("ORIENTED_EDGE", 48),
            ("EDGE_LOOP", 12),
            ("FACE_OUTER_BOUND", 10),
            ("FACE_BOUND", 2),
            ("PLANE", 10),
            ("ADVANCED_FACE", 10),
            ("CLOSED_SHELL", 1),
            ("MANIFOLD_SOLID_BREP", 1),
            ("ADVANCED_BREP_SHAPE_REPRESENTATION", 1),
        ] {
            assert_eq!(text.matches(&format!("={entity}(")).count(), n);
        }
        for forbidden in [
            "private-handle",
            "FACETED_BREP",
            "POLY_LOOP",
            "OPEN_SHELL",
            "TRIANGULATED_FACE_SET",
        ] {
            assert!(!text.contains(forbidden));
        }
    }

    #[test]
    fn damaged_or_out_of_budget_solid_has_no_fallback_step() {
        let mut part = slab();
        let far = part.translated(Vec3::new(1e8, 0., 0.)).unwrap();
        assert_eq!(far.planar_step_ap214().unwrap_err(), PrecisionLoss);
        part.0.coedges[0].reversed = !part.0.coedges[0].reversed;
        assert_eq!(part.planar_step_ap214().unwrap_err(), InvalidShell);
    }
}
