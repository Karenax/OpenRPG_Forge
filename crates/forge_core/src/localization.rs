//! Versioned interface catalog with validated named arguments and French fallback.
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

const MAX_CATALOG: usize = 262_144;
const MAX_TEMPLATE: usize = 4096;
const MAX_ARGUMENT: usize = 4096;
pub const UNAVAILABLE: &str = "Information indisponible.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forms {
    other: String,
    #[serde(default)]
    one: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    schema_version: u32,
    fallback: String,
    languages: BTreeMap<String, BTreeMap<String, Forms>>,
}

fn parameters(template: &str) -> Result<BTreeSet<String>, String> {
    if template.trim().is_empty() || template.len() > MAX_TEMPLATE {
        return Err("Texte de catalogue vide ou trop long.".into());
    }
    let mut names = BTreeSet::new();
    let mut remaining = template;
    while let Some(start) = remaining.find(['{', '}']) {
        if remaining.as_bytes()[start] == b'}' {
            return Err("Accolade inattendue.".into());
        }
        let tail = &remaining[start + 1..];
        let end = tail.find('}').ok_or("Variable non fermée.")?;
        let name = &tail[..end];
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err("Nom de variable invalide.".into());
        }
        names.insert(name.to_owned());
        remaining = &tail[end + 1..];
    }
    Ok(names)
}

impl Catalog {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_CATALOG {
            return Err("Catalogue trop volumineux.".into());
        }
        let catalog: Self = serde_json::from_slice(bytes).map_err(|_| "Catalogue illisible.")?;
        if catalog.schema_version != 1 || catalog.languages.len() > 32 {
            return Err("Version du catalogue invalide.".into());
        }
        let base = catalog
            .languages
            .get(&catalog.fallback)
            .ok_or("Langue de secours absente.")?;
        if base.is_empty() || base.len() > 1024 {
            return Err("Catalogue de secours invalide.".into());
        }
        for (locale, messages) in &catalog.languages {
            if locale.is_empty()
                || locale.len() > 24
                || !locale
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            {
                return Err("Langue de catalogue invalide.".into());
            }
            for (key, forms) in messages {
                if key.is_empty()
                    || key.len() > 128
                    || !key.bytes().all(|byte| {
                        byte.is_ascii_lowercase()
                            || byte.is_ascii_digit()
                            || matches!(byte, b'.' | b'_')
                    })
                {
                    return Err("Clé de catalogue invalide.".into());
                }
                let expected = base
                    .get(key)
                    .ok_or("Clé absente de la langue de secours.")?;
                let expected_names = parameters(&expected.other)?;
                if parameters(&forms.other)? != expected_names
                    || forms
                        .one
                        .as_deref()
                        .is_some_and(|one| parameters(one).as_ref() != Ok(&expected_names))
                {
                    return Err("Variables incohérentes dans le catalogue.".into());
                }
                if forms.one.is_some() != expected.one.is_some() {
                    return Err("Formes de pluriel incohérentes.".into());
                }
            }
        }
        Ok(catalog)
    }

    #[must_use]
    pub fn text(
        &self,
        language: &str,
        key: &str,
        arguments: &[(&str, &str)],
        count: Option<u64>,
    ) -> String {
        let locale = if language.len() <= 24 {
            language.to_ascii_lowercase()
        } else {
            String::new()
        };
        let entry = self
            .languages
            .get(&locale)
            .and_then(|messages| messages.get(key))
            .or_else(|| {
                locale
                    .split_once('-')
                    .and_then(|(base, _)| self.languages.get(base))
                    .and_then(|messages| messages.get(key))
            })
            .or_else(|| {
                self.languages
                    .get(&self.fallback)
                    .and_then(|messages| messages.get(key))
            });
        let Some(forms) = entry else {
            return UNAVAILABLE.into();
        };
        let actual_language = if self
            .languages
            .get(&locale)
            .is_some_and(|messages| messages.contains_key(key))
        {
            locale.as_str()
        } else if locale.split_once('-').is_some_and(|(base, _)| {
            self.languages
                .get(base)
                .is_some_and(|messages| messages.contains_key(key))
        }) {
            locale
                .split_once('-')
                .map_or(locale.as_str(), |(base, _)| base)
        } else {
            self.fallback.as_str()
        };
        let one = count.is_some_and(|n| {
            if actual_language == "fr" || actual_language.starts_with("fr-") {
                n <= 1
            } else {
                n == 1
            }
        });
        let template = if one {
            forms.one.as_deref().unwrap_or(&forms.other)
        } else {
            &forms.other
        };
        if forms.one.is_some() && count.is_none() {
            return UNAVAILABLE.into();
        }
        let count_value = count.map(|value| value.to_string());
        let mut output = String::new();
        let mut remaining = template;
        while let Some(start) = remaining.find('{') {
            output.push_str(&remaining[..start]);
            let Some(end) = remaining[start + 1..].find('}') else {
                return UNAVAILABLE.into();
            };
            let name = &remaining[start + 1..start + 1 + end];
            let value = if name == "count" {
                count_value.as_deref()
            } else {
                arguments
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| *value)
            };
            let Some(value) = value.filter(|value| value.len() <= MAX_ARGUMENT) else {
                return UNAVAILABLE.into();
            };
            output.push_str(value);
            if output.len() > MAX_CATALOG {
                return UNAVAILABLE.into();
            }
            remaining = &remaining[start + 2 + end..];
        }
        output.push_str(remaining);
        if output.len() > MAX_CATALOG {
            UNAVAILABLE.into()
        } else {
            output
        }
    }
}

/// Built-in catalogs are embedded for offline native and WASM use.
#[must_use]
pub fn text(language: &str, key: &str, arguments: &[(&str, &str)], count: Option<u64>) -> String {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    CATALOG
        .get_or_init(|| Catalog::from_json(include_bytes!("catalogs/ui.json")))
        .as_ref()
        .map_or_else(
            |_| UNAVAILABLE.into(),
            |catalog| catalog.text(language, key, arguments, count),
        )
}

/// Explains recognized opening errors. The caller keeps all other diagnostics.
#[must_use]
pub fn opening_error(language: &str, reason: &str) -> Option<String> {
    let key = match reason {
        "document is open for editing in another session" => "open.busy",
        "Workspace has an interrupted save; explicit recovery is required" => "open.interrupted",
        "Workspace has no saved head" => "open.missing",
        "Workspace authority must be a directory, not a link" => "open.invalid_directory",
        _ => return None,
    };
    Some(text(language, key, &[], None))
}
