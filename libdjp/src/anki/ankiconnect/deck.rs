use super::AnkiConnectClient;
use super::AnkiConnectError;
use super::Result;
use super::types::DeckStats;
use crate::anki::ankiconnect::types::DeckConfig;
use std::collections::HashMap;

impl AnkiConnectClient {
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
}
