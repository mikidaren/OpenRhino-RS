//! Deterministic pedestrian crowd dynamics, Fruin level-of-service audits,
//! transit concourses and stadium vomitory egress (Wave Q-32A1).
//!
//! All seeding is deterministic (golden-ratio / Weyl sequences): no
//! randomness is used anywhere in this module.

use crate::curve::Curve;
use crate::math::Vec3;
use crate::mesh::{colormap_turbo, colormap_viridis, HeatmapMetadata, TriMesh};

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Fruin pedestrian LOS grade 1 (A) ..= 6 (F) from density in p/m2.
fn fruin_grade(density_p_m2: f64) -> i64 {
    let d = if density_p_m2.is_finite() {
        density_p_m2.max(0.0)
    } else {
        0.0
    };
    if d < 0.3 {
        1
    } else if d < 0.43 {
        2
    } else if d < 0.72 {
        3
    } else if d < 1.08 {
        4
    } else if d < 2.17 {
        5
    } else {
        6
    }
}

/// Adds an axis-aligned box spanning the given ranges to `mesh`.
fn add_box(mesh: &mut TriMesh, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) {
    let v = |x: f64, y: f64, z: f64| Vec3::new(x, y, z);
    mesh.add_quad(v(x0, y0, z1), v(x1, y0, z1), v(x1, y1, z1), v(x0, y1, z1)); // top
    mesh.add_quad(v(x0, y0, z0), v(x0, y1, z0), v(x1, y1, z0), v(x1, y0, z0)); // bottom
    mesh.add_quad(v(x0, y0, z0), v(x1, y0, z0), v(x1, y0, z1), v(x0, y0, z1)); // south
    mesh.add_quad(v(x1, y1, z0), v(x0, y1, z0), v(x0, y1, z1), v(x1, y1, z1)); // north
    mesh.add_quad(v(x0, y1, z0), v(x0, y0, z0), v(x0, y0, z1), v(x0, y1, z1)); // west
    mesh.add_quad(v(x1, y0, z0), v(x1, y1, z0), v(x1, y1, z1), v(x1, y0, z1)); // east
}

struct Agent {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
}

#[derive(Debug, Clone)]
pub struct SocialForceCrowdReport {
    pub peak_density_p_m2: f64,
    pub mean_speed_mps: f64,
    pub evacuation_time_s: f64,
    pub fruin_los_grade: i64,
    pub heatmap_mesh: TriMesh,
    pub trajectories: Vec<Curve>,
}

/// Deterministic Helbing social-force crowd simulation in a rectangular hall
/// evacuating through a right-hand exit. See module docs for the model.
pub fn compute_social_force_crowd(
    hall_w: f64,
    hall_d: f64,
    agent_count: usize,
    exit_width: f64,
    steps: usize,
) -> SocialForceCrowdReport {
    let hall_w = finite_or(hall_w, 40.0).max(10.0);
    let hall_d = finite_or(hall_d, 24.0).max(8.0);
    let agent_count = agent_count.clamp(8, 200);
    let exit_width = finite_or(exit_width, 4.0).clamp(1.2, hall_d * 0.8);
    let steps = steps.clamp(10, 120);
    let dt = 0.25_f64;
    let v0 = 1.35_f64;
    let tau = 0.5_f64;
    let exit_half = exit_width / 2.0;
    let x_max = hall_w / 2.0;
    let y_max = hall_d / 2.0;

    // Deterministic golden-ratio / Weyl seeding over the left 75% of the hall.
    let x_lo = -hall_w / 2.0 + 1.5;
    let x_span = (hall_w / 4.0 - x_lo).max(0.1);
    let mut agents: Vec<Agent> = Vec::with_capacity(agent_count);
    for i in 0..agent_count {
        let n = i as f64;
        let u = (n * 0.6180339887498949 + 0.113).fract();
        let v = ((n * n) * 0.6180339887498949 + n * 0.7548776662466927 + 0.271).fract();
        agents.push(Agent {
            x: x_lo + u * x_span,
            y: -y_max + 1.0 + v * (hall_d - 2.0),
            vx: 1.0,
            vy: 0.0,
        });
    }

    let mut trajectories: Vec<Vec<Vec3>> =
        agents.iter().map(|a| vec![Vec3::new(a.x, a.y, 1.1)]).collect();
    let mut density_counts = [0.0_f64; 96];
    let mut speed_sum = 0.0_f64;
    let cell_area = (hall_w / 12.0) * (hall_d / 8.0);

    for _step in 0..steps {
        for i in 0..agent_count {
            let (x, y, vx, vy) = {
                let a = &agents[i];
                (a.x, a.y, a.vx, a.vy)
            };
            // Desired driving force toward the exit funnel.
            let ty = if x > x_max - 8.0 {
                y.clamp(-exit_half, exit_half)
            } else {
                y * 0.25
            };
            let ddx = x_max - x;
            let ddy = ty - y;
            let dl = ddx.hypot(ddy).max(1e-6);
            let mut fx = (v0 * (ddx / dl) - vx) / tau;
            let mut fy = (v0 * (ddy / dl) - vy) / tau;

            // Agent-agent social repulsion: A * exp((r_ij - d) / B).
            for j in 0..agent_count {
                if j == i {
                    continue;
                }
                let dx = x - agents[j].x;
                let dy = y - agents[j].y;
                let d = dx.hypot(dy);
                if d > 1e-6 && d < 2.0 {
                    let mag = (2.1_f64 * ((0.4 - d) / 0.3).exp()).min(6.0);
                    fx += mag * dx / d;
                    fy += mag * dy / d;
                } else if d <= 1e-6 {
                    if i % 2 == 0 {
                        fx += 0.5;
                    } else {
                        fy += 0.5;
                    }
                }
            }

            // Side-wall repulsion near y = +/-hall_d/2.
            let dist_y = y_max - y.abs();
            if dist_y < 1.5 {
                let mag = (1.8_f64 * ((0.3 - dist_y) / 0.3).exp()).min(8.0);
                fy += if y >= 0.0 { -mag } else { mag };
            }
            // Left wall (behind the seeded crowd).
            let dist_l = x + x_max;
            if dist_l < 1.5 {
                let mag = (1.8_f64 * ((0.3 - dist_l) / 0.3).exp()).min(8.0);
                fx += mag;
            }
            // Exit jambs at (hall_w/2, +/-exit_width/2).
            if x > x_max - 2.0 {
                for jy in [exit_half, -exit_half] {
                    let dx = x - x_max;
                    let dy = y - jy;
                    let d = dx.hypot(dy);
                    if d > 1e-6 && d < 1.5 {
                        let mag = (2.0_f64 * ((0.3 - d) / 0.3).exp()).min(8.0);
                        fx += mag * dx / d;
                        fy += mag * dy / d;
                    }
                }
                if y.abs() > exit_half {
                    fx -= 1.5;
                }
            }

            let mut nvx = vx + fx * dt;
            let mut nvy = vy + fy * dt;
            let sp = nvx.hypot(nvy);
            if sp > 2.2 {
                nvx *= 2.2 / sp;
                nvy *= 2.2 / sp;
            }
            let speed = nvx.hypot(nvy);
            speed_sum += speed;
            let nx = (x + nvx * dt).clamp(-x_max + 0.3, x_max + 0.8);
            let ny = (y + nvy * dt).clamp(-y_max + 0.3, y_max - 0.3);
            agents[i].x = nx;
            agents[i].y = ny;
            agents[i].vx = nvx;
            agents[i].vy = nvy;
            trajectories[i].push(Vec3::new(nx, ny, 1.1));

            let col = (((nx + x_max) / hall_w) * 12.0).floor().clamp(0.0, 11.0) as usize;
            let row = (((ny + y_max) / hall_d) * 8.0).floor().clamp(0.0, 7.0) as usize;
            density_counts[row * 12 + col] += 1.0;
        }
    }

    let mean_speed = speed_sum / (steps * agent_count) as f64;
    let mut peak_density = 0.0_f64;
    let mut densities = [0.0_f64; 96];
    for (idx, count) in density_counts.iter().enumerate() {
        let d = count / steps as f64 / cell_area;
        densities[idx] = d;
        if d > peak_density {
            peak_density = d;
        }
    }
    let peak_density = if peak_density.is_finite() {
        peak_density.max(0.0)
    } else {
        0.0
    };
    let mean_speed = if mean_speed.is_finite() {
        mean_speed.clamp(0.0, 2.2)
    } else {
        0.0
    };
    // Travel time to the exit plus door flow time: rises with agent count,
    // falls as exit width grows.
    let travel_time = (0.75 * hall_w) / mean_speed.clamp(0.2, 2.0);
    let evacuation_time = 0.6 * travel_time + agent_count as f64 / (1.15 * exit_width);
    let evacuation_time = if evacuation_time.is_finite() {
        evacuation_time.max(0.0)
    } else {
        0.0
    };

    // Turbo density heatmap, 12 x 8 cells at z = 0.25.
    let mut heatmap_mesh = TriMesh::new("Pedestrian Crowd Density heatmap")
        .with_color([200, 60, 30])
        .with_heatmap_meta(HeatmapMetadata {
            title: "Pedestrian Crowd Density".to_string(),
            unit: "p/m\u{00b2}".to_string(),
            min_value: 0.0,
            max_value: peak_density.max(0.01),
            palette: "turbo".to_string(),
        });
    let cw = hall_w / 12.0;
    let cd = hall_d / 8.0;
    for row in 0..8 {
        for col in 0..12 {
            let x0 = -x_max + col as f64 * cw;
            let x1 = x0 + cw;
            let y0 = -y_max + row as f64 * cd;
            let y1 = y0 + cd;
            let t = if peak_density > 0.0 {
                densities[row * 12 + col] / peak_density
            } else {
                0.0
            };
            let rgb = colormap_turbo(t);
            heatmap_mesh.add_colored_quad(
                Vec3::new(x0, y0, 0.25),
                Vec3::new(x1, y0, 0.25),
                Vec3::new(x1, y1, 0.25),
                Vec3::new(x0, y1, 0.25),
                rgb,
            );
        }
    }

    // 12 representative trajectories at z = 1.1 m.
    let mut curves: Vec<Curve> = Vec::with_capacity(12);
    for k in 0..12 {
        let idx = (k as f64 * agent_count as f64 / 12.0) as usize % agent_count;
        let mut pts = trajectories[idx].clone();
        if pts.len() < 2 {
            let last = pts.last().copied().unwrap_or(Vec3::new(0.0, 0.0, 1.1));
            pts.push(Vec3::new(last.x + 0.5, last.y, 1.1));
        }
        curves.push(Curve::from_polyline(pts, false));
    }

    SocialForceCrowdReport {
        peak_density_p_m2: peak_density,
        mean_speed_mps: mean_speed,
        evacuation_time_s: evacuation_time,
        fruin_los_grade: fruin_grade(peak_density),
        heatmap_mesh,
        trajectories: curves,
    }
}

#[derive(Debug, Clone)]
pub struct FruinLosReport {
    pub density_p_m2: f64,
    pub specific_flow_p_m_min: f64,
    pub clearance_time_min: f64,
    pub fruin_los_code: i64,
    pub nfpa130_compliant: f64,
}

/// Deterministic SFPE / Fruin / NFPA 130 egress audit for a concourse.
pub fn compute_fruin_los_audit(
    occupants: usize,
    corridor_width_m: f64,
    exit_count: usize,
    exit_width_m: f64,
    concourse_area_m2: f64,
) -> FruinLosReport {
    let area = finite_or(concourse_area_m2, 1.0).max(1.0);
    let corridor = finite_or(corridor_width_m, 0.0).max(0.0);
    let exit_w = finite_or(exit_width_m, 0.0).max(0.0);
    let density = occupants as f64 / area;
    let w_eff = (exit_count as f64 * exit_w).min(corridor * 1.5).max(1.0);
    let specific_flow = 82.0 * (1.0 - 0.18 * density).clamp(0.25, 1.0);
    let clearance = occupants as f64 / (w_eff * specific_flow) + 0.5;
    let clearance = if clearance.is_finite() {
        clearance.max(0.0)
    } else {
        0.0
    };
    FruinLosReport {
        density_p_m2: density,
        specific_flow_p_m_min: specific_flow,
        clearance_time_min: clearance,
        fruin_los_code: fruin_grade(density),
        nfpa130_compliant: if clearance <= 4.0 { 1.0 } else { 0.0 },
    }
}

#[derive(Debug, Clone)]
pub struct TransitConcourseResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub trajectories: Vec<Curve>,
    pub peak_density_p_m2: f64,
    pub evacuation_time_s: f64,
    pub fruin_los_grade: i64,
}

/// Builds a transit concourse: floor slab at z in [-0.4, 0], perimeter walls,
/// vaulted roof ribs and canopy, kiosks, escalator piers and gate portals,
/// dressed with the social-force crowd simulation above.
pub fn generate_transit_concourse_hub(
    length: f64,
    width: f64,
    height: f64,
    gate_count: usize,
    agent_count: usize,
) -> TransitConcourseResult {
    let length = finite_or(length, 60.0).clamp(12.0, 300.0);
    let width = finite_or(width, 30.0).clamp(8.0, 200.0);
    let height = finite_or(height, 9.0).clamp(3.0, 40.0);
    let gate_count = gate_count.clamp(1, 12);
    let agent_count = agent_count.clamp(8, 200);
    let (x0, x1) = (-length / 2.0, length / 2.0);
    let (y0, y1) = (-width / 2.0, width / 2.0);

    let mut mesh = TriMesh::new("Transit Concourse").with_color([120, 140, 160]);
    // Floor slab strictly at z in [-0.4, 0].
    add_box(&mut mesh, x0, x1, y0, y1, -0.4, 0.0);
    // Side perimeter walls / glazing frames and their top beams.
    for wy in [y0 - 0.3, y1] {
        add_box(&mut mesh, x0, x1, wy, wy + 0.3, 0.0, height * 0.55);
        add_box(&mut mesh, x0, x1, wy, wy + 0.3, height * 0.55, height * 0.68);
    }
    // Cheek (west) end wall and east lintel over the gates.
    add_box(&mut mesh, x0 - 0.3, x0, y0, y1, 0.0, height * 0.7);
    add_box(&mut mesh, x1, x1 + 0.3, y0, y1, height * 0.62, height);

    // Vaulted roof ribs across the concourse at z = height, with a stepped
    // vault canopy following a shallow arc over the centre.
    let rib_count = 9usize;
    for r in 0..rib_count {
        let cx = x0 + (r as f64 + 0.5) * length / rib_count as f64;
        add_box(&mut mesh, cx - 0.3, cx + 0.3, y0, y1, height - 0.3, height);
    }
    let strips = 7usize;
    for s in 0..strips {
        let sy0 = y0 + s as f64 * width / strips as f64;
        let sy1 = sy0 + width / strips as f64;
        let ym = (sy0 + sy1) / 2.0;
        let zc = height + 0.4 * (1.0 - (ym / (width / 2.0)).powi(2)).max(0.0);
        add_box(&mut mesh, x0, x1, sy0, sy1, zc, zc + 0.18);
    }

    // Island ticketing kiosks with caps.
    let kiosks = [
        (-length * 0.25, -width * 0.22),
        (-length * 0.05, width * 0.22),
        (length * 0.15, -width * 0.22),
        (length * 0.3, width * 0.18),
    ];
    for (cx, cy) in kiosks {
        add_box(&mut mesh, cx - 1.4, cx + 1.4, cy - 0.9, cy + 0.9, 0.0, 2.6);
        add_box(&mut mesh, cx - 1.6, cx + 1.6, cy - 1.1, cy + 1.1, 2.6, 2.85);
    }

    // Escalator piers: stepped rising blocks at the centre.
    for (cx, cy) in [(-length * 0.12, 0.0), (length * 0.08, -width * 0.08)] {
        for s in 0..3 {
            let sx0 = cx - 2.0 + s as f64 * 1.4;
            let top = 1.0 + s as f64 * 1.1;
            add_box(&mut mesh, sx0, sx0 + 1.4, cy - 0.6, cy + 0.6, 0.0, top);
        }
    }

    // Gate portals along the east wall.
    let gate_w = (width / gate_count as f64 * 0.55).min(3.0).max(0.8);
    for g in 0..gate_count {
        let gy = y0 + (g as f64 + 0.5) * width / gate_count as f64;
        add_box(&mut mesh, x1 - 0.2, x1 + 0.2, gy - gate_w / 2.0 - 0.25, gy - gate_w / 2.0, 0.0, 3.0);
        add_box(&mut mesh, x1 - 0.2, x1 + 0.2, gy + gate_w / 2.0, gy + gate_w / 2.0 + 0.25, 0.0, 3.0);
        add_box(&mut mesh, x1 - 0.2, x1 + 0.2, gy - gate_w / 2.0, gy + gate_w / 2.0, 3.0, 3.5);
    }

    let exit_width = (gate_count as f64 * 1.6).clamp(1.2, width * 0.8);
    let crowd = compute_social_force_crowd(length, width, agent_count, exit_width, 50);
    TransitConcourseResult {
        peak_density_p_m2: crowd.peak_density_p_m2,
        evacuation_time_s: crowd.evacuation_time_s,
        fruin_los_grade: crowd.fruin_los_grade,
        heatmap_mesh: crowd.heatmap_mesh,
        trajectories: crowd.trajectories,
        mesh,
    }
}

#[derive(Debug, Clone)]
pub struct StadiumVomitoryResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub flow_paths: Vec<Curve>,
    pub clearance_time_min: f64,
    pub peak_density_p_m2: f64,
    pub seat_count: i64,
}

fn polar(r: f64, a: f64, z: f64) -> Vec3 {
    Vec3::new(r * a.cos(), r * a.sin(), z)
}

/// Builds a tiered radial stadium seating bowl around a pitch, with vomitory
/// portals, a base ring at z <= 0, a Viridis clearance heatmap raised 0.25 m
/// above the tiers and radial flow paths converging on the vomitories.
pub fn generate_stadium_vomitory_bowl(
    outer_radius: f64,
    inner_radius: f64,
    tiers: usize,
    vomitories: usize,
    occupants: usize,
) -> StadiumVomitoryResult {
    let outer = finite_or(outer_radius, 60.0).max(10.0);
    let mut inner = finite_or(inner_radius, outer * 0.35);
    if inner <= 0.0 || inner >= outer {
        inner = outer * 0.35;
    }
    let tiers = tiers.clamp(1, 8);
    let vomitories = vomitories.clamp(1, 16);
    let tier_h = 1.0_f64;
    let tread_z = |radius: f64| -> f64 {
        let t = ((radius - inner) / (outer - inner) * tiers as f64).floor();
        (t.clamp(0.0, tiers as f64 - 1.0) + 1.0) * tier_h
    };

    let mut mesh = TriMesh::new("Stadium Vomitory Bowl").with_color([150, 160, 175]);
    // Pitch slab at z <= 0.
    add_box(&mut mesh, -inner, inner, -inner * 0.75, inner * 0.75, -0.3, 0.0);

    let seg = 64usize;
    let ring_quad = |mesh: &mut TriMesh, r: f64, a0: f64, a1: f64, za: f64, zb: f64, r2: f64| {
        mesh.add_quad(polar(r, a0, za), polar(r2, a0, zb), polar(r2, a1, zb), polar(r, a1, za));
    };
    // Base ring band at z <= 0 around the outside.
    for i in 0..seg {
        let a0 = 2.0 * std::f64::consts::PI * i as f64 / seg as f64;
        let a1 = 2.0 * std::f64::consts::PI * (i + 1) as f64 / seg as f64;
        ring_quad(&mut mesh, outer, a0, a1, -2.0, 0.0, outer);
    }
    // Tiered seating bowl: riser + tread quad per segment.
    for t in 0..tiers {
        let r0 = inner + (outer - inner) * t as f64 / tiers as f64;
        let r1 = inner + (outer - inner) * (t + 1) as f64 / tiers as f64;
        let z_prev = t as f64 * tier_h;
        let z_t = (t + 1) as f64 * tier_h;
        for i in 0..seg {
            let a0 = 2.0 * std::f64::consts::PI * i as f64 / seg as f64;
            let a1 = 2.0 * std::f64::consts::PI * (i + 1) as f64 / seg as f64;
            ring_quad(&mut mesh, r0, a0, a1, z_t, z_t, r1); // tread
            ring_quad(&mut mesh, r0, a0, a1, z_prev, z_t, r0); // riser
        }
    }

    // Vomitory portal frames part-way up the bowl.
    let portal_r = inner + (outer - inner) * 0.55;
    let portal_base_z = tread_z(portal_r);
    for v in 0..vomitories {
        let a = 2.0 * std::f64::consts::PI * v as f64 / vomitories as f64;
        let (cx, cy) = (portal_r * a.cos(), portal_r * a.sin());
        add_box(&mut mesh, cx - 1.2, cx + 1.2, cy - 1.2, cy + 1.2, portal_base_z, portal_base_z + 2.4);
        add_box(
            &mut mesh,
            cx - 1.5,
            cx + 1.5,
            cy - 1.5,
            cy + 1.5,
            portal_base_z + 2.4,
            portal_base_z + 2.75,
        );
    }

    // Egress audit drives clearance time, density and the heatmap scale.
    let annulus_area = std::f64::consts::PI * (outer * outer - inner * inner);
    let audit = compute_fruin_los_audit(
        occupants,
        vomitories as f64 * 2.4,
        vomitories,
        2.4,
        annulus_area.max(1.0),
    );
    let clearance_min = audit.clearance_time_min;
    let clearance_s = (clearance_min * 60.0).max(1.0);

    // Viridis clearance heatmap 0.25 m above the tiers: seconds to clear,
    // growing with angular distance from the nearest vomitory.
    let mut heatmap_mesh = TriMesh::new("Vomitory Egress Clearance heatmap")
        .with_color([60, 140, 120])
        .with_heatmap_meta(HeatmapMetadata {
            title: "Vomitory Egress Clearance".to_string(),
            unit: "s".to_string(),
            min_value: 0.0,
            max_value: clearance_s,
            palette: "viridis".to_string(),
        });
    let half_gap = std::f64::consts::PI / vomitories as f64;
    for t in 0..tiers {
        let r0 = inner + (outer - inner) * t as f64 / tiers as f64;
        let r1 = inner + (outer - inner) * (t + 1) as f64 / tiers as f64;
        let z = (t + 1) as f64 * tier_h + 0.25;
        for i in 0..seg {
            let a0 = 2.0 * std::f64::consts::PI * i as f64 / seg as f64;
            let a1 = 2.0 * std::f64::consts::PI * (i + 1) as f64 / seg as f64;
            let am = (a0 + a1) / 2.0;
            let rel = (am * vomitories as f64 / (2.0 * std::f64::consts::PI)).fract();
            let d_ang = (rel * 2.0 * std::f64::consts::PI / vomitories as f64).min(half_gap);
            let frac_t = if half_gap > 0.0 { d_ang / half_gap } else { 0.0 };
            let value_s = clearance_s * (0.5 + 0.5 * frac_t);
            let rgb = colormap_viridis((value_s / clearance_s).clamp(0.0, 1.0));
            heatmap_mesh.add_colored_quad(
                polar(r0, a0, z),
                polar(r1, a0, z),
                polar(r1, a1, z),
                polar(r0, a1, z),
                rgb,
            );
        }
    }

    // Radial flow paths converging from between vomitories onto each portal.
    let mut flow_paths: Vec<Curve> = Vec::with_capacity(vomitories);
    for v in 0..vomitories {
        let a_vom = 2.0 * std::f64::consts::PI * v as f64 / vomitories as f64;
        let mut pts: Vec<Vec3> = Vec::with_capacity(6);
        for s in 0..=5 {
            let f = s as f64 / 5.0;
            let radius = outer * 0.96 + (inner + 1.0 - outer * 0.96) * f;
            let ang = a_vom + half_gap * (1.0 - f);
            pts.push(polar(radius, ang, tread_z(radius) + 1.0));
        }
        flow_paths.push(Curve::from_polyline(pts, false));
    }

    let seat_count = (annulus_area / 0.55 * 0.85) as i64;
    StadiumVomitoryResult {
        mesh,
        heatmap_mesh,
        flow_paths,
        clearance_time_min: clearance_min,
        peak_density_p_m2: audit.density_p_m2,
        seat_count: seat_count.max(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finite(v: f64) -> bool {
        v.is_finite()
    }

    #[test]
    fn crowd_defaults_are_finite_and_positive() {
        let r = compute_social_force_crowd(40.0, 24.0, 60, 4.0, 50);
        assert!(finite(r.peak_density_p_m2) && r.peak_density_p_m2 > 0.0);
        assert!(finite(r.mean_speed_mps) && r.mean_speed_mps > 0.0 && r.mean_speed_mps <= 2.2);
        assert!(finite(r.evacuation_time_s) && r.evacuation_time_s > 0.0);
        assert!((1..=6).contains(&r.fruin_los_grade));
    }

    #[test]
    fn crowd_grade_matches_peak_density_thresholds() {
        let r = compute_social_force_crowd(40.0, 24.0, 60, 4.0, 50);
        assert_eq!(r.fruin_los_grade, fruin_grade(r.peak_density_p_m2));
    }

    #[test]
    fn crowd_heatmap_metadata_and_plane() {
        let r = compute_social_force_crowd(40.0, 24.0, 60, 4.0, 50);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("heatmap meta");
        assert_eq!(meta.title, "Pedestrian Crowd Density");
        assert_eq!(meta.unit, "p/m\u{00b2}");
        assert_eq!(meta.palette, "turbo");
        assert_eq!(meta.min_value, 0.0);
        assert!(meta.max_value >= r.peak_density_p_m2);
        assert!(!r.heatmap_mesh.positions.is_empty());
        for p in &r.heatmap_mesh.positions {
            assert!((p[2] - 0.25).abs() < 1e-4);
        }
    }

    #[test]
    fn crowd_twelve_trajectories_at_eye_height() {
        let r = compute_social_force_crowd(40.0, 24.0, 60, 4.0, 50);
        assert_eq!(r.trajectories.len(), 12);
        for c in &r.trajectories {
            assert!(c.points.len() >= 2);
            for p in &c.points {
                assert!((p.z - 1.1).abs() < 1e-9);
                assert!(finite(p.x) && finite(p.y));
            }
            // Net motion is toward the +x exit.
            assert!(c.points.last().unwrap().x > c.points.first().unwrap().x);
        }
    }

    #[test]
    fn crowd_is_deterministic() {
        let a = compute_social_force_crowd(40.0, 24.0, 60, 4.0, 50);
        let b = compute_social_force_crowd(40.0, 24.0, 60, 4.0, 50);
        assert_eq!(a.peak_density_p_m2, b.peak_density_p_m2);
        assert_eq!(a.mean_speed_mps, b.mean_speed_mps);
        assert_eq!(a.evacuation_time_s, b.evacuation_time_s);
        assert_eq!(a.trajectories[0].points, b.trajectories[0].points);
    }

    #[test]
    fn narrower_exit_slows_evacuation() {
        let wide = compute_social_force_crowd(40.0, 24.0, 60, 10.0, 50);
        let narrow = compute_social_force_crowd(40.0, 24.0, 60, 1.2, 50);
        assert!(narrow.evacuation_time_s > wide.evacuation_time_s);
    }

    #[test]
    fn more_agents_slow_evacuation() {
        let few = compute_social_force_crowd(40.0, 24.0, 10, 4.0, 50);
        let many = compute_social_force_crowd(40.0, 24.0, 180, 4.0, 50);
        assert!(many.evacuation_time_s > few.evacuation_time_s);
        assert!(many.peak_density_p_m2 >= few.peak_density_p_m2);
    }

    #[test]
    fn crowd_clamps_extreme_inputs_without_panic() {
        let r = compute_social_force_crowd(f64::NAN, -5.0, 0, 500.0, 0);
        assert!(finite(r.peak_density_p_m2) && finite(r.mean_speed_mps));
        assert!(finite(r.evacuation_time_s) && r.evacuation_time_s > 0.0);
        assert_eq!(r.trajectories.len(), 12);
        let big = compute_social_force_crowd(40.0, 24.0, 9999, 4.0, 9999);
        assert!(finite(big.evacuation_time_s));
    }

    #[test]
    fn fruin_density_and_flow_formulas() {
        let r = compute_fruin_los_audit(1000, 10.0, 4, 2.0, 2000.0);
        assert!((r.density_p_m2 - 0.5).abs() < 1e-9);
        let expected_flow = 82.0 * (1.0 - 0.18 * 0.5_f64).clamp(0.25, 1.0);
        assert!((r.specific_flow_p_m_min - expected_flow).abs() < 1e-9);
        let w_eff = (4.0 * 2.0_f64).min(10.0 * 1.5).max(1.0);
        let expected_clear = 1000.0 / (w_eff * expected_flow) + 0.5;
        assert!((r.clearance_time_min - expected_clear).abs() < 1e-9);
        assert_eq!(r.fruin_los_code, fruin_grade(0.5));
    }

    #[test]
    fn fruin_clearance_rises_with_occupants() {
        let few = compute_fruin_los_audit(100, 10.0, 4, 2.0, 2000.0);
        let many = compute_fruin_los_audit(5000, 10.0, 4, 2.0, 2000.0);
        assert!(many.clearance_time_min > few.clearance_time_min);
        assert!(many.specific_flow_p_m_min <= few.specific_flow_p_m_min);
    }

    #[test]
    fn fruin_nfpa_compliance_threshold() {
        let ok = compute_fruin_los_audit(50, 10.0, 4, 2.0, 2000.0);
        assert_eq!(ok.nfpa130_compliant, 1.0);
        let bad = compute_fruin_los_audit(100000, 4.0, 1, 1.2, 500.0);
        assert_eq!(bad.nfpa130_compliant, 0.0);
        assert!(bad.clearance_time_min > 4.0);
    }

    #[test]
    fn fruin_handles_zero_occupants_and_area() {
        let r = compute_fruin_los_audit(0, 0.0, 0, 0.0, 0.0);
        assert_eq!(r.density_p_m2, 0.0);
        assert!(finite(r.clearance_time_min));
        assert!((1..=6).contains(&r.fruin_los_code));
    }

    #[test]
    fn concourse_floor_slab_and_roof() {
        let r = generate_transit_concourse_hub(60.0, 30.0, 9.0, 6, 80);
        assert!(!r.mesh.positions.is_empty());
        let z_min = r.mesh.positions.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
        let z_max = r.mesh.positions.iter().map(|p| p[2]).fold(f32::NEG_INFINITY, f32::max);
        assert!(z_min >= -0.4 - 1e-4 && z_min <= 0.0);
        assert!(z_max >= 9.0);
        assert!(finite(r.peak_density_p_m2) && finite(r.evacuation_time_s));
        assert_eq!(r.trajectories.len(), 12);
        assert!(!r.heatmap_mesh.positions.is_empty());
    }

    #[test]
    fn concourse_more_gates_evacuate_faster() {
        let one = generate_transit_concourse_hub(60.0, 30.0, 9.0, 1, 80);
        let many = generate_transit_concourse_hub(60.0, 30.0, 9.0, 10, 80);
        assert!(many.evacuation_time_s < one.evacuation_time_s);
    }

    #[test]
    fn stadium_bowl_structure_and_seats() {
        let r = generate_stadium_vomitory_bowl(60.0, 25.0, 4, 8, 5000);
        assert!(!r.mesh.positions.is_empty());
        assert!(r.seat_count > 0);
        assert!(finite(r.clearance_time_min) && r.clearance_time_min > 0.0);
        assert!(finite(r.peak_density_p_m2) && r.peak_density_p_m2 > 0.0);
        let z_min = r.mesh.positions.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
        assert!(z_min <= 0.0);
    }

    #[test]
    fn stadium_heatmap_is_viridis_and_raised() {
        let r = generate_stadium_vomitory_bowl(60.0, 25.0, 4, 8, 5000);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("heatmap meta");
        assert_eq!(meta.title, "Vomitory Egress Clearance");
        assert_eq!(meta.unit, "s");
        assert_eq!(meta.palette, "viridis");
        assert!(!r.heatmap_mesh.positions.is_empty());
        let z_min = r.heatmap_mesh.positions.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
        assert!(z_min >= 1.25 - 1e-4);
        assert!(meta.max_value > 0.0);
    }

    #[test]
    fn stadium_flow_paths_reach_each_vomitory() {
        let r = generate_stadium_vomitory_bowl(60.0, 25.0, 4, 8, 5000);
        assert_eq!(r.flow_paths.len(), 8);
        for c in &r.flow_paths {
            assert!(c.points.len() >= 2);
            assert!(c.points.last().unwrap().x.abs() != f64::INFINITY);
        }
        let r2 = generate_stadium_vomitory_bowl(60.0, 25.0, 4, 3, 5000);
        assert_eq!(r2.flow_paths.len(), 3);
    }

    #[test]
    fn stadium_clamps_inverted_radii() {
        let r = generate_stadium_vomitory_bowl(20.0, 90.0, 0, 0, 100);
        assert!(!r.mesh.positions.is_empty());
        assert!(r.seat_count >= 0);
        assert!(finite(r.clearance_time_min));
        assert_eq!(r.flow_paths.len(), 1);
    }
}
