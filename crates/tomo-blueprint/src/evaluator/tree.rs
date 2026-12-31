//! Typed branch-local matching. The left input anchors branch order;
//! no intermediate goes through the legacy flat-list matcher.
use std::collections::{HashMap, HashSet};

use super::Evaluator;
use crate::{NodeInstance, PinValue, TreeBranch};
use tomo_geom::Vec3;

pub(super) fn valid_tree<T>(tree: &[TreeBranch<T>], valid_item: impl Fn(&T) -> bool) -> bool {
    let mut paths = HashSet::new();
    tree.iter().all(|b| paths.insert(b.path.as_slice()) && b.items.iter().all(&valid_item))
}

impl Evaluator<'_> {
    pub(super) fn compute_tree_node(&mut self, node: &NodeInstance) -> Option<Vec<(String, PinValue)>> {
        let result = match node.kind.as_str() {
            "tree.make_vec3" => {
                let x = self.resolve_input(node, "xs");
                let y = self.resolve_input(node, "ys");
                let z = self.resolve_input(node, "z").as_f64().filter(|v| v.is_finite());
                match (x, y, z) {
                    (PinValue::FloatTree(xs), PinValue::FloatTree(ys), Some(z))
                        if valid_tree(&xs, |v| v.is_finite()) && valid_tree(&ys, |v| v.is_finite()) =>
                    {
                        let ys: HashMap<_, _> = ys.iter().map(|b| (b.path.as_slice(), b.items.as_slice())).collect();
                        let branches = xs.into_iter().map(|TreeBranch { path, items: x }| {
                            let items = match (x.last(), ys.get(path.as_slice())) {
                                (Some(&last_x), Some(&y)) if !y.is_empty() =>
                                    (0..x.len().max(y.len())).map(|i| Vec3::new(
                                        x.get(i).copied().unwrap_or(last_x),
                                        y[i.min(y.len() - 1)], z,
                                    )).collect(),
                                _ => vec![],
                            };
                            TreeBranch { path, items }
                        }).collect();
                        Ok(PinValue::Vec3Tree(branches))
                    }
                    _ => Err("Expected finite Number Trees with unique paths and a scalar Z."),
                }
            }
            "tree.cull_points" => {
                let points = self.resolve_input(node, "points");
                let pattern = self.resolve_input(node, "pattern");
                let invert = self.resolve_input(node, "invert").as_bool();
                match (points, pattern, invert) {
                    (PinValue::Vec3Tree(points), PinValue::BoolTree(pattern), Some(invert))
                        if valid_tree(&points, |p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
                            && valid_tree(&pattern, |_| true) =>
                    {
                        let masks: HashMap<_, _> = pattern.iter().map(|b| (b.path.as_slice(), b.items.as_slice())).collect();
                        let branches = points.into_iter().map(|TreeBranch { path, items }| {
                            let mask = masks.get(path.as_slice()).copied().unwrap_or_default();
                            let items = items.into_iter().zip(mask.iter().copied().cycle())
                                .filter_map(|(p, keep)| (keep ^ invert).then_some(p)).collect();
                            TreeBranch { path, items }
                        }).collect();
                        Ok(PinValue::Vec3Tree(branches))
                    }
                    _ => Err("Expected a Point Tree and Boolean Tree with unique paths."),
                }
            }
            "tree.sphere" => Err("Tree Spheres require the exact B-Rep evaluator."),
            _ => return None,
        };
        Some(match result {
            Ok(value) => vec![("points".into(), value)],
            Err(message) => {
                self.diagnose(Some(&node.id), "error", message.into());
                vec![]
            }
        })
    }
}
