use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_curve_catenary(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let start = self.in_vec3(node, "origin");
                let end = self.in_vec3(node, "end");
                let length = positive_or(self.in_f64(node, "length"), 12.0);
                let count = clamp_usize(self.in_i64(node, "count"), 2, 256);
                match nurbs_catenary(start, end, length, count) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "catenary kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_parabola(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let vertex = self.in_vec3(node, "origin");
                let focus = self.in_vec3(node, "center");
                let extent = positive_or(self.in_f64(node, "length"), 5.0);
                let count = clamp_usize(self.in_i64(node, "count"), 2, 256);
                match nurbs_parabola(vertex, focus, extent, count) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "parabola kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_hyperbola(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let center = self.in_vec3(node, "center");
                let a = positive_or(self.in_f64(node, "radius"), 3.0);
                let b = positive_or(self.in_f64(node, "height"), 2.0);
                let extent = positive_or(self.in_f64(node, "length"), 1.0);
                let count = clamp_usize(self.in_i64(node, "count"), 2, 256);
                match nurbs_hyperbola(center, a, b, extent, count) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "hyperbola kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_elmo_rebuild(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let target = clamp_usize(self.in_i64(node, "count"), 2, 256);
                let degree = clamp_usize(self.in_i64(node, "degree"), 1, 7);
                let smooth = finite_or(self.in_f64(node, "smooth"), 0.1).max(0.0);
                match elmo_rebuild_curve(&curve, target, degree, smooth) {
                    Ok(rebuilt) => vec![out("curve", curve_geometry(&rebuilt, 48))],
                    Err(_) => {
                        self.warn_v9(node, "Elmo rebuild kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_inflate(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let amount = finite_or(self.in_f64(node, "distance"), 0.5);
                match inflate_curve_2d(&curve, amount) {
                    Ok(inflated) => vec![out("curve", curve_geometry(&inflated, 48))],
                    Err(_) => {
                        self.warn_v9(node, "inflate kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_stretch(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let target = positive_or(self.in_f64(node, "length"), 12.0);
                let from_end = self.in_bool(node, "from_end");
                match stretch_curve(&curve, from_end, target) {
                    Ok(stretched) => vec![out("curve", curve_geometry(&stretched, 48))],
                    Err(_) => {
                        self.warn_v9(node, "stretch kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_fillet_corners(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let radius = positive_or(self.in_f64(node, "radius"), 0.5);
                match nurbs_fillet_corners(&curve, &FilletCorners::new(radius)) {
                    Ok(filleted) => vec![out("curve", curve_geometry(&filleted, 48))],
                    Err(_) => {
                        self.warn_v9(node, "fillet-corners kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_sub_curve(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let t0 = finite_or(self.in_f64(node, "t0"), 0.25).clamp(0.0, 0.9);
                let t1 = finite_or(self.in_f64(node, "t1"), 0.75).clamp(t0 + 0.01, 1.0);
                match nurbs_sub_crv(&curve, &SubCrv::new(t0, t1)) {
                    Ok(sub) => vec![out("curve", curve_geometry(&sub, 48))],
                    Err(_) => {
                        self.warn_v9(node, "sub-curve kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_offset_normal(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let distance = finite_or(self.in_f64(node, "distance"), 0.5);
                match nurbs_offset_normal(&curve, &OffsetNormal::new(distance)) {
                    Ok(offset) => vec![out("curve", curve_geometry(&offset, 48))],
                    Err(_) => {
                        self.warn_v9(node, "offset-normal kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_gcon(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let a = self.in_nurbs(node, "curve_a");
                let b = self.in_nurbs(node, "curve_b");
                let (gap, angle, curvature) = nurbs_gcon(&a, &b);
                vec![
                    out("result", PinValue::Float(angle)),
                    out("gap", PinValue::Float(gap)),
                    out("curvature", PinValue::Float(curvature)),
                ]
    }
    pub(super) fn v9_curve_project_to_srf(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let surface = self.in_surface_from_geometry(node, "geometry");
                let mut direction = self.in_vec3(node, "direction");
                if direction.length() < 1e-12 {
                    direction = Vec3::new(0.0, 0.0, -1.0);
                }
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 4096);
                match nurbs_project_curve_to_surface(&curve, &surface, direction, samples) {
                    Ok(projected) => vec![out(
                        "curves",
                        PinValue::CurveList(
                            projected
                                .iter()
                                .map(|curve| nurbs_curve_to_curve(curve, 48))
                                .collect(),
                        ),
                    )],
                    Err(_) => {
                        self.warn_v9(node, "project kernel rejected its inputs");
                        vec![out("curves", PinValue::CurveList(Vec::new()))]
                    }
                }
    }
    pub(super) fn v9_curve_pull_to_srf(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let surface = self.in_surface_from_geometry(node, "geometry");
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 4096);
                match nurbs_pull_curve_to_surface(&curve, &surface, samples) {
                    Ok(pulled) => vec![out("curve", curve_geometry(&pulled, 48))],
                    Err(_) => {
                        self.warn_v9(node, "pull kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_extract_isocurve(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let surface = self.in_surface_from_geometry(node, "geometry");
                let is_u = self.in_bool(node, "is_u");
                let param = finite_or(self.in_f64(node, "param"), 0.5);
                match nurbs_extract_isocurve(&surface, is_u, param) {
                    Ok(curve) => vec![out("curve", curve_geometry(&curve, 48))],
                    Err(_) => {
                        self.warn_v9(node, "isocurve kernel rejected its inputs");
                        vec![out("curve", empty_curve_value())]
                    }
                }
    }
    pub(super) fn v9_curve_srf_srf_intersect(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let surface_a = self.in_surface_from_geometry(node, "geometry_a");
                let surface_b = self.in_surface_from_geometry(node, "geometry_b");
                let tolerance = positive_or(self.in_f64(node, "tolerance"), 0.01);
                match nurbs_surface_surface_intersect(&surface_a, &surface_b, tolerance) {
                    Ok(curves) => vec![out(
                        "curves",
                        PinValue::CurveList(
                            curves
                                .iter()
                                .map(|curve| nurbs_curve_to_curve(curve, 48))
                                .collect(),
                        ),
                    )],
                    Err(_) => {
                        self.warn_v9(node, "surface-surface intersect kernel rejected its inputs");
                        vec![out("curves", PinValue::CurveList(Vec::new()))]
                    }
                }
    }
    pub(super) fn v9_curve_nurbs_contour(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let surface = self.in_surface_from_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let normal = self.dir_or_z(node, "normal");
                let spacing = positive_or(self.in_f64(node, "spacing"), 1.0);
                match nurbs_contour_surface(&surface, origin, normal, spacing) {
                    Ok(curves) => vec![out(
                        "curves",
                        PinValue::CurveList(
                            curves
                                .iter()
                                .map(|curve| nurbs_curve_to_curve(curve, 48))
                                .collect(),
                        ),
                    )],
                    Err(_) => {
                        self.warn_v9(node, "contour kernel rejected its inputs");
                        vec![out("curves", PinValue::CurveList(Vec::new()))]
                    }
                }
    }
    pub(super) fn v9_solid_unroll_srf(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let surface = self.in_surface_from_geometry(node, "geometry");
                let samples_u = clamp_usize(self.in_i64(node, "samples_u"), 1, 512);
                let samples_v = clamp_usize(self.in_i64(node, "samples_v"), 1, 512);
                match nurbs_unroll_developable_ssi(&surface, samples_u, samples_v) {
                    Ok((flat, distortion)) => vec![
                        out("geometry", PinValue::Geometry(surface_geometry(&flat))),
                        out("distortion", PinValue::Float(distortion)),
                    ],
                    Err(_) => {
                        self.warn_v9(node, "unroll kernel rejected its inputs");
                        vec![
                            out("geometry", empty_geometry_value()),
                            out("distortion", PinValue::Float(0.0)),
                        ]
                    }
                }
    }
    pub(super) fn v9_solid_dev_loft(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let a = self.in_nurbs(node, "curve_a");
                let b = self.in_nurbs(node, "curve_b");
                let samples = clamp_usize(self.in_i64(node, "count"), 2, 128);
                match nurbs_dev_loft(&a, &b, samples) {
                    Ok(surface) => vec![out("geometry", PinValue::Geometry(surface_geometry(&surface)))],
                    Err(_) => {
                        self.warn_v9(node, "developable loft kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_drape(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let n = clamp_usize(self.in_i64(node, "count"), 2, 64);
                let z_top = finite_or(self.in_f64(node, "height"), 10.0);
                match nurbs_drape_surface(&mesh, n, n, z_top) {
                    Ok(surface) => vec![out("geometry", PinValue::Geometry(surface_geometry(&surface)))],
                    Err(_) => {
                        self.warn_v9(node, "drape kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_paraboloid(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let origin = self.in_vec3(node, "origin");
                let radius = positive_or(self.in_f64(node, "radius"), 3.0);
                let height = positive_or(self.in_f64(node, "height"), 4.0);
                match nurbs_paraboloid(origin, radius, height) {
                    Ok(brep) => vec![out("geometry", PinValue::Geometry(brep_tessellation(&brep)))],
                    Err(_) => {
                        self.warn_v9(node, "paraboloid kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_truncated_pyramid(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let origin = self.in_vec3(node, "origin");
                let sides = clamp_usize(self.in_i64(node, "count"), 3, 64);
                let r_bottom = positive_or(self.in_f64(node, "radius"), 3.0);
                let r_top = finite_or(self.in_f64(node, "distance"), 1.5).max(0.0);
                let height = positive_or(self.in_f64(node, "height"), 4.0);
                let rotation = finite_or(self.in_f64(node, "rotation_deg"), 0.0).rem_euclid(360.);
                match nurbs_truncated_pyramid(origin, sides, r_bottom, r_top, height) {
                    Ok(brep) => {
                        let mut mesh = brep_tessellation(&brep);
                        if rotation != 0. { mesh.rotate_z_deg(rotation, origin); }
                        vec![out("geometry", PinValue::Geometry(mesh))]
                    },
                    Err(_) => {
                        self.warn_v9(node, "truncated pyramid kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_ribbon(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let curve = self.in_nurbs(node, "curve");
                let width = positive_or(self.in_f64(node, "distance"), 1.5);
                let mut normal = self.in_vec3(node, "origin");
                if normal.length() < 1e-12 {
                    normal = Vec3::new(0.0, 1.0, 0.0);
                }
                match nurbs_ribbon_offset(&curve, width, normal) {
                    Ok(surface) => vec![out("geometry", PinValue::Geometry(surface_geometry(&surface)))],
                    Err(_) => {
                        self.warn_v9(node, "ribbon kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_tween_surfaces(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let s1 = self.in_surface(node, "curve_a");
                let s2 = self.in_surface(node, "curve_b");
                let count = clamp_usize(self.in_i64(node, "count"), 1, 16);
                match nurbs_tween_surfaces(&s1, &s2, &TweenSurfaces::new(count)) {
                    Ok(surfaces) if !surfaces.is_empty() => {
                        let mesh = surfaces
                            .iter()
                            .map(surface_geometry)
                            .fold(TriMesh::new(""), merge_two);
                        vec![out("geometry", PinValue::Geometry(mesh))]
                    }
                    _ => {
                        self.warn_v9(node, "tween surfaces kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_variable_offset_srf(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let surface = self.in_surface(node, "curve");
                let d0 = finite_or(self.in_f64(node, "distance"), 0.2);
                let d1 = finite_or(self.in_f64(node, "height"), 0.6);
                match nurbs_variable_offset_srf(&surface, &VariableOffsetSrf::new(vec![d0, d1])) {
                    Ok(offset) => vec![out("geometry", PinValue::Geometry(surface_geometry(&offset)))],
                    Err(_) => {
                        self.warn_v9(node, "variable offset kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_extrude_srf(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let surface = self.in_surface(node, "curve");
                let mut dir = self.in_vec3(node, "direction");
                if dir.length() < 1e-12 {
                    dir = Vec3::new(0.0, 0.0, 3.0);
                }
                match nurbs_extrude_srf(&surface, dir) {
                    Ok(brep) => vec![out("geometry", PinValue::Geometry(brep_tessellation(&brep)))],
                    Err(_) => {
                        self.warn_v9(node, "extrude surface kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
}
