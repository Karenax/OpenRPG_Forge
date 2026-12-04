//! Derived text vectors from the authenticated Kiara gateway on this machine.
use crate::asset_library_protocol::SearchCoverage;
use reqwest::{blocking::Client, redirect::Policy};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MODEL: &str = "google/embeddinggemma-2";
const ENDPOINT: &str = "http://127.0.0.1:8766/v1/embeddings";
const DIMENSIONS: usize = 768;
const RECORD_BYTES: usize = 32 + DIMENSIONS * 4;
const CACHE_HEADER: &[u8] = b"forge-eg2-text-v1\n";
const MAX_CACHE_BYTES: u64 = 512 * 1024 * 1024;
const MIN_COSINE: f32 = 0.69;
type Key = [u8; 32];
type Vector = Vec<f32>;

#[derive(Clone)]
struct Gateway {
    client: Client,
    token: Arc<str>,
}

impl Gateway {
    fn vectors(&self, input: &[&str], input_type: &str) -> Result<Vec<Vector>, ()> {
        #[derive(Deserialize)]
        struct Entry {
            index: usize,
            embedding: Vector,
        }
        #[derive(Deserialize)]
        struct Reply {
            model: String,
            data: Vec<Entry>,
        }
        let response = self
            .client
            .post(ENDPOINT)
            .bearer_auth(self.token.as_ref())
            .json(&json!({"model":MODEL,"input":input,"input_type":input_type}))
            .timeout(Duration::from_secs(if input_type == "query" {
                3
            } else {
                60
            }))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|_| ())?;
        let mut bytes = Vec::new();
        response
            .take(1024 * 1024)
            .read_to_end(&mut bytes)
            .map_err(|_| ())?;
        let mut reply: Reply = serde_json::from_slice(&bytes).map_err(|_| ())?;
        reply.data.sort_unstable_by_key(|entry| entry.index);
        if reply.model != MODEL || reply.data.len() != input.len() {
            return Err(());
        }
        reply
            .data
            .into_iter()
            .enumerate()
            .map(|(index, entry)| {
                if entry.index != index || !valid(&entry.embedding) {
                    return Err(());
                }
                Ok(entry.embedding)
            })
            .collect()
    }
}

fn valid(vector: &[f32]) -> bool {
    vector.len() == DIMENSIONS && (dot(vector, vector) - 1.0).abs() <= 0.01
}

fn dot(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

fn relevant(left: &[f32], right: &[f32]) -> Option<f32> {
    let score = dot(left, right);
    (score >= MIN_COSINE).then_some(score)
}

#[derive(Default)]
struct State {
    revision: String,
    keys: HashMap<String, Key>,
    vectors: HashMap<Key, Vector>,
    running: bool,
    retry_at: Option<Instant>,
    latest_query: Option<(String, Vector)>,
}

pub(super) struct SemanticSearch {
    gateway: Gateway,
    cache: PathBuf,
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for SemanticSearch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SemanticSearch")
            .finish_non_exhaustive()
    }
}

impl SemanticSearch {
    pub(super) fn configured(cache: PathBuf) -> Option<Self> {
        let token = std::env::var(crate::launch_configuration::ASSET_EMBEDDING_TOKEN_ENV).ok()?;
        if token.is_empty() || token.len() > 4096 {
            return None;
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(2))
            .build()
            .ok()?;
        Some(Self {
            gateway: Gateway {
                client,
                token: Arc::from(token),
            },
            cache,
            state: Arc::default(),
        })
    }

    pub(super) fn prepare(
        &self,
        revision: &str,
        documents: impl FnOnce() -> Vec<(String, String)>,
    ) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.revision == revision
            && (state.running || state.retry_at.is_none_or(|retry| retry > Instant::now()))
        {
            return;
        }
        // Let the previous worker observe the new revision and release the cache lock.
        let documents: Vec<_> = documents()
            .into_iter()
            .map(|(id, text)| (id, <Key>::from(Sha256::digest(text.as_bytes())), text))
            .collect();
        revision.clone_into(&mut state.revision);
        state.keys = documents
            .iter()
            .map(|(id, key, _)| (id.clone(), *key))
            .collect();
        state.vectors.clear();
        state.running = true;
        state.retry_at = None;
        let shared = Arc::clone(&self.state);
        let gateway = self.gateway.clone();
        let cache = self.cache.clone();
        let revision = revision.to_owned();
        let started = std::thread::Builder::new()
            .name("forge-asset-embeddings".into())
            .spawn(move || {
                let result = index(&cache, &shared, &revision, &gateway, &documents);
                if let Ok(mut state) = shared.lock()
                    && state.revision == revision
                {
                    state.running = false;
                    state.retry_at = result
                        .err()
                        .map(|()| Instant::now() + Duration::from_secs(15));
                }
            });
        if started.is_err() {
            state.running = false;
            state.retry_at = Some(Instant::now() + Duration::from_secs(15));
        }
    }

    pub(super) fn scores<'a>(
        &self,
        text: &str,
        ids: impl Iterator<Item = &'a str> + Clone,
    ) -> (SearchCoverage, HashMap<&'a str, f32>) {
        let Some((coverage, remembered)) = self.state.lock().ok().map(|state| {
            // A filtered search can use the index once every eligible card
            // has a vector, even while unrelated packs are being indexed.
            let coverage = if ids.clone().all(|id| {
                state
                    .keys
                    .get(id)
                    .is_some_and(|key| state.vectors.contains_key(key))
            }) {
                SearchCoverage::Hybrid
            } else if state.retry_at.is_some() {
                SearchCoverage::LexicalOnly
            } else if state.running {
                SearchCoverage::Indexing
            } else {
                SearchCoverage::LexicalOnly
            };
            (
                coverage,
                state
                    .latest_query
                    .as_ref()
                    .filter(|(query, _)| query == text)
                    .map(|(_, vector)| vector.clone()),
            )
        }) else {
            return (SearchCoverage::LexicalOnly, HashMap::new());
        };
        // Only use a complete revision so the ordering stays stable between pages.
        if coverage != SearchCoverage::Hybrid {
            return (coverage, HashMap::new());
        }
        let Some(vector) =
            remembered.or_else(|| self.gateway.vectors(&[text], "query").ok()?.pop())
        else {
            return (SearchCoverage::LexicalOnly, HashMap::new());
        };
        let Ok(mut state) = self.state.lock() else {
            return (SearchCoverage::LexicalOnly, HashMap::new());
        };
        let scores = ids
            .filter_map(|id| {
                relevant(state.vectors.get(state.keys.get(id)?)?, &vector).map(|score| (id, score))
            })
            .collect();
        state.latest_query = Some((text.to_owned(), vector));
        (coverage, scores)
    }
}

fn index(
    cache: &Path,
    shared: &Mutex<State>,
    revision: &str,
    gateway: &Gateway,
    documents: &[(String, Key, String)],
) -> Result<(), ()> {
    if std::fs::symlink_metadata(cache)
        .is_ok_and(|entry| !entry.is_file() || entry.file_type().is_symlink())
    {
        return Err(());
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache)
        .map_err(|_| ())?;
    file.try_lock().map_err(|_| ())?;
    let vectors = read_cache(&mut file, documents)?;
    let mut seen = std::collections::HashSet::new();
    let missing: Vec<_> = documents
        .iter()
        .filter(|(_, key, _)| !vectors.contains_key(key) && seen.insert(*key))
        .collect();
    if file.metadata().map_err(|_| ())?.len() + (missing.len() * RECORD_BYTES) as u64
        > MAX_CACHE_BYTES
    {
        file.set_len(0).map_err(|_| ())?;
        file.rewind().map_err(|_| ())?;
        file.write_all(CACHE_HEADER).map_err(|_| ())?;
        for (key, vector) in &vectors {
            append(&mut file, key, vector)?;
        }
    }
    {
        let mut state = shared.lock().map_err(|_| ())?;
        if state.revision != revision {
            return Ok(());
        }
        state.vectors = vectors;
    }
    for batch in missing.chunks(16) {
        if shared.lock().map_err(|_| ())?.revision != revision {
            return Ok(());
        }
        let texts: Vec<_> = batch.iter().map(|(_, _, text)| text.as_str()).collect();
        let reply = gateway.vectors(&texts, "document")?;
        for ((_, key, _), vector) in batch.iter().zip(&reply) {
            append(&mut file, key, vector)?;
        }
        file.flush().map_err(|_| ())?;
        {
            let mut state = shared.lock().map_err(|_| ())?;
            if state.revision != revision {
                return Ok(());
            }
            for ((_, key, _), vector) in batch.iter().zip(reply) {
                state.vectors.insert(*key, vector);
            }
        }
        // Yield capacity on the user’s shared Kiara inference queue.
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn read_cache(
    file: &mut File,
    documents: &[(String, Key, String)],
) -> Result<HashMap<Key, Vector>, ()> {
    let size = file.metadata().map_err(|_| ())?.len();
    let mut header = vec![0; CACHE_HEADER.len()];
    if size == 0 {
        file.write_all(CACHE_HEADER).map_err(|_| ())?;
        return Ok(HashMap::new());
    }
    if size > MAX_CACHE_BYTES || file.read_exact(&mut header).is_err() || header != CACHE_HEADER {
        return Err(());
    }
    let wanted: std::collections::HashSet<_> = documents.iter().map(|(_, key, _)| *key).collect();
    let complete = (size - CACHE_HEADER.len() as u64) / RECORD_BYTES as u64;
    let mut loaded = HashMap::new();
    let mut reader = BufReader::new(&mut *file);
    let mut record = [0; RECORD_BYTES];
    for _ in 0..complete {
        reader.read_exact(&mut record).map_err(|_| ())?;
        let mut key = [0; 32];
        key.copy_from_slice(&record[..32]);
        if wanted.contains(&key) {
            let vector: Vector = record[32..]
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(f32::from_le_bytes)
                .collect();
            if valid(&vector) {
                loaded.insert(key, vector);
            }
        }
    }
    let end = CACHE_HEADER.len() as u64 + complete * RECORD_BYTES as u64;
    file.set_len(end).map_err(|_| ())?;
    file.seek(SeekFrom::Start(end)).map_err(|_| ())?;
    Ok(loaded)
}

fn append(file: &mut File, key: &Key, vector: &[f32]) -> Result<(), ()> {
    let mut record = Vec::with_capacity(RECORD_BYTES);
    record.extend(key);
    for number in vector {
        record.extend(number.to_le_bytes());
    }
    file.write_all(&record).map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_threshold_rejects_neighbors_below_cutoff() {
        let vector = |cosine: f32| {
            let mut values = vec![0.0; DIMENSIONS];
            values[0] = cosine;
            values[1] = (1.0 - cosine * cosine).sqrt();
            values
        };
        let query = vector(1.0);
        assert!(valid(&query));
        assert!(relevant(&vector(0.689), &query).is_none());
        assert_eq!(relevant(&vector(0.69), &query), Some(0.69));
        assert!(!valid(&vector(f32::NAN)));
    }

    #[test]
    fn cache_recovers_complete_records_and_discards_an_incomplete_tail() {
        let path =
            std::env::temp_dir().join(format!("forge-eg2-cache-test-{}.bin", std::process::id()));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let key = [1; 32];
        let mut vector = vec![0.0; DIMENSIONS];
        vector[0] = 1.0;
        file.write_all(CACHE_HEADER).unwrap();
        append(&mut file, &key, &vector).unwrap();
        file.write_all(&[0; 31]).unwrap();
        file.rewind().unwrap();
        let docs = [
            ("kept".into(), key, "text".into()),
            ("missing".into(), [2; 32], "other".into()),
        ];
        assert_eq!(
            read_cache(&mut file, &docs).unwrap(),
            HashMap::from([(key, vector)])
        );
        assert_eq!(
            file.metadata().unwrap().len(),
            (CACHE_HEADER.len() + RECORD_BYTES) as u64
        );
        drop(file);
        std::fs::remove_file(path).unwrap();
    }
}
