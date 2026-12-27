//! Project a STEP product into a display-only prototype/occurrence graph.
//! Keep part placements in metres. Repeated occurrences reuse the same mesh.
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{step_io::read_step, tessellate::tessellate};
mod panels;
mod records;
mod turned;
use records::File;
type Id = u64;
type R<T> = Result<T, String>;
type Matrix = [f64; 16];
#[derive(Serialize)]
pub struct Asset {
    meshes: Vec<Mesh>,
    nodes: Vec<Node>,
    roots: Vec<usize>,
}
#[derive(Serialize)]
struct Mesh {
    name: String,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
    color: Option<[f64; 3]>,
}
#[derive(Serialize)]
struct Node {
    name: String,
    parts: Vec<usize>,
    children: Vec<(usize, Matrix)>,
}
impl Mesh {
    fn new(name: String) -> Self {
        Self {
            name,
            positions: vec![],
            normals: vec![],
            indices: vec![],
            color: None,
        }
    }
}
fn xyz(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}
fn point([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x as f64, y as f64, z as f64)
}
fn unit(v: Vec3) -> R<Vec3> {
    if v.length() > 0. && v.length().is_finite() {
        Ok(v.normalize())
    } else {
        Err("invalid axis".into())
    }
}
fn matrix(x: Vec3, y: Vec3, z: Vec3, p: Vec3) -> Matrix {
    [
        x.x, x.y, x.z, 0., y.x, y.y, y.z, 0., z.x, z.y, z.z, 0., p.x, p.y, p.z, 1.,
    ]
}
struct Frame {
    p: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}
impl Frame {
    fn relative(&self, from: &Frame) -> Matrix {
        let rot =
            |v: Vec3| self.x * v.dot(from.x) + self.y * v.dot(from.y) + self.z * v.dot(from.z);
        matrix(
            rot(Vec3::unit_x()),
            rot(Vec3::unit_y()),
            rot(Vec3::unit_z()),
            self.p - rot(from.p),
        )
    }
}
impl File {
    fn frame(&self, id: Id, scale: f64) -> R<Frame> {
        let r = self.row(id)?;
        if r.kind() != "AXIS2_PLACEMENT_3D" {
            return Err(format!("expected 3D placement #{id}"));
        }
        let p = self.xyz(r.at(0)?)? * scale;
        let z = if r.code.contains(",$,") {
            Vec3::unit_z()
        } else {
            unit(self.xyz(r.at(1)?)?)?
        };
        let x = if r.code.ends_with(",$)") {
            if z.x.abs() < 0.99 {
                Vec3::unit_x()
            } else {
                Vec3::unit_y()
            }
        } else {
            self.xyz(*r.refs.last().ok_or("missing direction")?)?
        };
        let y = unit(z.cross(x))?;
        Ok(Frame {
            p,
            x: y.cross(z),
            y,
            z,
        })
    }
    fn mapped_frame(&self, id: Id, scale: f64) -> R<Frame> {
        let op = self.row(id)?;
        if op.kind() != "CARTESIAN_TRANSFORMATION_OPERATOR_3D" {
            return Err(format!("unknown mapping #{id}"));
        }
        let fields = op
            .code
            .trim_end_matches(')')
            .rsplit(',')
            .take(5)
            .collect::<Vec<_>>();
        let [az, k, origin, ay, ax] = fields[..] else {
            return Err("incomplete transform".into());
        };
        let reference = |s: &str| {
            s.strip_prefix('#')
                .ok_or("invalid mapping axis")?
                .parse::<Id>()
                .map_err(|_| "invalid mapping id")
        };
        let axis = |s: &str, default: Vec3| -> R<Vec3> {
            if s == "$" {
                Ok(default)
            } else {
                unit(self.xyz(reference(s)?)?)
            }
        };
        let k = if k == "$" {
            1.
        } else {
            k.parse::<f64>().map_err(|_| "invalid scale")?
        };
        if !k.is_finite() || k <= 0. {
            return Err("invalid scale".into());
        }
        let z = axis(az, Vec3::unit_z())?;
        let raw = axis(
            ax,
            if z.x.abs() < 0.99 {
                Vec3::unit_x()
            } else {
                Vec3::unit_y()
            },
        )?;
        let x = unit(raw - z * raw.dot(z))?;
        let y = z.cross(x);
        let y = if axis(ay, y)?.dot(y) < 0. { -y } else { y };
        Ok(Frame {
            x: x * k,
            y: y * k,
            z: z * k,
            p: self.xyz(reference(origin)?)? * scale,
        })
    }
    fn prototype(&self, rep: Id, id: Id, ctx: Id) -> R<Mesh> {
        let row = self.row(id)?;
        let mut mesh = Mesh::new(if row.label.is_empty() {
            format!("Part {id}")
        } else {
            row.label.clone()
        });
        let scale = self.scale(ctx)?;
        // Flat panels / polyloops are also common in furniture files that contain
        // no editable B-Rep. Project these from their ordered display boundaries.
        if self.is_panel(id)? {
            self.panels(id, scale, &mut mesh)?;
        } else {
            let body = read_step(&self.component(rep, id, ctx)?)
                .map_err(|e| format!("unsupported STEP geometry: {e:?}"))?;
            let d = tessellate(&body, 0.001).map_err(|e| format!("tessellation: {e:?}"))?;
            for p in d.mesh.positions {
                mesh.positions.push(xyz(d
                    .placement
                    .world_point(point(p))
                    .map_err(|_| "invalid point")?))
            }
            for n in d.mesh.normals {
                mesh.normals.push(xyz(d
                    .placement
                    .world_vector(point(n))
                    .map_err(|_| "invalid normal")?))
            }
            mesh.indices = d.mesh.indices;
        }
        if mesh.indices.is_empty() || mesh.positions.iter().flatten().any(|x| !x.is_finite()) {
            return Err("empty or invalid mesh".into());
        }
        Ok(mesh)
    }
    fn colors(&self) -> R<BTreeMap<Id, [f64; 3]>> {
        let mut colors = BTreeMap::new();
        for r in self.rows.values().filter(|r| r.kind() == "STYLED_ITEM") {
            let (&item, styles) = r.refs.split_last().ok_or("empty style")?;
            let mut todo = styles.to_vec();
            let mut seen = BTreeSet::new();
            while let Some(id) = todo.pop() {
                if !seen.insert(id) {
                    continue;
                }
                let row = self.row(id)?;
                if row.kind() == "COLOUR_RGB" {
                    let values = row
                        .code
                        .trim_end_matches(')')
                        .split(',')
                        .skip(1)
                        .map(|s| s.parse::<f64>().map_err(|_| "invalid colour"))
                        .collect::<Result<Vec<_>, _>>()?;
                    if let [r, g, b] = values[..] {
                        colors.insert(item, [r, g, b]);
                    }
                    break;
                }
                todo.extend(&row.refs);
            }
        }
        Ok(colors)
    }
}
fn is_part(k: &str) -> bool {
    matches!(
        k,
        "MANIFOLD_SOLID_BREP" | "SHELL_BASED_SURFACE_MODEL" | "BREP_WITH_VOIDS" | "FACETED_BREP"
    )
}
fn count(
    nodes: &[Node],
    idx: usize,
    depth: usize,
    remaining: &mut usize,
    visited: &mut BTreeSet<usize>,
) -> R<usize> {
    if depth > 128 || *remaining == 0 {
        return Err("cyclic or oversized assembly".into());
    }
    *remaining -= 1;
    visited.insert(idx);
    let mut n = nodes[idx].parts.len();
    for (child, _) in &nodes[idx].children {
        n += count(nodes, *child, depth + 1, remaining, visited)?
    }
    Ok(n)
}
pub fn project(text: &str) -> R<Asset> {
    let f = File::parse(text)?;
    let mut asset = Asset {
        meshes: vec![],
        nodes: vec![],
        roots: vec![],
    };
    let mut reps = BTreeMap::new();
    let mut parts = BTreeMap::new();
    let colors = f.colors()?;
    for (&id, r) in &f.rows {
        if !r.kind().ends_with("SHAPE_REPRESENTATION") {
            continue;
        }
        let (&ctx, items) = r
            .refs
            .split_last()
            .ok_or("missing representation context")?;
        let mut node = Node {
            name: r.label.clone(),
            parts: vec![],
            children: vec![],
        };
        for &item in items {
            let part = f.row(item)?;
            match part.kind() {
                "AXIS2_PLACEMENT_3D" | "MAPPED_ITEM" => continue,
                k if is_part(k) => {}
                other => return Err(format!("unsupported #{item} {other}")),
            }
            let index = if let Some(&index) = parts.get(&item) {
                index
            } else {
                let mut mesh = f
                    .prototype(id, item, ctx)
                    .map_err(|e| format!("#{item} {}: {e}", part.label))?;
                mesh.color = colors
                    .get(&item)
                    .or_else(|| part.refs.first().and_then(|i| colors.get(i)))
                    .copied();
                let idx = asset.meshes.len();
                parts.insert(item, idx);
                asset.meshes.push(mesh);
                idx
            };
            node.parts.push(index);
        }
        reps.insert(id, (asset.nodes.len(), ctx));
        asset.nodes.push(node);
    }
    if asset.meshes.is_empty() {
        return Err("no supported solids or shells".into());
    }
    let lookup = |id: &Id| {
        reps.get(id)
            .copied()
            .ok_or_else(|| format!("missing representation #{id}"))
    };
    let mut children = BTreeSet::new();
    for (&id, r) in &f.rows {
        if is_part(r.kind()) && !parts.contains_key(&id) {
            return Err(format!("unassigned part #{id}"));
        }
        if let Some(&(parent, ctx)) = reps.get(&id) {
            for &item in &r.refs {
                let mapped = f.row(item)?;
                if mapped.kind() != "MAPPED_ITEM" {
                    continue;
                }
                let map = f.row(mapped.at(0)?)?;
                let (child, src) = lookup(&map.at(1)?)?;
                let a = f.frame(map.at(0)?, f.scale(src)?)?;
                let b = f.mapped_frame(mapped.at(1)?, f.scale(ctx)?)?;
                asset.nodes[parent].children.push((child, b.relative(&a)));
                children.insert(child);
            }
        }
        let transformed = r
            .code
            .contains("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(");
        let (parent, child, m) = if transformed {
            let (child, src) = lookup(&r.at(0)?)?;
            let (parent, dst) = lookup(&r.at(1)?)?;
            let tr = f.row(r.at(2)?)?;
            if tr.kind() != "ITEM_DEFINED_TRANSFORMATION" {
                return Err(format!("unsupported transform #{id}"));
            }
            let a = f.frame(tr.at(0)?, f.scale(src)?)?;
            let b = f.frame(tr.at(1)?, f.scale(dst)?)?;
            (parent, child, b.relative(&a))
        } else if r.kind() == "SHAPE_REPRESENTATION_RELATIONSHIP" {
            (
                lookup(&r.at(0)?)?.0,
                lookup(&r.at(1)?)?.0,
                matrix(Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z(), Vec3::zero()),
            )
        } else {
            continue;
        };
        asset.nodes[parent].children.push((child, m));
        children.insert(child);
    }
    let mut budget = 100000;
    let mut visited = BTreeSet::new();
    for i in 0..asset.nodes.len() {
        if !children.contains(&i) && count(&asset.nodes, i, 0, &mut budget, &mut visited)? > 0 {
            asset.roots.push(i)
        }
    }
    if visited.len() != asset.nodes.len() {
        return Err("cyclic assembly".into());
    }
    if asset.roots.is_empty() {
        return Err("no assembly root".into());
    }
    Ok(asset)
}
#[cfg(test)]
mod tests;
