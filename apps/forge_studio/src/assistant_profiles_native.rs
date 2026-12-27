//! Local provider profiles. Credentials remain in the native environment.
use crate::launch_configuration::AssistantConfiguration;
use forge_core::{ContentHash, document_store::DocumentStore};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

const INITIAL: &str = "Profil initial";
const MAX_PROFILES: usize = 32;
const MAX_INVENTORY_BYTES: u64 = 65_536;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProfileRequest {
    List,
    Test {
        id: String,
        revision: u64,
    },
    TestLocal {
        name: String,
        base_url: String,
        model: String,
        revision: u64,
    },
    Activate {
        id: String,
    },
    DiscardInterrupted,
}

/// Guided profiles are restricted to loopback and never resolve credentials.
pub fn local_candidate(
    name: String,
    base_url: String,
    model: String,
) -> Result<ProviderProfile, String> {
    use forge_project::assistant::{
        jobs::{JobLimits, TokenPrices},
        provider::ApiKind,
    };
    let url = reqwest::Url::parse(&base_url).map_err(|_| "Adresse locale invalide.")?;
    let loopback = match url.host_str() {
        Some(host) => host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    };
    if !loopback {
        return Err("Indiquez une adresse locale sur cet ordinateur.".into());
    }
    let profile = ProviderProfile {
        name,
        configuration: AssistantConfiguration {
            base_url,
            model,
            api_kind: ApiKind::ChatCompletions,
            enable_reasoning: false,
            api_key_environment: None,
            limits: JobLimits {
                maximum_attempts: 1,
                maximum_input_tokens: 16000,
                maximum_output_tokens: 2048,
                maximum_micro_usd: 0,
                prices: TokenPrices {
                    input_per_million: 0,
                    output_per_million: 0,
                },
            },
        },
    };
    validate_profile(&profile)?;
    Ok(profile)
}

pub fn has_interrupted(directory: &Path) -> Result<bool, String> {
    if !directory.exists() {
        return Ok(false);
    }
    forge_delivery::manifest::safe_chain(directory)?;
    let store = DocumentStore::open(directory).map_err(|error| error.to_string())?;
    Ok(store
        .pending()
        .map_err(|error| error.to_string())?
        .is_some())
}

pub fn discard_interrupted(directory: &Path) -> Result<(), String> {
    forge_delivery::manifest::safe_chain(directory)?;
    let store = DocumentStore::open(directory).map_err(|error| error.to_string())?;
    let committed = store
        .load()
        .map_err(|error| error.to_string())?
        .map(|value| value.hash);
    let pending = store
        .pending()
        .map_err(|error| error.to_string())?
        .ok_or("Aucun enregistrement interrompu.")?;
    store
        .recover(committed, pending.hash, false)
        .map_err(|error| error.to_string())
}

#[must_use]
pub fn public_inventory(profiles: &[ProviderProfile], active: Option<&str>) -> serde_json::Value {
    let profiles: Vec<_> = profiles.iter().map(|profile| serde_json::json!({"id":profile.name,"destination":profile.configuration.base_url,"model":profile.configuration.model})).collect();
    serde_json::json!({"active":active,"profiles":profiles})
}

pub fn resolve_candidate(
    profiles: &[ProviderProfile],
    id: &str,
) -> Result<ProviderProfile, String> {
    profiles
        .iter()
        .find(|profile| profile.name == id)
        .cloned()
        .ok_or_else(|| "Profil inconnu. Recharger la liste.".into())
}

pub fn verify_tested(
    id: &str,
    seal: &[u8],
    tested_id: &str,
    tested_seal: &[u8],
) -> Result<(), String> {
    if id != tested_id || seal != tested_seal {
        return Err("Les profils ont changé depuis le test. Recharger et tester à nouveau.".into());
    }
    Ok(())
}

pub fn verify_listed(
    revision: u64,
    seal: &[u8],
    listed_revision: u64,
    listed_seal: &[u8],
) -> Result<(), String> {
    if revision != listed_revision || seal != listed_seal {
        return Err("La liste des profils a changé. La recharger avant le test.".into());
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderProfile {
    pub name: String,
    pub configuration: AssistantConfiguration,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderProfiles {
    pub schema_version: u32,
    pub active: String,
    pub profiles: Vec<ProviderProfile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InventoryFile {
    schema_version: u32,
    profiles: Vec<ProviderProfile>,
}

pub type ProviderCandidates = (Vec<ProviderProfile>, Option<String>, Vec<u8>);

/// Native-only inventory: profile records and key references never come from the webview.
/// The returned seal must be compared again immediately before activating a tested profile.
pub fn candidates(
    inventory_path: &Path,
    directory: &Path,
    legacy: Option<AssistantConfiguration>,
) -> Result<ProviderCandidates, String> {
    forge_delivery::manifest::safe_chain(inventory_path)?;
    let bytes = match std::fs::File::open(inventory_path) {
        Ok(file) => {
            let mut bytes = Vec::new();
            file.take(MAX_INVENTORY_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_INVENTORY_BYTES {
                return Err("Inventaire des fournisseurs trop volumineux.".into());
            }
            if bytes.is_empty() {
                return Err("Inventaire des fournisseurs vide ou incomplet.".into());
            }
            bytes
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("Inventaire des fournisseurs illisible : {error}")),
    };
    let declared = if bytes.is_empty() {
        Vec::new()
    } else {
        let inventory: InventoryFile = serde_json::from_slice(&bytes)
            .map_err(|_| "Inventaire des fournisseurs invalide.".to_owned())?;
        if inventory.schema_version != 1 || inventory.profiles.len() > MAX_PROFILES {
            return Err("Version ou nombre de fournisseurs invalide.".into());
        }
        inventory.profiles
    };
    let (saved, revision) = read(directory, legacy)?;
    let active = saved.as_ref().map(|value| value.active.clone());
    let mut profiles = saved.map(|value| value.profiles).unwrap_or_default();
    let mut declared_names = std::collections::BTreeSet::new();
    for candidate in declared {
        validate_profile(&candidate)?;
        if !declared_names.insert(candidate.name.clone()) {
            return Err("Noms de fournisseurs en double.".into());
        }
        if let Some(old) = profiles.iter().find(|old| old.name == candidate.name) {
            if serde_json::to_vec(&old.configuration).map_err(|e| e.to_string())?
                != serde_json::to_vec(&candidate.configuration).map_err(|e| e.to_string())?
            {
                return Err(
                    "Un fournisseur enregistré porte déjà ce nom avec d’autres réglages.".into(),
                );
            }
        } else {
            profiles.push(candidate);
        }
    }
    if profiles.len() > MAX_PROFILES {
        return Err("Nombre maximum de profils atteint.".into());
    }
    for profile in &profiles {
        validate_profile(profile)?;
    }
    let seal =
        serde_json::to_vec(&(bytes, revision, &profiles, &active)).map_err(|e| e.to_string())?;
    Ok((profiles, active, seal))
}

pub fn validate_profile(profile: &ProviderProfile) -> Result<(), String> {
    let name = &profile.name;
    if name.is_empty()
        || name.len() > 128
        || name.trim() != name
        || name.chars().any(char::is_control)
    {
        return Err("Nom de profil invalide.".into());
    }
    let config = &profile.configuration;
    config.limits.maximum_call_micro_usd()?;
    if let Some(key) = &config.api_key_environment
        && (key.is_empty()
            || key.len() > 128
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
    {
        return Err("Nom de variable de clé invalide.".into());
    }
    // Validate destination, API and model without resolving or transmitting a key.
    crate::assistant_provider_native::NativeProvider::new(
        &config.base_url,
        &config.model,
        config.api_kind,
        None,
    )?;
    Ok(())
}

fn parse(bytes: &[u8]) -> Result<ProviderProfiles, String> {
    let document: ProviderProfiles =
        serde_json::from_slice(bytes).map_err(|_| "Profils IA illisibles.".to_owned())?;
    if document.schema_version != 1
        || document.profiles.is_empty()
        || document.profiles.len() > MAX_PROFILES
    {
        return Err("Version ou nombre de profils IA invalide.".into());
    }
    let mut names = std::collections::BTreeSet::new();
    for profile in &document.profiles {
        validate_profile(profile)?;
        if !names.insert(&profile.name) {
            return Err("Noms de profils IA en double.".into());
        }
    }
    if !names.contains(&document.active) {
        return Err("Profil IA actif introuvable.".into());
    }
    Ok(document)
}

fn initial(legacy: Option<AssistantConfiguration>) -> Option<ProviderProfiles> {
    legacy.map(|configuration| ProviderProfiles {
        schema_version: 1,
        active: INITIAL.into(),
        profiles: vec![ProviderProfile {
            name: INITIAL.into(),
            configuration,
        }],
    })
}

/// Read committed profiles; a prior incomplete candidate is never promoted implicitly.
pub fn read(
    directory: &Path,
    legacy: Option<AssistantConfiguration>,
) -> Result<(Option<ProviderProfiles>, Option<ContentHash>), String> {
    if !directory.exists() {
        return Ok((initial(legacy), None));
    }
    forge_delivery::manifest::safe_chain(directory)?;
    let store = DocumentStore::open(directory).map_err(|e| e.to_string())?;
    match store.load().map_err(|e| e.to_string())? {
        Some(stored) => Ok((Some(parse(&stored.bytes)?), Some(stored.hash))),
        None => Ok((initial(legacy), None)),
    }
}

/// Test a candidate before publishing it. The exact previously read revision must
/// still be current; failures never replace the committed document.
pub fn activate(
    directory: &Path,
    legacy: Option<AssistantConfiguration>,
    profile: ProviderProfile,
    test: impl FnOnce(&AssistantConfiguration) -> Result<(), String>,
) -> Result<(), String> {
    validate_profile(&profile)?;
    let (existing, expected) = read(directory, legacy)?;
    let mut next = existing.unwrap_or_else(|| ProviderProfiles {
        schema_version: 1,
        active: profile.name.clone(),
        profiles: Vec::new(),
    });
    for existing in &next.profiles {
        validate_profile(existing)?;
    }
    if let Some(previous) = next.profiles.iter().find(|item| item.name == profile.name) {
        // Existing profiles cannot be silently redefined; choose a fresh name.
        if serde_json::to_value(&previous.configuration).map_err(|e| e.to_string())?
            != serde_json::to_value(&profile.configuration).map_err(|e| e.to_string())?
        {
            return Err(
                "Ce nom existe déjà. Choisir un autre nom pour conserver l’ancien profil.".into(),
            );
        }
    } else {
        if next.profiles.len() >= MAX_PROFILES {
            return Err("Nombre maximum de profils atteint.".into());
        }
        next.profiles.push(profile.clone());
    }
    test(&profile.configuration)?;
    next.active = profile.name;
    let bytes = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
    forge_delivery::manifest::safe_chain(directory)?;
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    forge_delivery::manifest::safe_chain(directory)?;
    let store = DocumentStore::open(directory).map_err(|e| e.to_string())?;
    store
        .save(expected, &bytes)
        .map_err(|e| format!("Profil non enregistré : {e}"))?;
    Ok(())
}
