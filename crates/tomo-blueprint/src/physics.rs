//! Deterministic static form finding for Blueprint particle networks.
//!
//! Hard anchors are eliminated from the free degrees of freedom. Spring,
//! angle and fitted-plane goals contribute elastic energies; a load is a
//! constant force. The solver minimizes their sum, not each residual in
//! isolation. Dimensions follow the CAD model; force and stiffness are
//! relative design parameters, not a structural analysis certificate.

use serde::{Deserialize, Serialize};
use tomo_geom::Vec3;

#[path = "physics/mesh_topology.rs"]
pub mod mesh_topology;

#[path = "physics/contact_goals.rs"]
mod contact_goals;
use contact_goals::{hinge, ContactSet};

#[path = "physics/surface_goals.rs"]
mod surface_goals;
use surface_goals::{apply_area, valid_triangles, PressureShell};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhysicsGoal {
    /// Discrete membrane energy: tension times triangle area.
    AreaTension {
        triangles: Vec<[usize; 3]>,
        tension: f64,
    },
    /// Signed pressure on closed, consistently wound triangulated shells.
    Pressure {
        triangles: Vec<[usize; 3]>,
        pressure: f64,
    },
    ClampLength {
        particles: [usize; 2],
        min_length: Option<f64>,
        max_length: Option<f64>,
        stiffness: f64,
    },
    EqualizeLengths {
        edges: Vec<[usize; 2]>,
        stiffness: f64,
    },
    OnPlane {
        particles: Vec<usize>,
        origin: Vec3,
        normal: Vec3,
        stiffness: f64,
    },
    DirectionAngle {
        particles: [usize; 4],
        rest_radians: Option<f64>,
        stiffness: f64,
    },
    Hinge {
        particles: [usize; 4],
        rest_radians: Option<f64>,
        stiffness: f64,
    },
    SphereCollision {
        particles: Vec<usize>,
        radii: Vec<f64>,
        stiffness: f64,
    },
    Anchor {
        particle: usize,
        target: Option<Vec3>,
    },
    Spring {
        particles: [usize; 2],
        rest_length: Option<f64>,
        stiffness: f64,
    },
    Load {
        particle: usize,
        force: Vec3,
    },
    Angle {
        particles: [usize; 3],
        rest_radians: Option<f64>,
        stiffness: f64,
    },
    Planarize {
        particles: Vec<usize>,
        stiffness: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolveSettings {
    pub max_iterations: usize,
    pub force_tolerance: f64,
}

impl Default for SolveSettings {
    fn default() -> Self {
        Self {
            max_iterations: 300,
            force_tolerance: 1e-6,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolveStatus {
    Equilibrium,
    IterationLimit,
    Stalled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solution {
    pub positions: Vec<Vec3>,
    pub status: SolveStatus,
    pub iterations: usize,
    pub max_free_force: f64,
    pub max_distance_error: f64,
    pub max_angle_error: f64,
    #[serde(default)]
    pub max_penetration: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SolveError {
    #[error("initial particle {0} is not finite")]
    NonFinitePoint(usize),
    #[error("invalid solver tolerance")]
    InvalidTolerance,
    #[error("invalid physics goal at index {0}")]
    InvalidGoal(usize),
    #[error("pressure goal {0} needs a nonzero closed mesh shell with consistent winding and valid particle indices")]
    InvalidPressureShell(usize),
    #[error("particle {0} has conflicting anchor targets")]
    ConflictingAnchors(usize),
    #[error("physics solve exceeded the numeric range")]
    NumericRange,
}

enum Prepared<'a> {
    AreaTension(&'a [[usize; 3]], f64),
    Pressure(PressureShell<'a>),
    Spring([usize; 2], f64, f64, Vec3),
    Load(usize, Vec3),
    Angle([usize; 3], f64, f64),
    Planarize(&'a [usize], f64),
    OnPlane(&'a [usize], Vec3, Vec3, f64),
    DirectionAngle([usize; 4], f64, f64),
    Hinge([usize; 4], f64, f64),
    Contact(ContactSet<'a>),
    ClampLength([usize; 2], f64, f64, f64),
    EqualizeLengths(&'a [[usize; 2]], f64),
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn norm(v: Vec3) -> f64 {
    v.x.hypot(v.y).hypot(v.z)
}

fn unit(v: Vec3, length: f64) -> Vec3 {
    Vec3::new(v.x / length, v.y / length, v.z / length)
}

fn angle_frame(u: Vec3, v: Vec3) -> Option<(f64, Vec3, Vec3, f64, f64, Vec3)> {
    let (lu, lv) = (norm(u), norm(v));
    if !(lu > 0. && lv > 0. && lu.is_finite() && lv.is_finite()) {
        return None;
    }
    let (u, v) = (unit(u, lu), unit(v, lv));
    let cross = u.cross(v);
    let sine = norm(cross);
    let normal = if sine > 0. {
        unit(cross, sine)
    } else {
        // A perfectly straight input has no preferred bend plane. Choose a
        // deterministic perpendicular to give a nonzero angle goal a nudge.
        let helper = if u.x.abs() <= u.y.abs().min(u.z.abs()) {
            Vec3::unit_x()
        } else if u.y.abs() <= u.z.abs() {
            Vec3::unit_y()
        } else {
            Vec3::unit_z()
        };
        u.cross(helper).normalize()
    };
    Some((sine.atan2(u.dot(v)), u, v, lu, lv, normal))
}

fn distinct(indices: &[usize]) -> bool {
    let mut ordered = indices.to_vec();
    ordered.sort_unstable();
    !ordered.windows(2).any(|pair| pair[0] == pair[1])
}

fn prepare<'a>(
    points: &[Vec3],
    goals: &'a [PhysicsGoal],
) -> Result<(Vec<Option<Vec3>>, Vec<Prepared<'a>>, f64), SolveError> {
    let mut anchors = vec![None; points.len()];
    let mut prepared = Vec::with_capacity(goals.len());
    let mut max_stiffness: f64 = 1.;
    let exists = |i: usize| i < points.len();
    let strength = |k: f64| k.is_finite() && k >= 0.;
    for (index, goal) in goals.iter().enumerate() {
        let invalid = SolveError::InvalidGoal(index);
        let item = match *goal {
            PhysicsGoal::AreaTension {
                ref triangles,
                tension,
            } if strength(tension) && valid_triangles(points, triangles) => {
                max_stiffness = max_stiffness.max(tension);
                Prepared::AreaTension(triangles, tension)
            }
            PhysicsGoal::Pressure {
                ref triangles,
                pressure,
            } if pressure.is_finite() => {
                let shell = PressureShell::new(points, triangles, pressure)
                    .ok_or(SolveError::InvalidPressureShell(index))?;
                max_stiffness = max_stiffness.max(pressure.abs());
                Prepared::Pressure(shell)
            }
            PhysicsGoal::Anchor { particle, target } if exists(particle) => {
                let target = target.unwrap_or(points[particle]);
                if !finite(target) {
                    return Err(invalid);
                }
                if anchors[particle].is_some_and(|old| old != target) {
                    return Err(SolveError::ConflictingAnchors(particle));
                }
                anchors[particle] = Some(target);
                continue;
            }
            PhysicsGoal::Spring {
                particles: [a, b],
                rest_length,
                stiffness,
            } if exists(a) && exists(b) && a != b && strength(stiffness) => {
                let delta = points[b] - points[a];
                let length = norm(delta);
                let rest = rest_length.unwrap_or(length);
                if !rest.is_finite() || rest < 0. || !length.is_finite() {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                let direction = if length > 0. {
                    unit(delta, length)
                } else if a < b {
                    Vec3::unit_x()
                } else {
                    -Vec3::unit_x()
                };
                Prepared::Spring([a, b], rest, stiffness, direction)
            }
            PhysicsGoal::Load { particle, force } if exists(particle) && finite(force) => {
                Prepared::Load(particle, force)
            }
            PhysicsGoal::Angle {
                particles: [a, b, c],
                rest_radians,
                stiffness,
            } if [a, b, c].into_iter().all(exists)
                && a != b
                && a != c
                && b != c
                && strength(stiffness) =>
            {
                let angle = angle_frame(points[a] - points[b], points[c] - points[b])
                    .ok_or(invalid)?
                    .0;
                let rest = rest_radians.unwrap_or(angle);
                if !(0.0..=std::f64::consts::PI).contains(&rest) {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::Angle([a, b, c], rest, stiffness)
            }
            PhysicsGoal::Planarize {
                ref particles,
                stiffness,
            } if particles.len() >= 3
                && particles.iter().copied().all(exists)
                && strength(stiffness) =>
            {
                if !distinct(particles) {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::Planarize(particles, stiffness)
            }
            PhysicsGoal::OnPlane {
                ref particles,
                origin,
                normal,
                stiffness,
            } if particles.iter().copied().all(exists) && finite(origin) && strength(stiffness) => {
                let length = norm(normal);
                if !length.is_finite() || length == 0. || !distinct(particles) {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::OnPlane(particles, origin, unit(normal, length), stiffness)
            }
            PhysicsGoal::DirectionAngle {
                particles: [a, b, c, d],
                rest_radians,
                stiffness,
            } if [a, b, c, d].into_iter().all(exists)
                && a != b
                && c != d
                && strength(stiffness) =>
            {
                let angle = angle_frame(points[b] - points[a], points[d] - points[c])
                    .ok_or(invalid)?
                    .0;
                let rest = rest_radians.unwrap_or(angle);
                if !(0.0..=std::f64::consts::PI).contains(&rest) {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::DirectionAngle([a, b, c, d], rest, stiffness)
            }
            PhysicsGoal::Hinge {
                particles,
                rest_radians,
                stiffness,
            } if particles.into_iter().all(exists)
                && distinct(&particles)
                && strength(stiffness) =>
            {
                let angle = hinge(points, particles).ok_or(invalid)?.0;
                let rest = rest_radians.unwrap_or(angle);
                if !(-std::f64::consts::PI..=std::f64::consts::PI).contains(&rest) {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::Hinge(particles, rest, stiffness)
            }
            PhysicsGoal::SphereCollision {
                ref particles,
                ref radii,
                stiffness,
            } if particles.iter().copied().all(exists)
                && distinct(particles)
                && strength(stiffness) =>
            {
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::Contact(ContactSet::new(particles, radii, stiffness).ok_or(invalid)?)
            }
            PhysicsGoal::ClampLength {
                particles: [a, b],
                min_length,
                max_length,
                stiffness,
            } if exists(a) && exists(b) && a != b && strength(stiffness) => {
                if min_length
                    .into_iter()
                    .chain(max_length)
                    .any(|x| !x.is_finite() || x < 0.)
                {
                    return Err(invalid);
                }
                let min = min_length.unwrap_or(0.);
                let max = max_length.unwrap_or(f64::INFINITY);
                if min > max {
                    return Err(invalid);
                }
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::ClampLength([a, b], min, max, stiffness)
            }
            PhysicsGoal::EqualizeLengths {
                ref edges,
                stiffness,
            } if edges.iter().all(|&[a, b]| exists(a) && exists(b) && a != b)
                && strength(stiffness) =>
            {
                max_stiffness = max_stiffness.max(stiffness);
                Prepared::EqualizeLengths(edges, stiffness)
            }
            _ => return Err(invalid),
        };
        prepared.push(item);
    }
    Ok((anchors, prepared, max_stiffness))
}

/// The least-squares plane through a group: its normal is the smallest
/// eigenvector of its centred covariance. Three-by-three Jacobi sweeps avoid
/// an external linear-algebra dependency and work on tilted or vertical faces.
fn plane_fit(points: &[Vec3], ids: &[usize]) -> Option<(Vec3, Vec3)> {
    let base = points[ids[0]];
    let center = base
        + ids
            .iter()
            .fold(Vec3::zero(), |sum, &i| sum + (points[i] - base))
            * (1. / ids.len() as f64);
    let mut covariance = [[0.; 3]; 3];
    for &i in ids {
        let p = points[i] - center;
        let c = [p.x, p.y, p.z];
        for (j, &x) in c.iter().enumerate() {
            for k in j..3 {
                covariance[j][k] += x * c[k];
            }
        }
    }
    for (p, q) in [(0, 1), (0, 2), (1, 2)] {
        covariance[q][p] = covariance[p][q];
    }
    if !finite(center) || covariance.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut vectors = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let scale = covariance[0][0].max(covariance[1][1]).max(covariance[2][2]);
    // The fixed sweep count is tiny and removes any convergence-dependent
    // topology or ordering differences between platform targets.
    for _ in 0..8 {
        let mut changed = false;
        for (p, q, r) in [(0, 1, 2), (0, 2, 1), (1, 2, 0)] {
            let off = covariance[p][q];
            if off.abs() <= scale * f64::EPSILON {
                continue;
            }
            changed = true;
            let a = covariance[p][p];
            let b = covariance[q][q];
            let (s, c) = (0.5 * (off / scale).atan2((b / scale - a / scale) * 0.5)).sin_cos();
            let (ap, aq) = (covariance[r][p], covariance[r][q]);
            covariance[p][r] = ap * c - aq * s;
            covariance[q][r] = ap * s + aq * c;
            covariance[r][p] = covariance[p][r];
            covariance[r][q] = covariance[q][r];
            covariance[p][p] = a * c * c - 2. * s * c * off + b * s * s;
            covariance[q][q] = a * s * s + 2. * s * c * off + b * c * c;
            covariance[p][q] = 0.;
            covariance[q][p] = 0.;
            let (p_axis, q_axis) = (vectors[p], vectors[q]);
            vectors[p] = p_axis * c - q_axis * s;
            vectors[q] = p_axis * s + q_axis * c;
        }
        if !changed {
            break;
        }
    }
    let mut least = 0;
    for i in 1..3 {
        if covariance[i][i] < covariance[least][least] {
            least = i;
        }
    }
    Some((center, vectors[least]))
}

struct State {
    gradient: Vec<Vec3>,
    energy: f64,
    max_force: f64,
    max_distance: f64,
    max_angle: f64,
    max_penetration: f64,
}

impl State {
    fn new(count: usize) -> Self {
        Self {
            gradient: vec![Vec3::zero(); count],
            energy: 0.,
            max_force: 0.,
            max_distance: 0.,
            max_angle: 0.,
            max_penetration: 0.,
        }
    }

    fn add(&mut self, i: usize, g: Vec3) {
        self.gradient[i] = self.gradient[i] + g;
    }

    fn plane_error(
        &mut self,
        points: &[Vec3],
        ids: &[usize],
        origin: Vec3,
        normal: Vec3,
        stiffness: f64,
    ) {
        for &i in ids {
            let error = (points[i] - origin).dot(normal);
            self.max_distance = self.max_distance.max(error.abs());
            self.energy += 0.5 * stiffness * error * error;
            self.add(i, normal * (stiffness * error));
        }
    }

    fn length_error(
        &mut self,
        [a, b]: [usize; 2],
        length: f64,
        delta: Vec3,
        error: f64,
        stiffness: f64,
    ) {
        self.max_distance = self.max_distance.max(error.abs());
        self.energy += 0.5 * stiffness * error * error;
        let n = if length > 0. {
            unit(delta, length)
        } else if a < b {
            Vec3::unit_x()
        } else {
            -Vec3::unit_x()
        };
        let g = n * (stiffness * error);
        self.add(a, -g);
        self.add(b, g);
    }

    fn evaluate(
        &mut self,
        points: &[Vec3],
        initial: &[Vec3],
        anchors: &[Option<Vec3>],
        goals: &[Prepared<'_>],
    ) -> Option<()> {
        self.gradient.fill(Vec3::zero());
        self.energy = 0.;
        self.max_force = 0.;
        self.max_distance = 0.;
        self.max_angle = 0.;
        self.max_penetration = 0.;
        for goal in goals {
            match *goal {
                Prepared::AreaTension(triangles, tension) => {
                    apply_area(points, triangles, tension, self)?;
                }
                Prepared::Pressure(ref shell) => shell.apply(points, self)?,
                Prepared::Spring([a, b], rest, stiffness, fallback) => {
                    let delta = points[b] - points[a];
                    let length = norm(delta);
                    let error = length - rest;
                    self.max_distance = self.max_distance.max(error.abs());
                    self.energy += 0.5 * stiffness * error * error;
                    let n = if length > 0. {
                        unit(delta, length)
                    } else {
                        fallback
                    };
                    let g = n * (stiffness * error);
                    self.add(a, -g);
                    self.add(b, g);
                }
                Prepared::Load(i, force) => {
                    self.energy -= force.dot(points[i] - initial[i]);
                    self.add(i, -force);
                }
                Prepared::Angle([a, b, c], rest, stiffness) => {
                    let (value, u, v, lu, lv, n) =
                        angle_frame(points[a] - points[b], points[c] - points[b])?;
                    let error = value - rest;
                    self.max_angle = self.max_angle.max(error.abs());
                    self.energy += 0.5 * stiffness * error * error;
                    let gain = stiffness * error;
                    let ga = u.cross(n) * (gain / lu);
                    let gc = n.cross(v) * (gain / lv);
                    self.add(a, ga);
                    self.add(b, -(ga + gc));
                    self.add(c, gc);
                }
                Prepared::OnPlane(ids, origin, normal, stiffness) => {
                    self.plane_error(points, ids, origin, normal, stiffness);
                }
                Prepared::DirectionAngle([a, b, c, d], rest, stiffness) => {
                    let (value, u, v, lu, lv, n) =
                        angle_frame(points[b] - points[a], points[d] - points[c])?;
                    let error = value - rest;
                    self.max_angle = self.max_angle.max(error.abs());
                    self.energy += 0.5 * stiffness * error * error;
                    let gain = stiffness * error;
                    let du = u.cross(n) * (gain / lu);
                    let dv = n.cross(v) * (gain / lv);
                    self.add(a, -du);
                    self.add(b, du);
                    self.add(c, -dv);
                    self.add(d, dv);
                }
                Prepared::Hinge(particles, rest, stiffness) => {
                    let (value, derivatives) = hinge(points, particles)?;
                    let difference = value - rest;
                    let error = difference.sin().atan2(difference.cos());
                    self.max_angle = self.max_angle.max(error.abs());
                    self.energy += 0.5 * stiffness * error * error;
                    for (i, g) in particles.into_iter().zip(derivatives) {
                        self.add(i, g * (stiffness * error));
                    }
                }
                Prepared::Contact(set) => set.apply(points, self),
                Prepared::ClampLength([a, b], min, max, stiffness) => {
                    let delta = points[b] - points[a];
                    let length = norm(delta);
                    if !length.is_finite() {
                        return None;
                    }
                    let error = length - length.clamp(min, max);
                    if error != 0. {
                        self.length_error([a, b], length, delta, error, stiffness);
                    }
                }
                Prepared::EqualizeLengths(edges, stiffness) => {
                    if edges.len() < 2 {
                        continue;
                    }
                    // The target is the current collective mean, not the initial
                    // mean. In differentiating the sum of squared deviations,
                    // the contributions from the derivative of the mean cancel.
                    let count = edges.len() as f64;
                    let mean: f64 = edges
                        .iter()
                        .map(|&[a, b]| norm(points[b] - points[a]) / count)
                        .sum();
                    if !mean.is_finite() {
                        return None;
                    }
                    for &[a, b] in edges {
                        let delta = points[b] - points[a];
                        let length = norm(delta);
                        self.length_error([a, b], length, delta, length - mean, stiffness);
                    }
                }
                Prepared::Planarize(ids, stiffness) => {
                    let (center, normal) = plane_fit(points, ids)?;
                    self.plane_error(points, ids, center, normal, stiffness);
                }
            }
        }
        for (g, fixed) in self.gradient.iter_mut().zip(anchors) {
            if fixed.is_some() {
                *g = Vec3::zero();
            }
            if !finite(*g) {
                return None;
            }
            self.max_force = self.max_force.max(norm(*g));
        }
        (self.energy.is_finite() && self.max_force.is_finite()).then_some(())
    }
}

/// Find a static equilibrium. Particle indices are zero-based and shared by
/// every goal. A zero iteration budget still returns the anchored starting
/// positions and residuals. An exhausted budget returns the latest finite
/// positions, not a claim that elastic lengths or angles are satisfied.
pub fn solve(
    points: &[Vec3],
    goals: &[PhysicsGoal],
    settings: SolveSettings,
) -> Result<Solution, SolveError> {
    if !settings.force_tolerance.is_finite() || settings.force_tolerance <= 0. {
        return Err(SolveError::InvalidTolerance);
    }
    if let Some(i) = points.iter().position(|&point| !finite(point)) {
        return Err(SolveError::NonFinitePoint(i));
    }
    let (anchors, prepared, max_stiffness) = prepare(points, goals)?;
    let mut positions: Vec<_> = points
        .iter()
        .zip(&anchors)
        .map(|(&p, fixed)| fixed.unwrap_or(p))
        .collect();
    let mut trial = positions.clone();
    let mut state = State::new(points.len());
    let mut trial_state = State::new(points.len());
    state
        .evaluate(&positions, points, &anchors, &prepared)
        .ok_or(SolveError::NumericRange)?;
    let mut step = 1. / max_stiffness;
    let mut iterations = 0;
    let mut direction: Vec<_> = state.gradient.iter().map(|&g| -g).collect();
    let status = loop {
        if state.max_force <= settings.force_tolerance {
            break SolveStatus::Equilibrium;
        }
        if iterations == settings.max_iterations {
            break SolveStatus::IterationLimit;
        }
        let sq_gradient: f64 = state.gradient.iter().map(|g| g.dot(*g)).sum();
        if !sq_gradient.is_finite() {
            return Err(SolveError::NumericRange);
        }
        // Restart a stale conjugate direction when it is no longer a useful
        // descent direction; ill-conditioned cable nets otherwise zigzag.
        let mut slope: f64 = direction
            .iter()
            .zip(&state.gradient)
            .map(|(d, g)| d.dot(*g))
            .sum();
        if slope >= -0.2 * sq_gradient || !slope.is_finite() || iterations % 24 == 0 {
            direction
                .iter_mut()
                .zip(&state.gradient)
                .for_each(|(d, g)| *d = -*g);
            slope = -sq_gradient;
        }
        let mut accepted = false;
        for _ in 0..24 {
            for ((dst, &p), &g) in trial.iter_mut().zip(&positions).zip(&direction) {
                *dst = p + g * step;
            }
            if trial != positions
                && trial.iter().all(|&p| finite(p))
                && trial_state
                    .evaluate(&trial, points, &anchors, &prepared)
                    .is_some()
            {
                let decrease = state.energy - trial_state.energy;
                // At float round-off, prefer a smaller equilibrium residual
                // over a false stall caused by subtracting two large energies.
                let round_off = 16. * f64::EPSILON * state.energy.abs().max(1.);
                if decrease >= -1e-4 * step * slope
                    || (decrease.abs() <= round_off && trial_state.max_force < state.max_force)
                {
                    accepted = true;
                    break;
                }
            }
            step *= 0.5;
        }
        if !accepted {
            break SolveStatus::Stalled;
        }
        // Polak–Ribiere+ direction with a bounded restart coefficient and
        // Armijo step search. Order is deterministic and memory stays O(N).
        let beta = (trial_state
            .gradient
            .iter()
            .zip(&state.gradient)
            .map(|(&g, &old)| g.dot(g - old))
            .sum::<f64>()
            / sq_gradient)
            .max(0.)
            .min(2.);
        for (d, &g) in direction.iter_mut().zip(&trial_state.gradient) {
            *d = *d * beta - g;
        }
        std::mem::swap(&mut positions, &mut trial);
        std::mem::swap(&mut state, &mut trial_state);
        iterations += 1;
        step = (1.6 * step).min(1e12);
    };
    Ok(Solution {
        positions,
        status,
        iterations,
        max_free_force: state.max_force,
        max_distance_error: state.max_distance,
        max_angle_error: state.max_angle,
        max_penetration: state.max_penetration,
    })
}
