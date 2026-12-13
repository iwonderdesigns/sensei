//! Shared memory operations and embedding model used by the local backend.
use crate::catalog::{Catalog, MemoryHit, MemoryVersion};
use anyhow::{Context, Result, ensure};
use candle_core::{DType, Device};
use fastembed::BertTextEmbedding;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
const MODEL_REPO: &str = "BAAI/bge-small-en-v1.5";
pub(crate) const MODEL_ID: &str = "BAAI/bge-small-en-v1.5:candle-cls-v1";
const QUERY_PREFIX: &str = "Represent this sentence for searching relevant passages: ";
pub(crate) const MAX_TEXT_BYTES: usize = 1_000;
const MAX_SCOPE_BYTES: usize = 128;
const MAX_LIMIT: usize = 20;

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct AddRequest {
    /// A short, self-contained fact, preference, or decision (up to 1000 UTF-8 bytes).
    pub(crate) text: String,
    /// Project name. Omit to make this memory global.
    pub(crate) scope: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct SearchRequest {
    /// A natural-language query (up to 1000 UTF-8 bytes).
    pub(crate) query: String,
    /// Include memories for this project alongside global ones. Omit for global only.
    pub(crate) scope: Option<String>,
    /// Number of results to return, from 1 to 20. Defaults to 5.
    pub(crate) limit: Option<usize>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct UpdateRequest {
    /// ID returned by add or search.
    pub(crate) id: i64,
    /// Last observed revision; a stale revision fails without changing the memory.
    pub(crate) revision: i64,
    /// Replacement text (up to 1000 UTF-8 bytes).
    pub(crate) text: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct DeleteRequest {
    /// ID of the memory to delete.
    pub(crate) id: i64,
    /// Last observed revision; a stale revision fails without deleting the memory.
    pub(crate) revision: i64,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct SearchResult {
    pub(crate) matches: Vec<MemoryHit>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct DeleteResult {
    pub(crate) id: i64,
    pub(crate) deleted: bool,
}

pub(crate) type Embed = Box<dyn FnMut(&str) -> Result<Vec<f32>> + Send>;

pub(crate) struct MemoryStore {
    catalog: Catalog,
    embed: Embed,
}

impl MemoryStore {
    pub(crate) fn new(catalog: Catalog, embed: Embed) -> Self {
        Self { catalog, embed }
    }
    pub(crate) fn dispatch(
        &mut self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value> {
        Ok(match path {
            "/v1/memory/add" => {
                serde_json::to_value(self.memory_add(serde_json::from_value(body)?)?)?
            }
            "/v1/knowledge/search" => {
                serde_json::to_value(self.knowledge_search(serde_json::from_value(body)?)?)?
            }
            "/v1/memory/search" => {
                serde_json::to_value(self.memory_search(serde_json::from_value(body)?)?)?
            }
            "/v1/memory/update" => {
                serde_json::to_value(self.memory_update(serde_json::from_value(body)?)?)?
            }
            "/v1/memory/delete" => {
                serde_json::to_value(self.memory_delete(serde_json::from_value(body)?)?)?
            }
            _ => anyhow::bail!("Unknown memory operation"),
        })
    }
    fn memory_add(&mut self, request: AddRequest) -> Result<MemoryVersion> {
        let text = validate(&request.text, "Memory text", MAX_TEXT_BYTES)?;
        let scope = validate_scope(request.scope.as_deref())?;
        let embedding = self.embedding(text)?;
        self.catalog.add_memory(text, scope, MODEL_ID, &embedding)
    }
    fn knowledge_search(
        &mut self,
        r: crate::catalog::knowledge::Query,
    ) -> Result<crate::catalog::knowledge::Results> {
        let q = validate(&r.query, "Query", MAX_TEXT_BYTES)?;
        let v = self.embedding(&format!("{QUERY_PREFIX}{q}"))?;
        crate::catalog::knowledge::search(&self.catalog, r, v)
    }
    fn memory_search(&mut self, request: SearchRequest) -> Result<SearchResult> {
        let query = validate(&request.query, "Query", MAX_TEXT_BYTES)?;
        let scope = validate_scope(request.scope.as_deref())?;
        let limit = request.limit.unwrap_or(5);
        ensure!(
            (1..=MAX_LIMIT).contains(&limit),
            "Limit must be 1 to {MAX_LIMIT}"
        );
        let embedding = self.embedding(&format!("{QUERY_PREFIX}{query}"))?;
        let matches = self
            .catalog
            .search_memories(scope, MODEL_ID, &embedding, limit)?;
        Ok(SearchResult { matches })
    }
    fn memory_update(&mut self, request: UpdateRequest) -> Result<MemoryVersion> {
        validate_version(request.id, request.revision)?;
        let text = validate(&request.text, "Memory text", MAX_TEXT_BYTES)?;
        let embedding = self.embedding(text)?;
        self.catalog
            .update_memory(request.id, request.revision, text, MODEL_ID, &embedding)
    }
    fn memory_delete(&mut self, request: DeleteRequest) -> Result<DeleteResult> {
        validate_version(request.id, request.revision)?;
        self.catalog.delete_memory(request.id, request.revision)?;
        Ok(DeleteResult {
            id: request.id,
            deleted: true,
        })
    }

    fn embedding(&mut self, text: &str) -> Result<Vec<f32>> {
        normalize((self.embed)(text)?)
    }
}
pub(crate) fn normalize(mut embedding: Vec<f32>) -> Result<Vec<f32>> {
    let norm = embedding
        .iter()
        .map(|value| f64::from(*value).powi(2))
        .sum::<f64>()
        .sqrt();
    ensure!(
        norm.is_finite() && norm > 0.0,
        "Model produced an invalid embedding"
    );
    for value in &mut embedding {
        *value = (f64::from(*value) / norm) as f32;
    }
    Ok(embedding)
}

// FastEmbed 7 enables terminal progress unconditionally in BERT::from_hf.
// Populate its cache first so the loader never downloads over Ratatui.
fn prepare_model() -> Result<()> {
    let dir = std::env::var("HF_HOME").unwrap_or_else(|_| fastembed::get_cache_dir());
    let cache = hf_hub::Cache::new(dir.into());
    let files = ["config.json", "model.safetensors", "tokenizer.json"];
    let cached = cache.model(MODEL_REPO.into());
    if files.iter().all(|file| cached.get(file).is_some()) {
        return Ok(());
    }
    let mut builder = hf_hub::api::sync::ApiBuilder::from_cache(cache).with_progress(false);
    if let Ok(endpoint) = std::env::var("HF_ENDPOINT")
        && !endpoint.trim_end_matches('/').is_empty()
    {
        builder = builder.with_endpoint(endpoint.trim_end_matches('/').into());
    }
    if let Ok(token) = std::env::var("HF_TOKEN")
        && !token.trim().is_empty()
    {
        builder = builder.with_token(Some(token.trim().into()));
    }
    let repo = builder.build()?.model(MODEL_REPO.into());
    for file in files {
        repo.get(file)
            .map_err(|_| anyhow::anyhow!("Could not download {file} for the local memory model"))?;
    }
    Ok(())
}

pub(crate) fn local_embedder() -> Embed {
    let mut model = None;
    Box::new(move |text| {
        if model.is_none() {
            prepare_model()?;
            model = Some(
                BertTextEmbedding::from_hf(MODEL_REPO, &Device::Cpu, DType::F32, 512)
                    .context("Could not load the local memory model; first use requires access to Hugging Face")?,
            );
        }
        model
            .as_ref()
            .expect("model initialized")
            .embed(&[text])
            .context("Could not generate a local memory embedding")?
            .pop()
            .context("Model returned no embedding")
    })
}

pub(crate) fn validate<'a>(value: &'a str, name: &str, max_bytes: usize) -> Result<&'a str> {
    let value = value.trim();
    ensure!(!value.is_empty(), "{name} must not be blank");
    ensure!(
        value.len() <= max_bytes,
        "{name} must be at most {max_bytes} UTF-8 bytes"
    );
    Ok(value)
}

fn validate_scope(scope: Option<&str>) -> Result<Option<&str>> {
    scope
        .map(|scope| validate(scope, "Project scope", MAX_SCOPE_BYTES))
        .transpose()
}

fn validate_version(id: i64, revision: i64) -> Result<()> {
    ensure!(id > 0 && revision > 0, "ID and revision must be positive");
    Ok(())
}
