//! Urban microclimate physics: Tregenza sky dome, annual solar radiation,
//! pedestrian wind canyon, UTCI thermal comfort, solar courtyard synthesis
//! and wind streamline ribbons (Wave Q-26A).
//!
//! Directions: azimuths are degrees clockwise from north (+Y), with +X east.
//! `wind_dir_deg` is the azimuth toward which the wind blows (90 deg = +X).

use crate::curve::{Curve, CurveKind};
use crate::math::Vec3;
use crate::mesh::{colormap_turbo, colormap_viridis, HeatmapMetadata, TriMesh};
use crate::solid::make_box;
use serde::{Deserialize, Serialize};

const BAND_COUNTS: [usize; 8] = [30, 30, 24, 24, 18, 12, 6, 1];
const BAND_ALT_CENTERS: [f64; 8] = [6.0, 18.0, 30.0, 42.0, 54.0, 66.0, 78.0, 90.0];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TregenzaSkyPatch {
    pub index: usize,
    pub altitude_deg: f64,
    pub azimuth_deg: f64,
    pub direction: Vec3,
    pub annual_kwh_m2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TregenzaSkyDomeReport {
    pub latitude_deg: f64,
    pub patches: Vec<TregenzaSkyPatch>,
    pub annual_ghi_kwh_m2: f64,
    pub direct_fraction: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarGridReport {
    pub cols: usize,
    pub rows: usize,
    pub cell_kwh_m2: Vec<f64>,
    pub mean_kwh_m2: f64,
    pub max_kwh_m2: f64,
    pub shaded_ratio: f64,
    pub heatmap_mesh: TriMesh,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindCanyonReport {
    pub cols: usize,
    pub rows: usize,
    /// Row-major grid; excluded cells retain their legacy zero placeholder.
    pub wind_speeds_ms: Vec<f64>,
    /// Same alignment as wind_speeds_ms; true means a pedestrian sample.
    pub exterior_mask: Vec<bool>,
    pub eligible_cells: usize,
    pub excluded_cells: usize,
    pub qualifying_cells: usize,
    /// Exterior samples only; None when there is no pedestrian domain.
    pub mean_speed_ms: Option<f64>,
    pub venturi_peak_ms: Option<f64>,
    pub comfort_ratio: Option<f64>,
    pub heatmap_mesh: TriMesh,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UtciComfortReport {
    pub utci_c: Vec<f64>,
    pub mean_utci_c: f64,
    pub comfortable_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarCourtyardResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub achieved_far: f64,
    pub courtyard_sun_hours: f64,
    pub annual_pv_yield_mwh: f64,
    pub mean_solar_kwh_m2: f64,
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

fn clamp_finite(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    finite_or(value, fallback).clamp(min, max)
}

fn positive_or(value: f64, fallback: f64) -> f64 {
    let v = finite_or(value, fallback);
    if v > 0.0 {
        v
    } else {
        fallback
    }
}

fn sanitize_latitude(latitude_deg: f64) -> f64 {
    clamp_finite(latitude_deg, -66.5, 66.5, 39.9)
}

fn direction_from_alt_az(altitude_deg: f64, azimuth_deg: f64) -> Vec3 {
    let alt = altitude_deg.to_radians();
    let az = azimuth_deg.to_radians();
    Vec3::new(alt.cos() * az.sin(), alt.cos() * az.cos(), alt.sin())
}

/// Solar altitude/azimuth (degrees, azimuth clockwise from north) for a
/// latitude, day of year and local solar hour.
fn solar_position(latitude_deg: f64, day_of_year: f64, hour: f64) -> (f64, f64) {
    let phi = latitude_deg.to_radians();
    let decl = 23.44f64.to_radians() * (2.0 * std::f64::consts::PI * (284.0 + day_of_year) / 365.0).sin();
    let hour_angle = (15.0 * (hour - 12.0)).to_radians();
    let sin_alt = (phi.sin() * decl.sin() + phi.cos() * decl.cos() * hour_angle.cos()).clamp(-1.0, 1.0);
    let alt = sin_alt.asin().to_degrees();
    let east = -decl.cos() * hour_angle.sin();
    let north = decl.sin() * phi.cos() - decl.cos() * hour_angle.cos() * phi.sin();
    // Azimuth clockwise from north: atan2(east, north).
    let az = east.atan2(north).to_degrees().rem_euclid(360.0);
    (alt, az)
}

fn band_offset(band: usize) -> usize {
    BAND_COUNTS[..band].iter().sum()
}

pub fn tregenza_sky_dome(latitude_deg: f64, albedo: f64, cloud_cover: f64) -> TregenzaSkyDomeReport {
    let latitude = sanitize_latitude(latitude_deg);
    let albedo = clamp_finite(albedo, 0.0, 0.9, 0.2);
    let cloud = clamp_finite(cloud_cover, 0.0, 1.0, 0.25);

    let mut weights = vec![0.0f64; 145];
    // Solid angle of each band and per-patch diffuse (horizontal) weight.
    let bounds = [0.0f64, 12.0, 24.0, 36.0, 48.0, 60.0, 72.0, 84.0, 90.0];
    let mut patch_dirs: Vec<Vec3> = Vec::with_capacity(145);
    let mut diffuse_weights: Vec<f64> = Vec::with_capacity(145);
    for (band, &count) in BAND_COUNTS.iter().enumerate() {
        let alt_center = BAND_ALT_CENTERS[band];
        let solid_band = 2.0
            * std::f64::consts::PI
            * (bounds[band + 1].to_radians().sin() - bounds[band].to_radians().sin())
            * if band == 7 { 0.5 } else { 1.0 };
        // The zenith cap (84..90 deg band entries use full band area; the
        // single zenith patch owns the whole cap).
        let solid_band = if band == 7 {
            2.0 * std::f64::consts::PI * (1.0 - bounds[7].to_radians().sin())
        } else {
            solid_band
        };
        let solid_patch = solid_band / count as f64;
        for i in 0..count {
            let az = if count == 1 {
                0.0
            } else {
                (i as f64 + 0.5) * 360.0 / count as f64
            };
            let dir = if band == 7 {
                Vec3::new(0.0, 0.0, 1.0)
            } else {
                direction_from_alt_az(alt_center, az)
            };
            patch_dirs.push(dir);
            diffuse_weights.push(solid_patch * alt_center.to_radians().sin());
        }
    }
    let diffuse_norm: f64 = diffuse_weights.iter().sum();

    let month_days = [31.0f64, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0];
    let mut day_start = 0.0f64;
    let mut direct_total = 0.0f64;
    let cloud_attenuation = (1.0 - 0.72 * cloud * cloud).clamp(0.05, 1.0);
    // Isotropic diffuse fraction; ground inter-reflection grows with albedo.
    let diffuse_fraction = (0.10 + 0.30 * cloud) * (1.0 + 0.15 * albedo);

    for &days in &month_days {
        let day_of_year = day_start + days * 0.5;
        day_start += days;
        for hour_step in 0..12 {
            let hour = 6.5 + hour_step as f64;
            let (alt, az) = solar_position(latitude, day_of_year, hour);
            if alt <= 0.05 {
                continue;
            }
            let sin_alt = alt.to_radians().sin().max(1e-6);
            let air_mass = 1.0 / sin_alt;
            let transmittance = 0.7f64.powf(air_mass.powf(0.678));
            let i0 = 1361.0;
            let direct_kwh = i0 * transmittance * sin_alt * cloud_attenuation * days / 1000.0;
            let diffuse_kwh = i0 * transmittance * sin_alt * diffuse_fraction * days / 1000.0;
            direct_total += direct_kwh;

            // Isotropic diffuse: spread by patch solid-angle * sin(altitude).
            if diffuse_norm > 0.0 && diffuse_kwh > 0.0 {
                for (idx, &w) in diffuse_weights.iter().enumerate() {
                    weights[idx] += diffuse_kwh * w / diffuse_norm;
                }
            }

            // Direct + circumsolar: nearest patch plus azimuth neighbours.
            let candidates: Vec<(usize, f64)> = if alt >= 84.0 {
                vec![(144, 1.0)]
            } else {
                let band = ((alt / 12.0) as usize).min(6);
                let count = BAND_COUNTS[band];
                let az_bin = ((az / 360.0 * count as f64) as usize) % count;
                let off = band_offset(band);
                let mut v = vec![(off + az_bin, 0.74)];
                let prev = (az_bin + count - 1) % count;
                let next = (az_bin + 1) % count;
                v.push((off + prev, 0.08));
                v.push((off + next, 0.08));
                if band > 0 {
                    let c2 = BAND_COUNTS[band - 1];
                    let b2 = ((az / 360.0 * c2 as f64) as usize) % c2;
                    v.push((band_offset(band - 1) + b2, 0.05));
                }
                if band < 6 {
                    let c2 = BAND_COUNTS[band + 1];
                    let b2 = ((az / 360.0 * c2 as f64) as usize) % c2;
                    v.push((band_offset(band + 1) + b2, 0.05));
                }
                v
            };
            let frac_sum: f64 = candidates.iter().map(|c| c.1).sum();
            if frac_sum > 0.0 {
                for (idx, frac) in candidates {
                    weights[idx] += direct_kwh * frac / frac_sum;
                }
            }
        }
    }

    let annual_ghi: f64 = weights.iter().sum();
    let direct_fraction = if annual_ghi > 0.0 {
        (direct_total / annual_ghi).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut patches = Vec::with_capacity(145);
    let mut index = 0usize;
    for (band, &count) in BAND_COUNTS.iter().enumerate() {
        for i in 0..count {
            let az = if count == 1 {
                0.0
            } else {
                (i as f64 + 0.5) * 360.0 / count as f64
            };
            patches.push(TregenzaSkyPatch {
                index,
                altitude_deg: BAND_ALT_CENTERS[band],
                azimuth_deg: az,
                direction: patch_dirs[index],
                annual_kwh_m2: weights[index].max(0.0),
            });
            index += 1;
        }
    }

    TregenzaSkyDomeReport {
        latitude_deg: latitude,
        patches,
        annual_ghi_kwh_m2: annual_ghi.max(0.0),
        direct_fraction,
    }
}

#[derive(Debug, Clone)]
struct Aabb {
    min: Vec3,
    max: Vec3,
    height: f64,
    center_x: f64,
    center_y: f64,
    size_x: f64,
    size_y: f64,
}

fn collect_aabbs(obstacles: &[TriMesh]) -> Vec<Aabb> {
    let mut out = Vec::new();
    for mesh in obstacles {
        if mesh.positions.is_empty() {
            continue;
        }
        let bb = mesh.bounding_box();
        if !bb.is_valid() {
            continue;
        }
        let size_x = bb.max.x - bb.min.x;
        let size_y = bb.max.y - bb.min.y;
        let size_z = bb.max.z - bb.min.z;
        if size_x <= f64::EPSILON || size_y <= f64::EPSILON || size_z <= f64::EPSILON {
            continue;
        }
        out.push(Aabb {
            min: bb.min,
            max: bb.max,
            height: size_z.max(0.0),
            center_x: 0.5 * (bb.min.x + bb.max.x),
            center_y: 0.5 * (bb.min.y + bb.max.y),
            size_x,
            size_y,
        });
    }
    out
}

fn ray_hits_box(origin: Vec3, dir: Vec3, b: &Aabb) -> bool {
    let mins = [b.min.x, b.min.y, b.min.z];
    let maxs = [b.max.x, b.max.y, b.max.z];
    let org = [origin.x, origin.y, origin.z];
    let d = [dir.x, dir.y, dir.z];
    let mut t_min = f64::NEG_INFINITY;
    let mut t_max = f64::INFINITY;
    for axis in 0..3 {
        if d[axis].abs() < 1e-12 {
            if org[axis] < mins[axis] || org[axis] > maxs[axis] {
                return false;
            }
        } else {
            let inv = 1.0 / d[axis];
            let mut t1 = (mins[axis] - org[axis]) * inv;
            let mut t2 = (maxs[axis] - org[axis]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_max < t_min {
                return false;
            }
        }
    }
    t_max > 1e-4 && t_max > t_min
}

fn grid_shape(width: f64, depth: f64, cols: usize, rows: usize) -> (f64, f64, usize, usize) {
    (
        positive_or(width, 80.0),
        positive_or(depth, 60.0),
        cols.clamp(1, 256),
        rows.clamp(1, 256),
    )
}

fn values_min_max(values: &[f64]) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &v in values {
        let v = finite_or(v, 0.0);
        min = min.min(v);
        max = max.max(v);
    }
    if min.is_finite() && max.is_finite() {
        (min, max)
    } else {
        (0.0, 0.0)
    }
}

fn build_grid_heatmap(
    name: &str,
    layer: &str,
    title: &str,
    unit: &str,
    palette: &str,
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    values: &[f64],
    turbo: bool,
) -> TriMesh {
    let (min_v, max_v) = values_min_max(values);
    let range = max_v - min_v;
    let cell_w = width / cols.max(1) as f64;
    let cell_d = depth / rows.max(1) as f64;
    let mut mesh = TriMesh::new(name).with_layer(layer);
    for row in 0..rows {
        for col in 0..cols {
            let idx = row * cols + col;
            let v = values.get(idx).copied().unwrap_or(0.0);
            let norm = if range > f64::EPSILON {
                ((finite_or(v, min_v) - min_v) / range).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let color = if turbo {
                colormap_turbo(norm)
            } else {
                colormap_viridis(norm)
            };
            let x0 = col as f64 * cell_w;
            let x1 = x0 + cell_w;
            let y0 = row as f64 * cell_d;
            let y1 = y0 + cell_d;
            mesh.add_colored_quad(
                Vec3::new(x0, y0, 0.1),
                Vec3::new(x1, y0, 0.1),
                Vec3::new(x1, y1, 0.1),
                Vec3::new(x0, y1, 0.1),
                color,
            );
        }
    }
    if !mesh.positions.is_empty() {
        mesh.compute_flat_normals();
    }
    mesh.with_heatmap_meta(HeatmapMetadata {
        title: title.to_string(),
        unit: unit.to_string(),
        min_value: min_v,
        max_value: max_v,
        palette: palette.to_string(),
    })
}

pub fn compute_solar_radiation_grid(
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    latitude_deg: f64,
    obstacles: &[TriMesh],
) -> SolarGridReport {
    let (width, depth, cols, rows) = grid_shape(width, depth, cols, rows);
    let dome = tregenza_sky_dome(latitude_deg, 0.2, 0.25);
    let unshaded_ghi = dome.annual_ghi_kwh_m2;
    let aabbs = collect_aabbs(obstacles);
    let sunlit: Vec<&TregenzaSkyPatch> = dome
        .patches
        .iter()
        .filter(|p| p.direction.z > 0.05 && p.annual_kwh_m2 > 0.0)
        .collect();

    let cell_w = width / cols as f64;
    let cell_d = depth / rows as f64;
    let mut cell_kwh_m2 = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let cx = (col as f64 + 0.5) * cell_w;
            let cy = (row as f64 + 0.5) * cell_d;
            let origin = Vec3::new(cx, cy, 0.1);
            let mut total = 0.0f64;
            if aabbs.is_empty() {
                total = unshaded_ghi;
            } else {
                for patch in &sunlit {
                    let blocked = aabbs.iter().any(|b| ray_hits_box(origin, patch.direction, b));
                    if !blocked {
                        total += patch.annual_kwh_m2;
                    }
                }
            }
            cell_kwh_m2.push(finite_or(total, 0.0).max(0.0));
        }
    }

    let n = cell_kwh_m2.len().max(1) as f64;
    let mean_kwh_m2 = cell_kwh_m2.iter().sum::<f64>() / n;
    let (_, max_kwh_m2) = values_min_max(&cell_kwh_m2);
    let shaded_count = if unshaded_ghi > 0.0 {
        let threshold = 0.75 * unshaded_ghi;
        cell_kwh_m2.iter().filter(|&&v| v < threshold).count()
    } else {
        0
    };
    let shaded_ratio = shaded_count as f64 / n;

    let heatmap_mesh = build_grid_heatmap(
        "Solar_Radiation_Heatmap",
        "Microclimate::Solar",
        "Annual Solar Radiation",
        "kWh/m²·yr",
        "turbo",
        width,
        depth,
        cols,
        rows,
        &cell_kwh_m2,
        true,
    );

    SolarGridReport {
        cols,
        rows,
        cell_kwh_m2,
        mean_kwh_m2,
        max_kwh_m2,
        shaded_ratio,
        heatmap_mesh,
    }
}

fn compass_to_xy(dir_deg: f64) -> (f64, f64) {
    let rad = finite_or(dir_deg, 315.0).to_radians();
    (rad.sin(), rad.cos())
}

pub fn compute_wind_canyon(
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    freestream_ms: f64,
    wind_dir_deg: f64,
    obstacles: &[TriMesh],
) -> WindCanyonReport {
    let (width, depth, cols, rows) = grid_shape(width, depth, cols, rows);
    let freestream = finite_or(freestream_ms, 4.5).max(0.0);
    let (ux, uy) = compass_to_xy(wind_dir_deg);
    let (px, py) = (-uy, ux);
    let aabbs = collect_aabbs(obstacles);

    // Venturi pairs: nearby tall buildings side by side across the wind.
    struct Venturi {
        mid_x: f64,
        mid_y: f64,
        radius: f64,
        boost: f64,
    }
    let mut venturis: Vec<Venturi> = Vec::new();
    for i in 0..aabbs.len() {
        for j in (i + 1)..aabbs.len() {
            let a = &aabbs[i];
            let b = &aabbs[j];
            let href = a.height.min(b.height);
            if href <= 0.1 {
                continue;
            }
            let dx = f64::max(a.min.x - b.max.x, b.min.x - a.max.x).max(0.0);
            let dy = f64::max(a.min.y - b.max.y, b.min.y - a.max.y).max(0.0);
            let gap = (dx * dx + dy * dy).sqrt();
            if gap >= 1.2 * href {
                continue;
            }
            // Canyon must be roughly lateral to the wind so flow is
            // funnelled along the wind direction through the gap.
            let sep_x = b.center_x - a.center_x;
            let sep_y = b.center_y - a.center_y;
            let lateral_sep = (sep_x * px + sep_y * py).abs();
            let along_sep = (sep_x * ux + sep_y * uy).abs();
            if lateral_sep < 0.5 * along_sep {
                continue;
            }
            let closeness = (1.0 - gap / (1.2 * href)).clamp(0.0, 1.0);
            let hw = href / gap.max(1.0);
            let hw_factor = hw / (hw + 1.0);
            let boost = (1.15 + 0.40 * closeness * (0.5 + 0.5 * hw_factor)).clamp(1.15, 1.55);
            venturis.push(Venturi {
                mid_x: 0.5 * (a.center_x + b.center_x),
                mid_y: 0.5 * (a.center_y + b.center_y),
                radius: 0.75 * href + gap,
                boost,
            });
        }
    }

    let cell_w = width / cols as f64;
    let cell_d = depth / rows as f64;
    let mut wind_speeds_ms = Vec::with_capacity(cols * rows);
    let mut exterior_mask = Vec::with_capacity(cols * rows);
    let (mut eligible_cells, mut qualifying_cells) = (0, 0);
    let (mut speed_sum, mut speed_peak) = (0.0, 0.0_f64);
    for row in 0..rows {
        for col in 0..cols {
            let cx = (col as f64 + 0.5) * cell_w;
            let cy = (row as f64 + 0.5) * cell_d;

            let inside = aabbs
                .iter()
                .any(|b| cx >= b.min.x && cx <= b.max.x && cy >= b.min.y && cy <= b.max.y);
            exterior_mask.push(!inside);
            if inside {
                wind_speeds_ms.push(0.0);
                continue;
            }

            let mut speed = freestream;
            // Wake shelter downstream of each obstacle.
            for b in &aabbs {
                if b.height <= 0.1 {
                    continue;
                }
                let rx = cx - b.center_x;
                let ry = cy - b.center_y;
                let down = rx * ux + ry * uy;
                let lateral = rx * px + ry * py;
                let half_along = 0.5 * (b.size_x * ux.abs() + b.size_y * uy.abs());
                let half_lat = 0.5 * (b.size_x * px.abs() + b.size_y * py.abs());
                let dist_down_face = down - half_along;
                let wake_len = 2.5 * b.height;
                if dist_down_face > 0.0 && dist_down_face <= wake_len {
                    let spread = half_lat + 0.35 * b.height * (dist_down_face / wake_len);
                    if lateral.abs() <= spread {
                        let frac = (dist_down_face / wake_len).clamp(0.0, 1.0);
                        let factor = 0.30 + 0.55 * frac;
                        let edge = if spread > 0.0 {
                            lateral.abs() / spread
                        } else {
                            0.0
                        };
                        let blended = factor + (1.0 - factor) * edge * edge * 0.5;
                        speed = speed.min(freestream * blended);
                    }
                }
            }
            // Venturi acceleration through nearby-building gaps.
            for v in &venturis {
                let ddx = cx - v.mid_x;
                let ddy = cy - v.mid_y;
                if (ddx * ddx + ddy * ddy).sqrt() <= v.radius {
                    speed = speed.max(freestream * v.boost);
                }
            }
            let speed = finite_or(speed, 0.0).max(0.0);
            wind_speeds_ms.push(speed);
            eligible_cells += 1;
            qualifying_cells += usize::from(speed <= 4.0);
            speed_sum += speed;
            speed_peak = speed_peak.max(speed);
        }
    }

    let excluded_cells = wind_speeds_ms.len() - eligible_cells;
    let mean_speed_ms = (eligible_cells != 0).then(|| speed_sum / eligible_cells as f64);
    let venturi_peak_ms = (eligible_cells != 0).then_some(speed_peak);
    let comfort_ratio = (eligible_cells != 0).then(|| qualifying_cells as f64 / eligible_cells as f64);

    let heatmap_mesh = build_grid_heatmap(
        "Urban_Wind_Heatmap",
        "Microclimate::Wind",
        if eligible_cells == 0 {
            "Pedestrian Wind Speed (no exterior samples)"
        } else {
            "Pedestrian Wind Speed"
        },
        "m/s",
        "viridis",
        width,
        depth,
        cols,
        rows,
        &wind_speeds_ms,
        false,
    );

    WindCanyonReport {
        cols,
        rows,
        wind_speeds_ms,
        exterior_mask,
        eligible_cells,
        excluded_cells,
        qualifying_cells,
        mean_speed_ms,
        venturi_peak_ms,
        comfort_ratio,
        heatmap_mesh,
    }
}

pub fn compute_utci_comfort(
    air_temp_c: f64,
    rel_humidity_pct: f64,
    wind_speeds_ms: &[f64],
    radiation_kwh: &[f64],
) -> UtciComfortReport {
    let ta = clamp_finite(air_temp_c, -60.0, 60.0, 28.0);
    let rh = clamp_finite(rel_humidity_pct, 0.0, 100.0, 55.0);
    // Saturation vapor pressure (Magnus) and actual vapor pressure Pa (hPa).
    let es = 6.112 * (17.67 * ta / (ta + 243.5)).exp();
    let pa = rh / 100.0 * es;

    let mut utci_c = Vec::with_capacity(wind_speeds_ms.len());
    for (i, &wind_raw) in wind_speeds_ms.iter().enumerate() {
        let v = clamp_finite(wind_raw, 0.5, 17.0, 0.5);
        let rad = radiation_kwh
            .get(i)
            .copied()
            .map(|r| finite_or(r, 0.0).max(0.0))
            .unwrap_or(0.0);
        // Mean-radiant-temperature delta implied by annual insolation.
        let dt_mrt = (rad / 1200.0 * 14.0).clamp(0.0, 30.0);
        let solar_term = 0.32 * dt_mrt * (1.0 - 0.025 * (v - 0.5)).clamp(0.4, 1.0);
        let wind_cooling = 1.35 * (v / 0.5).ln();
        let humidity_term = 0.045 * (pa - 10.0) + 0.02 * (v - 0.5) * (pa - 12.0) * 0.05;
        let utci = ta + solar_term - wind_cooling + humidity_term;
        utci_c.push(finite_or(utci, ta));
    }

    let n = utci_c.len();
    let mean_utci_c = if n > 0 {
        utci_c.iter().sum::<f64>() / n as f64
    } else {
        0.0
    };
    let comfortable_count = utci_c.iter().filter(|&&v| (9.0..=26.0).contains(&v)).count();
    let comfortable_ratio = if n > 0 {
        comfortable_count as f64 / n as f64
    } else {
        0.0
    };

    UtciComfortReport {
        utci_c,
        mean_utci_c,
        comfortable_ratio,
    }
}

fn push_tiered_wing(
    parts: &mut Vec<TriMesh>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    height: f64,
    roof_area: &mut f64,
    floor_equiv_area: &mut f64,
) {
    let tiers: [(f64, f64, f64); 3] = [(0.7, 0.0, 0.0), (0.9, 1.2, 0.7), (1.0, 2.4, 0.9)];
    let mut prev = 0.0f64;
    for &(top_frac, inset, _lower) in &tiers {
        let z_top = height * top_frac;
        let tier_h = (z_top - height * prev).max(0.01);
        let ix0 = x0 + inset.min((x1 - x0) * 0.25);
        let ix1 = x1 - inset.min((x1 - x0) * 0.25);
        let iy0 = y0 + inset.min((y1 - y0) * 0.25);
        let iy1 = y1 - inset.min((y1 - y0) * 0.25);
        let w = (ix1 - ix0).max(0.5);
        let d = (iy1 - iy0).max(0.5);
        let cx = 0.5 * (ix0 + ix1);
        let cy = 0.5 * (iy0 + iy1);
        parts.push(make_box(w, d, tier_h, Vec3::new(cx, cy, height * prev + tier_h * 0.5)));
        *floor_equiv_area += w * d * tier_h / 3.2;
        prev = top_frac;
    }
    // Roof PV canopy panel on slim posts.
    let pw = ((x1 - x0) - 2.0).max(1.0);
    let pd = ((y1 - y0) - 2.0).max(1.0);
    let pcx = 0.5 * (x0 + x1);
    let pcy = 0.5 * (y0 + y1);
    parts.push(make_box(pw, pd, 0.18, Vec3::new(pcx, pcy, height + 0.5)));
    for sx in [-1.0f64, 1.0] {
        for sy in [-1.0f64, 1.0] {
            let px = pcx + sx * (pw * 0.5 - 0.4);
            let py = pcy + sy * (pd * 0.5 - 0.4);
            parts.push(make_box(0.35, 0.35, 0.5, Vec3::new(px, py, height + 0.25)));
        }
    }
    *roof_area += pw * pd;
}

pub fn generate_solar_courtyard(
    site_w: f64,
    site_d: f64,
    target_far: f64,
    latitude_deg: f64,
    south_step_ratio: f64,
) -> SolarCourtyardResult {
    let site_w = positive_or(site_w, 100.0);
    let site_d = positive_or(site_d, 80.0);
    let target_far = clamp_finite(target_far, 0.1, 12.0, 2.6);
    let latitude = sanitize_latitude(latitude_deg);
    let step_ratio = clamp_finite(south_step_ratio, 0.25, 0.85, 0.45);
    let northern = latitude >= 0.0;

    let t = (site_w.min(site_d) * 0.16).clamp(3.0, 22.0);
    let site_area = site_w * site_d;
    let court_w = (site_w - 2.0 * t).max(1.0);
    let court_d = (site_d - 2.0 * t).max(1.0);
    let a_north = site_w * t;
    let a_south = site_w * t;
    let a_east = t * (site_d - 2.0 * t).max(0.0);
    let a_west = a_east;
    let footprint = a_north + a_south + a_east + a_west;

    let (a_tall, a_step) = if northern {
        (a_north, a_south)
    } else {
        (a_south, a_north)
    };
    let mid_factor = 0.5 * (1.0 + step_ratio);
    let denom = a_tall + step_ratio * a_step + mid_factor * (a_east + a_west);
    let avg_height_needed = target_far * site_area / footprint.max(1.0) * 3.2;
    let tall_h = if denom > 0.0 {
        (avg_height_needed * footprint / denom).clamp(6.0, 90.0)
    } else {
        18.0
    };
    let step_h = tall_h * step_ratio;
    let mid_h = tall_h * mid_factor;
    let (north_h, south_h) = if northern {
        (tall_h, step_h)
    } else {
        (step_h, tall_h)
    };

    let mut parts: Vec<TriMesh> = Vec::new();
    let mut roof_area = 0.0f64;
    let mut floor_equiv_area = 0.0f64;
    push_tiered_wing(
        &mut parts,
        0.0,
        site_w,
        site_d - t,
        site_d,
        north_h,
        &mut roof_area,
        &mut floor_equiv_area,
    );
    push_tiered_wing(
        &mut parts,
        0.0,
        site_w,
        0.0,
        t,
        south_h,
        &mut roof_area,
        &mut floor_equiv_area,
    );
    push_tiered_wing(
        &mut parts,
        site_w - t,
        site_w,
        t,
        site_d - t,
        mid_h,
        &mut roof_area,
        &mut floor_equiv_area,
    );
    push_tiered_wing(
        &mut parts,
        0.0,
        t,
        t,
        site_d - t,
        mid_h,
        &mut roof_area,
        &mut floor_equiv_area,
    );

    let achieved_far = floor_equiv_area / site_area.max(1.0);

    let mut mesh = TriMesh::new("SolarCourtyardBlock").with_layer("Microclimate::Courtyard");
    for part in &parts {
        mesh.merge(part);
    }
    // Courtyard ground plane.
    let ground = make_box(
        court_w,
        court_d,
        0.1,
        Vec3::new(site_w * 0.5, site_d * 0.5, 0.05),
    );
    mesh.merge(&ground);

    let grid = compute_solar_radiation_grid(site_w, site_d, 12, 10, latitude, &parts);
    let dome = tregenza_sky_dome(latitude, 0.2, 0.25);
    let unshaded = dome.annual_ghi_kwh_m2.max(1.0);

    let cols = grid.cols;
    let rows = grid.rows;
    let cell_w = site_w / cols as f64;
    let cell_d = site_d / rows as f64;
    let mut court_sum = 0.0f64;
    let mut court_count = 0usize;
    for row in 0..rows {
        for col in 0..cols {
            let cx = (col as f64 + 0.5) * cell_w;
            let cy = (row as f64 + 0.5) * cell_d;
            if cx >= t && cx <= site_w - t && cy >= t && cy <= site_d - t {
                court_sum += grid.cell_kwh_m2[row * cols + col];
                court_count += 1;
            }
        }
    }
    let court_mean = if court_count > 0 {
        court_sum / court_count as f64
    } else {
        grid.mean_kwh_m2
    };
    // Equivalent bright-sun hours: fraction of unshaded annual radiation
    // applied to a 4380 h daylight year, discounted for diffuse-only hours.
    let courtyard_sun_hours = ((court_mean / unshaded).clamp(0.0, 1.0) * 4380.0 * 0.68).max(0.0);
    let rooftop_irradiance = unshaded * 0.9;
    let annual_pv_yield_mwh = roof_area * rooftop_irradiance * 0.18 / 1000.0;

    SolarCourtyardResult {
        mesh,
        heatmap_mesh: grid.heatmap_mesh,
        achieved_far,
        courtyard_sun_hours,
        annual_pv_yield_mwh: annual_pv_yield_mwh.max(0.0),
        mean_solar_kwh_m2: grid.mean_kwh_m2,
    }
}

pub fn generate_wind_streamlines(
    width: f64,
    depth: f64,
    wind_dir_deg: f64,
    freestream_ms: f64,
    ribbon_count: usize,
    obstacles: &[TriMesh],
) -> (TriMesh, Vec<Curve>) {
    let width = positive_or(width, 80.0);
    let depth = positive_or(depth, 60.0);
    let freestream = finite_or(freestream_ms, 4.5).max(0.0);
    let count = ribbon_count.clamp(3, 24);
    let (ux, uy) = compass_to_xy(wind_dir_deg);
    let (px, py) = (-uy, ux);
    let aabbs = collect_aabbs(obstacles);

    struct Cyl {
        cx: f64,
        cy: f64,
        radius: f64,
    }
    let cylinders: Vec<Cyl> = aabbs
        .iter()
        .map(|b| Cyl {
            cx: b.center_x,
            cy: b.center_y,
            radius: (0.5 * (b.size_x * b.size_x + b.size_y * b.size_y).sqrt()).max(0.5),
        })
        .collect();

    let velocity = |x: f64, y: f64| -> (f64, f64, f64) {
        // Uniform flow perturbed by a potential-flow doublet per obstacle:
        // v = U + 2 a^2 (U.r) r / r^4 - U a^2 / r^2  (r clamped to radius a).
        let mut ox = freestream * ux;
        let mut oy = freestream * uy;
        for c in &cylinders {
            let rx = x - c.cx;
            let ry = y - c.cy;
            let r2 = (rx * rx + ry * ry).max(c.radius * c.radius);
            let a2 = c.radius * c.radius;
            let dot = freestream * (ux * rx + uy * ry);
            ox += 2.0 * a2 * dot * rx / (r2 * r2) - freestream * ux * a2 / r2;
            oy += 2.0 * a2 * dot * ry / (r2 * r2) - freestream * uy * a2 / r2;
        }
        let speed = (ox * ox + oy * oy).sqrt();
        (ox, oy, speed)
    };

    let step_len = (width.max(depth) / 90.0).clamp(0.4, 2.0);
    let margin = 4.0;
    let ocx = width * 0.5;
    let ocy = depth * 0.5;
    let hp = width * px.abs() * 0.5 + depth * py.abs() * 0.5;

    let mut curves: Vec<Curve> = Vec::new();
    let mut curve_speeds: Vec<Vec<f64>> = Vec::new();
    let mut global_max_speed = freestream.max(0.0);

    for i in 0..count {
        let frac = if count == 1 {
            0.5
        } else {
            i as f64 / (count - 1) as f64
        };
        let offset = (frac - 0.5) * 2.0 * hp * 0.85;
        let base_x = ocx + px * offset;
        let base_y = ocy + py * offset;

        // Intersect the lateral line base + u*s with the expanded domain.
        let mut s_min = f64::NEG_INFINITY;
        let mut s_max = f64::INFINITY;
        let mut ok = true;
        for (b, u, lo, hi) in [
            (base_x, ux, -margin, width + margin),
            (base_y, uy, -margin, depth + margin),
        ] {
            if u.abs() < 1e-12 {
                if b < lo || b > hi {
                    ok = false;
                }
            } else {
                let mut s1 = (lo - b) / u;
                let mut s2 = (hi - b) / u;
                if s1 > s2 {
                    std::mem::swap(&mut s1, &mut s2);
                }
                s_min = s_min.max(s1);
                s_max = s_max.min(s2);
            }
        }
        if !ok || s_max <= s_min || !s_min.is_finite() || !s_max.is_finite() {
            continue;
        }

        let mut points: Vec<Vec3> = Vec::new();
        let mut speeds: Vec<f64> = Vec::new();
        let mut x = base_x + ux * s_min;
        let mut y = base_y + uy * s_min;
        let max_steps = (((s_max - s_min) / step_len) as usize + 4).min(600);
        for _ in 0..=max_steps {
            let (vx, vy, speed) = velocity(x, y);
            let sp = if speed > 1e-9 { speed } else { freestream };
            let (dx, dy) = if sp > 1e-9 {
                (vx / sp, vy / sp)
            } else {
                (ux, uy)
            };
            if speed > global_max_speed {
                global_max_speed = speed;
            }
            points.push(Vec3::new(x, y, 2.5));
            speeds.push(speed);
            // RK2 midpoint step.
            let mx = x + dx * step_len * 0.5;
            let my = y + dy * step_len * 0.5;
            let (mvx, mvy, mspeed) = velocity(mx, my);
            let (mdx, mdy) = if mspeed > 1e-9 && freestream > 0.0 {
                (mvx / mspeed, mvy / mspeed)
            } else if freestream > 0.0 {
                (dx, dy)
            } else {
                (ux, uy)
            };
            x += mdx * step_len;
            y += mdy * step_len;
            // Project out of any cylinder interior.
            for c in &cylinders {
                let rx = x - c.cx;
                let ry = y - c.cy;
                let r = (rx * rx + ry * ry).sqrt();
                if r < c.radius && r > 1e-9 {
                    x = c.cx + rx / r * c.radius;
                    y = c.cy + ry / r * c.radius;
                } else if r <= 1e-9 {
                    x = c.cx - ux * c.radius;
                    y = c.cy - uy * c.radius;
                }
            }
            if x < -margin - step_len
                || x > width + margin + step_len
                || y < -margin - step_len
                || y > depth + margin + step_len
            {
                break;
            }
        }
        if points.len() >= 2 {
            curves.push(Curve {
                points,
                closed: false,
                kind: CurveKind::Polyline,
            });
            curve_speeds.push(speeds);
        }
    }

    let norm_denominator = (global_max_speed * 1.05).max(freestream * 1.5).max(1e-9);
    let mut ribbon_mesh = TriMesh::new("WindStreamlineRibbons").with_layer("Microclimate::Wind");
    for (curve, speeds) in curves.iter().zip(curve_speeds.iter()) {
        for w in curve.points.windows(2) {
            let a = w[0];
            let b = w[1];
            let seg_x = b.x - a.x;
            let seg_y = b.y - a.y;
            let len = (seg_x * seg_x + seg_y * seg_y).sqrt();
            if len < 1e-9 {
                continue;
            }
            let (nx, ny) = (-seg_y / len, seg_x / len);
            let half = 0.18;
            let idx = curve
                .points
                .iter()
                .position(|p| p.x == a.x && p.y == a.y)
                .unwrap_or(0);
            let sp = speeds.get(idx).copied().unwrap_or(freestream);
            let norm = (sp / norm_denominator).clamp(0.0, 1.0);
            let color = colormap_viridis(norm);
            ribbon_mesh.add_colored_quad(
                Vec3::new(a.x + nx * half, a.y + ny * half, 2.5),
                Vec3::new(a.x - nx * half, a.y - ny * half, 2.5),
                Vec3::new(b.x - nx * half, b.y - ny * half, 2.5),
                Vec3::new(b.x + nx * half, b.y + ny * half, 2.5),
                color,
            );
        }
    }
    if !ribbon_mesh.positions.is_empty() {
        ribbon_mesh.compute_flat_normals();
    }
    let ribbon_mesh = ribbon_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Wind Streamline Velocity".to_string(),
        unit: "m/s".to_string(),
        min_value: 0.0,
        max_value: global_max_speed,
        palette: "viridis".to_string(),
    });

    (ribbon_mesh, curves)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_at(cx: f64, cy: f64, w: f64, d: f64, h: f64) -> TriMesh {
        make_box(w, d, h, Vec3::new(cx, cy, h * 0.5))
    }

    #[test]
    fn dome_has_145_patches_with_band_counts_and_zenith() {
        let r = tregenza_sky_dome(39.9, 0.2, 0.25);
        assert_eq!(r.patches.len(), 145);
        let bands = [30usize, 30, 24, 24, 18, 12, 6, 1];
        let mut start = 0usize;
        for (band, &count) in bands.iter().enumerate() {
            let slice = &r.patches[start..start + count];
            assert_eq!(slice.len(), count);
            assert!(slice.iter().all(|p| (p.altitude_deg - BAND_ALT_CENTERS[band]).abs() < 1e-9));
            start += count;
        }
        let zenith = &r.patches[144];
        assert!((zenith.altitude_deg - 90.0).abs() < 1e-9);
        assert!((zenith.direction.z - 1.0).abs() < 1e-9);
        assert_eq!(zenith.index, 144);
    }

    #[test]
    fn dome_sanitizes_inputs_and_directions_are_unit() {
        let r = tregenza_sky_dome(999.0, 5.0, -3.0);
        assert!((r.latitude_deg - 66.5).abs() < 1e-9);
        for p in &r.patches {
            assert!((p.direction.length() - 1.0).abs() < 1e-6, "{p:?}");
            assert!(p.annual_kwh_m2 >= 0.0);
            assert!(p.direction.z >= -1e-9);
        }
        let r2 = tregenza_sky_dome(f64::NAN, f64::NAN, f64::INFINITY);
        assert!(r2.annual_ghi_kwh_m2.is_finite());
        assert_eq!(r2.patches.len(), 145);
    }

    #[test]
    fn dome_annual_ghi_plausible_and_patch_sum_matches() {
        let r = tregenza_sky_dome(39.9, 0.2, 0.25);
        assert!(r.annual_ghi_kwh_m2 > 500.0 && r.annual_ghi_kwh_m2 < 2500.0, "{}", r.annual_ghi_kwh_m2);
        let sum: f64 = r.patches.iter().map(|p| p.annual_kwh_m2).sum();
        assert!((sum - r.annual_ghi_kwh_m2).abs() < 1.0, "{sum} vs {}", r.annual_ghi_kwh_m2);
        assert!(r.direct_fraction > 0.2 && r.direct_fraction < 0.95, "{}", r.direct_fraction);
    }

    #[test]
    fn dome_cloud_cover_reduces_ghi() {
        let clear = tregenza_sky_dome(39.9, 0.2, 0.0);
        let cloudy = tregenza_sky_dome(39.9, 0.2, 1.0);
        assert!(cloudy.annual_ghi_kwh_m2 < clear.annual_ghi_kwh_m2);
        assert!(cloudy.direct_fraction < clear.direct_fraction);
    }

    #[test]
    fn dome_equator_receives_more_than_high_latitude() {
        let eq = tregenza_sky_dome(0.0, 0.2, 0.25);
        let hi = tregenza_sky_dome(60.0, 0.2, 0.25);
        assert!(eq.annual_ghi_kwh_m2 > hi.annual_ghi_kwh_m2);
    }

    #[test]
    fn solar_grid_without_obstacles_matches_unshaded_ghi() {
        let g = compute_solar_radiation_grid(80.0, 60.0, 12, 10, 39.9, &[]);
        let dome = tregenza_sky_dome(39.9, 0.2, 0.25);
        assert_eq!(g.cell_kwh_m2.len(), 120);
        assert!((g.mean_kwh_m2 - dome.annual_ghi_kwh_m2).abs() < 2.0);
        assert!((g.max_kwh_m2 - dome.annual_ghi_kwh_m2).abs() < 2.0);
        assert!(g.shaded_ratio < 1e-9);
        assert_eq!(g.heatmap_mesh.triangle_count(), 240);
        assert_eq!(g.heatmap_mesh.vertex_colors.len(), g.heatmap_mesh.positions.len());
        let meta = g.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "Annual Solar Radiation");
        assert_eq!(meta.palette, "turbo");
        assert_eq!(g.heatmap_mesh.name, "Solar_Radiation_Heatmap");
    }

    #[test]
    fn solar_grid_obstacle_shades_and_reports_ratio() {
        let obstacle = box_at(40.0, 20.0, 30.0, 20.0, 25.0);
        let shaded = compute_solar_radiation_grid(80.0, 60.0, 12, 10, 39.9, &[obstacle]);
        let open = compute_solar_radiation_grid(80.0, 60.0, 12, 10, 39.9, &[]);
        assert!(shaded.mean_kwh_m2 < open.mean_kwh_m2);
        assert!(shaded.shaded_ratio > 0.0);
        assert!(shaded.shaded_ratio <= 1.0);
        // Cell underneath the obstacle footprint (center ~(43, 21) inside
        // x 25..55, y 10..30) is strongly shaded.
        assert!(shaded.cell_kwh_m2[3 * 12 + 6] < 0.5 * open.cell_kwh_m2[3 * 12 + 6]);
    }

    #[test]
    fn solar_grid_sanitizes_degenerate_inputs() {
        let g = compute_solar_radiation_grid(0.0, -5.0, 0, 0, 999.0, &[]);
        assert_eq!(g.cols, 1);
        assert_eq!(g.rows, 1);
        assert_eq!(g.cell_kwh_m2.len(), 1);
        assert!(g.cell_kwh_m2[0] >= 0.0);
        assert!(!g.heatmap_mesh.positions.is_empty());
    }

    #[test]
    fn wind_canyon_without_obstacles_is_uniform() {
        let w = compute_wind_canyon(80.0, 60.0, 12, 10, 4.5, 90.0, &[]);
        assert_eq!(w.wind_speeds_ms.len(), 120);
        assert!(w.wind_speeds_ms.iter().all(|&v| (v - 4.5).abs() < 1e-9));
        assert_eq!(w.mean_speed_ms, Some(4.5));
        assert_eq!(w.venturi_peak_ms, Some(4.5));
        assert_eq!(w.comfort_ratio, Some(0.0)); // 4.5 m/s exceeds the 4.0 threshold
        assert_eq!((w.eligible_cells, w.excluded_cells, w.qualifying_cells), (120, 0, 0));
        assert_eq!(w.exterior_mask, vec![true; 120]);
        let meta = w.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "Pedestrian Wind Speed");
        assert_eq!(meta.palette, "viridis");
        assert_eq!(w.heatmap_mesh.vertex_colors.len(), w.heatmap_mesh.positions.len());
    }

    #[test]
    fn wind_canyon_inside_footprint_zero_and_wake_attenuates() {
        // Wind blowing toward +X (90 deg): wake extends east of the box.
        let obstacle = box_at(30.0, 30.0, 20.0, 20.0, 20.0);
        let w = compute_wind_canyon(80.0, 60.0, 16, 12, 6.0, 90.0, &[obstacle]);
        // Cell well inside the footprint.
        let inside_idx = 6 * 16 + 6; // center ~(32.5, 32.5)
        assert_eq!(w.wind_speeds_ms[inside_idx], 0.0);
        assert!(!w.exterior_mask[inside_idx]);
        // Cell east of the box, within 2.5*height wake, same lane.
        let wake_idx = 6 * 16 + 10; // center ~(52.5, 32.5)
        assert!(w.wind_speeds_ms[wake_idx] < 6.0, "wake={}", w.wind_speeds_ms[wake_idx]);
        assert!(w.wind_speeds_ms[wake_idx] > 0.0);
        // Far upwind cell is unattenuated.
        let up_idx = 6 * 16 + 1;
        assert!((w.wind_speeds_ms[up_idx] - 6.0).abs() < 1e-9);
        let ratio = w.comfort_ratio.unwrap();
        assert!(ratio > 0.0 && ratio < 1.0);
    }

    #[test]
    fn wind_canyon_footprints_do_not_count_as_comfortable() {
        let obstacle = box_at(40.0, 40.0, 20.0, 20.0, 20.0);
        let w = compute_wind_canyon(80.0, 80.0, 16, 16, 6.0, 90.0, &[obstacle]);
        assert_eq!(w.wind_speeds_ms.len(), 256);
        assert_eq!((w.eligible_cells, w.excluded_cells, w.qualifying_cells), (240, 16, 24));
        assert_eq!(w.comfort_ratio, Some(0.1));
        let mut outside_sum = 0.0;
        for (i, &speed) in w.wind_speeds_ms.iter().enumerate() {
            let masked = (6..10).contains(&(i % 16)) && (6..10).contains(&(i / 16));
            assert_eq!(w.exterior_mask[i], !masked);
            if masked {
                assert_eq!(speed, 0.0);
            } else {
                outside_sum += speed;
            }
        }
        assert_eq!(w.mean_speed_ms, Some(outside_sum / 240.0));
    }

    #[test]
    fn wind_canyon_no_exterior_is_not_the_same_as_calm_exterior() {
        let cover = box_at(40.0, 40.0, 80.0, 80.0, 20.0);
        let no_exterior = compute_wind_canyon(80.0, 80.0, 16, 16, 6.0, 90.0, &[cover]);
        assert_eq!(no_exterior.wind_speeds_ms, vec![0.0; 256]);
        assert_eq!(no_exterior.exterior_mask, vec![false; 256]);
        assert_eq!(no_exterior.heatmap_mesh.heatmap_meta.as_ref().unwrap().title,
            "Pedestrian Wind Speed (no exterior samples)");
        assert_eq!((no_exterior.eligible_cells, no_exterior.excluded_cells, no_exterior.qualifying_cells), (0, 256, 0));
        assert_eq!((no_exterior.mean_speed_ms, no_exterior.venturi_peak_ms, no_exterior.comfort_ratio), (None, None, None));

        let partial = box_at(40.0, 40.0, 20.0, 20.0, 20.0);
        let calm = compute_wind_canyon(80.0, 80.0, 16, 16, 0.0, 90.0, &[partial]);
        assert_eq!(calm.wind_speeds_ms, no_exterior.wind_speeds_ms);
        assert_eq!((calm.eligible_cells, calm.excluded_cells, calm.qualifying_cells), (240, 16, 240));
        assert_eq!((calm.mean_speed_ms, calm.venturi_peak_ms, calm.comfort_ratio), (Some(0.0), Some(0.0), Some(1.0)));
    }

    #[test]
    fn wind_canyon_venturi_between_close_tall_buildings() {
        // Two tall slabs separated by a narrow lateral gap.
        let a = box_at(40.0, 22.0, 16.0, 12.0, 30.0);
        let b = box_at(40.0, 38.0, 16.0, 12.0, 30.0);
        let single = compute_wind_canyon(80.0, 60.0, 16, 12, 5.0, 90.0, &[a.clone()]);
        let paired = compute_wind_canyon(80.0, 60.0, 16, 12, 5.0, 90.0, &[a, b]);
        let peak = paired.venturi_peak_ms.unwrap();
        assert!(peak > 5.0 * 1.15, "peak={peak}");
        assert!(peak <= 5.0 * 1.55 + 1e-9);
        assert!(paired.venturi_peak_ms > single.venturi_peak_ms);
    }

    #[test]
    fn utci_empty_inputs_report_zeroes() {
        let r = compute_utci_comfort(28.0, 55.0, &[], &[]);
        assert!(r.utci_c.is_empty());
        assert!(r.mean_utci_c.abs() < 1e-9);
        assert!(r.comfortable_ratio.abs() < 1e-9);
    }

    #[test]
    fn utci_mild_conditions_are_comfortable() {
        let r = compute_utci_comfort(20.0, 50.0, &[2.0, 2.0, 2.0], &[800.0, 1000.0, 600.0]);
        assert_eq!(r.utci_c.len(), 3);
        assert!(r.comfortable_ratio > 0.5, "{:?}", r.utci_c);
        assert!(r.mean_utci_c > 9.0 && r.mean_utci_c < 26.0 + 6.0);
    }

    #[test]
    fn utci_solar_increases_and_wind_cools() {
        let shaded = compute_utci_comfort(28.0, 55.0, &[0.5], &[0.0]).utci_c[0];
        let sunny = compute_utci_comfort(28.0, 55.0, &[0.5], &[1800.0]).utci_c[0];
        let windy = compute_utci_comfort(28.0, 55.0, &[12.0], &[1800.0]).utci_c[0];
        assert!(sunny > shaded);
        assert!(windy < sunny);
        assert!(sunny > 26.0);
    }

    #[test]
    fn utci_humidity_and_clamping_stay_finite() {
        let dry = compute_utci_comfort(32.0, 10.0, &[100.0], &[f64::NAN]);
        let humid = compute_utci_comfort(32.0, 100.0, &[100.0], &[f64::NAN]);
        assert!(dry.utci_c[0].is_finite() && humid.utci_c[0].is_finite());
        assert!(humid.utci_c[0] > dry.utci_c[0]);
    }

    #[test]
    fn courtyard_defaults_achieve_far_and_pv() {
        let c = generate_solar_courtyard(100.0, 80.0, 2.6, 39.9, 0.45);
        assert!(!c.mesh.positions.is_empty());
        assert!(c.mesh.triangle_count() > 100);
        assert!((c.achieved_far - 2.6).abs() < 0.5, "far={}", c.achieved_far);
        assert!(c.courtyard_sun_hours > 0.0 && c.courtyard_sun_hours <= 4380.0);
        assert!(c.annual_pv_yield_mwh > 100.0, "pv={}", c.annual_pv_yield_mwh);
        assert!(c.mean_solar_kwh_m2 > 0.0);
        let meta = c.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "Annual Solar Radiation");
        assert_eq!(meta.palette, "turbo");
    }

    #[test]
    fn courtyard_south_wing_steps_down_in_northern_hemisphere() {
        let north_hemi = generate_solar_courtyard(100.0, 80.0, 2.2, 39.9, 0.45);
        let south_hemi = generate_solar_courtyard(100.0, 80.0, 2.2, -33.9, 0.45);
        let roof_z = |res: &SolarCourtyardResult, y_low: bool| {
            res.mesh
                .positions
                .iter()
                .filter(|p| {
                    // Wing boxes span the full site width, so their
                    // vertices sit at x=0 / x=site_w; selecting by y
                    // alone identifies the south / north wing roofs.
                    if y_low {
                        p[1] < 12.0
                    } else {
                        p[1] > 68.0
                    }
                })
                .map(|p| p[2] as f64)
                .fold(0.0f64, f64::max)
        };
        // Northern: south roof well below north roof.
        assert!(roof_z(&north_hemi, true) < roof_z(&north_hemi, false) * 0.75);
        // Southern: reversed.
        assert!(roof_z(&south_hemi, true) > roof_z(&south_hemi, false) * 1.3);
    }

    #[test]
    fn courtyard_sanitizes_inputs() {
        let c = generate_solar_courtyard(0.0, f64::NAN, -1.0, 999.0, 5.0);
        assert!(c.achieved_far.is_finite() && c.achieved_far > 0.0);
        assert!(c.annual_pv_yield_mwh.is_finite());
        assert!(!c.mesh.positions.is_empty());
    }

    #[test]
    fn streamlines_count_clamped_and_bend_around_obstacle() {
        let obstacle = box_at(40.0, 30.0, 20.0, 20.0, 24.0);
        let (mesh, curves) = generate_wind_streamlines(80.0, 60.0, 90.0, 4.5, 9, &[obstacle]);
        assert_eq!(curves.len(), 9);
        assert!(mesh.triangle_count() > 0);
        assert_eq!(mesh.vertex_colors.len(), mesh.positions.len());
        let meta = mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "Wind Streamline Velocity");
        assert_eq!(meta.palette, "viridis");
        // No curve point lies inside the obstacle footprint (30..50, 20..40).
        for curve in &curves {
            assert!(curve.points.len() >= 3);
            for p in &curve.points {
                let inside = p.x > 31.0 && p.x < 49.0 && p.y > 21.0 && p.y < 39.0;
                assert!(!inside, "point {p:?} inside footprint");
                assert!((p.z - 2.5).abs() < 1e-9);
            }
        }
        // At least one streamline visibly deflects in y around the box.
        let deflects = curves.iter().any(|c| {
            c.points
                .iter()
                .any(|p| p.x > 28.0 && p.x < 52.0 && (p.y - 30.0).abs() > 4.0)
        });
        assert!(deflects);
        let clamped = generate_wind_streamlines(80.0, 60.0, 90.0, 4.5, 100, &[]);
        assert_eq!(clamped.1.len(), 24);
    }

    #[test]
    fn streamlines_without_obstacles_flow_east_for_90_deg() {
        let (_mesh, curves) = generate_wind_streamlines(80.0, 60.0, 90.0, 4.5, 5, &[]);
        assert_eq!(curves.len(), 5);
        for curve in &curves {
            let first = &curve.points[0];
            let last = &curve.points[curve.points.len() - 1];
            assert!(last.x > first.x + 40.0);
            assert!((last.y - first.y).abs() < 2.0);
        }
    }
}
