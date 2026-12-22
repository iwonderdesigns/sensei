use super::Catalog;
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

#[derive(serde::Deserialize, Serialize, schemars::JsonSchema)]
pub(crate) struct MemoryVersion {
    pub id: i64,
    pub revision: i64,
}

#[derive(serde::Deserialize, Serialize, schemars::JsonSchema)]
pub(crate) struct MemoryHit {
    pub id: i64,
    pub revision: i64,
    pub text: String,
    pub scope: Option<String>,
    pub updated_at: String,
    pub score: f32,
}

pub(crate) struct MemoryRow {
    pub id: i64,
    pub text: String,
    pub scope: Option<String>,
    pub updated_at: String,
    pub revision: i64,
}

pub(crate) struct MemoryEntry {
    pub text: String,
    pub scope: Option<String>,
    pub updated_at: String,
}

/// Safe aggregate for ambient surfaces that must not receive memory text.
pub(crate) struct MemoryOverview {
    pub count: u64,
    pub updated_at: Option<String>,
}

impl Catalog {
    /// Count and latest timestamp without reading memory text into the caller.
    pub(crate) fn memory_overview(&self) -> Result<MemoryOverview> {
        self.0
            .query_row(
                "SELECT COUNT(*), MAX(updated_at) FROM memory_entries",
                [],
                |row| {
                    Ok(MemoryOverview {
                        count: row.get(0)?,
                        updated_at: row.get(1)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    /// Every memory with its id, newest first.
    pub(crate) fn list_memories(&self) -> Result<Vec<MemoryRow>> {
        let mut stmt = self.0.prepare(
            "SELECT id, text, scope, updated_at, revision FROM memory_entries
             ORDER BY updated_at DESC, id DESC",
        )?;
        Ok(stmt
            .query_map([], |row| {
                Ok(MemoryRow {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    scope: row.get(2)?,
                    updated_at: row.get(3)?,
                    revision: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn browse_memories(&self, query: &str) -> Result<Vec<MemoryEntry>> {
        let query = query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let mut stmt = self.0.prepare(
            "SELECT text, scope, updated_at FROM memory_entries
             ORDER BY updated_at DESC, id DESC LIMIT ?1",
        )?;
        let mut rows = stmt.query([if words.is_empty() { 10 } else { -1 }])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let entry = MemoryEntry {
                text: row.get(0)?,
                scope: row.get(1)?,
                updated_at: row.get(2)?,
            };
            if !words.is_empty() {
                let content = format!(
                    "{} {}",
                    entry.scope.as_deref().unwrap_or("global"),
                    entry.text
                )
                .to_lowercase();
                if !words.iter().all(|word| content.contains(word)) {
                    continue;
                }
            }
            entries.push(entry);
        }
        Ok(entries)
    }

    pub(crate) fn add_memory(
        &self,
        text: &str,
        scope: Option<&str>,
        model: &str,
        embedding: &[f32],
    ) -> Result<MemoryVersion> {
        let now = Utc::now().to_rfc3339();
        let transaction = self.0.unchecked_transaction()?;
        let version = transaction.query_row(
            "INSERT INTO memory_entries (text, scope, created_at, updated_at, embedding_model, embedding)
             VALUES (?1, ?2, ?3, ?3, ?4, ?5) RETURNING id, revision",
            params![text, scope, now, model, encode_embedding(embedding)],
            read_version,
        )?;
        transaction.commit()?;
        Ok(version)
    }

    /// Add a fixture memory with a fixed timestamp, for help screenshots.
    #[cfg(feature = "screenshots")]
    pub(crate) fn add_memory_at(&self, text: &str, scope: Option<&str>, at: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO memory_entries (text, scope, created_at, updated_at, embedding_model, embedding)
             VALUES (?1, ?2, ?3, ?3, 'fixture', ?4)",
            params![text, scope, at, encode_embedding(&[1.0])],
        )?;
        Ok(())
    }

    pub(crate) fn update_memory(
        &self,
        id: i64,
        revision: i64,
        text: &str,
        model: &str,
        embedding: &[f32],
    ) -> Result<MemoryVersion> {
        let transaction = self.0.unchecked_transaction()?;
        let version = transaction
            .query_row(
                "UPDATE memory_entries
                 SET text = ?3, embedding_model = ?4, embedding = ?5,
                     revision = revision + 1, updated_at = ?6
                 WHERE id = ?1 AND revision = ?2 RETURNING id, revision",
                params![
                    id,
                    revision,
                    text,
                    model,
                    encode_embedding(embedding),
                    Utc::now().to_rfc3339()
                ],
                read_version,
            )
            .optional()?
            .context("Memory was changed or deleted; search again before retrying")?;
        transaction.commit()?;
        Ok(version)
    }

    pub(crate) fn delete_memory(&self, id: i64, revision: i64) -> Result<()> {
        let deleted = self.0.execute(
            "DELETE FROM memory_entries WHERE id = ?1 AND revision = ?2",
            params![id, revision],
        )?;
        ensure!(
            deleted == 1,
            "Memory was changed or deleted; search again before retrying"
        );
        Ok(())
    }

    pub(crate) fn search_memories(
        &self,
        scope: Option<&str>,
        model: &str,
        query: &[f32],
        limit: usize,
    ) -> Result<Vec<MemoryHit>> {
        // Keep ranking and text lookup on the same read snapshot.
        let transaction = self.0.unchecked_transaction()?;
        let mut ranked = Vec::new();
        {
            let mut candidates = transaction.prepare(
                "SELECT id, embedding FROM memory_entries
                 WHERE embedding_model = ?1 AND scope IS NULL
                 UNION ALL
                 SELECT id, embedding FROM memory_entries
                 WHERE embedding_model = ?1 AND scope = ?2",
            )?;
            let mut rows = candidates.query(params![model, scope])?;
            while let Some(row) = rows.next()? {
                let id = row.get::<_, i64>(0)?;
                let bytes = row.get_ref(1)?.as_blob()?;
                ensure!(
                    bytes.len() == std::mem::size_of_val(query),
                    "Invalid stored embedding for memory {id}"
                );
                // Both vectors are unit length, so their dot product is cosine similarity.
                let score: f32 = query
                    .iter()
                    .zip(bytes.as_chunks::<4>().0)
                    .map(|(q, bytes)| q * f32::from_le_bytes(*bytes))
                    .sum();
                ensure!(
                    score.is_finite(),
                    "Invalid stored embedding for memory {id}"
                );
                ranked.push((id, score.clamp(-1.0, 1.0)));
            }
        }
        ranked.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
        let mut memory = transaction.prepare(
            "SELECT revision, text, scope, updated_at FROM memory_entries WHERE id = ?1",
        )?;
        ranked
            .into_iter()
            .take(limit)
            .map(|(id, score)| {
                Ok(memory.query_row([id], |row| {
                    Ok(MemoryHit {
                        id,
                        revision: row.get(0)?,
                        text: row.get(1)?,
                        scope: row.get(2)?,
                        updated_at: row.get(3)?,
                        score,
                    })
                })?)
            })
            .collect()
    }
}

fn read_version(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryVersion> {
    Ok(MemoryVersion {
        id: row.get(0)?,
        revision: row.get(1)?,
    })
}

fn encode_embedding(embedding: &[f32]) -> Vec<u8> {
    embedding
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}
