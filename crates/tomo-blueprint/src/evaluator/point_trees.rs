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
                let mut grafted = Vec::new();
                for b in tree {
                    if b.items.is_empty() {
                        grafted.push(b);
                        continue;
                    }
                    for (i, p) in b.items.into_iter().enumerate() {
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
                one(PinValue::Vec3Tree(merge_paths(grafted)))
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
