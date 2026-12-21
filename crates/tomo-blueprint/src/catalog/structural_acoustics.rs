use super::*;
#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    #[allow(unused_imports)]
    use PinType::Curve;
    use PinType::*;
    vec![
        // ---- Structural Topology & Timber Shells Q-28A (pure) --------------
        spec("math.truss_fea_3d", "3D Truss Linear FEA", NodeCategory::Math, true,
            "Pure node solving a 3D Warren-Pratt space truss (tomo_geom::structural_v9::compute_truss_fea_3d) by conjugate-gradient direct stiffness FEA with pinned/roller end supports, emitting member axial forces, max deflection and span ratio, peak utilization, mass, embodied carbon and a Turbo utilization heatmap.",
            vec![input("span", Float, f(24.0)), input("width", Float, f(4.0)), input("depth", Float, f(2.4)), input("bays", Int, i(8)), input("load_kn", Float, f(120.0)), input("material_code", Int, i(0))],
            vec![output("member_forces_kn", FloatList, empty_float_list()), output("max_deflection_mm", Float, f(0.0)), output("deflection_ratio", Float, f(0.0)), output("max_utilization", Float, f(0.0)), output("total_mass_kg", Float, f(0.0)), output("embodied_carbon_kg", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.thrust_network_vault", "ETH Thrust Network Vault", NodeCategory::Math, true,
            "Pure node running ETH BRG force-density thrust network analysis (tomo_geom::structural_v9::compute_thrust_network_vault) over a grid with pinned corners and stiff perimeter arches, emitting lifted heights, crown height, horizontal thrust, peak compression, shell volume and a viridis compression heatmap.",
            vec![input("span_x", Float, f(24.0)), input("span_y", Float, f(24.0)), input("nx", Int, i(12)), input("ny", Int, i(12)), input("load_kn_m2", Float, f(6.0)), input("force_density", Float, f(18.0))],
            vec![output("heights_m", FloatList, empty_float_list()), output("crown_height_m", Float, f(0.0)), output("horizontal_thrust_kn", Float, f(0.0)), output("max_compression_mpa", Float, f(0.0)), output("shell_volume_m3", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.embodied_carbon_lca", "Embodied Carbon LCA (A1-A3)", NodeCategory::Math, true,
            "Pure node assessing EN 15978 A1-A3 upfront structural embodied carbon (tomo_geom::structural_v9::compute_embodied_carbon_lca) against the RIBA 2030 Climate Challenge for mass-timber, hybrid, steel or concrete systems with span and height penalties, emitting intensity, total tonnes, timber-vs-concrete savings, compliance and the four-system comparison.",
            vec![input("gfa_m2", Float, f(4800.0)), input("floors", Int, i(6)), input("span_m", Float, f(9.0)), input("system_code", Int, i(0))],
            vec![output("carbon_intensity_kg_m2", Float, f(0.0)), output("total_co2e_tonnes", Float, f(0.0)), output("timber_vs_rc_savings_pct", Float, f(0.0)), output("riba_2030_compliant", Float, f(0.0)), output("comparison_kg_m2", FloatList, empty_float_list())]),
        spec("solid.funicular_vault_shell", "Funicular Compression Vault", Solid, true,
            "Pure node generating a funicular compression vault (tomo_geom::structural_v9::generate_funicular_vault_shell): variable-thickness extruded shell with a central oculus, masonry corner buttresses and diagonal/perimeter/cross thrust ribs, plus a Turbo compression heatmap floating above the extrados, emitting geometry, heatmap, rib curves, crown height, thrust and embodied carbon.",
            vec![input("span_x", Float, f(28.0)), input("span_y", Float, f(24.0)), input("nx", Int, i(14)), input("ny", Int, i(12)), input("load_kn_m2", Float, f(6.5)), input("force_density", Float, f(16.0)), input("oculus_ratio", Float, f(0.18))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("ribs", CurveList, empty_curve_list()), output("crown_height_m", Float, f(0.0)), output("horizontal_thrust_kn", Float, f(0.0)), output("embodied_carbon_kg", Float, f(0.0))]),
        spec("solid.timber_gridshell", "Parametric Timber Gridshell", Solid, true,
            "Pure node generating a double-curved glulam diagrid gridshell (tomo_geom::structural_v9::generate_timber_gridshell) with U/V/diagonal lamellas, edge ring beams and corner pin pedestals, emitting geometry, a viridis utilization heatmap, diagonal lamella curves, max deflection, timber volume and embodied carbon.",
            vec![input("span_x", Float, f(32.0)), input("span_y", Float, f(22.0)), input("rise", Float, f(6.5)), input("grid_u", Int, i(10)), input("grid_v", Int, i(8)), input("section_m", Float, f(0.24))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("lamellas", CurveList, empty_curve_list()), output("max_deflection_mm", Float, f(0.0)), output("timber_volume_m3", Float, f(0.0)), output("embodied_carbon_kg", Float, f(0.0))]),
        spec("solid.topo_opt_cantilever", "SIMP Topology Optimization", Solid, true,
            "Pure node running SIMP topology optimization (tomo_geom::structural_v9::generate_topo_opt_cantilever) with Q4 plane-stress FEA, density filtering and optimality-criteria updates on a cantilever, extruding the kept elements into 3D blocks with a Turbo density heatmap, emitting geometry, heatmap, compliance ratio, achieved volume fraction and mass reduction.",
            vec![input("length", Float, f(18.0)), input("height", Float, f(6.0)), input("thickness", Float, f(1.2)), input("nx", Int, i(18)), input("ny", Int, i(6)), input("volume_fraction", Float, f(0.45))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("compliance_ratio", Float, f(0.0)), output("achieved_volume_fraction", Float, f(0.0)), output("mass_reduction_pct", Float, f(0.0))]),
        spec("math.sabine_eyring_rt60", "Sabine & Eyring RT60", NodeCategory::Math, true,
            "Pure node computing Sabine (1922) and Eyring (1930) reverberation time (tomo_geom::acoustics_v9::compute_sabine_eyring_rt60) from room volume, surface area, mean absorption and audience occupancy, with six octave-band RT60 values including ISO 9613-1 air absorption, the ISO 3382-1:2009 target deviation and a compliance flag for the hall type.",
            vec![input("volume_m3", Float, f(15000.0)), input("surface_area_m2", Float, f(4200.0)), input("mean_absorption", Float, f(0.22)), input("audience_count", Int, i(1200)), input("hall_type_code", Int, i(0))],
            vec![output("rt60_sabine_s", Float, f(0.0)), output("rt60_eyring_s", Float, f(0.0)), output("band_rt60_s", FloatList, empty_float_list()), output("optimal_deviation_s", Float, f(0.0)), output("iso3382_compliant", Float, f(0.0))]),
        spec("math.auditorium_raytrace", "Auditorium Image-Source Raytrace", NodeCategory::Math, true,
            "Pure node running Allen & Berkley (1979) image-source ray tracing (tomo_geom::acoustics_v9::compute_auditorium_raytrace) over a receiver grid with direct sound, ceiling/canopy and wall reflections plus second-order paths, emitting per-receiver clarity C80, mean C80, an STI estimate, early energy ratio, a Viridis C80 heatmap and reflection rays.",
            vec![input("length", Float, f(42.0)), input("width", Float, f(26.0)), input("height", Float, f(16.0)), input("cols", Int, i(14)), input("rows", Int, i(10)), input("canopy_tilt_deg", Float, f(12.0))],
            vec![output("clarity_c80_db", FloatList, empty_float_list()), output("mean_c80_db", Float, f(0.0)), output("mean_sti", Float, f(0.0)), output("early_energy_ratio", Float, f(0.0)), output("heatmap", Geometry, empty_geometry()), output("rays", CurveList, empty_curve_list())]),
        spec("solid.concert_hall_shell", "Parametric Concert Hall Shell", Solid, true,
            "Pure node generating a parametric concert hall shell (tomo_geom::acoustics_v9::generate_concert_hall_shell) with a timber stage, raked audience tiers, faceted diffuser ribs, rear balcony and tilted canopy panels, then coupling the Sabine/Eyring and image-source solvers to emit geometry, a C80 heatmap, rays, Eyring RT60, mean C80, mean STI and seat count.",
            vec![input("length", Float, f(44.0)), input("width", Float, f(26.0)), input("height", Float, f(16.0)), input("rake_deg", Float, f(10.0)), input("canopy_panels", Int, i(7)), input("canopy_tilt_deg", Float, f(12.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("rays", CurveList, empty_curve_list()), output("rt60_eyring_s", Float, f(0.0)), output("mean_c80_db", Float, f(0.0)), output("mean_sti", Float, f(0.0)), output("seat_count", Int, i(0))]),
        spec("solid.acoustic_canopy_array", "Acoustic Reflector Canopy Array", Solid, true,
            "Pure node generating a suspended acoustic reflector canopy array (tomo_geom::acoustics_v9::generate_acoustic_canopy_array) of angled timber panels with hanger rods focused on a target, emitting geometry, a Turbo coverage-gain heatmap, focus reflection rays, coverage uniformity and mean gain.",
            vec![input("span_x", Float, f(22.0)), input("span_y", Float, f(18.0)), input("mount_height", Float, f(11.5)), input("panel_rows", Int, i(5)), input("panel_cols", Int, i(4)), input("target_focus_y", Float, f(26.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("rays", CurveList, empty_curve_list()), output("coverage_uniformity", Float, f(0.0)), output("mean_gain_db", Float, f(0.0))]),
    ]
}
