/** Scene-only presentation controls. Nothing here mutates the native document. */
use super::sky_scene::{self, SkySettings};
use crate::scene::CliResult;
use serde::{Deserialize, Serialize};
use tomo_geom::Vec3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub(crate) struct SceneRenderOptions {
    pub sun: Option<SunLight>,
    pub camera: Option<CameraScene>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sky: Option<SkySettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud_light: Option<CloudLight>,
}

/// Uniform approximate atmospheric attenuation, not geometric cloud shadows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct CloudLight {
    reference_world_m: [f64; 3],
    transmission: f64,
    unattenuated_direct_intensity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct SolarSite {
    pub latitude: f64,
    pub longitude: f64,
    pub utc: f64,
    pub north: f64,
    pub date: [i32; 3],
    pub minutes: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct SunLight {
    /// Unit direction from scene geometry toward the sun, in model Z-up world.
    pub direction: Vec3,
    pub altitude_deg: f64,
    pub bearing_deg: f64,
    pub site: Option<SolarSite>,
    /// Direct daylight intensity; zero below the geometric horizon.
    pub intensity: f64,
    pub ambient: f64,
    pub shadows: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct CameraScene {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    /// Vertical field of view, not a fit-to-bounds operation.
    pub fov_deg: f64,
    pub near_m: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneInput {
    schema: String,
    sun: Option<SunInput>,
    camera: Option<CameraInput>,
    sky: Option<SkySettings>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum SunInput {
    Geographic(GeographicSun),
    Directional(DirectionalSun),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GeographicSun {
    latitude: f64,
    longitude: f64,
    utc: f64,
    north: f64,
    date: String,
    time: String,
    #[serde(default = "default_intensity")]
    intensity: f64,
    #[serde(default = "default_ambient")]
    ambient: f64,
    #[serde(default = "default_shadows")]
    shadows: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectionalSun {
    direction: [f64; 3],
    #[serde(default = "default_intensity")]
    intensity: f64,
    #[serde(default = "default_ambient")]
    ambient: f64,
    #[serde(default = "default_shadows")]
    shadows: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraInput {
    eye: [f64; 3],
    target: [f64; 3],
    #[serde(default = "world_up")]
    up: [f64; 3],
    #[serde(default = "default_fov")]
    fov_deg: f64,
    #[serde(default = "default_near")]
    near_m: f64,
}
fn default_intensity() -> f64 {
    1.0
}
fn default_ambient() -> f64 {
    0.25
}
fn default_shadows() -> bool {
    true
}
fn world_up() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}
fn default_fov() -> f64 {
    45.0
}
fn default_near() -> f64 {
    0.05
}
fn point([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}
fn invalid(reason: &str) -> String {
    format!("render scene: {reason}")
}

impl SceneRenderOptions {
    pub(crate) fn parse(input: &str) -> CliResult<Self> {
        let raw: SceneInput = serde_json::from_str(input)
            .map_err(|e| invalid(&format!("invalid scene JSON: {e}")))?;
        if raw.schema != "tomo.render-scene/1" {
            return Err(invalid("expected schema tomo.render-scene/1"));
        }
        let mut sun = raw.sun.map(SunInput::resolve).transpose()?;
        let camera = raw.camera.map(CameraInput::resolve).transpose()?;
        let sky = raw.sky.map(SkySettings::validate).transpose()?;
        if sun.is_none() && camera.is_none() && sky.is_none() {
            return Err(invalid("provide sun, camera or sky settings"));
        }
        // Uniform direct-light attenuation from the actual weather field at a
        // fixed world reference (not the camera and not a fake cloud caster).
        // Ambient remains an authored diffuse term, as with desktop.
        let cloud_light = sky.zip(sun.as_mut()).map(|(sky, light)| {
            let reference = Vec3::zero();
            let transmission =
                sky_scene::sample(sky, light.direction, reference, Some(light.direction))
                    .transmission;
            let proof = CloudLight {
                reference_world_m: [0., 0., 0.],
                transmission,
                unattenuated_direct_intensity: light.intensity,
            };
            light.intensity *= transmission;
            light.shadows &= light.intensity > 0.;
            proof
        });
        Ok(Self {
            sun,
            camera,
            sky,
            cloud_light,
        })
    }
}

impl CameraInput {
    fn resolve(self) -> CliResult<CameraScene> {
        let (eye, target, up) = (
            point(self.eye),
            point(self.target),
            point(self.up).normalize(),
        );
        let forward = (target - eye).normalize();
        if forward == Vec3::zero() || up == Vec3::zero() || forward.cross(up).length() < 1e-10 {
            return Err(invalid(
                "camera requires distinct eye/target and nonparallel up",
            ));
        }
        if !(0.0 < self.fov_deg
            && self.fov_deg < 180.0
            && self.fov_deg.is_finite()
            && self.near_m > 0.0
            && self.near_m.is_finite())
        {
            return Err(invalid(
                "camera needs finite vertical fov in (0,180) and positive near_m",
            ));
        }
        Ok(CameraScene {
            eye,
            target,
            up,
            fov_deg: self.fov_deg,
            near_m: self.near_m,
        })
    }
}

impl SunInput {
    fn resolve(self) -> CliResult<SunLight> {
        let (direction, altitude_deg, bearing_deg, site, requested, ambient, shadows) = match self {
            SunInput::Geographic(s) => {
                if !(-90.0..=90.0).contains(&s.latitude)
                    || !(-180.0..=180.0).contains(&s.longitude)
                    || !(-14.0..=14.0).contains(&s.utc)
                    || !s.north.is_finite()
                {
                    return Err(invalid(
                        "sun latitude/longitude/UTC offset/north is invalid",
                    ));
                }
                let site = SolarSite {
                    latitude: s.latitude,
                    longitude: s.longitude,
                    utc: s.utc,
                    north: s.north,
                    date: parse_date(&s.date)?,
                    minutes: parse_time(&s.time)?,
                };
                let (dir, alt, bearing) = civil_sun(site);
                (
                    dir,
                    alt,
                    bearing,
                    Some(site),
                    s.intensity,
                    s.ambient,
                    s.shadows,
                )
            }
            SunInput::Directional(s) => {
                let dir = point(s.direction).normalize();
                if dir == Vec3::zero() {
                    return Err(invalid("sun direction requires a nonzero vector"));
                }
                let altitude = dir.z.atan2(dir.x.hypot(dir.y)).to_degrees();
                let bearing = dir.x.atan2(dir.y).to_degrees().rem_euclid(360.0);
                (
                    dir,
                    altitude,
                    bearing,
                    None,
                    s.intensity,
                    s.ambient,
                    s.shadows,
                )
            }
        };
        if !requested.is_finite() || requested < 0.0 || !(0.0..=1.0).contains(&ambient) {
            return Err(invalid(
                "sun requires nonnegative intensity and ambient in 0..1",
            ));
        }
        let intensity = if altitude_deg > 0.0 { requested } else { 0.0 };
        Ok(SunLight {
            direction,
            altitude_deg,
            bearing_deg,
            site,
            intensity,
            ambient,
            shadows: shadows && intensity > 0.0,
        })
    }
}

fn parse_date(s: &str) -> CliResult<[i32; 3]> {
    let invalid_date = || invalid("sun date must be a valid Gregorian YYYY-MM-DD");
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return Err(invalid_date());
    }
    let year = s[0..4].parse::<i32>().map_err(|_| invalid_date())?;
    let month = s[5..7].parse::<i32>().map_err(|_| invalid_date())?;
    let day = s[8..10].parse::<i32>().map_err(|_| invalid_date())?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if year == 0 || !(1..=12).contains(&month) || day < 1 || day > days[(month - 1) as usize] {
        return Err(invalid_date());
    }
    Ok([year, month, day])
}

fn parse_time(s: &str) -> CliResult<f64> {
    let invalid_time = || invalid("sun time must be local HH:MM or HH:MM:SS");
    let parts: Vec<_> = s.split(':').collect();
    if !(2..=3).contains(&parts.len())
        || parts
            .iter()
            .any(|p| p.len() != 2 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(invalid_time());
    }
    let h = parts[0].parse::<u8>().map_err(|_| invalid_time())?;
    let m = parts[1].parse::<u8>().map_err(|_| invalid_time())?;
    let sec = parts
        .get(2)
        .map(|v| v.parse::<u8>())
        .transpose()
        .map_err(|_| invalid_time())?
        .unwrap_or(0);
    if h >= 24 || m >= 60 || sec >= 60 {
        return Err(invalid_time());
    }
    Ok(f64::from(h) * 60.0 + f64::from(m) + f64::from(sec) / 60.0)
}

// Gregorian civil date to Unix day. March-based Gregorian 400-year eras.
fn unix_day([y, m, d]: [i32; 3]) -> i32 {
    let y = y - i32::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

// Same NOAA geometric, no-refraction civil instant convention as the desktop
// Solar panel (render/solar.ts). Local time includes the provided UTC offset;
// north is clockwise from model +Y, model Z remains up.
fn civil_sun(s: SolarSite) -> (Vec3, f64, f64) {
    let minutes = s.minutes - 60.0 * s.utc;
    let t = (f64::from(unix_day(s.date)) + minutes / 1440.0 - 10957.5) / 36525.0;
    let sin = |d: f64| d.to_radians().sin();
    let cos = |d: f64| d.to_radians().cos();
    let l = (280.46646 + t * (36000.76983 + 0.0003032 * t)).rem_euclid(360.0);
    let m = 357.52911 + t * (35999.05029 - 0.0001537 * t);
    let e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let center = sin(m) * (1.914602 - t * (0.004817 + t * 0.000014))
        + sin(2.0 * m) * (0.019993 - 0.000101 * t)
        + 0.000289 * sin(3.0 * m);
    let node = 125.04 - 1934.136 * t;
    let longitude = (l + center - 0.00569 - 0.00478 * sin(node)).rem_euclid(360.0);
    let tilt = 23.0
        + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0
        + 0.00256 * cos(node);
    let y = (tilt.to_radians() / 2.0).tan().powi(2);
    let equation = 4.0
        * (y * sin(2.0 * l) - 2.0 * e * sin(m) + 4.0 * e * y * sin(m) * cos(2.0 * l)
            - 0.5 * y * y * sin(4.0 * l)
            - 1.25 * e * e * sin(2.0 * m))
        .to_degrees();
    let dec = (sin(tilt) * sin(longitude))
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    let hour = (minutes + equation) / 4.0 + s.longitude - 180.0;
    let east = -cos(dec) * sin(hour);
    let north = cos(s.latitude) * sin(dec) - sin(s.latitude) * cos(dec) * cos(hour);
    let up = sin(s.latitude) * sin(dec) + cos(s.latitude) * cos(dec) * cos(hour);
    let altitude = up.atan2(east.hypot(north)).to_degrees();
    let bearing = east.atan2(north).to_degrees().rem_euclid(360.0);
    let model_bearing = (bearing + s.north).to_radians();
    let alt = altitude.to_radians();
    (
        Vec3::new(
            alt.cos() * model_bearing.sin(),
            alt.cos() * model_bearing.cos(),
            alt.sin(),
        )
        .normalize(),
        altitude,
        bearing,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn matches_desktop_solar_reference_and_clockwise_model_north() {
        // Same nine independent ephemeris references in render/solar.test.ts.
        let cases = [
            (
                "2026-06-21",
                [(45.7765, 96.6479), (73.1878, 167.0984), (51.8768, 256.9581)],
            ),
            (
                "2026-12-22",
                [(12.3645, 135.57), (26.5904, 176.7177), (15.6447, 219.4126)],
            ),
            (
                "2026-03-20",
                [
                    (29.0437, 118.0504),
                    (49.6097, 171.5192),
                    (36.1773, 232.0413),
                ],
            ),
        ];
        for (date, reference) in cases {
            for (i, (alt, bearing)) in reference.into_iter().enumerate() {
                let site = SolarSite {
                    latitude: 39.9,
                    longitude: 116.4,
                    utc: 8.0,
                    north: 0.0,
                    date: parse_date(date).unwrap(),
                    minutes: 540.0 + 180.0 * i as f64,
                };
                let (dir, a, b) = civil_sun(site);
                assert!(
                    (a - alt).abs() < 0.5 && (b - bearing).abs() < 0.5,
                    "{a}, {b}"
                );
                let (rotated, a2, b2) = civil_sun(SolarSite {
                    north: 15.0,
                    ..site
                });
                assert!((a - a2).abs() < 1e-12 && (b - b2).abs() < 1e-12);
                assert!(rotated.distance(dir.rotate_z_deg(-15.0)) < 1e-12);
                let (equiv, _, _) = civil_sun(SolarSite {
                    utc: 5.5,
                    minutes: site.minutes - 150.0,
                    ..site
                });
                assert!(equiv.distance(dir) < 1e-12);
            }
        }
    }
    #[test]
    fn scene_validates_real_sun_and_camera_and_disables_night_direct() {
        let scene=SceneRenderOptions::parse(&json!({
            "schema":"tomo.render-scene/1",
            "sun":{"latitude":39.9,"longitude":116.4,"utc":8.0,"north":0.0,"date":"2026-12-22","time":"17:30","ambient":0.4},
            "camera":{"eye":[1.5,3.0,2.0],"target":[1.5,5.0,2.0],"fov_deg":60.0}
        }).to_string()).unwrap();
        let sun = scene.sun.unwrap();
        assert!(sun.altitude_deg < 0.0);
        assert_eq!(sun.intensity, 0.0);
        assert!(!sun.shadows && sun.ambient == 0.4);
        assert_eq!(scene.camera.unwrap().near_m, 0.05);
        assert!(parse_date("2000-02-29").is_ok());
        assert!(parse_date("2026-02-29").is_err());
        assert_eq!(unix_day([1970, 1, 1]), 0);
        assert_eq!(unix_day([2000, 1, 1]), 10957);
        assert!(parse_time("24:00").is_err());
        assert!(SceneRenderOptions::parse(
            r#"{"schema":"tomo.render-scene/1","camera":{"eye":[0,0,1],"target":[0,0,0]}}"#
        )
        .is_err());
        assert!(SceneRenderOptions::parse(
            r#"{"schema":"tomo.render-scene/1","sun":{"direction":[0,0,0]}}"#
        )
        .is_err());
    }
}
