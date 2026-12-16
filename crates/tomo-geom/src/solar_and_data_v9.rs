//! Pure-Rust solar position and Grasshopper-style list operators.
//!
//! Solar model: a compact analytical approximation using the day of
//! year to derive the solar declination, the standard altitude
//! equation, and azimuth clockwise from north. Sunrise / sunset /
//! daylight come from `cos(H0) = -tan(phi) * tan(delta)` with the
//! cosine clamped so polar day and polar night saturate cleanly to
//! 24 h and 0 h of daylight.
//!
//! List helpers mirror the Grasshopper Cull Pattern / Dispatch /
//! Shift List / Weave / Jitter / SubList components on plain slices.

use crate::Vec3;

/// Solar position for one place, date and solar hour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolarPosition {
    pub azimuth_deg: f64,
    pub altitude_deg: f64,
    pub sun_dir: Vec3,
    pub sunrise_hour: f64,
    pub sunset_hour: f64,
    pub daylight_hours: f64,
}

fn day_of_year(month: u32, day: u32) -> f64 {
    const DAYS_IN_MONTH: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let month = month.clamp(1, 12);
    let day = day.clamp(1, DAYS_IN_MONTH[(month - 1) as usize]);
    let before: u32 = DAYS_IN_MONTH[..(month - 1) as usize].iter().sum();
    (before + day).clamp(1, 365) as f64
}

/// Compute the solar position for `latitude_deg` on `month`/`day`
/// (non-leap calendar) at `solar_hour`, with true north rotated by
/// `north_angle_deg` applied to `sun_dir` only.
///
/// `azimuth_deg` is clockwise from (true) north in `[0, 360)`;
/// `sun_dir` points toward the sun in Rhino Z-up coordinates
/// (`+X` east, `+Y` north, `+Z` up before the north rotation).
pub fn compute_solar_position(
    latitude_deg: f64,
    month: u32,
    day: u32,
    solar_hour: f64,
    north_angle_deg: f64,
) -> SolarPosition {
    let latitude_deg = if latitude_deg.is_finite() {
        latitude_deg.clamp(-90.0, 90.0)
    } else {
        0.0
    };
    let solar_hour = if solar_hour.is_finite() { solar_hour } else { 12.0 };
    let north_angle_deg = if north_angle_deg.is_finite() {
        north_angle_deg
    } else {
        0.0
    };

    let n = day_of_year(month, day);
    // Declination in degrees, then radians for the trig below.
    let delta_deg = 23.44 * (360.0 / 365.0 * (n - 81.0)).to_radians().sin();
    let phi = latitude_deg.to_radians();
    let delta = delta_deg.to_radians();
    let hour_angle_deg = 15.0 * (solar_hour - 12.0);
    let h = hour_angle_deg.to_radians();

    // Unit vector toward the sun in local east / north / up axes.
    let east = -delta.cos() * h.sin();
    let north = delta.sin() * phi.cos() - delta.cos() * phi.sin() * h.cos();
    let up = (phi.sin() * delta.sin() + phi.cos() * delta.cos() * h.cos()).clamp(-1.0, 1.0);

    let altitude_deg = up.asin().to_degrees();
    let azimuth_raw = east.atan2(north).to_degrees();
    let azimuth_deg = ((azimuth_raw % 360.0) + 360.0) % 360.0;

    let az_rad = (azimuth_deg + north_angle_deg).to_radians();
    let alt_rad = altitude_deg.to_radians();
    let sun_dir = Vec3::new(
        alt_rad.cos() * az_rad.sin(),
        alt_rad.cos() * az_rad.cos(),
        alt_rad.sin(),
    )
    .normalize();

    // Sunrise / sunset from cos(H0) = -tan(phi) * tan(delta).
    let cos_h0_raw = -(phi.tan() * delta.tan());
    // Clamping saturates polar day (H0 = 180 deg -> 24 h) and polar
    // night (H0 = 0 deg -> 0 h) cleanly.
    let cos_h0 = if cos_h0_raw.is_finite() {
        cos_h0_raw.clamp(-1.0, 1.0)
    } else {
        1.0
    };
    let h0_deg = cos_h0.acos().to_degrees();
    let half_day = h0_deg / 15.0;
    let daylight_hours = (2.0 * half_day).clamp(0.0, 24.0);
    let sunrise_hour = (12.0 - half_day).clamp(0.0, 24.0);
    let sunset_hour = (12.0 + half_day).clamp(0.0, 24.0);

    SolarPosition {
        azimuth_deg,
        altitude_deg,
        sun_dir,
        sunrise_hour,
        sunset_hour,
        daylight_hours,
    }
}

/// Parse a Grasshopper bool pattern such as `"1,0,1"`, `"true,false"`
/// or `"T,F"`. Separators are commas, semicolons and whitespace.
/// Recognised tokens (case-insensitive) are `1`/`true`/`t`/`yes`/`y`
/// (true) and `0`/`false`/`f`/`no`/`n` (false); any other numeric
/// token is true when non-zero. Unrecognised tokens are skipped and
/// an empty result defaults to `[true]`.
pub fn parse_bool_pattern(pattern: &str) -> Vec<bool> {
    let mut values = Vec::new();
    for token in pattern.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let token = token
            .trim()
            .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')' || c == '"' || c == '\'');
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        let value = match lower.as_str() {
            "1" | "true" | "t" | "yes" | "y" => Some(true),
            "0" | "false" | "f" | "no" | "n" => Some(false),
            _ => token.parse::<f64>().ok().map(|v| v != 0.0),
        };
        if let Some(value) = value {
            values.push(value);
        }
    }
    if values.is_empty() {
        vec![true]
    } else {
        values
    }
}

fn pattern_value(pattern: &[bool], index: usize) -> bool {
    if pattern.is_empty() {
        true
    } else {
        pattern[index % pattern.len()]
    }
}

/// Keep the items whose (cycling) pattern entry is true.
pub fn cull_by_pattern<T: Clone>(items: &[T], pattern: &[bool]) -> Vec<T> {
    items
        .iter()
        .enumerate()
        .filter(|(i, _)| pattern_value(pattern, *i))
        .map(|(_, item)| item.clone())
        .collect()
}

/// Split items into `(true-pattern items, false-pattern items)`,
/// cycling the pattern.
pub fn dispatch_by_pattern<T: Clone>(items: &[T], pattern: &[bool]) -> (Vec<T>, Vec<T>) {
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if pattern_value(pattern, i) {
            a.push(item.clone());
        } else {
            b.push(item.clone());
        }
    }
    (a, b)
}

/// Shift a list by `offset` items.
///
/// A positive offset moves the head of the list to the tail
/// (`offset = 1` turns `[a, b, c]` into `[b, c, a]`) and a negative
/// offset does the reverse. With `wrap` the shift cycles; without
/// it the items shifted off the end are dropped (no filler can be
/// synthesised for a generic `T`), so the result shortens.
pub fn shift_list<T: Clone>(items: &[T], offset: isize, wrap: bool) -> Vec<T> {
    let n = items.len();
    if n == 0 {
        return Vec::new();
    }
    if wrap {
        let start = (offset.rem_euclid(n as isize)) as usize;
        items[start..].iter().chain(&items[..start]).cloned().collect()
    } else if offset >= 0 {
        let start = (offset as usize).min(n);
        items[start..].to_vec()
    } else {
        let keep = n.saturating_sub((-offset) as usize);
        items[..keep].to_vec()
    }
}

/// Weave two lists according to a `0`/`1` pattern: a `0` entry takes
/// the next item of `a`, any other entry the next item of `b`
/// (indices advance independently per list, pattern cycles). When
/// one list is exhausted its slots take the other list's next item,
/// so every item of both lists appears exactly once. An empty
/// pattern defaults to alternating `[0, 1]`.
pub fn weave_lists<T: Clone>(a: &[T], b: &[T], pattern: &[usize]) -> Vec<T> {
    let default_pattern = [0usize, 1];
    let pattern = if pattern.is_empty() { &default_pattern } else { pattern };
    let mut result = Vec::with_capacity(a.len() + b.len());
    let mut ia = 0usize;
    let mut ib = 0usize;
    let mut step = 0usize;
    while ia < a.len() || ib < b.len() {
        let take_a = pattern[step % pattern.len()] == 0;
        step += 1;
        if take_a {
            if ia < a.len() {
                result.push(a[ia].clone());
                ia += 1;
            } else {
                result.push(b[ib].clone());
                ib += 1;
            }
        } else if ib < b.len() {
            result.push(b[ib].clone());
            ib += 1;
        } else {
            result.push(a[ia].clone());
            ia += 1;
        }
    }
    result
}

/// Deterministically "jitter" list order: each item gets the key
/// `i + strength * N * rand(-0.5..0.5)` from a seeded xorshift64
/// generator and the items are sorted by that key (stable for
/// ties). `strength = 0` is the identity permutation; larger
/// strengths shuffle more aggressively. The same seed always
/// produces the same order.
pub fn jitter_list<T: Clone>(items: &[T], strength: f64, seed: u64) -> Vec<T> {
    let n = items.len();
    if n <= 1 {
        return items.to_vec();
    }
    let strength = if strength.is_finite() { strength } else { 0.0 };
    let mut state = if seed == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        seed
    };
    let next_centered = move |state: &mut u64| -> f64 {
        // xorshift64*
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        let out = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        let unit = (out >> 11) as f64 / (1u64 << 53) as f64;
        unit - 0.5
    };
    let mut keyed: Vec<(f64, usize)> = Vec::with_capacity(n);
    for i in 0..n {
        let rand = next_centered(&mut state);
        let key = i as f64 + strength * n as f64 * rand;
        keyed.push((key, i));
    }
    keyed.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    keyed.iter().map(|&(_, i)| items[i].clone()).collect()
}

/// Take the sub-list `items[start..end]` (end exclusive, both
/// clamped to the list bounds; empty when `start >= end` after
/// clamping), optionally reversed.
pub fn sub_list<T: Clone>(items: &[T], start: usize, end: usize, reverse: bool) -> Vec<T> {
    let start = start.min(items.len());
    let end = end.min(items.len());
    if start >= end {
        return Vec::new();
    }
    let mut result: Vec<T> = items[start..end].to_vec();
    if reverse {
        result.reverse();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "expected {a} ~= {b}");
    }

    fn approx_tol(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "expected {a} ~= {b} within {tol}");
    }

    #[test]
    fn solar_equinox_noon_at_equator_is_overhead() {
        // Day 81: declination 0; equator at noon -> sun at zenith.
        let pos = compute_solar_position(0.0, 3, 22, 12.0, 0.0);
        approx_tol(pos.altitude_deg, 90.0, 1e-6);
        approx(pos.sun_dir.z, 1.0);
        approx_tol(pos.daylight_hours, 12.0, 1e-9);
        approx(pos.sunrise_hour, 6.0);
        approx(pos.sunset_hour, 18.0);
    }

    #[test]
    fn solar_beijing_summer_noon_south_and_long_day() {
        let pos = compute_solar_position(39.9, 6, 21, 12.0, 0.0);
        // Noon sun in the south (azimuth ~180), high but not overhead.
        approx_tol(pos.azimuth_deg, 180.0, 1e-6);
        assert!(pos.altitude_deg > 70.0 && pos.altitude_deg < 75.0, "{pos:?}");
        assert!(pos.daylight_hours > 14.0 && pos.daylight_hours < 15.5, "{pos:?}");
        assert!(pos.sunrise_hour < 6.0 && pos.sunset_hour > 18.0, "{pos:?}");
        approx(pos.sunrise_hour + pos.sunset_hour, 24.0);
        assert!(pos.sun_dir.y < 0.0, "noon sun must be southern: {pos:?}");
        assert!(pos.sun_dir.z > 0.9, "{pos:?}");
    }

    #[test]
    fn solar_beijing_winter_short_day_low_sun() {
        let pos = compute_solar_position(39.9, 12, 21, 12.0, 0.0);
        assert!(pos.daylight_hours > 9.0 && pos.daylight_hours < 10.0, "{pos:?}");
        assert!(pos.altitude_deg > 24.0 && pos.altitude_deg < 28.0, "{pos:?}");
        approx_tol(pos.azimuth_deg, 180.0, 1e-6);
    }

    #[test]
    fn solar_morning_east_evening_west() {
        let morning = compute_solar_position(39.9, 6, 21, 8.0, 0.0);
        assert!(morning.azimuth_deg > 45.0 && morning.azimuth_deg < 135.0, "{morning:?}");
        assert!(morning.sun_dir.x > 0.0, "morning sun in east: {morning:?}");
        let evening = compute_solar_position(39.9, 6, 21, 17.0, 0.0);
        assert!(evening.azimuth_deg > 225.0 && evening.azimuth_deg < 315.0, "{evening:?}");
        assert!(evening.sun_dir.x < 0.0, "summer evening sun in west: {evening:?}");
    }

    #[test]
    fn solar_sun_dir_is_unit_and_matches_altitude() {
        for (lat, month, day, hour) in [(0.0, 1, 15, 9.0), (51.5, 9, 1, 15.0), (-33.9, 6, 21, 10.0)] {
            let pos = compute_solar_position(lat, month, day, hour, 0.0);
            approx_tol(pos.sun_dir.length(), 1.0, 1e-9);
            approx(pos.sun_dir.z, pos.altitude_deg.to_radians().sin());
            assert!((0.0..360.0).contains(&pos.azimuth_deg), "{pos:?}");
        }
    }

    #[test]
    fn solar_north_angle_rotates_sun_dir_not_azimuth() {
        let base = compute_solar_position(39.9, 6, 21, 12.0, 0.0);
        let rotated = compute_solar_position(39.9, 6, 21, 12.0, 90.0);
        approx(base.azimuth_deg, rotated.azimuth_deg);
        approx(base.altitude_deg, rotated.altitude_deg);
        // Azimuth 180 + 90 = 270 -> direction toward -X at noon.
        assert!(rotated.sun_dir.x < -0.25, "{rotated:?}");
        approx(rotated.sun_dir.z, base.sun_dir.z);
        approx_tol(base.sun_dir.length(), 1.0, 1e-12);
    }

    #[test]
    fn solar_polar_day_and_night_saturate() {
        // North pole in June: polar day, 24 h daylight.
        let day = compute_solar_position(90.0, 6, 21, 12.0, 0.0);
        approx(day.daylight_hours, 24.0);
        approx(day.sunrise_hour, 0.0);
        approx(day.sunset_hour, 24.0);
        // North pole in December: polar night, 0 h daylight.
        let night = compute_solar_position(90.0, 12, 21, 12.0, 0.0);
        approx(night.daylight_hours, 0.0);
        approx(night.sunset_hour - night.sunrise_hour, 0.0);
        assert!(night.altitude_deg < 0.0, "{night:?}");
        // South pole flips the seasons.
        approx(compute_solar_position(-90.0, 12, 21, 12.0, 0.0).daylight_hours, 24.0);
        approx(compute_solar_position(-90.0, 6, 21, 12.0, 0.0).daylight_hours, 0.0);
    }

    #[test]
    fn solar_out_of_range_inputs_are_clamped() {
        let a = compute_solar_position(39.9, 13, 99, 12.0, 0.0);
        let b = compute_solar_position(39.9, 12, 31, 12.0, 0.0);
        approx(a.altitude_deg, b.altitude_deg);
        assert!(a.azimuth_deg.is_finite() && a.sun_dir.length() > 0.0);
        let nan = compute_solar_position(f64::NAN, 0, 0, f64::NAN, f64::NAN);
        assert!(nan.sun_dir.x.is_finite() && nan.daylight_hours.is_finite());
    }

    #[test]
    fn parse_bool_pattern_numeric() {
        assert_eq!(parse_bool_pattern("1,0,1"), vec![true, false, true]);
        assert_eq!(parse_bool_pattern("1 0;1,0"), vec![true, false, true, false]);
        assert_eq!(parse_bool_pattern(" 1 , 0 "), vec![true, false]);
    }

    #[test]
    fn parse_bool_pattern_words() {
        assert_eq!(parse_bool_pattern("true,false"), vec![true, false]);
        assert_eq!(parse_bool_pattern("T,F"), vec![true, false]);
        assert_eq!(parse_bool_pattern("True TRUE false"), vec![true, true, false]);
        assert_eq!(parse_bool_pattern("yes,no"), vec![true, false]);
    }

    #[test]
    fn parse_bool_pattern_empty_defaults_true() {
        assert_eq!(parse_bool_pattern(""), vec![true]);
        assert_eq!(parse_bool_pattern("  ,;  "), vec![true]);
        assert_eq!(parse_bool_pattern("bogus"), vec![true]);
    }

    #[test]
    fn cull_by_pattern_cycles() {
        let items = vec![10, 20, 30, 40, 50];
        assert_eq!(cull_by_pattern(&items, &[true, false]), vec![10, 30, 50]);
        assert_eq!(cull_by_pattern(&items, &[false]), Vec::<i32>::new());
        assert_eq!(cull_by_pattern(&items, &[true]), items);
        assert_eq!(cull_by_pattern(&items, &[]), items);
        assert_eq!(cull_by_pattern::<i32>(&[], &[true]), Vec::<i32>::new());
    }

    #[test]
    fn dispatch_by_pattern_splits() {
        let items = vec!["a", "b", "c", "d"];
        let (a, b) = dispatch_by_pattern(&items, &[true, false, true, false]);
        assert_eq!(a, vec!["a", "c"]);
        assert_eq!(b, vec!["b", "d"]);
        let (a, b) = dispatch_by_pattern(&items, &[false]);
        assert!(a.is_empty());
        assert_eq!(b, items);
        let (a, b) = dispatch_by_pattern(&items, &[]);
        assert_eq!(a, items);
        assert!(b.is_empty());
    }

    #[test]
    fn shift_list_wrap_rotates() {
        let items = vec![1, 2, 3, 4];
        assert_eq!(shift_list(&items, 1, true), vec![2, 3, 4, 1]);
        assert_eq!(shift_list(&items, -1, true), vec![4, 1, 2, 3]);
        assert_eq!(shift_list(&items, 4, true), items);
        assert_eq!(shift_list(&items, 5, true), vec![2, 3, 4, 1]);
        assert_eq!(shift_list(&items, 0, true), items);
    }

    #[test]
    fn shift_list_no_wrap_drops() {
        let items = vec![1, 2, 3, 4];
        assert_eq!(shift_list(&items, 1, false), vec![2, 3, 4]);
        assert_eq!(shift_list(&items, -2, false), vec![1, 2]);
        assert_eq!(shift_list(&items, 99, false), Vec::<i32>::new());
        assert_eq!(shift_list(&items, -99, false), Vec::<i32>::new());
        assert_eq!(shift_list::<i32>(&[], 3, true), Vec::<i32>::new());
    }

    #[test]
    fn weave_lists_alternates() {
        let a = vec![1, 3, 5];
        let b = vec![2, 4, 6];
        assert_eq!(weave_lists(&a, &b, &[0, 1]), vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(weave_lists(&a, &b, &[0, 0, 1]), vec![1, 3, 2, 5, 4, 6]);
        assert_eq!(weave_lists(&a, &b, &[]), vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn weave_lists_uneven_preserves_all_items() {
        let a = vec![1, 2, 3, 4];
        let b = vec![9];
        let woven = weave_lists(&a, &b, &[0, 1]);
        assert_eq!(woven.len(), 5);
        assert_eq!(woven[..2], [1, 9]);
        let mut sorted = woven.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![1, 2, 3, 4, 9]);
        assert_eq!(weave_lists(&a, &[], &[1]), a);
        assert_eq!(weave_lists::<i32>(&[], &[], &[0, 1]), Vec::<i32>::new());
    }

    #[test]
    fn jitter_list_zero_strength_is_identity() {
        let items: Vec<i32> = (0..20).collect();
        assert_eq!(jitter_list(&items, 0.0, 42), items);
        assert_eq!(jitter_list(&items, f64::NAN, 42), items);
    }

    #[test]
    fn jitter_list_is_deterministic_permutation() {
        let items: Vec<i32> = (0..20).collect();
        let a = jitter_list(&items, 0.5, 42);
        let b = jitter_list(&items, 0.5, 42);
        assert_eq!(a, b);
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, items);
        assert_ne!(a, items, "strength 0.5 with seed 42 should shuffle 20 items");
        let c = jitter_list(&items, 0.5, 7);
        assert_ne!(a, c, "different seeds should generally differ");
        assert_eq!(jitter_list::<i32>(&[], 1.0, 42), Vec::<i32>::new());
        assert_eq!(jitter_list(&[5], 1.0, 42), vec![5]);
    }

    #[test]
    fn jitter_list_strong_shuffles_more_than_weak() {
        let items: Vec<i32> = (0..40).collect();
        let displacement = |list: &[i32]| -> i32 {
            list.iter()
                .enumerate()
                .map(|(pos, v)| (pos as i32 - *v).abs())
                .sum()
        };
        let weak = jitter_list(&items, 0.05, 3);
        let strong = jitter_list(&items, 2.0, 3);
        assert!(displacement(&strong) > displacement(&weak));
    }

    #[test]
    fn sub_list_slices_and_clamps() {
        let items = vec![1, 2, 3, 4, 5];
        assert_eq!(sub_list(&items, 1, 4, false), vec![2, 3, 4]);
        assert_eq!(sub_list(&items, 0, 5, false), items);
        assert_eq!(sub_list(&items, 3, 99, false), vec![4, 5]);
        assert_eq!(sub_list(&items, 4, 2, false), Vec::<i32>::new());
        assert_eq!(sub_list(&items, 9, 20, false), Vec::<i32>::new());
    }

    #[test]
    fn sub_list_reverse() {
        let items = vec![1, 2, 3, 4, 5];
        assert_eq!(sub_list(&items, 0, 5, true), vec![5, 4, 3, 2, 1]);
        assert_eq!(sub_list(&items, 1, 3, true), vec![3, 2]);
    }
}
