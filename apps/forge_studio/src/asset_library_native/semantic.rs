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

impl State {
    fn begin(&mut self, revision: &str, documents: &[(String, Key, String)]) {
        if self.revision != revision {
            self.latest_query = None;
        }
        revision.clone_into(&mut self.revision);
        self.keys = documents
            .iter()
            .map(|(id, key, _)| (id.clone(), *key))
            .collect();
        self.vectors.clear();
        self.running = true;
        self.retry_at = None;
    }

    fn coverage<'a>(&self, revision: &str, ids: impl Iterator<Item = &'a str>) -> SearchCoverage {
        let mut ids = ids.peekable();
        if self.revision != revision || ids.peek().is_none() {
            return SearchCoverage::LexicalOnly;
        }
        if ids.all(|id| {
            self.keys
                .get(id)
                .is_some_and(|key| self.vectors.contains_key(key))
        }) {
            SearchCoverage::Hybrid
        } else if self.running && self.retry_at.is_none() {
            SearchCoverage::Indexing
        } else {
            SearchCoverage::LexicalOnly
        }
    }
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
    #[cfg(test)]
    pub(super) fn test_stub() -> Self {
        Self {
            gateway: Gateway {
                client: Client::new(),
                token: Arc::from("synthetic"),
            },
            cache: PathBuf::new(),
            state: Arc::default(),
        }
    }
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
        state.begin(revision, &documents);
        let shared = Arc::clone(&self.state);
        let gateway = self.gateway.clone();
        let cache = self.cache.clone();
        let revision = revision.to_owned();
        let started = std::thread::Builder::new()
            .name("forge-asset-embeddings".into())
            .spawn(move || {
                let result = index(&cache, &shared, &revision, &documents, |texts| {
                    gateway.vectors(texts, "document")
                });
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
        revision: &str,
        text: &str,
        ids: impl Iterator<Item = &'a str> + Clone,
    ) -> (SearchCoverage, HashMap<&'a str, f32>) {
        self.scores_with(revision, text, ids, || {
            self.gateway.vectors(&[text], "query").ok()?.pop()
        })
    }

    /// State of the whole admitted snapshot, independent of any search filter.
    pub(super) fn catalogue_coverage<'a>(
        &self,
        revision: &str,
        ids: impl Iterator<Item = &'a str>,
    ) -> SearchCoverage {
        let Ok(state) = self.state.lock() else {
            return SearchCoverage::LexicalOnly;
        };
        state.coverage(revision, ids)
    }

    fn scores_with<'a>(
        &self,
        revision: &str,
        text: &str,
        ids: impl Iterator<Item = &'a str> + Clone,
        fetch: impl FnOnce() -> Option<Vector>,
    ) -> (SearchCoverage, HashMap<&'a str, f32>) {
        let Some((coverage, remembered)) = self.state.lock().ok().map(|state| {
            // A filtered search can use the index once every eligible card
            // has a vector, even while unrelated packs are being indexed.
            let coverage = state.coverage(revision, ids.clone());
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
        let Some(vector) = remembered.or_else(fetch) else {
            return (SearchCoverage::LexicalOnly, HashMap::new());
        };
        let Ok(mut state) = self.state.lock() else {
            return (SearchCoverage::LexicalOnly, HashMap::new());
        };
        // The gateway call releases the lock. Never label an old snapshot as
        // hybrid after the catalogue or its complete vector set changed.
        if state.coverage(revision, ids.clone()) != SearchCoverage::Hybrid {
            return (SearchCoverage::LexicalOnly, HashMap::new());
        }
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
    documents: &[(String, Key, String)],
    mut vectors_for: impl FnMut(&[&str]) -> Result<Vec<Vector>, ()>,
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
        let reply = vectors_for(&texts)?;
        if reply.len() != batch.len() || shared.lock().map_err(|_| ())?.revision != revision {
            return Err(());
        }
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
    // A crash during first creation can leave a strict prefix of our header.
    // This cache is derived; only the recognized prefix is safe to rebuild.
    if size < CACHE_HEADER.len() as u64 {
        let mut prefix = vec![0; usize::try_from(size).map_err(|_| ())?];
        file.read_exact(&mut prefix).map_err(|_| ())?;
        if !CACHE_HEADER.starts_with(&prefix) {
            return Err(());
        }
        file.set_len(0).map_err(|_| ())?;
        file.rewind().map_err(|_| ())?;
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
    if size != end {
        file.set_len(end).map_err(|_| ())?;
    }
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

    fn descriptor(id: &str, body: &str) -> (String, Key, String) {
        (
            id.to_owned(),
            Sha256::digest(body.as_bytes()).into(),
            body.to_owned(),
        )
    }

    fn unit_vector(dimension: usize) -> Vector {
        let mut vector = vec![0.0; DIMENSIONS];
        vector[dimension] = 1.0;
        vector
    }

    #[test]
    fn interrupted_index_reuses_complete_vectors_then_adds_updates_and_retires_cards() {
        let path = std::env::temp_dir().join(format!("forge-eg2-retry-{}.bin", std::process::id()));
        assert!(!path.exists());
        let search = SemanticSearch::test_stub();
        let mut first: Vec<_> = (0..17)
            .map(|i| descriptor(&format!("item-{i}"), &format!("shape-{i}")))
            .collect();
        first.push(descriptor("alias", "shape-0"));
        search.state.lock().unwrap().begin("a", &first);
        let all = || first.iter().map(|(id, _, _)| id.as_str());
        let index_a = |texts: &[&str]| {
            assert_eq!(texts.len(), 16);
            vec![unit_vector(0); texts.len()]
        };
        let mut batches = 0;
        assert!(
            index(&path, &search.state, "a", &first, |texts| {
                batches += 1;
                if batches == 2 {
                    assert_eq!(texts, ["shape-16"]);
                    return Err(());
                }
                Ok(index_a(texts))
            })
            .is_err()
        );
        assert_eq!(batches, 2);
        assert_eq!(
            search.catalogue_coverage("a", all()),
            SearchCoverage::Indexing
        );
        search.state.lock().unwrap().running = false;
        assert_eq!(
            search.catalogue_coverage("a", all()),
            SearchCoverage::LexicalOnly
        );
        assert_eq!(
            search.catalogue_coverage("a", ["alias", "item-0"].into_iter()),
            SearchCoverage::Hybrid
        );
        let resumed = SemanticSearch::test_stub();
        resumed.state.lock().unwrap().begin("a", &first);
        index(&path, &resumed.state, "a", &first, |texts| {
            assert_eq!(texts, ["shape-16"]);
            Ok(vec![unit_vector(1)])
        })
        .unwrap();
        assert_eq!(
            resumed.catalogue_coverage("a", all()),
            SearchCoverage::Hybrid
        );
        let mut second = first[1..].to_vec();
        second[0] = descriptor("item-1", "different");
        second.push(descriptor("new", "added"));
        resumed.state.lock().unwrap().begin("b", &second);
        index(&path, &resumed.state, "b", &second, |texts| {
            assert_eq!(texts, ["different", "added"]);
            Ok(vec![unit_vector(1), unit_vector(1)])
        })
        .unwrap();
        let current = || second.iter().map(|(id, _, _)| id.as_str());
        assert_eq!(
            resumed.catalogue_coverage("a", all()),
            SearchCoverage::LexicalOnly
        );
        assert_eq!(
            resumed.catalogue_coverage("b", current()),
            SearchCoverage::Hybrid
        );
        let (coverage, matched) =
            resumed.scores_with("b", "new", current(), || Some(unit_vector(1)));
        assert_eq!(coverage, SearchCoverage::Hybrid);
        assert_eq!(matched.len(), 3);
        assert!(
            ["item-1", "item-16", "new"]
                .iter()
                .all(|id| matched.contains_key(*id))
        );
        assert!(!matched.contains_key("item-0"));
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            (CACHE_HEADER.len() + 19 * RECORD_BYTES) as u64
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn empty_selection_and_stale_index_reply_cannot_announce_hybrid_results() {
        let path = std::env::temp_dir().join(format!("forge-eg2-race-{}.bin", std::process::id()));
        assert!(!path.exists());
        let search = SemanticSearch::test_stub();
        let old = [descriptor("a", "old")];
        search.state.lock().unwrap().begin("v1", &old);
        assert_eq!(
            search.catalogue_coverage("v1", std::iter::empty()),
            SearchCoverage::LexicalOnly
        );
        let response =
            search.scores_with("v1", "old", std::iter::empty(), || panic!("empty search"));
        assert_eq!(response.0, SearchCoverage::LexicalOnly);
        assert!(
            index(&path, &search.state, "v1", &old, |_| {
                search
                    .state
                    .lock()
                    .unwrap()
                    .begin("v2", &[descriptor("a", "new")]);
                Ok(vec![unit_vector(0)])
            })
            .is_err()
        );
        assert_eq!(
            search.catalogue_coverage("v2", ["a"].into_iter()),
            SearchCoverage::Indexing
        );
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            CACHE_HEADER.len() as u64
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn query_never_reports_hybrid_when_catalogue_changes_during_gateway_request() {
        let search = SemanticSearch::test_stub();
        let key = [7; 32];
        let mut vector = vec![0.0; DIMENSIONS];
        vector[0] = 1.0;
        {
            let mut state = search.state.lock().unwrap();
            state.revision = "old".into();
            state.keys.insert("object".into(), key);
            state.vectors.insert(key, vector.clone());
        }
        assert_eq!(
            search.catalogue_coverage("old", ["object", "missing"].into_iter()),
            SearchCoverage::LexicalOnly
        );
        assert_eq!(
            search.catalogue_coverage("old", ["object"].into_iter()),
            SearchCoverage::Hybrid
        );
        assert_eq!(
            search.catalogue_coverage("new", ["object"].into_iter()),
            SearchCoverage::LexicalOnly
        );
        search.state.lock().unwrap().running = true;
        assert_eq!(
            search.catalogue_coverage("old", ["object", "missing"].into_iter()),
            SearchCoverage::Indexing
        );
        search.state.lock().unwrap().running = false;
        let ids = || std::iter::once("object");
        let (coverage, scores) = search.scores_with("different", "arche", ids(), || {
            panic!("stale revision must not contact the gateway")
        });
        assert_eq!(coverage, SearchCoverage::LexicalOnly);
        assert!(scores.is_empty());
        let (coverage, scores) = search.scores_with("old", "arche", ids(), || Some(vector.clone()));
        assert_eq!(coverage, SearchCoverage::Hybrid);
        assert_eq!(scores.get("object"), Some(&1.0));
        search.state.lock().unwrap().latest_query = None;
        let (coverage, scores) = search.scores_with("old", "arche", ids(), || {
            let mut state = search.state.lock().unwrap();
            state.revision = "new".into();
            state.keys.clear();
            state.vectors.clear();
            Some(vector)
        });
        assert_eq!(coverage, SearchCoverage::LexicalOnly);
        assert!(scores.is_empty());
    }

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
    fn interrupted_cache_header_recovers_only_a_valid_prefix() {
        let path =
            std::env::temp_dir().join(format!("forge-eg2-header-test-{}.bin", std::process::id()));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        file.write_all(&CACHE_HEADER[..5]).unwrap();
        file.rewind().unwrap();
        assert!(read_cache(&mut file, &[]).unwrap().is_empty());
        file.rewind().unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, CACHE_HEADER);
        file.set_len(0).unwrap();
        file.rewind().unwrap();
        file.write_all(b"wrong").unwrap();
        file.rewind().unwrap();
        assert!(read_cache(&mut file, &[]).is_err());
        file.rewind().unwrap();
        bytes.clear();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"wrong");
        drop(file);
        std::fs::remove_file(path).unwrap();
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
