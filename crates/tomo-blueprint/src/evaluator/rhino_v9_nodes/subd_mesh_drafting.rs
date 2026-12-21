use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_subd_multipipe(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut polylines: Vec<Vec<Vec3>> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .map(|c| c.points)
                    .filter(|p| p.len() >= 2)
                    .collect();
                if polylines.is_empty() {
                    polylines = vec![
                        vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
                        vec![Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, -5.0, 0.0)],
                    ];
                }
                let radius = positive_or(self.in_f64(node, "radius"), 0.3);
                let struts = clamp_usize(self.in_i64(node, "count"), 3, 32);
                match subd_multipipe(&polylines, radius, struts) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "multipipe kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_subd_loft(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut profiles: Vec<Vec<Vec3>> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .map(|c| c.points)
                    .filter(|p| p.len() >= 2)
                    .collect();
                if profiles.len() < 2 {
                    profiles = vec![
                        vec![Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 0.0), Vec3::new(-2.0, 2.0, 0.0)],
                        vec![Vec3::new(-1.0, -1.0, 5.0), Vec3::new(1.0, -1.0, 5.0), Vec3::new(1.0, 1.0, 5.0), Vec3::new(-1.0, 1.0, 5.0)],
                    ];
                }
                let closed = self.in_bool(node, "closed");
                match subd_loft(&profiles, closed) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "SubD loft kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_subd_sweep1(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let rail_curve = self.in_curve(node, "curve");
                let rail = if rail_curve.points.len() >= 2 {
                    rail_curve.points.clone()
                } else {
                    fallback_curve().points
                };
                let profile_curve = self.in_curve(node, "profile");
                let profile = if profile_curve.points.len() >= 3 {
                    profile_curve.points.clone()
                } else {
                    fallback_profile().points
                };
                match subd_sweep1(&rail, &profile) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "SubD sweep1 kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_subd_sweep2(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let rail_curve = self.in_curve(node, "curve");
                let rail = if rail_curve.points.len() >= 2 {
                    rail_curve.points.clone()
                } else {
                    fallback_curve().points
                };
                let guide_curve = self.in_curve(node, "curve_a");
                let guide = if guide_curve.points.len() >= 2 {
                    guide_curve.points.clone()
                } else {
                    rail.iter().map(|p| Vec3::new(p.x, p.y + 2.0, p.z)).collect()
                };
                let profile_curve = self.in_curve(node, "profile");
                let profile = if profile_curve.points.len() >= 3 {
                    profile_curve.points.clone()
                } else {
                    fallback_profile().points
                };
                match subd_sweep2(&rail, &guide, &profile) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "SubD sweep2 kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_subd_radiate(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let center = self.in_vec3(node, "center");
                let axis = self.dir_or_z(node, "direction");
                let copies = clamp_usize(self.in_i64(node, "count"), 1, 64);
                let angle_rad = finite_or(self.in_f64(node, "angle"), 360.0).to_radians();
                let offset_box = || {
                    SubDMesh::subd_box(
                        center + Vec3::new(3.0, 0.0, 0.0),
                        1.0,
                        1.0,
                        1.0,
                        1,
                        1,
                        1,
                    )
                };
                let raw = self.in_geometry(node, "geometry");
                let base = if raw.triangle_count() > 0 {
                    quad_remesh_trimesh(&raw, 24, 1).unwrap_or_else(|_| offset_box())
                } else {
                    offset_box()
                };
                match subd_radiate(&base, center, axis, copies, angle_rad) {
                    Ok(mesh) => vec![out("geometry", PinValue::Geometry(mesh.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "radiate kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_subd_quad_remesh(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let target = clamp_usize(self.in_i64(node, "count"), 4, 512);
                let smooth = clamp_usize(self.in_i64(node, "level"), 0, 8);
                match quad_remesh_trimesh(&mesh, target, smooth) {
                    Ok(cage) => vec![out("geometry", PinValue::Geometry(cage.to_smooth_trimesh(1)))],
                    Err(_) => {
                        self.warn_v9(node, "quad remesh kernel rejected its inputs");
                        vec![out("geometry", empty_geometry_value())]
                    }
                }
    }
    pub(super) fn v9_solid_shrink_wrap(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let edge = positive_or(self.in_f64(node, "distance"), 0.5);
                let offset = finite_or(self.in_f64(node, "radius"), 0.05);
                let smooth = clamp_usize(self.in_i64(node, "count"), 0, 16);
                match shrink_wrap_meshes(&[mesh.clone()], edge, offset, smooth) {
                    Ok(wrapped) => vec![out("geometry", PinValue::Geometry(wrapped))],
                    Err(_) => {
                        self.warn_v9(node, "shrink-wrap kernel rejected its inputs");
                        vec![out("geometry", PinValue::Geometry(mesh))]
                    }
                }
    }
    pub(super) fn v9_curve_make2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let curves = self.in_curve_list(node, "curves");
                let view = match self.in_string(node, "view").to_ascii_lowercase().as_str() {
                    "front" => Make2DView::Front,
                    "right" => Make2DView::Right,
                    "perspective" => Make2DView::Perspective,
                    "four" | "fourview" => Make2DView::FourView,
                    _ => Make2DView::Top,
                };
                let hidden = self.in_bool(node, "closed");
                let result = make_2d_projection(&[mesh], &curves, view, hidden);
                let projected: Vec<Curve> = result
                    .segments
                    .iter()
                    .map(|seg| Curve {
                        points: vec![
                            Vec3::new(seg.start[0], seg.start[1], 0.0),
                            Vec3::new(seg.end[0], seg.end[1], 0.0),
                        ],
                        closed: false,
                        kind: CurveKind::Polyline,
                    })
                    .collect();
                vec![out("curves", PinValue::CurveList(projected))]
    }
    pub(super) fn v9_curve_section(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let origin = self.in_vec3(node, "origin");
                let dir = self.dir_or_z(node, "direction");
                let plane = Plane::from_origin_normal(origin, dir);
                let curves = section_meshes(&[mesh], &plane);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_curve_contour(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let origin = self.in_vec3(node, "origin");
                let dir = self.dir_or_z(node, "direction");
                let spacing = positive_or(self.in_f64(node, "distance"), 0.5);
                let curves = contour_meshes(&[mesh], origin, dir, spacing);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_transform_maelstrom(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let center = self.in_vec3(node, "center");
                let angle = finite_or(self.in_f64(node, "angle"), 90.0);
                let radius = finite_or(self.in_f64(node, "radius"), 5.0);
                let twisted = maelstrom_mesh(&mesh, center, angle, radius);
                vec![out("geometry", PinValue::Geometry(twisted))]
    }
    pub(super) fn v9_transform_soft_move(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 5.0);
                let delta = self.in_vec3(node, "offset");
                let moved = soft_move_mesh(&mesh, center, radius, delta);
                vec![out("geometry", PinValue::Geometry(moved))]
    }
    pub(super) fn v9_math_clash_detect(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let a = self.in_geometry_or(node, "geometry", fallback_box());
                let b = self.in_geometry_or(
                    node,
                    "mesh",
                    make_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0)),
                );
                let clashes = clash_detect_meshes(&a, &b);
                vec![
                    out("clashes", PinValue::Bool(clashes)),
                    out("result", PinValue::Bool(clashes)),
                ]
    }
    pub(super) fn v9_math_hydrostatics(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let water_z = finite_or(self.in_f64(node, "height"), 0.0);
                let (volume, centroid) = hydrostatics_report(&mesh, water_z);
                vec![
                    out("volume", PinValue::Float(volume)),
                    out("centroid", PinValue::Vec3(centroid)),
                ]
    }
}
