//! Explicit preparation of the four quality variants for the current scene/weather.
//! Uses normal adapter requests, never author documents or a renderer fork.
use crate::{
    GlobalQualityRequest, GlobalQualityStats, GovernedAssetKitReadiness, WeatherRuntimeState,
};
use bevy::{
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, RenderApp,
        render_resource::{CachedPipelineState, PipelineCache},
    },
    shader::ShaderCacheError,
};
use forge_project::{VisualQualityTier, WeatherState, effective_quality::QualitySubstitution};
use serde::Serialize;

const TIMEOUT_SECONDS: f64 = 120.0;
const STABLE_OBSERVATIONS: u32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileWarmupPhase {
    #[default]
    Idle,
    Warming,
    Ready,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Default, Serialize)]
struct CacheSample {
    sequence: u64,
    total: usize,
    pending: usize,
    failed: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PreparedQualityVariant {
    pub tier: VisualQualityTier,
    pub pipelines: usize,
    /// Elapsed since the initial request, including initial scene readiness.
    pub elapsed_seconds: f64,
    /// Elapsed since this tier was requested, excluding the initial wait.
    pub preparation_seconds: f64,
    pub substitutions: Vec<QualitySubstitution>,
}

#[derive(Clone, Debug, Default, Resource, Serialize)]
pub struct ProfileWarmup {
    pub phase: ProfileWarmupPhase,
    pub completed: Vec<PreparedQualityVariant>,
    pub error: Option<String>,
    pub elapsed_seconds: f64,
    #[serde(skip)]
    start_requested: bool,
    #[serde(skip)]
    original: Option<(VisualQualityTier, bool, WeatherState)>,
    #[serde(skip)]
    owned_revision: Option<u64>,
    #[serde(skip)]
    initial_revision: u64,
    #[serde(skip)]
    started: f64,
    #[serde(skip)]
    variant_started: f64,
    #[serde(skip)]
    sample: CacheSample,
    #[serde(skip)]
    last_sample: CacheSample,
    #[serde(skip)]
    stable: u32,
}

impl ProfileWarmup {
    /// Explicit opt-in; repeated clicks while preparing do not restart the deadline.
    pub fn request(&mut self) {
        if !self.is_warming() {
            *self = Self {
                start_requested: true,
                ..default()
            };
        }
    }
    #[must_use]
    pub fn is_warming(&self) -> bool {
        self.phase == ProfileWarmupPhase::Warming || self.start_requested
    }
    pub(crate) fn permits_capture(&self) -> bool {
        !self.start_requested
            && matches!(
                self.phase,
                ProfileWarmupPhase::Idle | ProfileWarmupPhase::Ready
            )
    }
    fn fail(&mut self, request: &mut GlobalQualityRequest, reason: &str) {
        let mut message = reason.to_owned();
        if let Some((tier, adaptive, _)) = self.original
            && self.owned_revision.unwrap_or(self.initial_revision) == request.snapshot().2
        {
            request.request(tier);
            if adaptive {
                request.enable_adaptation();
            }
            message.push_str(" Retour au profil initial demandé.");
        }
        self.start_requested = false;
        self.phase = ProfileWarmupPhase::Failed;
        self.error = Some(message);
    }

    fn failure_reason(&self, stats: &GlobalQualityStats, kit_ready: bool) -> Option<String> {
        if self.sample.failed > 0 {
            return Some(
                "Échec de la préparation graphique. Consultez le diagnostic des shaders.".into(),
            );
        }
        if !self.elapsed_seconds.is_finite() || self.elapsed_seconds < 0.0 {
            return Some("Chronomètre de préparation indisponible.".into());
        }
        if self.elapsed_seconds < TIMEOUT_SECONDS {
            return None;
        }
        let blockers = stats
            .effective
            .as_ref()
            .and_then(|e| e.plan.as_ref())
            .filter(|plan| plan.requested_tier == stats.requested_tier)
            .map(|p| {
                p.blockers
                    .iter()
                    .map(|b| b.label_fr())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let cause = if !blockers.is_empty() {
            format!("Effets non disponibles ou non vérifiés ({blockers}).")
        } else if !kit_ready {
            "Les ressources de la scène ne sont pas prêtes.".into()
        } else if self.sample.pending > 0 {
            "La préparation des shaders reste en attente.".into()
        } else if self.sample.total == 0 {
            "Aucune préparation graphique observée.".into()
        } else {
            "Le rendu du profil reste à confirmer.".into()
        };
        Some(format!("Délai dépassé. {cause}"))
    }

    fn label(&self, now: f64) -> String {
        if self.is_warming() {
            return format!(
                "Préparation des profils graphiques ({}/5)\nLa scène reste affichée.",
                self.completed.len()
            );
        }
        if let Some(error) = &self.error {
            return error.clone();
        }
        // Only the restored tier is active. Earlier variants stay in the diagnostic.
        if self.phase == ProfileWarmupPhase::Ready
            && (0.0..10.0).contains(&(now - self.started - self.elapsed_seconds))
            && let Some(last) = self.completed.last()
        {
            return last
                .substitutions
                .iter()
                .map(|s| s.explanation_fr())
                .collect::<Vec<_>>()
                .join("\n");
        }
        String::new()
    }

    fn begin_or_resume(
        &mut self,
        request: &mut GlobalQualityRequest,
        weather: Option<&WeatherRuntimeState>,
        now: f64,
    ) -> bool {
        if self.start_requested {
            let Some(weather) = weather else {
                self.fail(request, "La météo de la scène est indisponible.");
                return false;
            };
            let (tier, adaptive, _) = request.snapshot();
            request.request(tier);
            self.start_requested = false;
            self.phase = ProfileWarmupPhase::Warming;
            self.original = Some((tier, adaptive, weather.target_state()));
            self.started = now;
            self.initial_revision = request.snapshot().2;
        }
        self.elapsed_seconds = now - self.started;
        let Some((original_tier, adaptive, original_weather)) = self.original else {
            return false;
        };
        let newer_quality =
            self.owned_revision.unwrap_or(self.initial_revision) != request.snapshot().2;
        let changed_weather = weather.is_none_or(|w| w.target_state() != original_weather);
        if newer_quality || changed_weather {
            if !newer_quality {
                request.request(original_tier);
                if adaptive {
                    request.enable_adaptation();
                }
            }
            self.phase = ProfileWarmupPhase::Cancelled;
            self.error =
                Some("Préparation annulée après un changement de profil ou de météo.".into());
            return false;
        }
        true
    }

    fn tier(&self) -> Option<VisualQualityTier> {
        match self.completed.len() {
            0 => Some(VisualQualityTier::Low),
            1 => Some(VisualQualityTier::Medium),
            2 => Some(VisualQualityTier::High),
            3 => Some(VisualQualityTier::Ultra),
            4 => self.original.map(|original| original.0),
            _ => None,
        }
    }
    fn cache_stable(&mut self, ready: bool) -> bool {
        if !ready || self.sample.total == 0 || self.sample.pending > 0 || self.sample.failed > 0 {
            self.stable = 0;
        } else if self.sample.sequence != self.last_sample.sequence {
            self.stable = if self.sample.total == self.last_sample.total {
                self.stable.saturating_add(1)
            } else {
                1
            };
        }
        self.last_sample = self.sample.clone();
        self.stable >= STABLE_OBSERVATIONS
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<ProfileWarmup>()
        .add_systems(Last, advance.after(crate::global_quality::observe))
        .add_systems(Update, publish);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(ExtractSchedule, observe_cache);
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy extraction parameters")]
fn observe_cache(mut main: ResMut<MainWorld>, cache: Res<PipelineCache>) {
    let Some(mut state) = main.get_resource_mut::<ProfileWarmup>() else {
        return;
    };
    if !state.is_warming() {
        return;
    }
    let mut sample = CacheSample {
        sequence: state.sample.sequence.wrapping_add(1),
        ..default()
    };
    for pipeline in cache.pipelines() {
        sample.total += 1;
        match &pipeline.state {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Queued
            | CachedPipelineState::Creating(_)
            | CachedPipelineState::Err(
                ShaderCacheError::ShaderNotLoaded(_)
                | ShaderCacheError::ShaderImportNotYetAvailable,
            ) => sample.pending += 1,
            CachedPipelineState::Err(_) => sample.failed += 1,
        }
    }
    state.sample = sample;
}

fn applied(stats: &GlobalQualityStats, tier: VisualQualityTier) -> bool {
    stats.requested_tier == tier
        && stats.requests_dispatched
        && stats.available_budgets_projected
        && stats.application.as_ref().is_some_and(|a| {
            a.status == "plan_application_ready"
                && a.gpu_ready
                && a.error.is_none()
                && a.projected_domains.iter().all(|ready| *ready)
                && a.identity.is_some_and(|identity| {
                    stats.effective.as_ref().is_some_and(|e| {
                        Some(identity.plan_hash) == e.plan_hash
                            && e.plan.as_ref().is_some_and(|p| {
                                identity.adapter_generation == p.adapter_generation
                            })
                    })
                })
        })
        && stats.effective.as_ref().is_some_and(|e| {
            e.status == "plan_application_ready"
                && e.gpu_ready
                && e.error.is_none()
                && e.plan.as_ref().is_some_and(|p| {
                    p.requested_tier == tier && p.blockers.is_empty() && p.source_bindings.is_some()
                })
        })
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn advance(
    mut state: ResMut<ProfileWarmup>,
    mut request: ResMut<GlobalQualityRequest>,
    quality: Res<GlobalQualityStats>,
    weather: Option<Res<WeatherRuntimeState>>,
    kit: Option<Res<GovernedAssetKitReadiness>>,
    time: Option<Res<Time<Real>>>,
) {
    if !state.is_warming() {
        return;
    }
    let Some(time) = time else {
        state.fail(
            &mut request,
            "La préparation nécessite une horloge en temps réel.",
        );
        return;
    };
    if !state.begin_or_resume(&mut request, weather.as_deref(), time.elapsed_secs_f64()) {
        return;
    }
    let Some((original_tier, adaptive, _)) = state.original else {
        return;
    };
    let kit_ready = kit.as_ref().is_none_or(|k| k.ready);
    if let Some(reason) = state.failure_reason(&quality, kit_ready) {
        state.fail(&mut request, &reason);
        return;
    }
    let Some(tier) = state.tier() else {
        return;
    };
    if state.owned_revision.is_none() {
        if !applied(&quality, original_tier) || !kit_ready {
            return;
        }
        request.request(tier);
        state.owned_revision = Some(request.snapshot().2);
        state.variant_started = state.elapsed_seconds;
        state.last_sample = state.sample.clone();
        return;
    }
    if !state.cache_stable(applied(&quality, tier) && kit_ready) {
        return;
    }
    let record = PreparedQualityVariant {
        tier,
        pipelines: state.sample.total,
        elapsed_seconds: state.elapsed_seconds,
        preparation_seconds: state.elapsed_seconds - state.variant_started,
        substitutions: quality
            .effective
            .as_ref()
            .and_then(|e| e.plan.as_ref())
            .map(|p| p.substitutions.clone())
            .unwrap_or_default(),
    };
    info!(target: "forge::proof", event_kind = "quality_variant_prepared", tier = ?tier,
        pipelines = record.pipelines, elapsed_seconds = record.elapsed_seconds,
        preparation_seconds = record.preparation_seconds, substitutions = ?record.substitutions,
        "Known quality variant prepared; not a hitch-free guarantee");
    state.completed.push(record);
    if let Some(next) = state.tier() {
        request.request(next);
        state.owned_revision = Some(request.snapshot().2);
        state.variant_started = state.elapsed_seconds;
        state.stable = 0;
        state.last_sample = state.sample.clone();
    } else {
        if adaptive {
            request.enable_adaptation();
        }
        state.phase = ProfileWarmupPhase::Ready;
    }
}

#[derive(Component)]
struct PreparationText;
#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn publish(
    mut commands: Commands,
    state: Res<ProfileWarmup>,
    time: Option<Res<Time<Real>>>,
    #[cfg(not(target_arch = "wasm32"))] fonts: Option<ResMut<Assets<Font>>>,
    mut text: Query<(&mut Text, &mut Visibility), With<PreparationText>>,
) {
    if !state.is_changed() && state.phase != ProfileWarmupPhase::Ready {
        return;
    }
    let label = state.label(time.as_ref().map_or(0.0, |time| time.elapsed_secs_f64()));
    if let Ok((mut text, mut visibility)) = text.single_mut() {
        if text.0 == label {
            return;
        }
        *visibility = if label.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        text.0 = label;
    } else if !label.is_empty() {
        commands.spawn((
            PreparationText,
            Visibility::Inherited,
            Text::new(label),
            TextFont {
                #[cfg(not(target_arch = "wasm32"))]
                font: fonts
                    .map(|mut fonts| crate::native_gameplay::native_ui_font(&mut fonts))
                    .unwrap_or_default(),
                font_size: bevy::text::FontSize::Px(20.0),
                ..default()
            },
            TextColor(Color::WHITE),
            BackgroundColor(Color::srgb(0.02, 0.03, 0.05)),
            GlobalZIndex(1000),
            Node {
                position_type: PositionType::Absolute,
                max_width: percent(55),
                left: px(16),
                bottom: px(80),
                padding: UiRect::all(px(16)),
                ..default()
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(crate::GlobalQualityPlugin(VisualQualityTier::High));
        let document = serde_json::from_str(include_str!(
            "../../../examples/visual_valley/weather.v1.json"
        ))
        .unwrap();
        app.insert_resource(WeatherRuntimeState::at_state(
            &document,
            WeatherState::Clear,
        ));
        app.init_resource::<Time<Real>>();
        app
    }

    fn report_effective_tier(app: &mut App, tier: VisualQualityTier, sequence: u64) {
        use crate::global_quality::{EffectiveQualityEvidence, QualityApplicationEvidence};
        let profile = forge_project::VisualValleyQualityProfileDocument::from_json(include_str!(
            "../../../examples/visual_valley/quality-profile.v1.json"
        ))
        .unwrap();
        let guard = crate::global_quality::test_plan::guard_with_sequence(&profile, tier, sequence);
        let mut stats = app.world_mut().resource_mut::<GlobalQualityStats>();
        stats.requested_tier = tier;
        stats.requests_dispatched = true;
        stats.available_budgets_projected = true;
        stats.effective = Some(EffectiveQualityEvidence {
            status: "plan_application_ready",
            plan: Some(guard.plan().clone()),
            plan_hash: Some(guard.identity().plan_hash),
            error: None,
            gpu_ready: true,
        });
        stats.application = Some(QualityApplicationEvidence {
            status: "plan_application_ready",
            identity: Some(guard.identity()),
            projected_domains: [true; 7],
            gpu_ready: true,
            error: None,
        });
    }

    fn observe_frame(app: &mut App, millis: u64, failed: usize) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_millis(millis));
        {
            let mut state = app.world_mut().resource_mut::<ProfileWarmup>();
            state.sample.sequence += 1;
            state.sample.total = 12;
            state.sample.failed = failed;
        }
        app.world_mut().run_system_once(advance).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_preparation_banner_uses_the_bundled_ui_font() {
        let mut app = App::new();
        app.init_resource::<ProfileWarmup>()
            .init_resource::<Assets<Font>>()
            .add_systems(Update, publish);
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.update();
        let expected = crate::native_gameplay::native_ui_font(
            &mut app.world_mut().resource_mut::<Assets<Font>>(),
        );
        let world = app.world_mut();
        let (text, font) = world
            .query_filtered::<(&Text, &TextFont), With<PreparationText>>()
            .single(world)
            .unwrap();
        assert!(text.0.contains("Préparation"));
        assert_eq!(font.font, expected);
    }

    #[test]
    fn unavailable_effects_are_visible_only_for_the_restored_plan_and_costs_are_separate() {
        let mut app = test_app();
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.world_mut().run_system_once(advance).unwrap();
        report_effective_tier(&mut app, VisualQualityTier::High, 1);
        observe_frame(&mut app, 500, 0);
        for sequence in 2..=6 {
            let tier = app.world().resource::<GlobalQualityRequest>().snapshot().0;
            report_effective_tier(&mut app, tier, sequence);
            for _ in 0..STABLE_OBSERVATIONS {
                observe_frame(&mut app, 25, 0);
            }
        }
        let state = app.world().resource::<ProfileWarmup>();
        assert!(state.permits_capture());
        assert_eq!(state.phase, ProfileWarmupPhase::Ready);
        assert_eq!(state.completed.len(), 5);
        assert!(
            state
                .completed
                .iter()
                .all(|v| (v.preparation_seconds - 0.2).abs() < 1e-6)
        );
        assert!((state.elapsed_seconds - 1.5).abs() < 1e-6);
        let restored = state.completed.last().unwrap();
        assert_eq!(restored.tier, VisualQualityTier::High);
        assert!(
            restored
                .substitutions
                .contains(&QualitySubstitution::ScreenRefractionToSurfaceTint)
        );
        assert!(
            restored
                .substitutions
                .contains(&QualitySubstitution::VolumetricToAuthoredDistanceFog)
        );
        let label = state.label(1.6);
        assert!(
            label.contains("réfraction à l’écran") && label.contains("brouillard volumétrique")
        );
        assert!(state.label(12.0).is_empty());
    }

    #[test]
    fn failed_shader_overrides_a_valid_substitute_and_a_retry_uses_fresh_samples() {
        let mut app = test_app();
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        report_effective_tier(&mut app, VisualQualityTier::High, 1);
        observe_frame(&mut app, 10, 0);
        report_effective_tier(&mut app, VisualQualityTier::Low, 2);
        for _ in 1..STABLE_OBSERVATIONS {
            observe_frame(&mut app, 25, 0);
        }
        observe_frame(&mut app, 25, 1);
        let state = app.world().resource::<ProfileWarmup>();
        assert_eq!(state.phase, ProfileWarmupPhase::Failed);
        assert!(state.label(0.3).contains("shaders"));
        assert!(!state.permits_capture());
        assert!(state.completed.is_empty());
        assert_eq!(
            app.world().resource::<GlobalQualityRequest>().snapshot().0,
            VisualQualityTier::High
        );
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.world_mut().run_system_once(advance).unwrap();
        let state = app.world().resource::<ProfileWarmup>();
        assert_eq!(state.phase, ProfileWarmupPhase::Warming);
        assert_eq!(state.sample.total, 0);
        assert!(state.error.is_none());
    }

    #[test]
    fn missing_clock_restores_our_tier_but_does_not_override_another_choice() {
        for override_user in [false, true] {
            let mut app = test_app();
            app.world_mut().resource_mut::<ProfileWarmup>().request();
            report_effective_tier(&mut app, VisualQualityTier::High, 1);
            observe_frame(&mut app, 10, 0);
            assert_eq!(
                app.world().resource::<GlobalQualityRequest>().snapshot().0,
                VisualQualityTier::Low
            );
            if override_user {
                app.world_mut()
                    .resource_mut::<GlobalQualityRequest>()
                    .request(VisualQualityTier::Medium);
            }
            app.world_mut().remove_resource::<Time<Real>>();
            app.world_mut().run_system_once(advance).unwrap();
            let state = app.world().resource::<ProfileWarmup>();
            assert_eq!(state.phase, ProfileWarmupPhase::Failed);
            assert_eq!(
                state.label(0.0).contains("Retour au profil"),
                !override_user
            );
            let expected = if override_user {
                VisualQualityTier::Medium
            } else {
                VisualQualityTier::High
            };
            assert_eq!(
                app.world().resource::<GlobalQualityRequest>().snapshot().0,
                expected
            );
        }
    }

    #[test]
    fn unresolved_capability_names_its_blocker_without_reporting_a_fallback() {
        let mut app = test_app();
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.world_mut().run_system_once(advance).unwrap();
        report_effective_tier(&mut app, VisualQualityTier::High, 1);
        app.world_mut()
            .resource_mut::<GlobalQualityStats>()
            .effective
            .as_mut()
            .unwrap()
            .plan
            .as_mut()
            .unwrap()
            .blockers
            .push(forge_project::effective_quality::QualityCapability::DistanceFog);
        observe_frame(&mut app, 121_000, 0);
        let state = app.world().resource::<ProfileWarmup>();
        assert!(state.label(122.0).contains("brouillard de distance"));
        assert!(!state.label(122.0).contains("faute de"));
        assert!(!state.permits_capture());
    }

    #[test]
    fn newer_manual_request_wins_even_before_first_variant_is_issued() {
        let mut app = test_app();
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.world_mut().run_system_once(advance).unwrap();
        app.world_mut()
            .resource_mut::<GlobalQualityRequest>()
            .request(VisualQualityTier::Low);
        app.world_mut().run_system_once(advance).unwrap();
        assert_eq!(
            app.world().resource::<ProfileWarmup>().phase,
            ProfileWarmupPhase::Cancelled
        );
        assert_eq!(
            app.world().resource::<GlobalQualityRequest>().snapshot().0,
            VisualQualityTier::Low
        );
    }

    #[test]
    fn timeout_restores_original_tier_and_adaptation_without_becoming_ready() {
        let mut app = test_app();
        app.world_mut()
            .resource_mut::<GlobalQualityRequest>()
            .enable_adaptation();
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.world_mut().run_system_once(advance).unwrap();
        assert!(!app.world().resource::<GlobalQualityRequest>().snapshot().1);
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_secs(121));
        app.world_mut().run_system_once(advance).unwrap();
        let state = app.world().resource::<ProfileWarmup>();
        assert_eq!(state.phase, ProfileWarmupPhase::Failed);
        assert!(!state.permits_capture());
        let (tier, adaptive, _) = app.world().resource::<GlobalQualityRequest>().snapshot();
        assert_eq!(tier, VisualQualityTier::High);
        assert!(adaptive);
    }

    #[test]
    fn weather_cancellation_restores_owned_tier_but_preserves_new_weather() {
        let mut app = test_app();
        app.world_mut().resource_mut::<ProfileWarmup>().request();
        app.world_mut().run_system_once(advance).unwrap();
        app.world_mut()
            .resource_mut::<GlobalQualityRequest>()
            .request(VisualQualityTier::Low);
        let revision = app.world().resource::<GlobalQualityRequest>().snapshot().2;
        app.world_mut()
            .resource_mut::<ProfileWarmup>()
            .owned_revision = Some(revision);
        app.world_mut()
            .resource_mut::<WeatherRuntimeState>()
            .request_state(WeatherState::Rain);
        app.world_mut().run_system_once(advance).unwrap();
        assert_eq!(
            app.world().resource::<ProfileWarmup>().phase,
            ProfileWarmupPhase::Cancelled
        );
        assert_eq!(
            app.world().resource::<GlobalQualityRequest>().snapshot().0,
            VisualQualityTier::High
        );
        assert_eq!(
            app.world().resource::<WeatherRuntimeState>().target_state(),
            WeatherState::Rain
        );
    }
    #[test]
    fn cache_requires_fresh_stable_complete_observations() {
        let mut state = ProfileWarmup::default();
        for _ in 0..20 {
            assert!(!state.cache_stable(true));
        }
        for i in 1..=8 {
            state.sample = CacheSample {
                sequence: i,
                total: 10,
                ..default()
            };
            assert_eq!(state.cache_stable(true), i == 8);
        }
        state.sample.pending = 1;
        assert!(!state.cache_stable(true));
        state.sample.pending = 0;
        assert!(!state.cache_stable(true)); // Same observation cannot earn readiness.
    }
    #[test]
    fn ordered_variants_restore_original_profile() {
        let mut state = ProfileWarmup {
            original: Some((VisualQualityTier::Medium, false, WeatherState::Clear)),
            ..default()
        };
        for expected in [
            VisualQualityTier::Low,
            VisualQualityTier::Medium,
            VisualQualityTier::High,
            VisualQualityTier::Ultra,
            VisualQualityTier::Medium,
        ] {
            assert_eq!(state.tier(), Some(expected));
            state.completed.push(PreparedQualityVariant {
                tier: expected,
                pipelines: 1,
                elapsed_seconds: 1.0,
                preparation_seconds: 1.0,
                substitutions: Vec::new(),
            });
        }
        assert_eq!(state.tier(), None);
    }
    #[test]
    fn incomplete_and_failed_preparation_never_permit_capture() {
        let mut state = ProfileWarmup::default();
        assert!(state.permits_capture());
        state.request();
        assert!(!state.permits_capture());
        state.start_requested = false;
        for phase in [
            ProfileWarmupPhase::Warming,
            ProfileWarmupPhase::Failed,
            ProfileWarmupPhase::Cancelled,
        ] {
            state.phase = phase;
            assert!(!state.permits_capture());
        }
        state.phase = ProfileWarmupPhase::Ready;
        assert!(state.permits_capture());
    }
}
