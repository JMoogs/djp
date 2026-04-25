//! This module provides Anki integration functionality

use std::collections::HashMap;

use crate::{
    anki::ankiconnect::{AnkiConnectClient, MediaNoFields, NewNote, NewNoteOptions},
    dicts::{Pitch, TermInfo},
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AnkiError {
    #[error("Network error: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("API error: {0}")]
    Api(String),
    #[error("JSON serialization/deserialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Mapping error: {0}")]
    Mapping(String),
    #[error("Error: {0}")]
    Unknown(String),
}

pub mod ankiconnect;

/// A struct that contains all information that an Anki card might have for language learning.
///
/// By converting to and from this format, we can easily change the card type of an Anki card or
/// add/remove information.
#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub furigana: Vec<String>,
    /// Audio for the expression
    pub expression_audio: Option<MediaNoFields>,
    /// Image for the expression
    pub expression_image: Option<MediaNoFields>,
    /// Video for the expression
    pub expression_video: Option<MediaNoFields>,
    /// A url linking to the source of the expression
    pub source_url: Option<String>,
    /// The title of the source
    pub source_title: Option<String>,
    /// Frequencies for the expression from various sources
    pub frequencies: HashMap<String, u64>,
    /// Pitch accent information for the expression
    pub pitch: Vec<Pitch>,
    /// Meaning(s) of the expression as HTML strings
    pub meanings: Vec<String>,
    /// Tags for the card
    pub tags: Vec<String>,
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

/// A mapping from the fields in a specific Anki note type to the fields in `AnkiCardInfo`. Expects
/// a string for each field that corresponds to the field name in Anki. If a field is not used, it
/// can be set to `None`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnkiFieldMapping {
    /// The name of the Anki note type (model) that this mapping corresponds to
    pub model_name: String,
    pub expression: String,
    pub context_sentence: Option<String>,
    pub context_sentence_furigana: Option<String>,
    pub context_sentence_translation: Option<String>,
    pub furigana: Option<String>,
    pub expression_audio: Option<String>,
    pub expression_image: Option<String>,
    pub expression_video: Option<String>,
    pub source_url: Option<String>,
    pub source_title: Option<String>,
    pub frequencies: Option<String>,
    pub frequency_average: Option<String>,
    pub pitch: Option<String>,
    pub meanings: Option<String>,
}

impl AnkiFieldMapping {
    /// Get a list of all field names that are mapped in this mapping.
    /// This is useful for checking if the mapping is valid for a given model.
    fn get_field_names(&self) -> Vec<&str> {
        let mut fields = Vec::new();

        fields.push(self.expression.as_str());

        if let Some(field) = &self.context_sentence {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.context_sentence_furigana {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.context_sentence_translation {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.furigana {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.expression_audio {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.expression_image {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.expression_video {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.source_url {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.source_title {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.frequencies {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.pitch {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.meanings {
            fields.push(field.as_str());
        }
        if let Some(field) = &self.frequency_average {
            fields.push(field.as_str());
        }
        fields
    }

    /// Check if the mapping is valid for the given model name by verifying that all mapped fields
    /// exist in the model.
    /// Returns `Ok(true)` if the mapping is valid, `Ok(false)` if not, and an `AnkiError` if there
    /// was an error communicating with Anki.
    pub async fn check_mapping(&self, client: &AnkiConnectClient) -> Result<bool, AnkiError> {
        let model_fields = client.model_field_names(&self.model_name).await?;
        let field_names = self.get_field_names();
        for field in field_names {
            if !model_fields.contains(&field.to_string()) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Create a HashMap of field names to values for creating a new Anki note.
    fn get_fields(&self, info: &AnkiCardInfo) -> HashMap<String, String> {
        let mut fields = HashMap::new();

        fields.insert(self.expression.clone(), info.expression.clone());

        if let (Some(field), Some(value)) = (&self.context_sentence, &info.context_sentence) {
            fields.insert(field.clone(), value.clone());
        }
        if let (Some(field), Some(value)) = (
            &self.context_sentence_furigana,
            &info.context_sentence_furigana,
        ) {
            fields.insert(field.clone(), value.clone());
        }
        if let (Some(field), Some(value)) = (
            &self.context_sentence_translation,
            &info.context_sentence_translation,
        ) {
            fields.insert(field.clone(), value.clone());
        }
        if let Some(field) = &self.furigana {
            fields.insert(field.clone(), info.furigana.join("[[PLACEHOLDER]]"));
        }
        if let (Some(field), Some(value)) = (&self.source_url, &info.source_url) {
            fields.insert(field.clone(), value.clone());
        }
        if let (Some(field), Some(value)) = (&self.source_title, &info.source_title) {
            fields.insert(field.clone(), value.clone());
        }
        if let Some(field) = &self.frequencies {
            let freq_strings: Vec<String> = info
                .frequencies
                .iter()
                .map(|(source, freq)| format!("{}: {}", source, freq))
                .collect();
            fields.insert(field.clone(), freq_strings.join("\n"));
        }

        if let Some(field) = &self.frequency_average {
            if let Some(avg) = info.calculate_frequency_arithmetic_mean() {
                fields.insert(field.clone(), avg.to_string());
            }
        }

        if let (Some(field), value) = (&self.pitch, &info.pitch) {
            let pitch_strings: Vec<String> = value
                .iter()
                .map(|p| p.get_downstep_position().to_string())
                .collect();
            fields.insert(field.clone(), pitch_strings.join("; "));
        }

        if let Some(field) = &self.meanings {
            fields.insert(field.clone(), info.meanings.join("\nPLACEHOLDER\n"));
        }

        fields
    }
}

impl From<TermInfo> for AnkiCardInfo {
    fn from(value: TermInfo) -> Self {
        AnkiCardInfo {
            expression: value.term,
            context_sentence: None,
            context_sentence_furigana: None,
            context_sentence_translation: None,
            furigana: value.readings.clone(),
            expression_audio: None,
            expression_image: None,
            expression_video: None,
            source_url: None,
            source_title: None,
            frequencies: value
                .frequencies
                .into_iter()
                .map(|f| (f.source.title, f.frequency as u64))
                .collect(),
            pitch: value.pitch.clone(),
            meanings: value
                .definitions
                .iter()
                .map(|x| x.get_definition_html())
                .collect(),
            tags: value.tags.into_iter().map(|x| x.name).collect(),
        }
    }
}

#[cfg(test)]
async fn get_cards_in_deck(
    client: &AnkiConnectClient,
    deck_name: &str,
) -> Result<Vec<i64>, AnkiError> {
    let query = format!("deck:{}", deck_name);
    let card_ids = client.find_notes(&query).await?;
    Ok(card_ids)
}

/// Add a new card to the specified deck using the provided `AnkiCardInfo` and `AnkiFieldMapping`.
pub async fn add_card(
    client: &AnkiConnectClient,
    deck_name: &str,
    card_info: &AnkiCardInfo,
    mapping: &AnkiFieldMapping,
) -> Result<(), AnkiError> {
    // Check the mapping is valid
    if !mapping.check_mapping(client).await? {
        return Err(AnkiError::Mapping(format!(
            "Mapping is not valid for model '{}'",
            mapping.model_name
        )));
    }

    let note = NewNote {
        deck_name: deck_name.to_string(),
        model_name: mapping.model_name.clone(),
        fields: ankiconnect::Fields {
            fields: mapping.get_fields(card_info),
        },
        options: NewNoteOptions::default(),
        tags: card_info.tags.clone(),
        audio: {
            if let (Some(field), Some(media)) =
                (&mapping.expression_audio, &card_info.expression_audio)
            {
                Some(vec![media.clone().add_fields(vec![field.clone()])])
            } else {
                None
            }
        },
        picture: {
            if let (Some(field), Some(media)) =
                (&mapping.expression_image, &card_info.expression_image)
            {
                Some(vec![media.clone().add_fields(vec![field.clone()])])
            } else {
                None
            }
        },
        video: {
            if let (Some(field), Some(media)) =
                (&mapping.expression_video, &card_info.expression_video)
            {
                Some(vec![media.clone().add_fields(vec![field.clone()])])
            } else {
                None
            }
        },
    };

    client.add_note(&note).await?;

    Ok(())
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
    async fn get_model_fields() {
        let client = ankiconnect::AnkiConnectClient::default();
        let model_name = "GoodNote";

        match client.model_field_names(model_name).await {
            Ok(fields) => {
                println!("Fields of Model '{}': {:?}", model_name, fields);
            }
            Err(e) => eprintln!("Error fetching model fields for '{}': {}", model_name, e),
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
