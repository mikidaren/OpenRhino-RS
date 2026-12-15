#[path = "../src/render/studio.rs"]
mod studio;

fn sum(v: [f64; 3]) -> f64 {
    v[0] + v[1] + v[2]
}

fn finite(v: [f64; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

#[test]
fn matte_backface_keeps_some_diffuse() {
    let (d, _) = studio::response([0.8; 3], [1.0; 3], 1.0, 0.0, [-1.0, 0.3, 0.0, 0.0]);
    assert!(d.iter().all(|&x| x > 0.0), "{d:?}");
}

#[test]
fn polished_dielectric_glints_brighter_face_on() {
    let matte = studio::response([0.2, 0.4, 0.9], [1.0; 3], 1.0, 0.0, [1.0; 4]);
    let polish = studio::response([0.2, 0.4, 0.9], [1.0; 3], 0.045, 0.0, [1.0; 4]);
    assert!(sum(polish.1) > sum(matte.1), "{:?} <= {:?}", polish.1, matte.1);
}

#[test]
fn full_metal_fill_is_tinted_and_has_no_diffuse() {
    let base = [0.8, 0.35, 0.12];
    let (d, s) = studio::response(base, [0.7; 3], 0.5, 1.0, [0.0, 0.7, 0.7, 0.7]);
    assert_eq!(d, [0.0; 3]);
    for i in 0..3 {
        let ratio = s[i] / base[i];
        assert!((0.35..0.65).contains(&ratio), "s[{i}]/base[{i}] = {ratio}");
    }
    assert!(s[0] > s[1] && s[1] > s[2], "{s:?}");
}

#[test]
fn metal_vs_dielectric_contrast() {
    let base = [0.6, 0.45, 0.3];
    let metal = studio::response(base, [0.7; 3], 0.5, 1.0, [0.0, 0.7, 0.7, 0.7]);
    let dielectric = studio::response(base, [0.7; 3], 0.5, 0.0, [0.0, 0.7, 0.7, 0.7]);
    assert_eq!(metal.0, [0.0; 3]);
    assert!(dielectric.0.iter().all(|&x| x > 0.0), "{:?}", dielectric.0);
    let msum = sum(metal.1);
    assert!(msum > sum(dielectric.1), "{:?} <= {:?}", metal.1, dielectric.1);
}

#[test]
fn nonfinite_inputs_stay_finite() {
    let (d, s) = studio::response(
        [f64::NAN, f64::INFINITY, f64::NEG_INFINITY],
        [f64::INFINITY, f64::NAN, 1.0],
        f64::NAN,
        f64::INFINITY,
        [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::NAN],
    );
    assert!(finite(d) && finite(s), "{d:?} {s:?}");
}
