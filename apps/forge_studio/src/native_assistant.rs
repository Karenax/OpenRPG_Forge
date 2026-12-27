//! Tauri adapter: human-confirmed UI operations only; provider IO holds no host lock.
use forge_studio_frontend::{
    assistant_native::AssistantCoordinator,
    assistant_protocol::{AssistantRequest, AssistantView},
    launch_configuration,
};
use std::sync::{Mutex, OnceLock};

pub(super) use forge_studio_frontend::assistant_profiles_native::ProfileRequest;

use forge_studio_frontend::assistant_profiles_native::{self, ProviderProfile};

type TestedProfile = Option<(ProviderProfile, Vec<u8>)>;
type ListedProfiles = Option<(u64, Vec<u8>)>;
static TESTED: OnceLock<Mutex<TestedProfile>> = OnceLock::new();
static LISTED: OnceLock<Mutex<ListedProfiles>> = OnceLock::new();
static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) fn profiles(request: ProfileRequest) -> Result<serde_json::Value, String> {
    let root = launch_configuration::authoring_root()?
        .ok_or("Configurer un espace utilisateur avant les profils IA.")?;
    let directory = launch_configuration::assistant_profiles_directory()?
        .ok_or("Configurer un espace utilisateur avant les profils IA.")?;
    let legacy = launch_configuration::legacy_assistant()?;
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let inventory = exe
        .parent()
        .ok_or("Dossier du Studio indisponible.")?
        .join("forge-studio.assistant-profiles.json");
    let (profiles, active, seal) =
        assistant_profiles_native::candidates(&inventory, &directory, legacy.clone())?;
    match request {
        ProfileRequest::List => {
            let mut view =
                assistant_profiles_native::public_inventory(&profiles, active.as_deref());
            view["interrupted"] =
                serde_json::json!(assistant_profiles_native::has_interrupted(&directory)?);
            let revision = REVISION
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                .wrapping_add(1);
            *LISTED
                .get_or_init(|| Mutex::new(None))
                .lock()
                .map_err(|_| "Liste de profils indisponible.")? = Some((revision, seal));
            view["revision"] = serde_json::json!(revision);
            Ok(view)
        }
        ProfileRequest::DiscardInterrupted => {
            assistant_profiles_native::discard_interrupted(&directory)?;
            Ok(
                serde_json::json!({"message":"Enregistrement interrompu écarté ; le profil précédent est conservé."}),
            )
        }
        ProfileRequest::Test { id, revision } => test_profile(&root, seal, revision, || {
            assistant_profiles_native::resolve_candidate(&profiles, &id)
        }),
        ProfileRequest::TestLocal {
            name,
            base_url,
            model,
            revision,
        } => test_profile(&root, seal, revision, || {
            let profile = assistant_profiles_native::local_candidate(name, base_url, model)?;
            if profiles
                .iter()
                .any(|existing| existing.name == profile.name)
            {
                return Err("Ce nom existe déjà. Choisissez un autre nom pour conserver le profil précédent.".into());
            }
            Ok(profile)
        }),
        ProfileRequest::Activate { id } => {
            if std::env::var_os("FORGE_ASSISTANT_CONFIGURATION").is_some() {
                return Err("La configuration IA imposée par l’environnement empêche le changement de profil.".into());
            }
            let mut tested = TESTED
                .get_or_init(|| Mutex::new(None))
                .lock()
                .map_err(|_| "Test de profil indisponible.")?;
            let (profile, expected) = tested
                .take()
                .ok_or("Tester ce profil avant de l’enregistrer.")?;
            assistant_profiles_native::verify_tested(&id, &seal, &profile.name, &expected)?;
            assistant_profiles_native::activate(&directory, legacy.clone(), profile, |_| {
                let (_, _, current) =
                    assistant_profiles_native::candidates(&inventory, &directory, legacy)?;
                if current != expected {
                    return Err(
                        "Les profils ont changé depuis le test. Recharger et tester à nouveau."
                            .into(),
                    );
                }
                Ok(())
            })?;
            Ok(
                serde_json::json!({"message":"Profil enregistré. Relancer le Studio pour l’utiliser."}),
            )
        }
    }
}

fn test_profile(
    root: &std::path::Path,
    seal: Vec<u8>,
    revision: u64,
    candidate: impl FnOnce() -> Result<ProviderProfile, String>,
) -> Result<serde_json::Value, String> {
    if std::env::var_os("FORGE_ASSISTANT_CONFIGURATION").is_some() {
        return Err("La configuration IA imposée par l’environnement empêche le changement de profil. Retirer cette surcharge puis relancer le Studio.".into());
    }
    let mut tested = TESTED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "Test de profil indisponible.")?;
    *tested = None;
    let listed = LISTED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "Liste de profils indisponible.")?;
    let (listed_revision, listed_seal) =
        listed.as_ref().ok_or("Charger la liste avant le test.")?;
    assistant_profiles_native::verify_listed(revision, &seal, *listed_revision, listed_seal)?;
    let profile = candidate()?;
    AssistantCoordinator::new(root, profile.configuration.clone())?
        .connection_provider()
        .test_connection()?;
    *tested = Some((profile, seal));
    Ok(serde_json::json!({"message":"Connexion réussie. Vous pouvez enregistrer ce profil."}))
}

fn with_coordinator<T>(
    operation: impl FnOnce(&mut AssistantCoordinator) -> Result<T, String>,
) -> Result<T, String> {
    static COORDINATOR: OnceLock<Mutex<Result<AssistantCoordinator, String>>> = OnceLock::new();
    let coordinator = COORDINATOR.get_or_init(|| {
        Mutex::new((|| {
            let root = launch_configuration::authoring_root()?
                .ok_or("Configurer un espace utilisateur avant l'assistant.")?;
            AssistantCoordinator::new(&root, launch_configuration::assistant()?)
        })())
    });
    let mut guard = coordinator
        .lock()
        .map_err(|_| "Assistant indisponible après une erreur interne.")?;
    operation(guard.as_mut().map_err(|error| error.clone())?)
}

pub(super) fn execute(request: AssistantRequest) -> Result<AssistantView, String> {
    match request {
        AssistantRequest::Configuration => {
            with_coordinator(|coordinator| Ok(coordinator.configuration_view()))
        }
        AssistantRequest::TestConnection => {
            let (provider, mut view) = with_coordinator(|coordinator| {
                Ok((
                    coordinator.connection_provider(),
                    coordinator.configuration_view(),
                ))
            })?;
            provider.test_connection()?;
            view.message =
                "Connexion réussie. Le modèle figure dans la liste du fournisseur.".into();
            Ok(view)
        }
        AssistantRequest::InspectRecoveries {
            offset,
            current_job,
        } => with_coordinator(|coordinator| coordinator.inspect_recoveries(offset, current_job)),
        AssistantRequest::RecoverJob {
            job_id,
            expected_saved,
            expected_pending,
            promote,
        } => with_coordinator(|coordinator| {
            coordinator.recover_job(job_id, expected_saved, expected_pending, promote)
        }),
        AssistantRequest::Prepare { draft } => with_coordinator(|coordinator| {
            super::with_authoring_host(|host| {
                coordinator.prepare_with_assets(host, &draft, |selection| {
                    super::with_asset_library(|library| {
                        forge_studio_frontend::assistant_assets_native::resolve(library, selection)
                    })
                })
            })
        }),
        AssistantRequest::Inspect { job_id } => {
            with_coordinator(|coordinator| coordinator.inspect(job_id))
        }
        AssistantRequest::Generate {
            job_id,
            expected_outbound_hash,
        } => {
            let generation = with_coordinator(|coordinator| {
                super::with_authoring_host(|host| {
                    coordinator.begin(host, job_id, expected_outbound_hash)
                })
            })?;
            let attempt = generation.attempt;
            let result = generation.run();
            with_coordinator(|coordinator| coordinator.finish(job_id, attempt, result))
        }
        AssistantRequest::Review { job_id } => {
            let utc = super::utc_now_rfc3339()?;
            with_coordinator(|coordinator| {
                super::with_authoring_host(|host| coordinator.review(host, job_id, &utc))
            })
        }
        AssistantRequest::Apply {
            job_id,
            expected_review_hash,
        } => with_coordinator(|coordinator| {
            super::with_authoring_host(|host| coordinator.apply(host, job_id, expected_review_hash))
        }),
        AssistantRequest::Interrupt { job_id, attempt } => {
            with_coordinator(|coordinator| coordinator.interrupt(job_id, attempt))
        }
        AssistantRequest::Cancel { job_id } => with_coordinator(|coordinator| {
            super::with_authoring_host(|host| coordinator.cancel(host, job_id))
        }),
    }
}
