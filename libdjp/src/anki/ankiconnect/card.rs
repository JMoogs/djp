use super::AnkiConnectError;
use super::Result;
use super::types::{CardInfo, CardModificationTime, Ease};
use crate::anki::ankiconnect::AnkiConnectClient;
use std::collections::HashMap;

impl AnkiConnectClient {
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
}
