//! An interface to interact with the AnkiConnect API: <https://git.sr.ht/~foosoft/anki-connect>
//! Currently implemented actions:
//! - [X] Card Actions
//! - [X] Deck Actions
//! - [ ] Graphical Actions
//! - [ ] Media Actions
//! - [ ] Miscellaneous Actions
//! - [X] Model Actions
//! - [ ] Note Actions
//! - [ ] Statistic Actions
use std::collections::HashMap;

use reqwest::Client;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

pub mod card;
pub mod deck;
pub mod model;
mod types;
use types::{DeckConfig, DeckStats, NewNote, Note};

type Result<T> = std::result::Result<T, AnkiConnectError>;

#[derive(Error, Debug)]
pub enum AnkiConnectError {
    #[error("Network error: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("API error: {0}")]
    Api(String),
    #[error("JSON serialization/deserialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Error: {0}")]
    Unknown(String),
}

/// The main client for interacting with the AnkiConnect API.
#[derive(Debug, Clone)]
pub struct AnkiConnectClient {
    client: Client,
    url: String,
}

#[derive(Serialize, Debug)]
struct AnkiConnectRequest<'a, T> {
    action: &'a str,
    version: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<T>,
}

#[derive(Deserialize, Debug)]
struct AnkiConnectResponse<T> {
    result: Option<T>,
    error: Option<String>,
}

impl AnkiConnectClient {
    /// Creates a new `AnkiConnectClient`.
    ///
    /// # Arguments
    ///
    /// * `url` - The URL of the AnkiConnect server (e.g., "http://127.0.0.1:8765").
    pub fn new(url: &str) -> Self {
        Self {
            client: Client::new(),
            url: url.to_string(),
        }
    }

    /// Creates a new `AnkiConnectClient` with the default URL
    pub fn default() -> Self {
        Self {
            client: Client::new(),
            url: String::from("http://localhost:8765"),
        }
    }

    /// Generic method to send a request to the AnkiConnect API.
    async fn post<T: Serialize, R: DeserializeOwned>(
        &self,
        action: &str,
        params: Option<T>,
    ) -> Result<R> {
        let request = AnkiConnectRequest {
            action,
            version: 6,
            params,
        };

        let response: AnkiConnectResponse<R> = self
            .client
            .post(&self.url)
            .json(&request)
            .send()
            .await?
            .json()
            .await?;

        match response.error {
            Some(err) => Err(AnkiConnectError::Api(err)),
            None => Ok(response.result.ok_or_else(|| {
                AnkiConnectError::Api("No result returned from AnkiConnect API".to_string())
            })?),
        }
    }

    // --- Note Actions ---

    /// Adds a new note to a deck.
    pub async fn add_note(&self, note: NewNote) -> Result<i64> {
        self.post("addNote", Some(serde_json::json!({ "note": note })))
            .await
    }

    /// Finds notes using a query.
    pub async fn find_notes(&self, query: &str) -> Result<Vec<i64>> {
        self.post("findNotes", Some(serde_json::json!({ "query": query })))
            .await
    }

    /// Gets information for a list of notes.
    pub async fn notes_info(&self, note_ids: &[i64]) -> Result<Vec<Note>> {
        self.post("notesInfo", Some(serde_json::json!({ "notes": note_ids })))
            .await
    }

    // --- Miscellaneous Actions ---

    /// Requests permission to use the API.
    pub async fn request_permission(&self) -> Result<serde_json::Value> {
        self.post("requestPermission", None::<()>).await
    }

    /// Gets the version of the AnkiConnect API.
    pub async fn version(&self) -> Result<i32> {
        self.post("version", None::<()>).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_deck_names() {
        let client = AnkiConnectClient::default();
        match client.deck_names().await {
            Ok(decks) => println!("Decks: {:?}", decks),
            Err(e) => eprintln!("Error fetching deck names: {}", e),
        }
    }

    #[tokio::test]
    async fn test_model_names() {
        let client = AnkiConnectClient::default();
        match client.model_names().await {
            Ok(models) => println!("Models: {:?}", models),
            Err(e) => eprintln!("Error fetching model names: {}", e),
        }
    }

    #[tokio::test]
    async fn test_model_field_names() {
        let client = AnkiConnectClient::default();
        match client.model_field_names("GoodNote").await {
            Ok(fields) => println!("Fields for Basic model: {:?}", fields),
            Err(e) => eprintln!("Error fetching model field names: {}", e),
        }
    }
}
