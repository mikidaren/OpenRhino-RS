//! Analysis geometry command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_analysis_geometry(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "clash" => {
                // `Clash [a] [b]` (read-only): reports whether two meshes clash.
                let (index_a, index_b) = resolve_csg_pair(&self.meshes, &parsed, "Clash")?;
                let mesh_a = self.meshes[index_a].clone();
                let mesh_b = self.meshes[index_b].clone();
                let clashing = clash_detect_meshes(&mesh_a, &mesh_b);
                if clashing {
                    Ok(format!("Clash detected between '{}' and '{}'", mesh_a.name, mesh_b.name))
                } else {
                    Ok(format!("No clash between '{}' and '{}'", mesh_a.name, mesh_b.name))
                }
            }
            "hydrostatics" => {
                // `Hydrostatics [water_z]` reports submerged volume/COB.
                let mesh = self.meshes.last().cloned().ok_or_else(|| {
                    "Hydrostatics needs a mesh; create one with Box/Sphere first".to_string()
                })?;
                let water_z = parsed.num(0, &["water_z", "waterline", "level", "z"], 0.0)?;
                if !water_z.is_finite() {
                    return Err("Hydrostatics usage: Hydrostatics [water_z]".to_string());
                }
                let (volume, cob) = hydrostatics_report(&mesh, water_z);
                Ok(format!("Hydrostatics at water_z={water_z}: submerged volume {volume:.6}, centre of buoyancy ({:.6}, {:.6}, {:.6})", cob.x, cob.y, cob.z))
            }
            "voronoi2d" | "voronoi_2d" | "voronoi-2d" | "voronoi" => {
                // `Voronoi2D [width] [height] [site x,y ...]`
                // (also `width=`/`height=`/`min=`/`max=`/`bounds=`/`sites=` keys;
                // sites fall back to the last mesh's XY points, then a seed grid).
                let mut site_points = arch_site_points(&parsed)?;
                if site_points.is_empty() {
                    if let Some(mesh) = self.meshes.last() {
                        site_points = arch_mesh_points(mesh);
                    }
                }
                let numbers = arch_number_tokens(&parsed);
                let width = match kv_num(&parsed, &["width", "w"])? {
                    Some(v) => Some(v),
                    None => numbers.first().copied(),
                };
                let height = match kv_num(&parsed, &["height", "h"])? {
                    Some(v) => Some(v),
                    None => numbers.get(1).copied(),
                };
                if let Some(w) = width {
                    require_positive("Voronoi2D width", w)?;
                }
                if let Some(h) = height {
                    require_positive("Voronoi2D height", h)?;
                }
                let (bounds_min, bounds_max) = if let Some(bounds) = arch_bounds(&parsed)? {
                    bounds
                } else if width.is_some() || height.is_some() {
                    (
                        [0.0, 0.0],
                        [width.unwrap_or(10.0), height.unwrap_or(10.0)],
                    )
                } else if !site_points.is_empty() {
                    arch_padded_bounds(&site_points)
                } else {
                    ([0.0, 0.0], [10.0, 10.0])
                };
                let mut sites: Vec<[f64; 2]> =
                    site_points.iter().map(|p| [p.x, p.y]).collect();
                if sites.is_empty() {
                    let (x0, x1) = (bounds_min[0], bounds_max[0]);
                    let (y0, y1) = (bounds_min[1], bounds_max[1]);
                    for fy in [0.25, 0.5, 0.75] {
                        for fx in [0.25, 0.5, 0.75] {
                            sites.push([x0 + (x1 - x0) * fx, y0 + (y1 - y0) * fy]);
                        }
                    }
                }
                let cells = voronoi_cells_2d(&sites, bounds_min, bounds_max);
                let cell_count = cells.len();
                let point_count = sites.len();
                self.curves.extend(cells);
                Ok(format!(
                    "Created Voronoi2D with {cell_count} cell(s) from {point_count} site(s) bounds {:?}..{:?}",
                    bounds_min, bounds_max
                ))
            }
            "delaunaymesh" | "delaunay_mesh" | "delaunay" => {
                // `DelaunayMesh [point x,y,z ...]` (else last mesh, else defaults).
                let mut points = arch_site_points(&parsed)?;
                if points.len() < 3 {
                    if let Some(mesh) = self.meshes.last() {
                        points = arch_mesh_points(mesh);
                    }
                }
                if points.len() < 3 {
                    points = vec![
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(10.0, 0.0, 0.0),
                        Vec3::new(10.0, 10.0, 0.0),
                        Vec3::new(0.0, 10.0, 0.0),
                        Vec3::new(5.0, 5.0, 1.0),
                    ];
                }
                let mesh = delaunay_triangulation_2d(&points);
                let tris = mesh.triangle_count();
                let point_count = points.len();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created DelaunayMesh with {tris} triangle(s) from {point_count} point(s)"
                ))
            }
            "convexhull" | "convex_hull" | "convexhull3d" | "convex_hull_3d" => {
                // `ConvexHull [point x,y,z ...]` (else last mesh, else a cube).
                let mut points = arch_site_points(&parsed)?;
                if points.len() < 4 {
                    if let Some(mesh) = self.meshes.last() {
                        let mesh_points = arch_mesh_points(mesh);
                        if mesh_points.len() >= 4 {
                            points = mesh_points;
                        }
                    }
                }
                if points.len() < 4 {
                    points = vec![
                        Vec3::new(-5.0, -5.0, -5.0),
                        Vec3::new(5.0, -5.0, -5.0),
                        Vec3::new(5.0, 5.0, -5.0),
                        Vec3::new(-5.0, 5.0, -5.0),
                        Vec3::new(-5.0, -5.0, 5.0),
                        Vec3::new(5.0, -5.0, 5.0),
                        Vec3::new(5.0, 5.0, 5.0),
                        Vec3::new(-5.0, 5.0, 5.0),
                    ];
                }
                let mesh = convex_hull_3d(&points);
                let tris = mesh.triangle_count();
                let point_count = points.len();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created ConvexHull with {tris} triangle(s) from {point_count} point(s)"
                ))
            }
            "shortpath" | "short_path" | "shortestpath" | "shortest_path" => {
                // `ShortPath [start_vertex] [end_vertex]` along last-mesh edges
                // (default box, vertices 0 and last, when empty).
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let vertex_count = source.positions.len();
                let start = arch_index(
                    &parsed,
                    0,
                    &["start", "from", "v0", "start_vertex"],
                    0,
                )?;
                let end = arch_index(
                    &parsed,
                    1,
                    &["end", "to", "v1", "end_vertex"],
                    vertex_count.saturating_sub(1),
                )?;
                if vertex_count == 0 || start >= vertex_count || end >= vertex_count {
                    return Err(format!(
                        "ShortPath vertex indices {start}..{end} out of range for {vertex_count} vertices"
                    ));
                }
                let curve = shortest_path_on_mesh(&source, start, end);
                if curve.points.is_empty() {
                    return Err(format!(
                        "ShortPath: no mesh path from vertex {start} to {end}"
                    ));
                }
                let length: f64 = curve
                    .points
                    .windows(2)
                    .map(|pair| pair[0].distance(pair[1]))
                    .sum();
                let point_count = curve.points.len();
                self.curves.push(curve);
                Ok(format!(
                    "Created ShortPath with {point_count} point(s) from vertex {start} to {end} length={length}"
                ))
            }
            "isolines" | "isoline" | "marching_squares" | "marchingsquares" => {
                // `Isolines [level] [cols] [rows] [width] [height] [origin]`
                // (also `level=`/`cols=`/`rows=`/`field=`/`values=a|b|...` keys).
                let level = parsed.num(0, &["level", "iso", "value"], 0.5)?;
                let cols = arch_count(&parsed, 1, &["cols", "columns"], 16)?;
                let rows = arch_count(&parsed, 2, &["rows"], 16)?;
                let width = parsed.num(3, &["width", "w"], 10.0)?;
                let height = parsed.num(4, &["height", "h"], 10.0)?;
                let origin = parsed.center(5)?;
                if !level.is_finite() {
                    return Err(format!(
                        "Isolines level must be a finite number, got {level}"
                    ));
                }
                if cols < 2 || rows < 2 {
                    return Err("Isolines usage: Isolines [level] [cols>=2] [rows>=2] [width] [height] [origin]".to_string());
                }
                require_positive("Isolines width", width)?;
                require_positive("Isolines height", height)?;
                let explicit_values = arch_kv_values(&parsed)?;
                let values = match explicit_values {
                    Some(values) if !values.is_empty() => values,
                    _ => {
                        let kind = parsed
                            .kv
                            .get("field")
                            .or_else(|| parsed.kv.get("kind"))
                            .map(|s| s.as_str())
                            .unwrap_or("gaussian");
                        arch_isoline_field(kind, cols, rows)
                    }
                };
                let bounds_min = [origin.x, origin.y];
                let bounds_max = [origin.x + width, origin.y + height];
                let curves = marching_squares_isolines(
                    &values,
                    cols,
                    rows,
                    bounds_min,
                    bounds_max,
                    level,
                );
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created Isolines with {count} segment(s) level={level} grid={cols}x{rows}"
                ))
            }
            "attractorfield" | "attractor_field" => {
                // `AttractorField [radius] [min] [max] [attractor x,y,z ...]`
                // over the last mesh's vertices (5x5 grid when empty); prints metrics.
                let radius = parsed.num(0, &["radius", "influence", "falloff"], 10.0)?;
                let min_val = parsed.num(1, &["min", "min_val", "minimum"], 0.0)?;
                let max_val = parsed.num(2, &["max", "max_val", "maximum"], 1.0)?;
                if !radius.is_finite() || radius < 0.0 {
                    return Err(format!(
                        "AttractorField radius must be a non-negative number, got {radius}"
                    ));
                }
                if !min_val.is_finite() || !max_val.is_finite() {
                    return Err("AttractorField min/max must be finite numbers".to_string());
                }
                let mut attractors = arch_site_points(&parsed)?;
                let points: Vec<Vec3> = match self.meshes.last() {
                    Some(mesh) => arch_mesh_points(mesh),
                    None => (0..5)
                        .flat_map(|iy| {
                            (0..5).map(move |ix| {
                                Vec3::new(ix as f64 * 2.5, iy as f64 * 2.5, 0.0)
                            })
                        })
                        .collect(),
                };
                if attractors.is_empty() {
                    let centroid = if points.is_empty() {
                        Vec3::new(5.0, 5.0, 0.0)
                    } else {
                        points
                            .iter()
                            .fold(Vec3::zero(), |acc, p| acc + *p)
                            .scale(1.0 / points.len() as f64)
                    };
                    attractors.push(centroid);
                }
                let weights =
                    attractor_field_weights(&points, &attractors, radius, min_val, max_val);
                let (mean, min_weight, max_weight) = arch_metrics(&weights);
                Ok(format!(
                    "AttractorField points={} attractors={} mean_weight={} min_weight={} max_weight={} radius={}",
                    points.len(),
                    attractors.len(),
                    mean,
                    min_weight,
                    max_weight,
                    radius
                ))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
