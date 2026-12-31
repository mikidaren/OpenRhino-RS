//! Typed graph adapters for the single native particle solver.
use super::{lists::MAX_LIST_COUNT, Evaluator};
use crate::{
    graph::NodeInstance,
    physics::{solve, PhysicsGoal as Goal, SolveSettings, SolveStatus},
    types::PinValue,
};
use tomo_geom::Vec3;

const MAX_ITEMS: usize = MAX_LIST_COUNT as usize;

/// The redraw path can evaluate a live solver every time an input changes.
/// Large systems get a finite partial preview instead of an unbounded
/// synchronous loop; status and actual iteration count expose the limit.
const MAX_SWEEP_WORK: usize = 16_000_000;

type Outputs = Vec<(String, PinValue)>;

pub(super) fn physics_node(kind: &str) -> bool {
    matches!(
        kind,
        "physics.anchor"
            | "physics.spring"
            | "physics.clamp_length"
            | "physics.equalize_lengths"
            | "physics.load"
            | "physics.angle"
            | "physics.planarize"
            | "physics.on_plane"
            | "physics.direction_angle"
            | "physics.hinge"
            | "physics.sphere_collision"
            | "physics.area_tension"
            | "physics.pressure"
            | "physics.merge_goals"
            | "physics.solve"
    )
}

fn goal_output(goals: Vec<Goal>) -> Outputs {
    vec![("goals".into(), PinValue::PhysicsGoals(goals))]
}

fn parse_indices(values: Vec<f64>, pin: &str) -> Result<Vec<usize>, String> {
    if values.len() > MAX_ITEMS {
        return Err(format!("too many particle indices on {pin}"));
    }
    values
        .into_iter()
        .enumerate()
        .map(|(i, v)| {
            if !v.is_finite() || v < 0. || v > u32::MAX as f64 || v.fract() != 0. {
                Err(format!(
                    "{pin} item {i} must be a nonnegative integer particle index"
                ))
            } else {
                Ok(v as usize)
            }
        })
        .collect()
}

fn match_count(pin: &str, count: usize, other: usize) -> Result<(), String> {
    if count == other {
        Ok(())
    } else {
        Err(format!(
            "{pin} needs {count} items to match the particle list, got {other}"
        ))
    }
}

fn rest_values(
    values: Vec<f64>,
    count: usize,
    pin: &str,
    min: f64,
    max: f64,
) -> Result<Vec<Option<f64>>, String> {
    if values.is_empty() {
        return Ok(vec![None; count]);
    }
    if values
        .iter()
        .any(|v| !v.is_finite() || *v < min || *v > max)
    {
        return Err(format!("{pin} contains an invalid target"));
    }
    if values.len() == 1 {
        return Ok(vec![Some(values[0]); count]);
    }
    match_count(pin, count, values.len())?;
    Ok(values.into_iter().map(Some).collect())
}

impl Evaluator<'_> {
    fn physics_input(&mut self, node: &NodeInstance, pin: &str) -> Result<PinValue, String> {
        let source = self
            .incoming
            .get(&(node.id.clone(), pin.into()))
            .map(|w| w.from_node.clone());
        let value = self.resolve_input(node, pin);
        if let Some(id) = source {
            if self
                .diagnostics
                .iter()
                .any(|d| d.node_id.as_deref() == Some(&id) && d.severity == "error")
            {
                return Err(format!("{pin} has an invalid upstream input from {id}"));
            }
        }
        Ok(value)
    }

    fn physics_numbers(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec<f64>, String> {
        let value = self.physics_input(node, pin)?;
        match value {
            PinValue::FloatList(values) => Ok(values),
            PinValue::Int(v) if v as f64 as i128 == i128::from(v) => Ok(vec![v as f64]),
            PinValue::Float(v) => Ok(vec![v]),
            _ => Err(format!("{pin} expects a number or number list")),
        }
    }

    fn physics_indices(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec<usize>, String> {
        parse_indices(self.physics_numbers(node, pin)?, pin)
    }

    fn physics_points(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec<Vec3>, String> {
        match self.physics_input(node, pin)? {
            PinValue::Vec3List(values) if values.len() <= MAX_ITEMS => Ok(values),
            _ => Err(format!("{pin} expects a point list")),
        }
    }

    fn physics_goals(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec<Goal>, String> {
        match self.physics_input(node, pin)? {
            PinValue::PhysicsGoals(goals) if goals.len() <= MAX_ITEMS => Ok(goals),
            _ => Err(format!("{pin} expects a physics goal list")),
        }
    }

    fn physics_f64(&mut self, node: &NodeInstance, pin: &str) -> Result<f64, String> {
        self.physics_input(node, pin)?
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{pin} needs a finite number"))
    }

    fn physics_stiffness(&mut self, node: &NodeInstance) -> Result<f64, String> {
        let k = self.physics_f64(node, "stiffness")?;
        (k >= 0.)
            .then_some(k)
            .ok_or_else(|| "stiffness must be nonnegative".into())
    }

    fn evaluate_physics(&mut self, node: &NodeInstance) -> Result<Outputs, String> {
        let goals = match node.kind.as_str() {
            "physics.anchor" => {
                let indices = self.physics_indices(node, "indices")?;
                let targets = self.physics_points(node, "targets")?;
                if !targets.is_empty() {
                    match_count("targets", indices.len(), targets.len())?;
                }
                indices
                    .into_iter()
                    .enumerate()
                    .map(|(i, particle)| Goal::Anchor {
                        particle,
                        target: targets.get(i).copied(),
                    })
                    .collect()
            }
            "physics.spring" => {
                let a = self.physics_indices(node, "a")?;
                let b = self.physics_indices(node, "b")?;
                match_count("b", a.len(), b.len())?;
                let rest = rest_values(
                    self.physics_numbers(node, "rest_lengths")?,
                    a.len(),
                    "rest_lengths",
                    0.,
                    f64::MAX,
                )?;
                let stiffness = self.physics_stiffness(node)?;
                a.into_iter()
                    .zip(b)
                    .zip(rest)
                    .map(|((a, b), rest_length)| Goal::Spring {
                        particles: [a, b],
                        rest_length,
                        stiffness,
                    })
                    .collect()
            }
            "physics.clamp_length" | "physics.equalize_lengths" => {
                let a = self.physics_indices(node, "a")?;
                let b = self.physics_indices(node, "b")?;
                match_count("b", a.len(), b.len())?;
                let stiffness = self.physics_stiffness(node)?;
                if node.kind == "physics.clamp_length" {
                    let min = rest_values(
                        self.physics_numbers(node, "min_lengths")?,
                        a.len(),
                        "min_lengths",
                        0.,
                        f64::MAX,
                    )?;
                    let max = rest_values(
                        self.physics_numbers(node, "max_lengths")?,
                        a.len(),
                        "max_lengths",
                        0.,
                        f64::MAX,
                    )?;
                    a.into_iter()
                        .zip(b)
                        .zip(min)
                        .zip(max)
                        .map(|(((a, b), min_length), max_length)| Goal::ClampLength {
                            particles: [a, b],
                            min_length,
                            max_length,
                            stiffness,
                        })
                        .collect()
                } else {
                    vec![Goal::EqualizeLengths {
                        edges: a.into_iter().zip(b).map(|(a, b)| [a, b]).collect(),
                        stiffness,
                    }]
                }
            }
            "physics.load" => {
                let indices = self.physics_indices(node, "indices")?;
                let force = self
                    .physics_input(node, "force")?
                    .as_vec3()
                    .ok_or_else(|| "force expects a vector".to_string())?;
                indices
                    .into_iter()
                    .map(|particle| Goal::Load { particle, force })
                    .collect()
            }
            "physics.angle" => {
                let a = self.physics_indices(node, "a")?;
                let b = self.physics_indices(node, "pivot")?;
                let c = self.physics_indices(node, "b")?;
                match_count("pivot", a.len(), b.len())?;
                match_count("b", a.len(), c.len())?;
                let rest = rest_values(
                    self.physics_numbers(node, "rest_angles")?,
                    a.len(),
                    "rest_angles",
                    0.,
                    std::f64::consts::PI,
                )?;
                let stiffness = self.physics_stiffness(node)?;
                a.into_iter()
                    .zip(b)
                    .zip(c)
                    .zip(rest)
                    .map(|(((a, b), c), rest_radians)| Goal::Angle {
                        particles: [a, b, c],
                        rest_radians,
                        stiffness,
                    })
                    .collect()
            }
            "physics.planarize" => {
                let indices = self.physics_indices(node, "indices")?;
                let PinValue::FloatTree(groups) = self.physics_input(node, "groups")? else {
                    return Err("groups expects a number tree with a panel per branch".into());
                };
                let stiffness = self.physics_stiffness(node)?;
                let mut goals = vec![];
                for particles in std::iter::once(Ok(indices)).chain(
                    groups
                        .into_iter()
                        .map(|group| parse_indices(group.items, "groups")),
                ) {
                    let particles = particles?;
                    if particles.is_empty() {
                        continue;
                    }
                    if particles.len() < 3 {
                        return Err(
                            "a planarize group needs at least three particle indices".into()
                        );
                    }
                    goals.push(Goal::Planarize {
                        particles,
                        stiffness,
                    });
                }
                goals
            }
            "physics.on_plane" => {
                let particles = self.physics_indices(node, "indices")?;
                let plane = self
                    .physics_input(node, "plane")?
                    .as_plane()
                    .copied()
                    .ok_or_else(|| "plane expects a plane".to_string())?;
                let stiffness = self.physics_stiffness(node)?;
                vec![Goal::OnPlane {
                    particles,
                    origin: plane.origin,
                    normal: plane.normal,
                    stiffness,
                }]
            }
            "physics.hinge" | "physics.direction_angle" => {
                let a = self.physics_indices(node, "a")?;
                let b = self.physics_indices(node, "b")?;
                let c = self.physics_indices(node, "c")?;
                let d = self.physics_indices(node, "d")?;
                for (pin, n) in [("b", b.len()), ("c", c.len()), ("d", d.len())] {
                    match_count(pin, a.len(), n)?;
                }
                let hinge = node.kind == "physics.hinge";
                let pi = std::f64::consts::PI;
                let rest_angles = rest_values(
                    self.physics_numbers(node, "rest_angles")?,
                    a.len(),
                    "rest_angles",
                    if hinge { -pi } else { 0. },
                    pi,
                )?;
                let stiffness = self.physics_stiffness(node)?;
                a.into_iter()
                    .zip(b)
                    .zip(c)
                    .zip(d)
                    .zip(rest_angles)
                    .map(|((((a, b), c), d), rest_radians)| {
                        let particles = [a, b, c, d];
                        if hinge {
                            Goal::Hinge {
                                particles,
                                rest_radians,
                                stiffness,
                            }
                        } else {
                            Goal::DirectionAngle {
                                particles,
                                rest_radians,
                                stiffness,
                            }
                        }
                    })
                    .collect()
            }
            "physics.sphere_collision" => {
                let particles = self.physics_indices(node, "indices")?;
                let radii = self.physics_numbers(node, "radii")?;
                if radii.len() != 1 {
                    match_count("radii", particles.len(), radii.len())?;
                }
                let stiffness = self.physics_stiffness(node)?;
                vec![Goal::SphereCollision {
                    particles,
                    radii,
                    stiffness,
                }]
            }
            "physics.area_tension" | "physics.pressure" => {
                let PinValue::FloatTree(faces) = self.physics_input(node, "faces")? else {
                    return Err("faces expects a number tree with one face per branch".into());
                };
                let pressure = node.kind == "physics.pressure";
                let mut triangles = Vec::new();
                for face in faces {
                    let indices = parse_indices(face.items, "faces")?;
                    match indices.as_slice() {
                        &[a, b, c] if a != b && b != c && c != a => triangles.push([a, b, c]),
                        &[a, b, c, d]
                            if !pressure
                                && a != b
                                && a != c
                                && a != d
                                && b != c
                                && b != d
                                && c != d =>
                        {
                            triangles.extend([[a, b, c], [a, c, d]]);
                        }
                        _ => {
                            return Err(format!(
                                "face {:?} needs {} distinct particle indices",
                                face.path,
                                if pressure { "three" } else { "three or four" }
                            ))
                        }
                    }
                    if triangles.len() > MAX_ITEMS {
                        return Err("mesh face list exceeds its item budget".into());
                    }
                }
                if pressure {
                    let pressure = self.physics_f64(node, "pressure")?;
                    if triangles.is_empty() {
                        Vec::new()
                    } else {
                        vec![Goal::Pressure {
                            triangles,
                            pressure,
                        }]
                    }
                } else {
                    let tension = self.physics_f64(node, "tension")?;
                    if tension < 0. {
                        return Err("tension must be nonnegative".into());
                    }
                    vec![Goal::AreaTension { triangles, tension }]
                }
            }
            "physics.merge_goals" => {
                let mut goals = vec![];
                for pin in ["a", "b", "c", "d"] {
                    goals.extend(self.physics_goals(node, pin)?);
                    if goals.len() > MAX_ITEMS {
                        return Err("combined physics goal list exceeds its item budget".into());
                    }
                }
                goals
            }
            "physics.solve" => {
                let points = self.physics_points(node, "points")?;
                let goals = self.physics_goals(node, "goals")?;
                let PinValue::Int(n) = self.physics_input(node, "max_iterations")? else {
                    return Err("max_iterations needs an integer".into());
                };
                if n < 0 {
                    return Err("max_iterations must be nonnegative".into());
                }
                let mut sweep_work = points.len().saturating_add(goals.len());
                for goal in &goals {
                    let extra = match goal {
                        Goal::EqualizeLengths { edges, .. } => edges.len().saturating_mul(2),
                        Goal::AreaTension { triangles, .. } | Goal::Pressure { triangles, .. } => {
                            triangles.len().saturating_mul(3)
                        }
                        Goal::Planarize { particles, .. } | Goal::OnPlane { particles, .. } => {
                            particles.len()
                        }
                        Goal::SphereCollision { particles, .. } => {
                            particles.len().saturating_mul(27)
                        }
                        _ => 0,
                    };
                    sweep_work = sweep_work.saturating_add(extra);
                }
                let max_iterations =
                    (n as u64).min((MAX_SWEEP_WORK / sweep_work.max(1)).max(1) as u64) as usize;
                let result = solve(
                    &points,
                    &goals,
                    SolveSettings {
                        max_iterations,
                        force_tolerance: self.physics_f64(node, "force_tolerance")?,
                    },
                )
                .map_err(|err| err.to_string())?;
                let status = match result.status {
                    SolveStatus::Equilibrium => "equilibrium",
                    SolveStatus::IterationLimit => "iteration_limit",
                    SolveStatus::Stalled => "stalled",
                };
                return Ok(vec![
                    ("points".into(), PinValue::Vec3List(result.positions)),
                    ("status".into(), PinValue::String(status.into())),
                    ("iterations".into(), PinValue::Int(result.iterations as i64)),
                    (
                        "max_free_force".into(),
                        PinValue::Float(result.max_free_force),
                    ),
                    (
                        "max_distance_error".into(),
                        PinValue::Float(result.max_distance_error),
                    ),
                    (
                        "max_angle_error".into(),
                        PinValue::Float(result.max_angle_error),
                    ),
                    (
                        "max_penetration".into(),
                        PinValue::Float(result.max_penetration),
                    ),
                ]);
            }
            _ => return Err("unknown physics node".into()),
        };
        Ok(goal_output(goals))
    }

    pub(super) fn compute_physics_node(&mut self, node: &NodeInstance) -> Option<Outputs> {
        if !physics_node(&node.kind) {
            return None;
        }
        Some(match self.evaluate_physics(node) {
            Ok(outputs) => outputs,
            Err(message) => {
                self.diagnose(Some(&node.id), "error", message);
                if node.kind == "physics.solve" {
                    vec![
                        ("points".into(), PinValue::Vec3List(Vec::new())),
                        ("status".into(), PinValue::String("invalid".into())),
                    ]
                } else {
                    goal_output(Vec::new())
                }
            }
        })
    }
}
