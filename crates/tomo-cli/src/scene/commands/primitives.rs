//! Primitives command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_primitives(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "box" => {
                let w = parsed.num(0, &["width", "w"], 10.0)?;
                let d = parsed.num(1, &["depth", "d"], 10.0)?;
                let h = parsed.num(2, &["height", "h"], 10.0)?;
                let center = parsed.center(3)?;
                require_positive("Box width", w)?;
                require_positive("Box depth", d)?;
                require_positive("Box height", h)?;
                self.meshes.push(make_box(w, d, h, center));
                self.nurbs_solids
                    .push(BrepSolid::box_solid(center, w, d, h));
                Ok(format!("Created Box {w} x {d} x {h}"))
            }
            "cylinder" | "cyl" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                let segments = parsed.segments(2, &["segments", "segment_count"], 32);
                let base = parsed.center(3)?;
                require_positive("Cylinder radius", radius)?;
                require_positive("Cylinder height", height)?;
                self.meshes.push(make_cylinder(radius, height, segments, base));
                self.nurbs_solids
                    .push(BrepSolid::cylinder(base, radius, height));
                Ok(format!("Created Cylinder r={radius} h={height}"))
            }
            "sphere" => {
                let radius = parsed.num(0, &["radius", "r"], 1.0)?;
                let segments = parsed.segments(1, &["segments", "segment_count"], 24);
                let center = parsed.center(2)?;
                require_positive("Sphere radius", radius)?;
                let v_segments = (segments / 2).max(3);
                self.meshes.push(make_sphere(radius, segments, v_segments, center));
                self.nurbs_solids.push(BrepSolid::sphere(center, radius));
                Ok(format!("Created Sphere r={radius}"))
            }
            "cone" => {
                let radius = parsed.num(0, &["radius", "r"], 4.0)?;
                let height = parsed.num(1, &["height", "h"], 10.0)?;
                let segments = parsed.segments(2, &["segments", "segment_count"], 24);
                let base = parsed.center(3)?;
                require_positive("Cone radius", radius)?;
                require_positive("Cone height", height)?;
                self.meshes.push(make_cone(radius, height, segments, base));
                self.nurbs_solids.push(BrepSolid::cone(base, radius, height));
                Ok(format!("Created Cone r={radius} h={height}"))
            }
            "torus" => {
                let major = parsed.num(0, &["major_radius", "major", "r"], 6.0)?;
                let minor = parsed.num(1, &["minor_radius", "minor", "tube_radius"], 1.8)?;
                let u_segments = parsed.segments(2, &["u_segments", "segments"], 28);
                let v_segments = parsed.segments(3, &["v_segments"], 16);
                let center = parsed.center(4)?;
                require_positive("Torus major radius", major)?;
                require_positive("Torus minor radius", minor)?;
                self.meshes
                    .push(make_torus(major, minor, u_segments, v_segments, center));
                self.nurbs_solids
                    .push(BrepSolid::torus(center, major, minor));
                Ok(format!("Created Torus R={major} r={minor}"))
            }
            "plane" => {
                let width = parsed.num(0, &["width", "w"], 20.0)?;
                let depth = parsed.num(1, &["depth", "d"], 20.0)?;
                let center = parsed.center(2)?;
                require_positive("Plane width", width)?;
                require_positive("Plane depth", depth)?;
                self.meshes.push(make_plane_surface(width, depth, center));
                self.nurbs_solids.push(BrepSolid::from_surface(
                    NurbsSurface::plane(
                        Plane::from_origin_normal(center, Vec3::unit_z()),
                        width,
                        depth,
                    ),
                    "Plane",
                ));
                Ok(format!("Created Plane {width} x {depth}"))
            }
            "beam" => {
                let (start, end) = parse_line(&parsed)?;
                let width = parsed.num(2, &["width", "w"], 1.0)?;
                let depth = parsed.num(3, &["depth", "d"], 1.0)?;
                let end_width = parsed.num(4, &["end_width", "ew"], 0.0)?;
                let end_depth = parsed.num(5, &["end_depth", "ed"], 0.0)?;
                let mesh = beam_between(start, end, width, depth, end_width, end_depth)
                    .map_err(|e| e.to_string())?;
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Beam ({}, {}, {}) to ({}, {}, {}) {} x {}",
                    start.x, start.y, start.z, end.x, end.y, end.z, width, depth
                ))
            }
            "paraboloid" => {
                // `Paraboloid [radius] [height] [origin x,y,z]`
                let radius = parsed.num(0, &["radius", "r"], 2.0)?;
                let height = parsed.num(1, &["height", "h"], 2.0)?;
                let origin = parsed.center(2)?;
                require_positive("Paraboloid radius", radius)?;
                require_positive("Paraboloid height", height)?;
                let solid = nurbs_paraboloid(origin, radius, height)
                    .map_err(|e| e.to_string())?;
                let mesh = solid.tessellate(20, 20);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                self.nurbs_solids.push(solid);
                Ok(format!("Created Paraboloid r={radius} h={height} ({tris} triangles)"))
            }
            "truncatedpyramid" | "truncated_pyramid" => {
                // `TruncatedPyramid [sides] [r_bottom] [r_top] [height] [origin x,y,z]`
                let sides_raw = parsed.num(0, &["sides", "segment_count", "segments"], 4.0)?;
                let r_bottom = parsed.num(1, &["r_bottom", "radius_bottom", "bottom"], 3.0)?;
                let r_top = parsed.num(2, &["r_top", "radius_top", "top"], 1.5)?;
                let height = parsed.num(3, &["height", "h"], 3.0)?;
                let origin = parsed.center(4)?;
                if !sides_raw.is_finite() || sides_raw < 3.0 {
                    return Err("TruncatedPyramid usage: TruncatedPyramid [sides>=3] [r_bottom] [r_top>=0] [height] [origin]".to_string());
                }
                require_positive("TruncatedPyramid r_bottom", r_bottom)?;
                if !r_top.is_finite() || r_top < 0.0 {
                    return Err("TruncatedPyramid r_top must be finite and >= 0".to_string());
                }
                require_positive("TruncatedPyramid height", height)?;
                let solid = nurbs_truncated_pyramid(origin, sides_raw as usize, r_bottom, r_top, height)
                    .map_err(|e| e.to_string())?;
                let mesh = solid.tessellate(8, 8);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                self.nurbs_solids.push(solid);
                Ok(format!("Created TruncatedPyramid sides={} r_bottom={r_bottom} r_top={r_top} h={height} ({tris} triangles)", sides_raw as usize))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
