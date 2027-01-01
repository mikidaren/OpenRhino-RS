//! Oriented scalar domains for Blueprint. Unlike geometric trim ranges,
//! these retain endpoint order and allow a zero-length domain.

use super::{lists::range_steps_count, Evaluator};
use crate::{Interval, NodeInstance, PinValue};

pub(super) fn domain_node(kind: &str) -> bool {
    matches!(kind, "math.construct_domain" | "math.deconstruct_domain" | "list.domain_range")
}

impl Evaluator<'_> {
    fn domain_input(&mut self, node: &NodeInstance) -> Option<Interval> {
        let key = (node.id.clone(), "domain".into());
        let has_input = self.incoming.contains_key(&key)
            || node.params.contains_key("domain")
            || self.catalog.get(&node.kind).is_some_and(|spec| {
                spec.inputs.iter().any(|pin| pin.id == "domain" && pin.default_value.is_some())
            });
        let interval = has_input
            .then(|| self.resolve_input(node, "domain"))
            .and_then(|value| value.as_interval())
            .filter(|value| value.is_finite());
        if interval.is_none() {
            self.diagnose(Some(&node.id), "error", "Connect an interval with finite endpoints.".into());
        }
        interval
    }

    pub(super) fn compute_domain_node(&mut self, node: &NodeInstance) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            "math.construct_domain" => {
                let start = self.resolve_input(node, "start").as_f64();
                let end = self.resolve_input(node, "end").as_f64();
                match (start, end) {
                    (Some(start), Some(end)) if start.is_finite() && end.is_finite() => {
                        vec![("domain".into(), PinValue::Interval(Interval { start, end }))]
                    }
                    _ => {
                        self.diagnose(Some(&node.id), "error", "Domain start and end must be finite numbers.".into());
                        Vec::new()
                    }
                }
            }
            "math.deconstruct_domain" => {
                let Some(Interval { start, end }) = self.domain_input(node) else {
                    return Some(Vec::new());
                };
                vec![("start".into(), PinValue::Float(start)), ("end".into(), PinValue::Float(end))]
            }
            "list.domain_range" => {
                let Some(domain) = self.domain_input(node) else {
                    return Some(Vec::new());
                };
                let steps = self.resolve_input(node, "steps");
                let Some(count) = range_steps_count(steps) else {
                    self.diagnose(Some(&node.id), "error", "Range steps must be a positive integer.".into());
                    return Some(Vec::new());
                };
                let Some(values) = self.reserve_numeric_values(node, count) else {
                    return Some(Vec::new());
                };
                vec![("values".into(), PinValue::FloatList(subdivide_into(values, domain, count as usize - 1)))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}

fn subdivide_into(mut values: Vec<f64>, Interval { start, end }: Interval, steps: usize) -> Vec<f64> {
    values.push(start);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        // Avoid overflow in end - start for large, opposite-signed endpoints.
        let value = if start.is_sign_negative() == end.is_sign_negative() {
            start + (end - start) * t
        } else {
            start * (1.0 - t) + end * t
        };
        values.push(value);
    }
    values.push(end);
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subdivide(domain: Interval, steps: usize) -> Vec<f64> {
        subdivide_into(Vec::with_capacity(steps + 1), domain, steps)
    }

    #[test]
    fn domain_interval_preserves_orientation_and_exact_ends() {
        assert_eq!(subdivide(Interval { start: 10., end: 20. }, 4), [10., 12.5, 15., 17.5, 20.]);
        assert_eq!(subdivide(Interval { start: 3., end: 1. }, 4), [3., 2.5, 2., 1.5, 1.]);
        assert_eq!(subdivide(Interval { start: 2.25, end: 2.25 }, 3), [2.25; 4]);
        let zeros = subdivide(Interval { start: -0., end: 0. }, 4);
        assert_eq!(zeros[0].to_bits(), (-0_f64).to_bits());
        assert_eq!(zeros[4].to_bits(), 0_f64.to_bits());
        assert_eq!(subdivide(Interval { start: f64::MAX, end: -f64::MAX }, 2), [f64::MAX, 0., -f64::MAX]);
    }

    #[test]
    fn domain_interval_has_a_typed_oriented_wire_representation() {
        let descending = PinValue::Interval(Interval { start: 3., end: 1. });
        let raw = serde_json::json!({"kind":"Interval","value":{"start":3.,"end":1.}});
        assert_eq!(serde_json::to_value(&descending).unwrap(), raw);
        assert_eq!(serde_json::from_value::<PinValue>(raw).unwrap(), descending);
    }
}
