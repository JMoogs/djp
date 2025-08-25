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

use crate::anki::AnkiError;
use reqwest::Client;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub mod card;
pub mod deck;
pub mod model;
pub mod note;
mod types;
pub use types::{Fields, Media, MediaNoFields, NewNote, NewNoteOptions, Note};

type Result<T> = std::result::Result<T, AnkiError>;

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
            Some(err) => Err(AnkiError::Api(err)),
            None => Ok(response.result.ok_or_else(|| {
                AnkiError::Api("No result returned from AnkiConnect API".to_string())
            })?),
        }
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
