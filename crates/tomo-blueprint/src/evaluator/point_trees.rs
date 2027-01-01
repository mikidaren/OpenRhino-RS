//! Typed point-list and tree reshaping. Ordered branches remain explicit and
//! path collisions merge values rather than dropping them.
use super::{lists::MAX_LIST_COUNT, tree::valid_tree, Evaluator};
use crate::{NodeInstance, PinValue, TreeBranch};
use std::collections::HashMap;
use tomo_geom::{shift_list, Vec3};

pub(super) fn point_tree_node(kind: &str) -> bool {
    matches!(
        kind,
        "tree.partition_points"
            | "tree.flatten_points"
            | "tree.graft_points"
            | "tree.simplify_points"
            | "tree.shift_points"
            | "tree.replace_point_path_prefix"
            | "list.cross_reference_points"
    )
}
fn finite(p: &Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}
fn merge_paths(branches: impl IntoIterator<Item = TreeBranch<Vec3>>) -> Vec<TreeBranch<Vec3>> {
    let mut indices = HashMap::new();
    let mut ordered: Vec<TreeBranch<Vec3>> = Vec::new();
    for mut b in branches {
        if let Some(&i) = indices.get(&b.path) {
            let target: &mut TreeBranch<Vec3> = &mut ordered[i];
            target.items.append(&mut b.items);
        } else {
            indices.insert(b.path.clone(), ordered.len());
            ordered.push(b);
        }
    }
    ordered
}
fn parse_prefix(text: &str) -> Result<Vec<i32>, String> {
    if text.trim().is_empty() {
        return Ok(vec![]);
    }
    text.trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .split(';')
        .map(|s| {
            s.trim()
                .parse::<i32>()
                .map_err(|_| "Path prefixes require semicolon-separated integer indices.".into())
        })
        .collect()
}
impl Evaluator<'_> {
    fn point_tree_list(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec<Vec3>, String> {
        match self.resolve_input(node, pin) {
            PinValue::Vec3List(items)
                if items.len() <= MAX_LIST_COUNT as usize && items.iter().all(finite) =>
            {
                Ok(items)
            }
            _ => Err(format!("Expected a finite point list on {pin}.")),
        }
    }
    fn point_tree_value(&mut self, node: &NodeInstance) -> Result<Vec<TreeBranch<Vec3>>, String> {
        match self.resolve_input(node, "points") {
            PinValue::Vec3Tree(branches) if valid_tree(&branches, finite) => Ok(branches),
            _ => Err("Expected finite point branches with unique paths.".into()),
        }
    }
    fn point_tree_int(&mut self, node: &NodeInstance, pin: &str) -> Result<i64, String> {
        let value = self.resolve_input(node, pin);
        match value {
            PinValue::Int(n) => Ok(n),
            PinValue::Float(n)
                if n.is_finite()
                    && n.fract() == 0.
                    && n >= i64::MIN as f64
                    && n < i64::MAX as f64 =>
            {
                Ok(n as i64)
            }
            _ => Err(format!("Expected an integer on {pin}.")),
        }
    }
    pub(super) fn compute_point_tree_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        if !point_tree_node(&node.kind) {
            return None;
        }
        Some(match self.point_tree_outputs(node) {
            Ok(out) => out,
            Err(message) => {
                self.diagnose(Some(&node.id), "error", message);
                vec![]
            }
        })
    }
    fn point_tree_outputs(
        &mut self,
        node: &NodeInstance,
    ) -> Result<Vec<(String, PinValue)>, String> {
        let one = |value| Ok(vec![("points".into(), value)]);
        match node.kind.as_str() {
            "tree.partition_points" => {
                let items = self.point_tree_list(node, "points")?;
                let n = self.point_tree_int(node, "size")?;
                if n <= 0 {
                    return Err("Partition size must be positive.".into());
                }
                let size = usize::try_from(n).unwrap_or(usize::MAX);
                one(PinValue::Vec3Tree(
                    items
                        .chunks(size)
                        .enumerate()
                        .map(|(i, chunk)| TreeBranch {
                            path: vec![i as i32],
                            items: chunk.to_vec(),
                        })
                        .collect(),
                ))
            }
            "tree.flatten_points" => {
                let tree = self.point_tree_value(node)?;
                let count = tree.iter().map(|b| b.items.len()).sum::<usize>();
                if count > MAX_LIST_COUNT as usize {
                    return Err("Flattened points exceed the existing list count budget.".into());
                }
                one(PinValue::Vec3List(
                    tree.into_iter().flat_map(|b| b.items).collect(),
                ))
            }
            "tree.graft_points" => {
                let tree = self.point_tree_value(node)?;
                let parent_sizes: HashMap<_, _> = tree.iter()
                    .map(|branch| (branch.path.as_slice(), branch.items.len()))
                    .collect();
                let mut grafted = Vec::new();
                for b in &tree {
                    if b.items.is_empty() {
                        // If a parent will populate this path, let that item
                        // establish its position. An earlier empty placeholder
                        // must not pull a later item ahead in authored order.
                        let populated = b.path.split_last().is_some_and(|(&i, parent)| {
                            usize::try_from(i).ok().is_some_and(|i| {
                                parent_sizes.get(parent).is_some_and(|&len| i < len)
                            })
                        });
                        if !populated {
                            grafted.push(b.clone());
                        }
                        continue;
                    }
                    for (i, &p) in b.items.iter().enumerate() {
                        let mut path = b.path.clone();
                        path.push(
                            i32::try_from(i)
                                .map_err(|_| "Item index exceeds path integer range.")?,
                        );
                        grafted.push(TreeBranch {
                            path,
                            items: vec![p],
                        });
                    }
                }
                // Unique source parents yield unique child paths; noncolliding
                // empty branches retain their original paths and order.
                one(PinValue::Vec3Tree(grafted))
            }
            "tree.simplify_points" => {
                let mut tree = self.point_tree_value(node)?;
                if let Some(first) = tree.first() {
                    let min_len = tree.iter().map(|b| b.path.len()).min().unwrap_or(0);
                    let mut remove = (0..min_len)
                        .filter(|&i| tree.iter().all(|b| b.path[i] == first.path[i]))
                        .collect::<Vec<_>>();
                    if remove.len() == min_len {
                        remove.pop();
                    }
                    for branch in &mut tree {
                        for &i in remove.iter().rev() {
                            branch.path.remove(i);
                        }
                    }
                }
                one(PinValue::Vec3Tree(tree))
            }
            "tree.shift_points" => {
                let mut tree = self.point_tree_value(node)?;
                let offset = self.point_tree_int(node, "offset")?;
                let wrap = self
                    .resolve_input(node, "wrap")
                    .as_bool()
                    .ok_or("Expected a Boolean Wrap value.")?;
                for b in &mut tree {
                    let n = b.items.len() as i64;
                    if n == 0 {
                        continue;
                    }
                    let offset = if wrap {
                        offset.rem_euclid(n)
                    } else {
                        offset.clamp(-n, n)
                    };
                    b.items = shift_list(&b.items, offset as isize, wrap);
                }
                one(PinValue::Vec3Tree(tree))
            }
            "tree.replace_point_path_prefix" => {
                let mut tree = self.point_tree_value(node)?;
                let first = self.resolve_input(node, "from_prefix");
                let second = self.resolve_input(node, "to_prefix");
                let from = parse_prefix(first.as_str().ok_or("Expected a source path prefix.")?)?;
                let to = parse_prefix(second.as_str().ok_or("Expected a target path prefix.")?)?;
                for b in &mut tree {
                    if let Some(suffix) = b.path.strip_prefix(from.as_slice()) {
                        b.path = to.iter().chain(suffix).copied().collect();
                    }
                }
                one(PinValue::Vec3Tree(merge_paths(tree)))
            }
            "list.cross_reference_points" => {
                let a = self.point_tree_list(node, "a")?;
                let b = self.point_tree_list(node, "b")?;
                let n = a
                    .len()
                    .checked_mul(b.len())
                    .filter(|&n| n <= MAX_LIST_COUNT as usize)
                    .ok_or("Cross-reference exceeds the existing list count budget.")?;
                let mut left = Vec::with_capacity(n);
                let mut right = Vec::with_capacity(n);
                for p in a {
                    for &q in &b {
                        left.push(p);
                        right.push(q);
                    }
                }
                Ok(vec![
                    ("a".into(), PinValue::Vec3List(left)),
                    ("b".into(), PinValue::Vec3List(right)),
                ])
            }
            _ => unreachable!("only dispatched point tree nodes"),
        }
    }
}

#[cfg(test)]
mod graft_order_tests {
    use super::*;
    use crate::{
        evaluator::brep_v2_bridge::{
            evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin, ExactOutputPin,
            ExactPreviewBatch,
        },
        BlueprintGraph, Wire,
    };
    use std::collections::BTreeSet;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
        BodyId,
    };

    fn graph(rows: &[(&[i32], &[f64])], op: &str, params: &[(&str, PinValue)], flat: bool) -> BlueprintGraph {
        let node = |id: &str, kind: &str, params: &[(&str, PinValue)]| NodeInstance {
            id: id.into(), kind: kind.into(), label: None, position: [0., 0.],
            params: params.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
        };
        let wire = |a: &str, b: &str, c: &str, d: &str| Wire {
            id: format!("{a}:{b}:{c}:{d}"), from_node: a.into(), from_pin: b.into(),
            to_node: c.into(), to_pin: d.into(),
        };
        let tree = |use_x| PinValue::FloatTree(rows.iter().map(|(path, xs)| TreeBranch {
            path: path.to_vec(), items: if use_x { xs.to_vec() } else if xs.is_empty() { vec![] } else { vec![0.] },
        }).collect());
        let mut nodes = vec![
            node("x", "input.float_tree", &[("values", tree(true))]),
            node("y", "input.float_tree", &[("values", tree(false))]),
            node("point", "tree.make_vec3", &[]),
            node("op", op, params),
            node("ball", if flat { "solid.sphere" } else { "tree.sphere" }, &[("radius", PinValue::Float(0.125))]),
        ];
        let mut wires = vec![
            wire("x", "values", "point", "xs"), wire("y", "values", "point", "ys"),
            wire("point", "points", "op", "points"),
        ];
        if flat && op != "tree.flatten_points" {
            nodes.push(node("flatten", "tree.flatten_points", &[]));
            wires.push(wire("op", "points", "flatten", "points"));
            wires.push(wire("flatten", "points", "ball", "center"));
        } else {
            wires.push(wire("op", "points", "ball", if flat { "center" } else { "centers" }));
        }
        BlueprintGraph { version: "1.0".into(), name: "graft order".into(), description: String::new(), nodes, wires }
    }

    fn preview(g: &BlueprintGraph, xs: &[f64], paths: Option<&[(&[i32], usize, usize)]>) -> ExactPreviewBatch {
        let pin = ExactOutputPin { node: "ball".into(), port: "geometry".into(), body: BodyId("row".into()) };
        let result = evaluate_exact_preview_batch(g, &[pin]).unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let group = &result.groups[0];
        assert_eq!(group.members.iter().collect::<BTreeSet<_>>().len(), xs.len());
        assert_eq!(result.bodies.iter().map(|b| b.placement.frame().origin.x).collect::<Vec<_>>(), xs);
        if let Some(expected) = paths {
            let branches = group.branches.as_ref().unwrap();
            assert_eq!(branches.iter().map(|e| (e.path.as_slice(), e.start, e.count)).collect::<Vec<_>>(), expected);
        }
        result
    }

    #[test]
    fn graft_order_ignores_empty_collision_slots_for_real_payload_order() {
        let early: &[(&[i32], &[f64])] = &[(&[4,0], &[]), (&[2], &[12.]), (&[4], &[-4.,7.]), (&[8], &[])];
        let late: &[(&[i32], &[f64])] = &[(&[2], &[12.]), (&[4], &[-4.,7.]), (&[4,0], &[]), (&[8], &[])];
        let disjoint: &[(&[i32], &[f64])] = &[(&[4,0,7], &[]), (&[2], &[12.]), (&[4], &[-4.,7.]), (&[8], &[])];
        let expected = [12., -4., 7.];
        let g = graph(early, "tree.graft_points", &[], true);
        let result = preview(&g, &expected, None);
        preview(&graph(late, "tree.graft_points", &[], true), &expected, None);
        preview(&graph(disjoint, "tree.graft_points", &[], true), &expected, None);

        preview(&graph(early, "tree.graft_points", &[], false), &expected,
            Some(&[(&[2,0],0,1), (&[4,0],1,1), (&[4,1],2,1), (&[8],3,0)]));
        preview(&graph(disjoint, "tree.graft_points", &[], false), &expected,
            Some(&[(&[4,0,7],0,0), (&[2,0],0,1), (&[4,0],1,1), (&[4,1],2,1), (&[8],3,0)]));
        let pins = result.groups[0].members.iter().enumerate().map(|(i, body)| ExactBakePin {
            node: "ball", port: "geometry", body, item: Some(i),
        }).collect::<Vec<_>>();
        let bodies = evaluate_exact_bake_pins(&g, &pins).unwrap();
        assert_eq!(bodies, result.bodies);
        let mut session = KernelSessionV2::new("graft-order").unwrap();
        assert_eq!(session.import_bodies_atomic_at(0, bodies).unwrap().revision, 1);
        assert_eq!(session.history_depths(), (1,0));
        let archive = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("graft-order-cold", &archive).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        for body in &result.bodies {
            assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
        }
    }

    #[test]
    fn graft_order_preserves_noncollision_simplify_and_explicit_prefix_merge() {
        let varied: &[(&[i32], &[f64])] = &[(&[9,2], &[-4.,7.]), (&[2,6], &[]), (&[0,1], &[-4.,8.])];
        let xs = [-4.,7.,-4.,8.];
        preview(&graph(varied, "tree.flatten_points", &[], true), &xs, None);
        preview(&graph(varied, "tree.graft_points", &[], false), &xs,
            Some(&[(&[9,2,0],0,1), (&[9,2,1],1,1), (&[2,6],2,0), (&[0,1,0],2,1), (&[0,1,1],3,1)]));
        let simplify: &[(&[i32], &[f64])] = &[(&[9,4,2], &[-4.]), (&[7,4,8], &[7.]), (&[1,4,6], &[])];
        preview(&graph(simplify, "tree.simplify_points", &[], false), &[-4.,7.],
            Some(&[(&[9,2],0,1), (&[7,8],1,1), (&[1,6],2,0)]));

        // ReplacePrefix explicitly keeps the first matched slot, unlike
        // Graft's positional handling of colliding empty placeholders.
        let replace: &[(&[i32], &[f64])] = &[(&[9,0], &[]), (&[2], &[12.]), (&[4,0], &[-4.,7.]), (&[5], &[])];
        let params = [
            ("from_prefix", PinValue::String("9".into())), ("to_prefix", PinValue::String("4".into())),
        ];
        preview(&graph(replace, "tree.replace_point_path_prefix", &params, false), &[-4.,7.,12.],
            Some(&[(&[4,0],0,2), (&[2],2,1), (&[5],3,0)]));
    }
}
