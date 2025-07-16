//! An interface to interact with the AnkiConnect API: <https://git.sr.ht/~foosoft/anki-connect>
use std::collections::HashMap;

use reqwest::Client;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

mod types;
use types::{CardInfo, CardModificationTime, DeckConfig, DeckStats, Ease, NewNote, Note};

type Result<T> = std::result::Result<T, AnkiConnectError>;

#[derive(Error, Debug)]
pub enum AnkiConnectError {
    #[error("Network error: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("API error: {0}")]
    Api(String),
    #[error("JSON serialization/deserialization error: {0}")]
    Serde(#[from] serde_json::Error),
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

        // let response = self
        //     .client
        //     .post(&self.url)
        //     .json(&request)
        //     .send()
        //     .await?
        //     .text()
        //     .await?;
        //
        // println!("Response: {}", response);
        // panic!();

        match response.error {
            Some(err) => Err(AnkiConnectError::Api(err)),
            None => Ok(response.result.ok_or_else(|| {
                AnkiConnectError::Api("No result returned from AnkiConnect API".to_string())
            })?),
        }
    }

    // --- Card Actions ---

    /// Returns an array with the ease factor for each of the given card IDs (in the same order)
    pub async fn get_ease_factors(&self, card_ids: &[i64]) -> Result<Vec<i64>> {
        self.post(
            "getEaseFactors",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    /// Sets the ease factor for each of the given card IDs
    ///
    /// The `ease_factors` array must have the same length as `card_ids`
    ///
    /// Returns a vector of booleans indicating success for each card ID (in the same order)
    pub async fn set_ease_factors(
        &self,
        card_ids: &[i64],
        ease_factors: &[i64],
    ) -> Result<Vec<bool>> {
        if card_ids.len() != ease_factors.len() {
            return Err(AnkiConnectError::Api(
                "Card IDs and ease factors must have the same length".to_string(),
            ));
        }
        self.post(
            "setEaseFactors",
            Some(serde_json::json!({ "cards": card_ids, "easeFactors": ease_factors })),
        )
        .await
    }

    /// Sets the specific value of a field for a single card
    ///
    /// The key of the `new_data` map should be the name of the field you want to set,
    /// and the value should be the new value for that field.
    ///
    /// Some keys will only work if `warning_check` is set to `true` in the request.
    ///
    /// See <https://github.com/ankidroid/Anki-Android/wiki/Database-Structure>
    pub async fn set_specific_value_of_card(
        &self,
        card_id: i64,
        new_data: HashMap<String, String>,
        warning_check: bool,
    ) -> Result<Vec<bool>> {
        let (keys, values): (Vec<_>, Vec<_>) = new_data.into_iter().map(|(k, v)| (k, v)).unzip();
        let params = if warning_check {
            serde_json::json!({
                "cardId": card_id,
                "keys": keys,
                "values": values,
                "warningCheck": warning_check,
            })
        } else {
            serde_json::json!({
                "cardId": card_id,
                "keys": keys,
                "values": values,
            })
        };

        self.post("setSpecificValueOfCard", Some(params)).await
    }

    /// Suspends cards by their IDs
    ///
    /// Returns true if successful, i.e. at least one card **wasn't** previously suspended
    pub async fn suspend(&self, card_ids: &[i64]) -> Result<bool> {
        self.post("suspend", Some(serde_json::json!({ "cards": card_ids })))
            .await
    }

    /// Unsuspends cards by their IDs
    ///
    /// Returns true if successful, i.e. at least one card **was** previously suspended
    pub async fn unsuspend(&self, card_ids: &[i64]) -> Result<bool> {
        self.post("unsuspend", Some(serde_json::json!({ "cards": card_ids })))
            .await
    }

    /// Checks if a card is suspended
    pub async fn is_suspended(&self, card_id: i64) -> Result<bool> {
        self.post("isSuspended", Some(serde_json::json!({ "card": card_id })))
            .await
    }

    /// Returns an array indicating whether each card ID is suspended (in the same order)
    pub async fn are_suspended(&self, card_ids: &[i64]) -> Result<Vec<bool>> {
        self.post(
            "areSuspended",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    /// Returns an array indicating whether each card is due (in the same order)
    ///
    /// Cards in the learning queue with an interval of over 20 minutes are not treated as due
    /// until the time of their interval has passed
    pub async fn are_due(&self, card_ids: &[i64]) -> Result<Vec<bool>> {
        self.post("areDue", Some(serde_json::json!({ "cards": card_ids })))
            .await
    }

    /// Returns the most recent interval for each card (in the same order)
    ///
    /// NOTE: Negative intervals are in seconds and positive intervals are in days
    pub async fn get_recent_intervals(&self, card_ids: &[i64]) -> Result<Vec<i64>> {
        self.post(
            "getIntervals",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    /// Returns all the intervals for each card (in the same order) as a 2D array
    /// Each inner array contains the intervals for a specific card
    ///
    /// NOTE: Negative intervals are in seconds and positive intervals are in days
    pub async fn get_all_intervals(&self, card_ids: &[i64]) -> Result<Vec<Vec<i64>>> {
        self.post(
            "getIntervals",
            Some(serde_json::json!({ "cards": card_ids, "complete": true })),
        )
        .await
    }

    /// Find an array of card IDs based on a search query
    pub async fn find_cards(&self, query: &str) -> Result<Vec<i64>> {
        self.post("findCards", Some(serde_json::json!({ "query": query })))
            .await
    }

    /// Returns an unordered array of note IDs for the given card IDs
    ///
    /// For cards with the same note, the note ID will only appear once
    pub async fn cards_to_notes(&self, card_ids: &[i64]) -> Result<Vec<i64>> {
        self.post(
            "cardsToNotes",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    pub async fn cards_modification_times(
        &self,
        card_ids: &[i64],
    ) -> Result<Vec<CardModificationTime>> {
        self.post(
            "cardsModTime",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    /// Returns a list of objects containing for each card ID the card fields, front and back sides
    /// including CSS, note type, the note that the card belongs to, and the deck name, last
    /// modification timestamp as well as ease and interval
    pub async fn cards_info(&self, card_ids: &[i64]) -> Result<Vec<CardInfo>> {
        self.post("cardsInfo", Some(serde_json::json!({ "cards": card_ids })))
            .await
    }

    /// Forget cards, making them appear as new cards again
    pub async fn forget_cards(&self, card_ids: &[i64]) -> Result<()> {
        self.post(
            "forgetCards",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    /// Mark cards as "relearning"
    pub async fn relearn_cards(&self, card_ids: &[i64]) -> Result<()> {
        self.post(
            "relearnCards",
            Some(serde_json::json!({ "cards": card_ids })),
        )
        .await
    }

    /// Answer cards with specific ease factors
    pub async fn answer_cards(&self, answers: &[(i64, Ease)]) -> Result<Vec<bool>> {
        let format = answers
            .iter()
            .map(|(id, ease)| {
                serde_json::json!({
                    "cardId": id,
                    "ease": *ease as u8,
                })
            })
            .collect::<Vec<_>>();
        self.post(
            "answerCards",
            Some(serde_json::json!({ "answers": format })),
        )
        .await
    }

    /// Set due dates for cards
    ///
    /// 0 = today
    /// 1! = tomorrow + change interval to 1
    /// 3-7 = random choice of 3-7 days
    pub async fn set_due_dates(&self, card_ids: &[i64], date: &str) -> Result<bool> {
        self.post(
            "setDueDate",
            Some(serde_json::json!({ "cards": card_ids, "days": date })),
        )
        .await
    }

    // --- Deck Actions ---

    /// Gets the list of deck names.
    pub async fn deck_names(&self) -> Result<Vec<String>> {
        self.post("deckNames", None::<()>).await
    }

    /// Gets the list of deck names and their corresponding IDs.
    pub async fn deck_names_and_ids(&self) -> Result<HashMap<String, i64>> {
        self.post("deckNamesAndIds", None::<()>).await
    }

    /// Classifies the given card IDs into their respective decks
    pub async fn get_decks(&self, card_ids: &[i64]) -> Result<HashMap<String, Vec<i64>>> {
        self.post("getDecks", Some(serde_json::json!({ "cards": card_ids })))
            .await
    }

    /// Creates an empty deck with the given name
    ///
    /// Will not overwrite an existing deck with the same name
    ///
    /// Returns the ID of the created deck
    pub async fn create_deck(&self, deck_name: &str) -> Result<i64> {
        self.post("createDeck", Some(serde_json::json!({ "deck": deck_name })))
            .await
    }

    /// Moves cards with the given IDs to the specified deck, creating the deck if it doesn't exist
    pub async fn change_deck(&self, card_ids: &[i64], deck_name: &str) -> Result<bool> {
        self.post(
            "changeDeck",
            Some(serde_json::json!({ "cards": card_ids, "deck": deck_name })),
        )
        .await
    }

    /// Deletes the decks with the given names.
    ///
    /// Decks cannot be deleted without deleting their cards first.
    /// This function will delete the decks and their cards if `delete_cards` is true.
    /// Otherwise, it will do nothing and return an error
    pub async fn delete_decks(&self, deck_names: &[String], delete_cards: bool) -> Result<()> {
        if !delete_cards {
            return Err(AnkiConnectError::Api(
                "Cannot delete decks without also deleting cards".to_string(),
            ));
        }
        self.post(
            "deleteDecks",
            Some(serde_json::json!({ "decks": deck_names, "cardsToo": true })),
        )
        .await
    }

    /// Gets the configuration for a deck.
    pub async fn get_deck_config(&self, deck_name: &str) -> Result<DeckConfig> {
        self.post(
            "getDeckConfig",
            Some(serde_json::json!({ "deck": deck_name })),
        )
        .await
    }

    /// Saves the given configuration, returning true on success or false if the ID of the
    /// configuration group is invalid (such as when it does not exist)
    pub async fn save_deck_config(&self, config: &DeckConfig) -> Result<bool> {
        self.post(
            "saveDeckConfig",
            Some(serde_json::json!({"config": config})),
        )
        .await
    }

    /// Changes the configuration group for the given decks to the one with the given ID. Returns true on success or false if the given configuration group or any of the given decks do not exist.
    pub async fn set_config_deck_id(&self, deck_names: &[String], config_id: i64) -> Result<bool> {
        self.post(
            "setConfigDeckId",
            Some(serde_json::json!({ "decks": deck_names, "configId": config_id })),
        )
        .await
    }

    /// Creates a new configuration group with the given name, cloning from the group with the given ID, or from the default group if this is unspecified. Returns the ID of the new configuration group, or false if the specified group to clone from does not exist.
    pub async fn clone_deck_config(&self, name: &str, clone_from_id: Option<i64>) -> Result<i64> {
        let params = match clone_from_id {
            Some(id) => serde_json::json!({ "name": name, "cloneFrom": id }),
            None => serde_json::json!({ "name": name }),
        };
        self.post("cloneDeckConfigId", Some(params)).await
    }

    /// Removes the configuration group with the given ID, returning true if successful, or false if attempting to remove either the default configuration group (ID = 1) or a configuration group that does not exist.
    pub async fn remove_deck_config(&self, config_id: i64) -> Result<bool> {
        self.post(
            "removeDeckConfigId",
            Some(serde_json::json!({ "configId": config_id })),
        )
        .await
    }

    /// Get statistics for the given decks.
    pub async fn get_deck_stats(
        &self,
        deck_names: &[String],
    ) -> Result<HashMap<String, DeckStats>> {
        self.post(
            "getDeckStats",
            Some(serde_json::json!({ "decks": deck_names })),
        )
        .await
    }

    // --- Model Actions ---

    /// Gets the list of model names.
    pub async fn model_names(&self) -> Result<Vec<String>> {
        self.post("modelNames", None::<()>).await
    }

    /// Gets the list of field names for a given model.
    pub async fn model_field_names(&self, model_name: &str) -> Result<Vec<String>> {
        self.post(
            "modelFieldNames",
            Some(serde_json::json!({ "modelName": model_name })),
        )
        .await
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
