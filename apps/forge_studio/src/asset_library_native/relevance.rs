//! Ranking hints use only the words in the current record.
//! Aliases and free text remain searchable even when a title is a better match.
use super::{StoredAsset, normalized};

pub(super) struct Keywords<'a> {
    all: Vec<&'a str>,
    content: Vec<&'a str>,
}

impl<'a> Keywords<'a> {
    pub(super) fn new(query: &'a str) -> Self {
        let all: Vec<_> = query.split_whitespace().collect();
        // Keep initial and final tokens, including identifiers such as "Porte A".
        // A connector may differ between the query and the actual title.
        let content = all
            .iter()
            .copied()
            .enumerate()
            .filter(|(index, word)| {
                *index == 0
                    || *index + 1 == all.len()
                    || !matches!(
                        *word,
                        "de" | "du" | "des" | "au" | "aux" | "en" | "avec" | "of" | "with"
                    )
            })
            .map(|(_, word)| word)
            .collect();
        Self { all, content }
    }

    pub(super) fn rank(&self, asset: &StoredAsset) -> Option<f32> {
        if self.all.is_empty() {
            return Some(0.0);
        }
        let haystack = super::searchable_text(asset);
        let full_match = self.all.iter().all(|word| haystack.contains(word));
        if !full_match
            && (self.content.len() == self.all.len()
                || !self.content.iter().all(|word| haystack.contains(word)))
        {
            return None;
        }
        let names = localized(asset, "names", &asset.card.name);
        let titles: Vec<_> = names.iter().map(|name| words(name)).collect();
        let same_title = titles
            .iter()
            .any(|tokens| self.content.iter().all(|word| tokens.contains(word)));
        // Only a single matching title justifies relaxing a connector. Do not
        // combine two different language variants or unrelated description words.
        if !full_match && !same_title {
            return None;
        }
        let descriptions = localized(asset, "descriptions", &asset.card.description);
        let bodies: Vec<_> = descriptions
            .iter()
            .map(|description| words(description))
            .collect();
        let mut rank = if same_title { 8.0 } else { 0.0 };
        for word in &self.content {
            if titles.iter().any(|tokens| tokens.contains(word)) {
                rank += 4.0;
            }
            if bodies.iter().any(|tokens| tokens.contains(word)) {
                rank += 1.0;
            }
        }
        Some(rank)
    }
}

fn words(title: &str) -> Vec<&str> {
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect()
}

fn localized(asset: &StoredAsset, field: &str, fallback: &str) -> Vec<String> {
    let mut values = vec![normalized(fallback)];
    for locale in ["fr", "en"] {
        if let Some(value) = asset.details[field][locale].as_str() {
            let value = normalized(value);
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    values
}
