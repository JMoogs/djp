//! This module provides Anki integration functionality

use std::collections::HashMap;

use crate::anki::ankiconnect::{AnkiConnectClient, AnkiConnectError};

pub mod ankiconnect;

/// A struct that contains all information that an Anki card might have for language learning.
///
/// By converting to and from this format, we can easily change the card type of an Anki card or
/// add/remove information.
pub struct AnkiCardInfo {
    /// The expression/term in the target language (e.g. a Japanese word)
    pub expression: String,
    /// A sentence that provides context for the expression
    pub context_sentence: Option<String>,
    /// The reading of the context sentence (if applicable)
    pub context_sentence_furigana: Option<String>,
    /// The translation of the context sentence in the user's native language
    pub context_sentence_translation: Option<String>,
    /// Furigana or some other pronunciation guide for the expression
    pub furigana: Option<String>,
    /// Audio for the expression TODO: Find type
    pub expression_audio: Option<()>,
    /// Image for the expression TODO: Find type
    pub expression_image: Option<()>,
    /// Video for the expression TODO: Find type
    pub expression_video: Option<()>,
    /// A url linking to the source of the expression
    pub source_url: Option<String>,
    /// The title of the source
    pub source_title: Option<String>,
    /// Frequencies for the expression from various sources
    pub frequencies: HashMap<String, u64>,
    /// Pitch accent information for the expression
    pub pitch: Option<u8>,
    /// Meaning(s) of the expression in the user's native language
    pub meanings_native: Vec<String>,
    /// Meaning(s) of the expression in the target language
    pub meanings_target: Vec<String>,
}

impl AnkiCardInfo {
    pub fn calculate_frequency_harmonic_mean(&self) -> Option<u64> {
        if self.frequencies.is_empty() {
            return None;
        }
        let n = self.frequencies.len() as u64;
        let sum_reciprocal: f64 = self
            .frequencies
            .values()
            .map(|&freq| 1.0 / freq as f64)
            .sum();
        Some((n as f64 / sum_reciprocal).round() as u64)
    }

    pub fn calculate_frequency_arithmetic_mean(&self) -> Option<u64> {
        if self.frequencies.is_empty() {
            return None;
        }
        let sum: u64 = self.frequencies.values().sum();
        Some(sum / self.frequencies.len() as u64)
    }
}

async fn get_cards_in_deck(
    client: &AnkiConnectClient,
    deck_name: &str,
) -> Result<Vec<i64>, AnkiConnectError> {
    let query = format!("deck:{}", deck_name);
    let card_ids = client.find_notes(&query).await?;
    Ok(card_ids)
}

#[cfg(test)]
mod tests {
    use crate::anki::ankiconnect;

    #[tokio::test]
    async fn get_deck_names() {
        let client = ankiconnect::AnkiConnectClient::default();

        match client.deck_names_and_ids().await {
            Ok(decks) => println!("Decks: {:?}", decks),
            Err(e) => eprintln!("Error fetching deck names: {}", e),
        }
    }

    #[tokio::test]
    async fn test_model_names() {
        let client = ankiconnect::AnkiConnectClient::default();

        match client.model_names().await {
            Ok(models) => println!("Models: {:?}", models),
            Err(e) => eprintln!("Error fetching model names: {}", e),
        }
    }

    #[tokio::test]
    async fn get_cards_in_deck() {
        let client = ankiconnect::AnkiConnectClient::default();
        let deck_name = "JP";

        match super::get_cards_in_deck(&client, deck_name).await {
            Ok(card_ids) => println!("Card IDs in deck '{}': {:?}", deck_name, card_ids.len()),
            Err(e) => eprintln!("Error fetching cards in deck '{}': {}", deck_name, e),
        }
    }
}
