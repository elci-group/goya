//! [`SpatialSource`] adapter over Rugid's headless vector render path.

use crate::BRIDGE_ID;
use goya_avr::ingestion::{snap, ObservationPayload, Observer, SourceError, SpatialSource};
use goya_avr::representation::RepresentationClass;
use rugid::geometry3d::{Point3D, Rotation3D};
use rugid::physics::light::LightSource;
use rugid::physics::optics::Scene;
use rugid::shapes3d::{self, ShapeType};

/// A static Rugid 3D shape exposed as an AVR spatial source.
///
/// The source definition (shape, base size, lighting) is the state subset
/// consumed by the canonical compiler; render-time state (rotation) is
/// derived from the observer, never mutated here.
pub struct RugidShapeSource {
    pub shape: ShapeType,
    /// Model size at `reference_distance`.
    pub base_size: f32,
    /// Observer distance that renders the model at `base_size`.
    pub reference_distance: f32,
    /// Rugid optics scene (materials and lighting state, `L` and `M`).
    pub scene: Scene,
    /// SVG viewport centre used for the observation canvas.
    pub center: (f32, f32),
}

impl RugidShapeSource {
    pub fn new(shape: ShapeType, base_size: f32) -> Self {
        Self {
            shape,
            base_size,
            reference_distance: 2.0,
            scene: default_scene(),
            center: (400.0, 300.0),
        }
    }

    /// Import the static single-shape RDF subset supported by this bridge.
    /// Parse with RUGID itself, and refuse extra geometry, animation or material
    /// attributes rather than silently substituting a default specimen.
    pub fn from_rdf(text: &str) -> Result<Self, String> {
        use rugid::rdf::{ElementClass, RdfNode};
        if text.len() > 128 * 1024 { return Err("RDF asset exceeds 128 KiB".into()); }
        let doc = rugid::rdf::parse_document(text).map_err(|e|e.to_string())?;
        fn visit<'a>(n: &'a RdfNode, out: &mut Vec<&'a RdfNode>) -> Result<(),String> {
            match n.element {
                ElementClass::Window | ElementClass::Pane | ElementClass::Shape3D => {},
                _ => return Err(format!("unsupported RDF node {:?}", n.element))
            }
            out.push(n);
            for c in &n.children {visit(c,out)?;}
            Ok(())
        }
        let mut nodes=Vec::new();
        for n in &doc.roots {visit(n,&mut nodes)?;}
        let shapes:Vec<_>=nodes.iter().filter(|n|n.element==ElementClass::Shape3D).collect();
        if shapes.len()!=1 {return Err("AVR RDF bridge requires exactly one static shape3d".into());}
        let n=shapes[0];
        for key in n.attributes.keys() {
            if !["id","parent","type","origin","extent","size","opacity"].contains(&key.as_str()) {
                return Err(format!("unsupported RDF shape attribute {key}"));
            }
        }
        let shape=match n.get_str("type") {
            Some("octahedron")=>ShapeType::Octahedron,
            Some("cube")=>ShapeType::Cube,
            _=>return Err("unsupported RDF shape type".into())
        };
        if n.get_float("opacity").unwrap_or(1.0)!=1.0 || n.get_point("extent").unwrap_or((1.,1.))!=(1.,1.) {
            return Err("AVR RDF bridge requires opaque full-extent geometry".into());
        }
        let size=n.get_float("size").ok_or("RDF shape size missing")?;
        if !size.is_finite() || !(0.0..=1.0).contains(&size) || size==0.0 {return Err("invalid RDF shape size".into());}
        let origin=n.get_point("origin").unwrap_or((0.5,0.5));
        if !origin.0.is_finite() || !origin.1.is_finite() {return Err("invalid RDF origin".into());}
        // The bridge uses an 800x600 logical viewport. Size is proportional
        // to its shorter side, matching the RDF host's parent-relative scale.
        let mut source=Self::new(shape,size*600.0);
        source.center=(origin.0*800.0,origin.1*600.0);
        Ok(source)
    }

    /// Digest of the static model definition (§7.3 source asset digest).
    /// Lights participate; the scene's faces do not (Rugid derives faces
    /// from the shape at render time).
    fn definition_digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(BRIDGE_ID.as_bytes());
        hasher.update(format!("{:?}", self.shape).as_bytes());
        hasher.update(self.base_size.to_le_bytes());
        hasher.update(self.reference_distance.to_le_bytes());
        for light in &self.scene.lights {
            hasher.update(format!("{light:?}").as_bytes());
        }
        hasher.update((self.scene.ambient_light.0 as u32).to_le_bytes());
        hasher.update((self.scene.ambient_light.1 as u32).to_le_bytes());
        hasher.update((self.scene.ambient_light.2 as u32).to_le_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        format!("sha256:{hex}")
    }
}

impl SpatialSource for RugidShapeSource {
    fn source_digest(&self) -> String {
        self.definition_digest()
    }

    fn render(&self, observer: &Observer) -> Result<ObservationPayload, SourceError> {
        if observer.distance <= 0.0 {
            return Err(SourceError::UnsupportedObservation);
        }
        // Ingestion contract: render the snapped observer, so a canonical
        // payload is a function of the quantised observation state (§7.3)
        // and exact retrieval reproduces it bit for bit.
        let o = snap(observer);
        // Camera-model decision: observer (azimuth, elevation) ≡ model
        // rotated by (elevation, azimuth). Rugid's camera is fixed at −Z.
        let rotation = Rotation3D::new(o.elevation_deg, o.azimuth_deg, 0.0);
        // Distance-driven zoom: Rugid's projection has a fixed focal
        // length, so distance maps to equivalent model size.
        let size = self.base_size * (self.reference_distance / o.distance);
        if !size.is_finite() || size <= 0.0 {
            return Err(SourceError::UnsupportedObservation);
        }
        let svg = shapes3d::render_shape(
            self.shape,
            self.center.0,
            self.center.1,
            size,
            rotation,
            1.0,
            Point3D::zero(),
            &self.scene,
        );
        if svg.is_empty() {
            return Err(SourceError::RenderFailed("empty render".into()));
        }
        Ok(ObservationPayload {
            representation: RepresentationClass::Vec,
            bytes: svg.into_bytes(),
        })
    }
}

/// A deterministic default optics scene for canonical compilation: one
/// directional light plus the Scene default ambient. Canonical identity
/// folds the lighting state in, so scenes must be constructed
/// deterministically (§7.3).
pub fn default_scene() -> Scene {
    let mut scene = Scene::new();
    // Rugid's convention: light coming from the viewer's upper left.
    scene.add_light(LightSource::directional(
        Point3D::new(-1.0, 1.0, 2.0),
        (255, 255, 255),
        1.0,
    ));
    scene
}


/// One room of a navigation environment: a static Rugid model observed
/// from discrete camera positions laid out along the room's x axis (§5.3).
pub struct RugidEnvironmentRoom {
    pub shape: ShapeType,
    /// Model size at `reference_distance`.
    pub base_size: f32,
    /// World-space camera positions, one per navigation node. Model
    /// offset at a node is the negation of the node position (camera at
    /// `p` ≡ model at `−p` with Rugid's fixed −Z camera).
    pub node_positions: Vec<(f32, f32, f32)>,
}

/// A multi-room Rugid environment exposed as an AVR
/// [`EnvironmentalSource`](goya_avr::navigation::EnvironmentalSource).
///
/// Rugid has no environment/camera-node substrate (ADR-AVR-001 audit F1),
/// so node movement is expressed through model offsets: a genuinely
/// node-dependent render path over real Rugid geometry, lighting and
/// projection, standing in for a future native substrate.
pub struct RugidNavigationSource {
    pub rooms: Vec<RugidEnvironmentRoom>,
    pub reference_distance: f32,
    /// Shared optics scene (lighting and material state, §6.1 L/M).
    pub scene: Scene,
    pub center: (f32, f32),
}

impl RugidNavigationSource {
    pub fn new(rooms: Vec<RugidEnvironmentRoom>) -> Self {
        Self { rooms, reference_distance: 2.0, scene: default_scene(), center: (400.0, 300.0) }
    }

    fn node_location(&self, node: u32) -> Option<(&RugidEnvironmentRoom, usize)> {
        let mut accumulated = 0u32;
        for room in &self.rooms {
            if node < accumulated + room.node_positions.len() as u32 {
                return Some((room, (node - accumulated) as usize));
            }
            accumulated += room.node_positions.len() as u32;
        }
        None
    }
}

impl goya_avr::navigation::EnvironmentalSource for RugidNavigationSource {
    fn source_digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(BRIDGE_ID.as_bytes());
        hasher.update(b"navigation-environment");
        for room in &self.rooms {
            hasher.update(format!("{:?}", room.shape).as_bytes());
            hasher.update(room.base_size.to_le_bytes());
            for (x, y, z) in &room.node_positions {
                hasher.update(x.to_le_bytes());
                hasher.update(y.to_le_bytes());
                hasher.update(z.to_le_bytes());
            }
        }
        hasher.update(self.reference_distance.to_le_bytes());
        for light in &self.scene.lights {
            hasher.update(format!("{light:?}").as_bytes());
        }
        hasher.update((self.scene.ambient_light.0 as u32).to_le_bytes());
        hasher.update((self.scene.ambient_light.1 as u32).to_le_bytes());
        hasher.update((self.scene.ambient_light.2 as u32).to_le_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        format!("sha256:{hex}")
    }

    fn render_node(
        &self,
        node: u32,
        view: &Observer,
    ) -> Result<ObservationPayload, SourceError> {
        let Some((room, index)) = self.node_location(node) else {
            return Err(SourceError::UnsupportedObservation);
        };
        if view.distance <= 0.0 {
            return Err(SourceError::UnsupportedObservation);
        }
        let o = snap(view);
        let (px, py, pz) = room.node_positions[index];
        let offset = Point3D::new(-px, -py, -pz);
        let rotation = Rotation3D::new(o.elevation_deg, o.azimuth_deg, 0.0);
        let size = room.base_size * (self.reference_distance / o.distance);
        if !size.is_finite() || size <= 0.0 {
            return Err(SourceError::UnsupportedObservation);
        }
        let svg = shapes3d::render_shape(
            room.shape,
            self.center.0,
            self.center.1,
            size,
            rotation,
            1.0,
            offset,
            &self.scene,
        );
        if svg.is_empty() {
            return Err(SourceError::RenderFailed("empty render".into()));
        }
        Ok(ObservationPayload { representation: RepresentationClass::Vec, bytes: svg.into_bytes() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use goya_avr::canonical::{compile, states_are_reproducible, CompilationBudget};
    use goya_avr::domain::ObservationDomain;
    use goya_avr::ingestion::Observer;
    use goya_avr::retrieval::{resolve, Resolution, UnsupportedReason};
    use goya_avr::sampling::SamplingPolicy;

    fn observer(azimuth: f32, elevation: f32, distance: f32) -> Observer {
        Observer { azimuth_deg: azimuth, elevation_deg: elevation, distance, fov_deg: 60.0 }
    }

    fn budget() -> CompilationBudget {
        CompilationBudget { max_observations: 4096, max_payload_bytes: 64 << 20 }
    }

    #[test]
    fn source_digest_is_stable_and_definition_sensitive() {
        let a = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let b = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let c = RugidShapeSource::new(ShapeType::F1Car, 100.0);
        assert_eq!(a.source_digest(), b.source_digest());
        assert_ne!(a.source_digest(), c.source_digest());
    }

    #[test]
    fn observation_render_is_deterministic_and_view_dependent() {
        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let front = observer(0.0, 0.0, 2.0);
        let side = observer(90.0, 0.0, 2.0);

        let front_a = source.render(&front).expect("front render");
        let front_b = source.render(&front).expect("front render again");
        assert_eq!(front_a, front_b, "same observer, same payload");
        assert_eq!(front_a.representation, RepresentationClass::Vec);

        let side_svg = source.render(&side).expect("side render");
        assert_ne!(front_a, side_svg, "different observer, different observation");
        assert!(side_svg.bytes.starts_with(b"<"));
    }

    #[test]
    fn canonical_compilation_and_exact_retrieval_round_trip() {
        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let policy = SamplingPolicy { initial_samples: 64, distance: 2.0, fov_deg: 60.0 };
        let report = compile(
            &source,
            ObservationDomain::Spherical,
            &policy,
            &budget(),
        )
        .expect("canonical compilation of a Rugid cube");

        assert!(report.complete);
        assert_eq!(report.generated, 64);
        assert!(report.canonical_digest.starts_with("sha256:"));

        // Exact retrieval of every compiled observation, verified against a
        // direct render of the same observer.
        for record in &report.inventory.observations {
            let azimuth = record.state.orientation[0] as f32 / 100.0;
            let elevation = record.state.orientation[1] as f32 / 100.0;
            let distance = record.state.camera[0] as f32 / 256.0;
            let request = observer(azimuth, elevation, distance);
            match resolve(&report, &request) {
                Resolution::Exact(payload) => {
                    let direct = source.render(&request).expect("direct render");
                    assert_eq!(payload.bytes, direct.bytes);
                }
                other => panic!("compiled observation failed to resolve: {other:?}"),
            }
        }
    }

    #[test]
    fn compilation_is_reproducible_across_runs() {
        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let policy = SamplingPolicy { initial_samples: 16, distance: 2.0, fov_deg: 60.0 };
        let a = compile(
            &source,
            ObservationDomain::Orbital,
            &policy,
            &budget(),
        )
        .expect("first compilation");
        let b = compile(
            &source,
            ObservationDomain::Orbital,
            &policy,
            &budget(),
        )
        .expect("second compilation");
        assert!(states_are_reproducible(&a, &b), "canonical identity must hold");
    }

    #[test]
    fn uncompiled_in_domain_request_fails_explicitly() {
        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let policy = SamplingPolicy { initial_samples: 8, distance: 2.0, fov_deg: 60.0 };
        let report = compile(&source, ObservationDomain::Orbital, &policy, &budget())
            .expect("compilation");

        let between = observer(10.0, 0.0, 2.0);
        assert_eq!(
            resolve(&report, &between),
            Resolution::Unsupported(UnsupportedReason::NotCompiled)
        );
        // No fallback: the store has exactly the compiled payloads.
        assert_eq!(report.store.len(), 8);
    }

    #[test]
    fn out_of_domain_request_is_rejected() {
        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let policy = SamplingPolicy { initial_samples: 8, distance: 2.0, fov_deg: 60.0 };
        let report = compile(&source, ObservationDomain::Hemispherical, &policy, &budget())
            .expect("compilation");

        let below = observer(0.0, -30.0, 2.0);
        assert_eq!(
            resolve(&report, &below),
            Resolution::Unsupported(UnsupportedReason::OutsideDomain)
        );
    }

    #[test]
    fn relational_derivation_resolves_real_rugid_observations() {
        // Phase 2: derive a relational inventory from a real Rugid model;
        // anchors resolve Hot, neighbourhood members resolve Cold, and
        // both are bit-identical to a direct render of the same observer.
        use goya_avr::derivation::{DerivationProfile, InventoryProfile};
        use goya_avr::retrieval::{resolve_derived, DerivedResolution};
        use goya_avr::target::{derive, Tier};

        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let policy = SamplingPolicy { initial_samples: 256, distance: 2.0, fov_deg: 60.0 };
        let report = compile(&source, ObservationDomain::Spherical, &policy, &budget())
            .expect("canonical compilation");

        let profile = DerivationProfile {
            profile: InventoryProfile::Relational,
            canonical_digest: report.canonical_digest.clone(),
            index: goya_avr::derivation::IndexPolicy {
                primary_nodes: 16,
                max_neighbourhood_size: 64,
                preserve_canonical_granularity: true,
                allow_pruning: false,
            },
            reconstruction: goya_avr::derivation::ReconstructionPolicy {
                max_dependency_depth: 4,
                allowed_encodings: vec![
                    goya_avr::encoding::EncodingClass::Anchor,
                    goya_avr::encoding::EncodingClass::Copy,
                    goya_avr::encoding::EncodingClass::Shared,
                    goya_avr::encoding::EncodingClass::Delta,
                ],
            },
            residency: goya_avr::derivation::ResidencyPolicy {
                asset_budget_bytes: u64::MAX,
                prefetch_neighbourhoods: 1,
            },
            max_silhouette_error_px: 1,
            allow_live_fallback: false,
        };
        let derivation = derive(&report, &profile, None).expect("relational derivation");
        assert_eq!(derivation.metrics.canonical_observations, 256);
        assert_eq!(derivation.metrics.directly_indexed, 16);
        assert_eq!(derivation.metrics.retained_observations, 256);
        assert!(derivation.metrics.residency_reduction_bp >= 8000);

        // Every retained observation resolves exactly; a sample of them is
        // bit-identical to a direct render.
        let mut hot_seen = 0;
        let mut cold_seen = 0;
        for record in &derivation.inventory.observations {
            let azimuth = record.state.orientation[0] as f32 / 100.0;
            let elevation = record.state.orientation[1] as f32 / 100.0;
            let distance = record.state.camera[0] as f32 / 256.0;
            let request = observer(azimuth, elevation, distance);
            match resolve_derived(&derivation, &request, None) {
                DerivedResolution::Exact { payload, tier, .. } => {
                    match tier {
                        Tier::Hot => hot_seen += 1,
                        Tier::Cold => cold_seen += 1,
                    }
                    if cold_seen <= 4 || hot_seen <= 4 {
                        let direct = source.render(&request).expect("direct render");
                        assert_eq!(payload.bytes, direct.bytes);
                    }
                }
                other => panic!("retained observation failed to resolve: {other:?}"),
            }
        }
        assert_eq!(hot_seen, 16, "anchors resolve from the hot tier");
        assert_eq!(cold_seen, 240, "neighbourhood members resolve from the cold tier");

        // In-domain but under-observed states fail explicitly.
        let between = observer(1.0, 1.0, 2.0);
        assert_eq!(
            resolve_derived(&derivation, &between, None),
            DerivedResolution::Unsupported(goya_avr::retrieval::UnsupportedReason::NotCompiled)
        );
    }

    #[test]
    fn delta_encoding_compresses_real_svg_observations() {
        // Phase 3 (§12.2): real Rugid SVG observations share most lines
        // between neighbouring views, so differential encoding against the
        // neighbourhood anchor must reduce persistent storage — and every
        // delta must reconstruct bit-identically without re-rendering.
        use goya_avr::derivation::{DerivationProfile, InventoryProfile};
        use goya_avr::encoding::EncodingClass;
        use goya_avr::retrieval::{resolve_derived, DerivedResolution};
        use goya_avr::target::derive;

        let source = RugidShapeSource::new(ShapeType::Cube, 100.0);
        let policy = SamplingPolicy { initial_samples: 256, distance: 2.0, fov_deg: 60.0 };
        let report = compile(&source, ObservationDomain::Spherical, &policy, &budget())
            .expect("canonical compilation");

        let profile = DerivationProfile {
            profile: InventoryProfile::Relational,
            canonical_digest: report.canonical_digest.clone(),
            index: goya_avr::derivation::IndexPolicy {
                primary_nodes: 16,
                max_neighbourhood_size: 64,
                preserve_canonical_granularity: true,
                allow_pruning: false,
            },
            reconstruction: goya_avr::derivation::ReconstructionPolicy {
                max_dependency_depth: 4,
                allowed_encodings: vec![
                    goya_avr::encoding::EncodingClass::Anchor,
                    goya_avr::encoding::EncodingClass::Copy,
                    goya_avr::encoding::EncodingClass::Shared,
                    goya_avr::encoding::EncodingClass::Delta,
                ],
            },
            residency: goya_avr::derivation::ResidencyPolicy {
                asset_budget_bytes: u64::MAX,
                prefetch_neighbourhoods: 1,
            },
            max_silhouette_error_px: 1,
            allow_live_fallback: false,
        };
        let derivation = derive(&report, &profile, None).expect("relational derivation");

        let delta_count = derivation
            .encodings
            .values()
            .filter(|e| **e == EncodingClass::Delta)
            .count();
        assert!(
            delta_count > 0,
            "real SVG observations must delta-compress against their anchors"
        );
        assert!(
            derivation.metrics.stored_payload_bytes < derivation.metrics.canonical_payload_bytes,
            "differential encoding must reduce stored bytes (§12.5)"
        );

        // Every delta resolves exactly, bit-identical to a direct render.
        let mut delta_resolved = 0;
        for (id, encoding) in &derivation.encodings {
            if *encoding != EncodingClass::Delta {
                continue;
            }
            let record = derivation
                .inventory
                .observations
                .iter()
                .find(|r| r.id.0 == *id)
                .expect("record");
            let request = observer(
                record.state.orientation[0] as f32 / 100.0,
                record.state.orientation[1] as f32 / 100.0,
                record.state.camera[0] as f32 / 256.0,
            );
            match resolve_derived(&derivation, &request, None) {
                DerivedResolution::Exact { payload, fidelity, .. } => {
                    assert_eq!(fidelity, goya_avr::inventory::FidelityClass::Exact);
                    let direct = source.render(&request).expect("direct render");
                    assert_eq!(payload.bytes, direct.bytes, "delta must be bit-identical");
                    delta_resolved += 1;
                }
                other => panic!("delta {id} failed to resolve: {other:?}"),
            }
        }
        assert_eq!(delta_resolved, delta_count);
        assert_eq!(derivation.inventory.reconstruction.verify(), Ok(()));
    }

    #[test]
    fn vehicle_shapes_compile_and_retrieve() {
        // §20 POC shapes: the bridge serves them without Rugid changes.
        for shape in [ShapeType::F1Car, ShapeType::MercedesW14] {
            let source = RugidShapeSource::new(shape, 80.0);
            let policy = SamplingPolicy { initial_samples: 8, distance: 2.0, fov_deg: 60.0 };
            let report = compile(&source, ObservationDomain::Orbital, &policy, &budget())
                .unwrap_or_else(|e| panic!("{shape:?} compilation failed: {e:?}"));
            assert!(report.complete);
            let front = observer(0.0, 0.0, 2.0);
            assert!(matches!(resolve(&report, &front), Resolution::Exact(_)));
        }
    }
}
