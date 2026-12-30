//! Modular plugin registry for blueprint node packs.
//!
//! A [`PluginManifest`] describes one installable pack: the node kinds
//! and CLI commands it contributes plus descriptive metadata (author,
//! reference URL, category). The [`PluginRegistry`] tracks which packs
//! are enabled; [`PluginRegistry::active_node_catalog`] returns the
//! full node catalog filtered down to core (unowned) nodes plus the
//! nodes of every enabled plugin.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::catalog::node_catalog;
use crate::types::NodeSpec;

/// Descriptive manifest for one plugin pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub reference_url: String,
    pub category: String,
    pub description: String,
    pub node_kinds: Vec<String>,
    pub commands: Vec<String>,
    pub enabled_by_default: bool,
}

/// Registry of plugin manifests and their enabled state.
#[derive(Default)]
pub struct PluginRegistry {
    manifests: Vec<PluginManifest>,
    enabled: HashMap<String, bool>,
}

impl PluginRegistry {
    /// An empty registry (no plugins registered).
    pub fn new() -> Self {
        Self::default()
    }

    /// Registry pre-loaded with the built-in official plugins
    /// (MIT UNA Toolbox and UCL depthmapX Space Syntax), each in its
    /// `enabled_by_default` state.
    pub fn with_builtin_plugins() -> Self {
        let mut registry = Self::new();
        for manifest in builtin_plugins() {
            registry.register(manifest);
        }
        registry
    }

    /// Registers a plugin manifest. Returns `false` (and keeps the
    /// existing registration) when a plugin with the same id is
    /// already registered; otherwise stores the manifest in its
    /// `enabled_by_default` state and returns `true`.
    pub fn register(&mut self, manifest: PluginManifest) -> bool {
        if self.manifests.iter().any(|m| m.id == manifest.id) {
            return false;
        }
        self.enabled
            .insert(manifest.id.clone(), manifest.enabled_by_default);
        self.manifests.push(manifest);
        true
    }

    /// Sets the enabled state of the plugin with `id`. Returns
    /// `false` when no plugin with that id is registered.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if self.manifests.iter().any(|m| m.id == id) {
            self.enabled.insert(id.to_string(), enabled);
            true
        } else {
            false
        }
    }

    /// Whether the plugin with `id` is registered and enabled.
    /// Unknown ids report `false`.
    pub fn is_enabled(&self, id: &str) -> bool {
        self.enabled.get(id).copied().unwrap_or(false)
    }

    /// The manifest for the plugin with `id`, when registered.
    pub fn get(&self, id: &str) -> Option<&PluginManifest> {
        self.manifests.iter().find(|m| m.id == id)
    }

    /// All registered manifests, in registration order.
    pub fn list(&self) -> &[PluginManifest] {
        &self.manifests
    }

    /// Number of registered plugins.
    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    /// Whether no plugins are registered.
    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }

    /// Number of currently enabled plugins.
    pub fn enabled_count(&self) -> usize {
        self.manifests
            .iter()
            .filter(|m| self.is_enabled(&m.id))
            .count()
    }

    /// The plugin that owns node kind `kind`, when one is registered.
    pub fn plugin_for_node(&self, kind: &str) -> Option<&PluginManifest> {
        self.manifests
            .iter()
            .find(|m| m.node_kinds.iter().any(|k| k == kind))
    }

    /// The full node catalog filtered to nodes that are either core
    /// (not owned by any registered plugin) or owned by an enabled
    /// plugin. Disabling a plugin therefore hides exactly its nodes.
    pub fn active_node_catalog(&self) -> Vec<NodeSpec> {
        let mut owner_enabled: HashMap<String, bool> = HashMap::new();
        for manifest in &self.manifests {
            let enabled = self.is_enabled(&manifest.id);
            for kind in &manifest.node_kinds {
                owner_enabled.insert(kind.clone(), enabled);
            }
        }
        node_catalog()
            .into_iter()
            .filter(|spec| owner_enabled.get(&spec.kind).copied().unwrap_or(true))
            .collect()
    }
}

/// The built-in official plugin manifests, in registration order.
pub fn builtin_plugins() -> Vec<PluginManifest> {
    vec![
        mit_una_urban_plugin(),
        ucl_depthmapx_syntax_plugin(),
        urban_microclimate_plugin(),
        building_code_egress_plugin(),
        structural_karamba_plugin(),
        acoustics_odeon_plugin(),
        urban_15min_city_plugin(),
        adaptive_facade_robotics_plugin(),
        crowd_pedsim_plugin(),
    ]
}

/// Built-in MIT City Form Lab UNA Toolbox plugin manifest.
pub fn mit_una_urban_plugin() -> PluginManifest {
    PluginManifest {
        id: "mit-una-urban".to_string(),
        name: "MIT City Form Lab · UNA Toolbox".to_string(),
        version: "1.0.0".to_string(),
        author: "MIT City Form Lab".to_string(),
        reference_url: "https://cityform.mit.edu/projects/una-rhino-toolbox".to_string(),
        category: "Urban Analysis".to_string(),
        description: "Urban Network Analysis (UNA) pedestrian reach, gravity, \
                      betweenness, closeness/straightness and Huff retail \
                      patronage over street networks, plus gravity-led \
                      commercial cluster generation."
            .to_string(),
        node_kinds: vec![
            "math.una_reach_gravity".to_string(),
            "math.una_betweenness".to_string(),
            "math.una_closeness_straightness".to_string(),
            "math.una_huff_patronage".to_string(),
            "solid.commercial_cluster".to_string(),
        ],
        commands: vec!["UnaAnalyze".to_string(), "CommercialCluster".to_string()],
        enabled_by_default: true,
    }
}

/// Built-in UCL Bartlett depthmapX Space Syntax plugin manifest.
pub fn ucl_depthmapx_syntax_plugin() -> PluginManifest {
    PluginManifest {
        id: "ucl-depthmapx-syntax".to_string(),
        name: "UCL Bartlett · depthmapX Space Syntax".to_string(),
        version: "1.0.0".to_string(),
        author: "UCL Bartlett School of Architecture".to_string(),
        reference_url: "https://www.ucl.ac.uk/bartlett/research-projects/2016/dec/depthmapx-visual-and-spatial-network-analysis-software".to_string(),
        category: "Space Syntax".to_string(),
        description: "depthmapX-style Visibility Graph Analysis (VGA), axial \
                      line analysis, vision agents, commercial floorplan \
                      generation and spatial heatmap grids."
            .to_string(),
        node_kinds: vec![
            "math.vga_analysis".to_string(),
            "math.axial_analysis".to_string(),
            "curve.syntax_agents".to_string(),
            "solid.commercial_floorplan".to_string(),
            "solid.heatmap_grid".to_string(),
        ],
        commands: vec![
            "SpaceSyntaxVGA".to_string(),
            "CommercialFloorplan".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in Urban Microclimate & Solar plugin manifest (Tregenza sky
/// dome, solar radiation, wind canyon, UTCI and courtyard synthesis).
pub fn urban_microclimate_plugin() -> PluginManifest {
    PluginManifest {
        id: "urban-microclimate".to_string(),
        name: "Urban Microclimate & Solar".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Environmental Lab (Ladybug / Tregenza)".to_string(),
        reference_url: "https://www.ladybug.tools/".to_string(),
        category: "Environmental Microclimate".to_string(),
        description: "145-patch Tregenza sky dome, annual solar radiation, urban wind canyon, UTCI thermal comfort, and solar-envelope courtyard synthesis."
            .to_string(),
        node_kinds: vec![
            "math.tregenza_sky_dome".to_string(),
            "math.solar_radiation_grid".to_string(),
            "math.wind_canyon".to_string(),
            "math.utci_comfort".to_string(),
            "solid.solar_courtyard".to_string(),
            "solid.wind_streamlines".to_string(),
        ],
        commands: vec![
            "SolarRadiation".to_string(),
            "WindCanyon".to_string(),
            "SolarCourtyard".to_string(),
            "ViewFactors".to_string(),
            "SolarHours".to_string(),
            "RadiantComfort".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in Building Core & Fire Egress Code plugin manifest
/// (multi-source Dijkstra fire egress verification, EN 17037
/// perimeter daylight depth, high-rise core leasing floorplans and
/// 90-degree parking layouts).
pub fn building_code_egress_plugin() -> PluginManifest {
    PluginManifest {
        id: "building-code-egress".to_string(),
        name: "Building Core & Fire Egress Code".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Architecture Lab (IBC / EN 17037)".to_string(),
        reference_url: "https://codes.iccsafe.org/content/IBC2024".to_string(),
        category: "Building Code".to_string(),
        description: "Multi-source Dijkstra fire egress distance verification, EN 17037 perimeter daylight depth, high-rise core leasing floorplans, and 90-degree parking layouts.".to_string(),
        node_kinds: vec![
            "math.egress_dijkstra".to_string(),
            "math.daylight_depth_check".to_string(),
            "solid.core_floorplan".to_string(),
            "solid.parking_layout".to_string(),
        ],
        commands: vec![
            "EgressAnalyze".to_string(),
            "DaylightDepth".to_string(),
            "TowerCorePlan".to_string(),
            "ParkingLayout".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in Structural Topology & Timber Shells plugin manifest
/// (Karamba3D-style 3D truss FEA and SIMP topology optimization plus
/// ETH BRG thrust-network vaults, funicular shells, timber gridshells
/// and embodied-carbon LCA).
pub fn structural_karamba_plugin() -> PluginManifest {
    PluginManifest {
        id: "structural-karamba".to_string(),
        name: "Structural Topology & Timber Shells (Karamba3D / ETH BRG)".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Structural Lab (Karamba3D / ETH Zurich BRG)".to_string(),
        reference_url: "https://block.arch.ethz.ch/brg/research/thrust-network-analysis"
            .to_string(),
        category: "Structural Engineering".to_string(),
        description: "Karamba3D-style 3D space-truss FEA and SIMP topology optimization, ETH BRG thrust-network vaults, funicular compression shells, glulam gridshells and EN 15978 embodied-carbon LCA.".to_string(),
        node_kinds: vec![
            "math.truss_fea_3d".to_string(),
            "math.thrust_network_vault".to_string(),
            "math.embodied_carbon_lca".to_string(),
            "solid.funicular_vault_shell".to_string(),
            "solid.timber_gridshell".to_string(),
            "solid.topo_opt_cantilever".to_string(),
        ],
        commands: vec![
            "TrussFEA".to_string(),
            "FunicularVault".to_string(),
            "TimberGridshell".to_string(),
            "TopoOptCantilever".to_string(),
            "EmbodiedCarbon".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in Architectural Acoustics & Auditorium Raytracing plugin
/// manifest (ODEON-style Sabine/Eyring RT60 against ISO 3382 targets,
/// image-source auditorium ray tracing, parametric concert hall shells
/// and suspended reflector canopy arrays).
pub fn acoustics_odeon_plugin() -> PluginManifest {
    PluginManifest {
        id: "acoustics-odeon".to_string(),
        name: "Architectural Acoustics & Auditorium Raytracing (ODEON / ISO 3382)".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Acoustics Lab (ODEON / ISO 3382)".to_string(),
        reference_url: "https://www.iso.org/standard/40979.html".to_string(),
        category: "Architectural Acoustics".to_string(),
        description: "ODEON-style room acoustics: Sabine (1922) and Eyring (1930) RT60 against ISO 3382-1:2009 targets, Allen & Berkley (1979) image-source auditorium ray tracing with clarity C80 and STI, parametric concert hall shells and suspended acoustic canopy arrays.".to_string(),
        node_kinds: vec![
            "math.sabine_eyring_rt60".to_string(),
            "math.auditorium_raytrace".to_string(),
            "solid.concert_hall_shell".to_string(),
            "solid.acoustic_canopy_array".to_string(),
        ],
        commands: vec![
            "SabineRT60".to_string(),
            "AuditoriumRaytrace".to_string(),
            "ConcertHall".to_string(),
            "AcousticCanopy".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in 15-Minute City & TOD Morphology plugin manifest
/// (Moreno et al. 2021 isochrone walksheds and Shannon land-use
/// entropy, Cervero & Kockelman 1997 transit-oriented development,
/// and UN-Habitat Compact City district masterplans and transit
/// corridor blocks).
pub fn urban_15min_city_plugin() -> PluginManifest {
    PluginManifest {
        id: "urban-15min-city".to_string(),
        name: "15-Minute City & TOD Morphology (Moreno / UN-Habitat)".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Urban Lab (Moreno / UN-Habitat)".to_string(),
        reference_url: "https://www.mdpi.com/2624-6511/4/2/30".to_string(),
        category: "Urban Morphology".to_string(),
        description: "15-minute city analytics after Moreno et al. 2021 (Smart Cities): street-network isochrone walksheds with 5/10/15-minute coverage, Shannon land-use entropy and the weighted city15 score, Cervero & Kockelman 1997 transit-oriented development district masterplans, and UN-Habitat Compact City transit-corridor urban blocks.".to_string(),
        node_kinds: vec![
            "math.isochrone_walkshed".to_string(),
            "math.land_use_entropy".to_string(),
            "solid.tod_district_masterplan".to_string(),
            "solid.transit_corridor_blocks".to_string(),
        ],
        commands: vec![
            "WalkshedIsochrone".to_string(),
            "LandUseEntropy".to_string(),
            "TodMasterplan".to_string(),
            "TransitCorridor".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in Adaptive Kinetic Facade & Robotic Timber plugin manifest
/// (ETH Zurich Gramazio Kohler Research adaptive solar shading,
/// ICD Stuttgart BUGA Wood Pavilion robotic timber fabrication, and
/// ASHRAE 90.1 Adaptive Solar Shading kinetic origami facades and
/// segmented robotic timber pavilions).
pub fn adaptive_facade_robotics_plugin() -> PluginManifest {
    PluginManifest {
        id: "adaptive-facade-robotics".to_string(),
        name: "Adaptive Kinetic Facade & Robotic Timber (ETH / ICD Stuttgart)".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Adaptive Facade Lab (ETH Gramazio Kohler / ICD Stuttgart)".to_string(),
        reference_url: "https://gkr.arch.ethz.ch/".to_string(),
        category: "Adaptive Facade & Robotic Fabrication".to_string(),
        description: "Adaptive kinetic facade and robotic timber fabrication after ETH Zurich Gramazio Kohler Research and the ICD Stuttgart BUGA Wood Pavilion: ASHRAE 90.1 Adaptive Solar Shading louver solar-load and cooling analysis, 6-axis robotic timber CNC finger-joint toolpaths, responsive kinetic origami facades and segmented robotic timber pavilions.".to_string(),
        node_kinds: vec![
            "math.adaptive_shading_solar".to_string(),
            "math.robotic_timber_toolpath".to_string(),
            "solid.kinetic_origami_facade".to_string(),
            "solid.robotic_timber_pavilion".to_string(),
        ],
        commands: vec![
            "AdaptiveShading".to_string(),
            "RoboticToolpath".to_string(),
            "KineticOrigamiFacade".to_string(),
            "RoboticTimberPavilion".to_string(),
        ],
        enabled_by_default: true,
    }
}

/// Built-in Pedestrian Crowd Dynamics & Evacuation plugin manifest
/// (Helbing & Molnar 1995 Social Force Model, Fruin 1971 Pedestrian
/// Level of Service, and NFPA 130 fixed-guideway transit egress).
pub fn crowd_pedsim_plugin() -> PluginManifest {
    PluginManifest {
        id: "crowd-pedsim".to_string(),
        name: "Pedestrian Crowd Dynamics & Evacuation (Helbing / Fruin / NFPA 130)".to_string(),
        version: "1.0.0".to_string(),
        author: "TOMO3D Crowd Dynamics Lab (Helbing / Fruin / NFPA 130)".to_string(),
        reference_url: "https://www.nfpa.org/codes-and-standards/nfpa-130-standard-development/130"
            .to_string(),
        category: "Crowd Dynamics & Evacuation".to_string(),
        description: "Pedestrian crowd dynamics and evacuation after Helbing & Molnar 1995 Social Force Model, Fruin 1971 Pedestrian Level of Service (LOS) and NFPA 130: deterministic Helbing social-force crowd simulation with Fruin LOS grading, NFPA 130 egress audits, transit concourse crowd hubs and stadium vomitory egress bowls.".to_string(),
        node_kinds: vec![
            "math.social_force_crowd".to_string(),
            "math.fruin_los_audit".to_string(),
            "solid.transit_concourse_hub".to_string(),
            "solid.stadium_vomitory_bowl".to_string(),
        ],
        commands: vec![
            "SocialForceCrowd".to_string(),
            "FruinLosAudit".to_string(),
            "TransitConcourse".to_string(),
            "StadiumVomitory".to_string(),
        ],
        enabled_by_default: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom_manifest(id: &str, enabled_by_default: bool) -> PluginManifest {
        PluginManifest {
            id: id.to_string(),
            name: format!("Custom {id}"),
            version: "0.1.0".to_string(),
            author: "Test Author".to_string(),
            reference_url: "https://example.invalid/plugin".to_string(),
            category: "Test".to_string(),
            description: "Synthetic test plugin.".to_string(),
            node_kinds: vec!["math.add".to_string()],
            commands: vec!["CustomCmd".to_string()],
            enabled_by_default,
        }
    }

    #[test]
    fn builtin_registry_has_nine_plugins() {
        let registry = PluginRegistry::with_builtin_plugins();
        assert_eq!(registry.list().len(), 9);
        assert_eq!(registry.len(), 9);
        assert!(!registry.is_empty());
    }

    #[test]
    fn builtin_mit_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let mit = registry.get("mit-una-urban").expect("mit plugin");
        assert_eq!(mit.name, "MIT City Form Lab · UNA Toolbox");
        assert_eq!(
            mit.reference_url,
            "https://cityform.mit.edu/projects/una-rhino-toolbox"
        );
        assert!(!mit.author.is_empty());
        assert!(!mit.version.is_empty());
        assert!(!mit.category.is_empty());
        assert!(!mit.description.is_empty());
    }

    #[test]
    fn builtin_ucl_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let ucl = registry.get("ucl-depthmapx-syntax").expect("ucl plugin");
        assert_eq!(ucl.name, "UCL Bartlett · depthmapX Space Syntax");
        assert_eq!(
            ucl.reference_url,
            "https://www.ucl.ac.uk/bartlett/research-projects/2016/dec/depthmapx-visual-and-spatial-network-analysis-software"
        );
        assert!(!ucl.author.is_empty());
    }

    #[test]
    fn builtin_mit_nodes_and_commands_exact() {
        let mit = mit_una_urban_plugin();
        assert_eq!(
            mit.node_kinds,
            vec![
                "math.una_reach_gravity".to_string(),
                "math.una_betweenness".to_string(),
                "math.una_closeness_straightness".to_string(),
                "math.una_huff_patronage".to_string(),
                "solid.commercial_cluster".to_string(),
            ]
        );
        assert_eq!(
            mit.commands,
            vec!["UnaAnalyze".to_string(), "CommercialCluster".to_string()]
        );
    }

    #[test]
    fn builtin_ucl_nodes_and_commands_exact() {
        let ucl = ucl_depthmapx_syntax_plugin();
        assert_eq!(
            ucl.node_kinds,
            vec![
                "math.vga_analysis".to_string(),
                "math.axial_analysis".to_string(),
                "curve.syntax_agents".to_string(),
                "solid.commercial_floorplan".to_string(),
                "solid.heatmap_grid".to_string(),
            ]
        );
        assert_eq!(
            ucl.commands,
            vec![
                "SpaceSyntaxVGA".to_string(),
                "CommercialFloorplan".to_string()
            ]
        );
    }

    #[test]
    fn builtin_plugins_enabled_by_default() {
        let registry = PluginRegistry::with_builtin_plugins();
        assert!(registry.is_enabled("mit-una-urban"));
        assert!(registry.is_enabled("ucl-depthmapx-syntax"));
        assert!(registry.is_enabled("urban-microclimate"));
        assert!(registry.is_enabled("building-code-egress"));
        assert!(registry.is_enabled("structural-karamba"));
        assert!(registry.is_enabled("acoustics-odeon"));
        assert!(registry.is_enabled("urban-15min-city"));
        assert!(registry.is_enabled("adaptive-facade-robotics"));
        assert!(registry.is_enabled("crowd-pedsim"));
        assert_eq!(registry.enabled_count(), 9);
        assert!(mit_una_urban_plugin().enabled_by_default);
        assert!(ucl_depthmapx_syntax_plugin().enabled_by_default);
        assert!(urban_microclimate_plugin().enabled_by_default);
        assert!(building_code_egress_plugin().enabled_by_default);
        assert!(structural_karamba_plugin().enabled_by_default);
        assert!(acoustics_odeon_plugin().enabled_by_default);
        assert!(urban_15min_city_plugin().enabled_by_default);
        assert!(adaptive_facade_robotics_plugin().enabled_by_default);
        assert!(crowd_pedsim_plugin().enabled_by_default);
    }

    #[test]
    fn plugin_for_node_resolves_owner() {
        let registry = PluginRegistry::with_builtin_plugins();
        let owner = registry
            .plugin_for_node("math.una_huff_patronage")
            .expect("owner");
        assert_eq!(owner.id, "mit-una-urban");
        let owner = registry
            .plugin_for_node("solid.heatmap_grid")
            .expect("owner");
        assert_eq!(owner.id, "ucl-depthmapx-syntax");
        assert!(registry.plugin_for_node("math.no_such_node").is_none());
        assert!(registry.plugin_for_node("math.add").is_none());
    }

    #[test]
    fn active_catalog_includes_plugin_nodes_when_enabled() {
        let registry = PluginRegistry::with_builtin_plugins();
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        for kind in [
            "math.una_reach_gravity",
            "solid.commercial_cluster",
            "math.vga_analysis",
            "solid.heatmap_grid",
            "math.add",
        ] {
            assert!(kinds.contains(&kind), "missing {kind}");
        }
        assert_eq!(active.len(), node_catalog().len());
    }

    #[test]
    fn disabling_plugin_removes_only_its_nodes() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        assert!(registry.set_enabled("mit-una-urban", false));
        assert!(!registry.is_enabled("mit-una-urban"));
        assert!(registry.is_enabled("ucl-depthmapx-syntax"));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.una_betweenness"));
        assert!(!kinds.contains(&"solid.commercial_cluster"));
        assert!(kinds.contains(&"math.vga_analysis"));
        assert!(kinds.contains(&"math.add"), "core nodes stay active");
        assert_eq!(active.len(), node_catalog().len() - 5);
    }

    #[test]
    fn reenabling_plugin_restores_its_nodes() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        assert!(registry.set_enabled("ucl-depthmapx-syntax", false));
        assert_eq!(
            registry.active_node_catalog().len(),
            node_catalog().len() - 5
        );
        assert!(registry.set_enabled("ucl-depthmapx-syntax", true));
        assert!(registry.is_enabled("ucl-depthmapx-syntax"));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn register_custom_plugin_and_toggle() {
        let mut registry = PluginRegistry::new();
        assert!(registry.register(custom_manifest("acme-test", true)));
        assert!(registry.is_enabled("acme-test"));
        assert_eq!(registry.list().len(), 1);
        assert_eq!(registry.list()[0].id, "acme-test");
        assert!(registry.set_enabled("acme-test", false));
        assert!(!registry.is_enabled("acme-test"));
    }

    #[test]
    fn register_disabled_by_default_plugin() {
        let mut registry = PluginRegistry::new();
        assert!(registry.register(custom_manifest("acme-off", false)));
        assert!(!registry.is_enabled("acme-off"));
        assert_eq!(registry.enabled_count(), 0);
    }

    #[test]
    fn duplicate_register_is_rejected() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        assert!(!registry.register(mit_una_urban_plugin()));
        assert!(!registry.register(urban_microclimate_plugin()));
        assert!(!registry.register(building_code_egress_plugin()));
        assert!(!registry.register(structural_karamba_plugin()));
        assert!(!registry.register(acoustics_odeon_plugin()));
        assert!(!registry.register(urban_15min_city_plugin()));
        assert!(!registry.register(adaptive_facade_robotics_plugin()));
        assert!(!registry.register(crowd_pedsim_plugin()));
        assert_eq!(registry.list().len(), 9);
    }

    #[test]
    fn set_enabled_unknown_id_is_false_and_safe() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        assert!(!registry.set_enabled("no-such-plugin", true));
        assert!(!registry.set_enabled("no-such-plugin", false));
        assert!(!registry.is_enabled("no-such-plugin"));
        assert!(registry.get("no-such-plugin").is_none());
    }

    #[test]
    fn builtin_microclimate_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry.get("urban-microclimate").expect("microclimate plugin");
        assert_eq!(plugin.name, "Urban Microclimate & Solar");
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(plugin.author, "TOMO3D Environmental Lab (Ladybug / Tregenza)");
        assert_eq!(plugin.reference_url, "https://www.ladybug.tools/");
        assert_eq!(
            plugin.description,
            "145-patch Tregenza sky dome, annual solar radiation, urban wind canyon, UTCI thermal comfort, and solar-envelope courtyard synthesis."
        );
        assert!(plugin.enabled_by_default);
    }

    #[test]
    fn builtin_microclimate_nodes_and_commands_exact() {
        let plugin = urban_microclimate_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.tregenza_sky_dome".to_string(),
                "math.solar_radiation_grid".to_string(),
                "math.wind_canyon".to_string(),
                "math.utci_comfort".to_string(),
                "solid.solar_courtyard".to_string(),
                "solid.wind_streamlines".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "SolarRadiation".to_string(),
                "WindCanyon".to_string(),
                "SolarCourtyard".to_string(),
                "ViewFactors".to_string(),
                "SolarHours".to_string(),
                "RadiantComfort".to_string()
            ]
        );
    }

    #[test]
    fn microclimate_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.tregenza_sky_dome",
            "math.solar_radiation_grid",
            "math.wind_canyon",
            "math.utci_comfort",
            "solid.solar_courtyard",
            "solid.wind_streamlines",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "urban-microclimate", "{kind}");
        }
        assert!(registry.set_enabled("urban-microclimate", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.tregenza_sky_dome"));
        assert!(!kinds.contains(&"solid.wind_streamlines"));
        assert!(kinds.contains(&"math.una_reach_gravity"));
        assert_eq!(active.len(), node_catalog().len() - 6);
        assert!(registry.set_enabled("urban-microclimate", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn builtin_building_code_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry
            .get("building-code-egress")
            .expect("building code plugin");
        assert_eq!(plugin.name, "Building Core & Fire Egress Code");
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(plugin.author, "TOMO3D Architecture Lab (IBC / EN 17037)");
        assert_eq!(plugin.reference_url, "https://codes.iccsafe.org/content/IBC2024");
        assert_eq!(
            plugin.description,
            "Multi-source Dijkstra fire egress distance verification, EN 17037 perimeter daylight depth, high-rise core leasing floorplans, and 90-degree parking layouts."
        );
        assert!(plugin.enabled_by_default);
        assert!(registry.is_enabled("building-code-egress"));
    }

    #[test]
    fn builtin_building_code_nodes_and_commands_exact() {
        let plugin = building_code_egress_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.egress_dijkstra".to_string(),
                "math.daylight_depth_check".to_string(),
                "solid.core_floorplan".to_string(),
                "solid.parking_layout".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "EgressAnalyze".to_string(),
                "DaylightDepth".to_string(),
                "TowerCorePlan".to_string(),
                "ParkingLayout".to_string(),
            ]
        );
    }

    #[test]
    fn building_code_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.egress_dijkstra",
            "math.daylight_depth_check",
            "solid.core_floorplan",
            "solid.parking_layout",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "building-code-egress", "{kind}");
        }
        assert!(registry.set_enabled("building-code-egress", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.egress_dijkstra"));
        assert!(!kinds.contains(&"solid.parking_layout"));
        assert!(kinds.contains(&"math.tregenza_sky_dome"));
        assert_eq!(active.len(), node_catalog().len() - 4);
        assert!(registry.set_enabled("building-code-egress", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn empty_registry_has_no_plugins() {
        let registry = PluginRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.list().len(), 0);
        assert_eq!(registry.enabled_count(), 0);
        assert_eq!(
            registry.active_node_catalog().len(),
            node_catalog().len(),
            "with no plugins every core node stays active"
        );
    }

    #[test]
    fn builtin_structural_karamba_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry
            .get("structural-karamba")
            .expect("structural karamba plugin");
        assert_eq!(
            plugin.name,
            "Structural Topology & Timber Shells (Karamba3D / ETH BRG)"
        );
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(
            plugin.author,
            "TOMO3D Structural Lab (Karamba3D / ETH Zurich BRG)"
        );
        assert_eq!(
            plugin.reference_url,
            "https://block.arch.ethz.ch/brg/research/thrust-network-analysis"
        );
        assert_eq!(plugin.category, "Structural Engineering");
        assert!(plugin.enabled_by_default);
        assert!(registry.is_enabled("structural-karamba"));
    }

    #[test]
    fn builtin_structural_karamba_nodes_and_commands_exact() {
        let plugin = structural_karamba_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.truss_fea_3d".to_string(),
                "math.thrust_network_vault".to_string(),
                "math.embodied_carbon_lca".to_string(),
                "solid.funicular_vault_shell".to_string(),
                "solid.timber_gridshell".to_string(),
                "solid.topo_opt_cantilever".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "TrussFEA".to_string(),
                "FunicularVault".to_string(),
                "TimberGridshell".to_string(),
                "TopoOptCantilever".to_string(),
                "EmbodiedCarbon".to_string(),
            ]
        );
    }

    #[test]
    fn structural_karamba_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.truss_fea_3d",
            "math.thrust_network_vault",
            "math.embodied_carbon_lca",
            "solid.funicular_vault_shell",
            "solid.timber_gridshell",
            "solid.topo_opt_cantilever",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "structural-karamba", "{kind}");
        }
        assert!(registry.set_enabled("structural-karamba", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.truss_fea_3d"));
        assert!(!kinds.contains(&"solid.topo_opt_cantilever"));
        assert!(kinds.contains(&"math.egress_dijkstra"));
        assert_eq!(active.len(), node_catalog().len() - 6);
        assert!(registry.set_enabled("structural-karamba", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn builtin_acoustics_odeon_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry
            .get("acoustics-odeon")
            .expect("acoustics odeon plugin");
        assert_eq!(
            plugin.name,
            "Architectural Acoustics & Auditorium Raytracing (ODEON / ISO 3382)"
        );
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(plugin.author, "TOMO3D Acoustics Lab (ODEON / ISO 3382)");
        assert_eq!(plugin.reference_url, "https://www.iso.org/standard/40979.html");
        assert_eq!(plugin.category, "Architectural Acoustics");
        assert!(plugin.description.contains("ISO 3382-1:2009"));
        assert!(plugin.description.contains("Sabine"));
        assert!(plugin.description.contains("Eyring"));
        assert!(plugin.description.contains("Allen & Berkley"));
        assert!(plugin.enabled_by_default);
        assert!(registry.is_enabled("acoustics-odeon"));
    }

    #[test]
    fn builtin_acoustics_odeon_nodes_and_commands_exact() {
        let plugin = acoustics_odeon_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.sabine_eyring_rt60".to_string(),
                "math.auditorium_raytrace".to_string(),
                "solid.concert_hall_shell".to_string(),
                "solid.acoustic_canopy_array".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "SabineRT60".to_string(),
                "AuditoriumRaytrace".to_string(),
                "ConcertHall".to_string(),
                "AcousticCanopy".to_string(),
            ]
        );
    }

    #[test]
    fn acoustics_odeon_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.sabine_eyring_rt60",
            "math.auditorium_raytrace",
            "solid.concert_hall_shell",
            "solid.acoustic_canopy_array",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "acoustics-odeon", "{kind}");
        }
        assert!(registry.set_enabled("acoustics-odeon", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.sabine_eyring_rt60"));
        assert!(!kinds.contains(&"solid.acoustic_canopy_array"));
        assert!(kinds.contains(&"math.truss_fea_3d"));
        assert_eq!(active.len(), node_catalog().len() - 4);
        assert!(registry.set_enabled("acoustics-odeon", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn builtin_urban_15min_city_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry
            .get("urban-15min-city")
            .expect("urban 15min city plugin");
        assert_eq!(
            plugin.name,
            "15-Minute City & TOD Morphology (Moreno / UN-Habitat)"
        );
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(plugin.author, "TOMO3D Urban Lab (Moreno / UN-Habitat)");
        assert_eq!(plugin.reference_url, "https://www.mdpi.com/2624-6511/4/2/30");
        assert_eq!(plugin.category, "Urban Morphology");
        assert!(plugin.description.contains("Moreno et al. 2021"));
        assert!(plugin.description.contains("Smart Cities"));
        assert!(plugin.description.contains("Cervero & Kockelman 1997"));
        assert!(plugin.description.contains("UN-Habitat Compact City"));
        assert!(plugin.enabled_by_default);
        assert!(registry.is_enabled("urban-15min-city"));
    }

    #[test]
    fn builtin_urban_15min_city_nodes_and_commands_exact() {
        let plugin = urban_15min_city_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.isochrone_walkshed".to_string(),
                "math.land_use_entropy".to_string(),
                "solid.tod_district_masterplan".to_string(),
                "solid.transit_corridor_blocks".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "WalkshedIsochrone".to_string(),
                "LandUseEntropy".to_string(),
                "TodMasterplan".to_string(),
                "TransitCorridor".to_string(),
            ]
        );
    }

    #[test]
    fn urban_15min_city_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.isochrone_walkshed",
            "math.land_use_entropy",
            "solid.tod_district_masterplan",
            "solid.transit_corridor_blocks",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "urban-15min-city", "{kind}");
        }
        assert!(registry.set_enabled("urban-15min-city", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.isochrone_walkshed"));
        assert!(!kinds.contains(&"solid.transit_corridor_blocks"));
        assert!(kinds.contains(&"solid.acoustic_canopy_array"));
        assert_eq!(active.len(), node_catalog().len() - 4);
        assert!(registry.set_enabled("urban-15min-city", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn builtin_adaptive_facade_robotics_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry
            .get("adaptive-facade-robotics")
            .expect("adaptive facade robotics plugin");
        assert_eq!(
            plugin.name,
            "Adaptive Kinetic Facade & Robotic Timber (ETH / ICD Stuttgart)"
        );
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(
            plugin.author,
            "TOMO3D Adaptive Facade Lab (ETH Gramazio Kohler / ICD Stuttgart)"
        );
        assert_eq!(plugin.reference_url, "https://gkr.arch.ethz.ch/");
        assert_eq!(plugin.category, "Adaptive Facade & Robotic Fabrication");
        assert!(plugin.description.contains("ETH Zurich Gramazio Kohler Research"));
        assert!(plugin.description.contains("ICD Stuttgart BUGA Wood Pavilion"));
        assert!(plugin.description.contains("ASHRAE 90.1 Adaptive Solar Shading"));
        assert!(plugin.enabled_by_default);
        assert!(registry.is_enabled("adaptive-facade-robotics"));
    }

    #[test]
    fn builtin_adaptive_facade_robotics_nodes_and_commands_exact() {
        let plugin = adaptive_facade_robotics_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.adaptive_shading_solar".to_string(),
                "math.robotic_timber_toolpath".to_string(),
                "solid.kinetic_origami_facade".to_string(),
                "solid.robotic_timber_pavilion".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "AdaptiveShading".to_string(),
                "RoboticToolpath".to_string(),
                "KineticOrigamiFacade".to_string(),
                "RoboticTimberPavilion".to_string(),
            ]
        );
    }

    #[test]
    fn adaptive_facade_robotics_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.adaptive_shading_solar",
            "math.robotic_timber_toolpath",
            "solid.kinetic_origami_facade",
            "solid.robotic_timber_pavilion",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "adaptive-facade-robotics", "{kind}");
        }
        assert!(registry.set_enabled("adaptive-facade-robotics", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.adaptive_shading_solar"));
        assert!(!kinds.contains(&"solid.robotic_timber_pavilion"));
        assert!(kinds.contains(&"solid.transit_corridor_blocks"));
        assert_eq!(active.len(), node_catalog().len() - 4);
        assert!(registry.set_enabled("adaptive-facade-robotics", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }

    #[test]
    fn builtin_crowd_pedsim_identity_and_reference() {
        let registry = PluginRegistry::with_builtin_plugins();
        let plugin = registry.get("crowd-pedsim").expect("crowd pedsim plugin");
        assert_eq!(
            plugin.name,
            "Pedestrian Crowd Dynamics & Evacuation (Helbing / Fruin / NFPA 130)"
        );
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(
            plugin.author,
            "TOMO3D Crowd Dynamics Lab (Helbing / Fruin / NFPA 130)"
        );
        assert_eq!(
            plugin.reference_url,
            "https://www.nfpa.org/codes-and-standards/nfpa-130-standard-development/130"
        );
        assert_eq!(plugin.category, "Crowd Dynamics & Evacuation");
        assert!(plugin.description.contains("Helbing & Molnar 1995 Social Force Model"));
        assert!(plugin.description.contains("Fruin 1971 Pedestrian Level of Service"));
        assert!(plugin.description.contains("NFPA 130"));
        assert!(plugin.enabled_by_default);
        assert!(registry.is_enabled("crowd-pedsim"));
    }

    #[test]
    fn builtin_crowd_pedsim_nodes_and_commands_exact() {
        let plugin = crowd_pedsim_plugin();
        assert_eq!(
            plugin.node_kinds,
            vec![
                "math.social_force_crowd".to_string(),
                "math.fruin_los_audit".to_string(),
                "solid.transit_concourse_hub".to_string(),
                "solid.stadium_vomitory_bowl".to_string(),
            ]
        );
        assert_eq!(
            plugin.commands,
            vec![
                "SocialForceCrowd".to_string(),
                "FruinLosAudit".to_string(),
                "TransitConcourse".to_string(),
                "StadiumVomitory".to_string(),
            ]
        );
    }

    #[test]
    fn crowd_pedsim_plugin_owns_nodes_and_disables_cleanly() {
        let mut registry = PluginRegistry::with_builtin_plugins();
        for kind in [
            "math.social_force_crowd",
            "math.fruin_los_audit",
            "solid.transit_concourse_hub",
            "solid.stadium_vomitory_bowl",
        ] {
            let owner = registry.plugin_for_node(kind).expect("owner");
            assert_eq!(owner.id, "crowd-pedsim", "{kind}");
        }
        assert!(registry.set_enabled("crowd-pedsim", false));
        let active = registry.active_node_catalog();
        let kinds: Vec<&str> = active.iter().map(|s| s.kind.as_str()).collect();
        assert!(!kinds.contains(&"math.social_force_crowd"));
        assert!(!kinds.contains(&"solid.stadium_vomitory_bowl"));
        assert!(kinds.contains(&"solid.robotic_timber_pavilion"));
        assert_eq!(active.len(), node_catalog().len() - 4);
        assert!(registry.set_enabled("crowd-pedsim", true));
        assert_eq!(registry.active_node_catalog().len(), node_catalog().len());
    }
}
