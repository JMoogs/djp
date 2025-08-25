/// Contains the data structures used for requests and responses.
use super::*;
use std::collections::HashMap;

/// Represents the fields of a note.
///
/// For standard note types like "Basic", this will contain "Front" and "Back".
/// For other note types, it may contain different fields.
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct Fields {
    #[serde(flatten)]
    pub fields: HashMap<String, String>,
}

#[derive(Serialize, Deserialize, Debug, Default)]
pub struct FieldsWithOrder {
    #[serde(flatten)]
    pub fields: HashMap<String, FieldOrderData>,
}

#[derive(Serialize, Deserialize, Debug, Default)]
pub struct FieldOrderData {
    pub value: String,
    pub order: i64,
}

/// Represents the options for a new note.
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NewNoteOptions {
    pub allow_duplicate: bool,
    // A value of "deck" will only check for duplicates in the target deck; any other value will
    // check the entire collection
    pub duplicate_scope: String,
    pub duplicate_scope_options: DuplicateScopeOptions,
}

/// Represents the options for duplicate scope.
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateScopeOptions {
    pub deck_name: Option<String>,
    pub check_all_models: bool,
    pub check_children: bool,
}

/// Structure for creating a new note.
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NewNote {
    pub deck_name: String,
    pub model_name: String,
    pub fields: Fields,
    pub options: NewNoteOptions,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<Vec<Media>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<Vec<Media>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Vec<Media>>,
}

/// Represents an Anki note.
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub note_id: i64,
    pub profile: String,
    pub model_name: String,
    pub tags: Vec<String>,
    pub fields: FieldsWithOrder,
    #[serde(rename = "mod")]
    pub modification: i64,
    pub cards: Vec<i64>,
}

#[derive(Serialize, Deserialize, Debug)]
pub enum NotesQuery {
    #[serde(rename = "query")]
    Query(String),
    #[serde(rename = "notes")]
    NoteIds(Vec<i64>),
}

/// Represents a media file to be added to a note.
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    #[serde(flatten)]
    pub media: MediaDataType,
    pub filename: String,
    pub skip_hash: Option<String>,
    pub fields: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MediaNoFields {
    #[serde(flatten)]
    pub media: MediaDataType,
    pub filename: String,
    pub skip_hash: Option<String>,
}

impl MediaNoFields {
    pub fn add_fields(self, fields: Vec<String>) -> Media {
        Media {
            media: self.media,
            filename: self.filename,
            skip_hash: self.skip_hash,
            fields,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "lowercase")]
pub enum MediaDataType {
    Data(String),
    Path(String),
    Url(String),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CardModificationTime {
    #[serde(rename = "cardId")]
    pub card_id: i64,
    #[serde(rename = "mod")]
    pub modification_time: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CardInfo {
    /// The back side of the card
    pub answer: String,
    /// The front side of the card
    pub question: String,
    /// The name of the deck the card belongs to
    #[serde(rename = "deckName")]
    pub deck_name: String,
    /// The note type of the card
    #[serde(rename = "modelName")]
    pub model_name: String,
    /// Unknown
    #[serde(rename = "fieldOrder")]
    pub field_order: i64,
    /// The fields of the card
    pub fields: HashMap<String, CardFieldInfo>,
    /// The CSS styles applied to the card
    pub css: String,
    /// The ID of the card
    #[serde(rename = "cardId")]
    pub card_id: i64,
    /// The interval of the card (most recent? likely seconds when negative and days when
    /// positive)
    pub interval: i64,
    /// Unknown, possibly the note ID?
    pub note: i64,
    /// Unknown
    pub ord: i64,
    /// Unknown
    #[serde(rename = "type")]
    pub card_type: i64,
    /// Unknown
    pub queue: i64,
    /// Unknown, possibly days till due
    pub due: i64,
    /// Unknown, likely number of times the card has been reviewed
    pub reps: i64,
    /// Unknown
    pub lapses: i64,
    /// Unknown
    pub left: i64,
    /// Modification time of the card
    #[serde(rename = "mod")]
    pub modification_time: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CardFieldInfo {
    pub value: String,
    pub order: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
// Repr u8 to ensure enum is serialized as a numeric value
#[repr(u8)]
pub enum Ease {
    Again = 1,
    Easy = 2,
    Good = 3,
    Hard = 4,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DeckConfig {
    pub lapse: LapseConfig,
    #[serde(rename = "dyn")]
    // Unknown
    pub dynamic: bool,
    /// Whether autoplay audio is enabled (?)
    autoplay: bool,
    /// The last time the deck was modified
    #[serde(rename = "mod")]
    pub modification_time: i64,
    /// The ID of the configuration (?)
    pub id: i64,
    /// Unknown
    #[serde(rename = "maxTaken")]
    pub max_taken: i64,
    pub new: NewConfig,
    pub name: String,
    #[serde(rename = "rev")]
    pub review: ReviewConfig,
    /// Unknown
    pub timer: i64,
    /// Unknown
    pub replayq: bool,
    /// Unknown
    pub usn: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LapseConfig {
    /// The amount of times a card can be failed before it becomes a leech
    #[serde(rename = "leechFails")]
    pub leech_fail_threshold: i64,
    /// Delays before a card can be reviewed again after failing (unit unknown, likely seconds)
    pub delays: Vec<i64>,
    /// Minimum interval (?)
    #[serde(rename = "minInt")]
    pub min_int: i64,
    /// Action to take when a card becomes a leech. Values unknown
    #[serde(rename = "leechAction")]
    pub leech_action: i64,
    /// Unknown
    pub mult: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct NewConfig {
    /// Unknown, maybe whether to bury siblings?
    pub bury: bool,
    /// Unknown
    pub order: i64,
    /// Unknown
    #[serde(rename = "initialFactor")]
    pub initial_factor: i64,
    /// New cards per day
    #[serde(rename = "perDay")]
    pub new_cards_per_day: i64,
    /// Unknown
    pub delays: Vec<i64>,
    /// Unknown
    pub separate: bool,
    /// Intervals (?)
    pub ints: Vec<i64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ReviewConfig {
    /// Unknown, maybe whether to bury siblings?
    pub bury: bool,
    /// Unknown, interval factor?
    #[serde(rename = "ivlFct")]
    ivl_fct: i64,
    /// Unknown
    #[serde(rename = "ease4")]
    ease4: i64,
    /// Maximum interval in days (?)
    #[serde(rename = "maxIvl")]
    pub max_interval: i64,
    /// Maximum reviews per day
    #[serde(rename = "perDay")]
    pub max_reviews_per_day: i64,
    /// Unknown
    #[serde(rename = "minSpace")]
    pub min_space: i64,
    /// Unknown
    pub fuzz: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DeckStats {
    pub deck_id: i64,
    pub name: String,
    pub new_count: i64,
    pub review_count: i64,
    pub learn_count: i64,
    pub total_in_deck: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Model {
    pub id: i64,
    pub name: String,
    #[serde(rename = "type")]
    pub model_type: i64,
    #[serde(rename = "mod")]
    pub model_mod: i64,
    pub usn: i64,
    pub sortf: i64,
    // Type unknown
    pub did: Option<i64>,
    #[serde(rename = "tmpls")]
    pub templates: Vec<ModelTemplate>,
    #[serde(rename = "flds")]
    pub fields: Vec<ModelField>,
    pub css: String,
    #[serde(rename = "latexPre")]
    pub latex_pre: String,
    #[serde(rename = "latexPost")]
    pub latex_post: String,
    pub latexsvg: bool,
    pub req: Vec<(i64, String, Vec<i64>)>,
    #[serde(rename = "originalStockKind")]
    pub original_stock_kind: i64,
    #[serde(flatten)]
    pub other: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelTemplate {
    pub name: String,
    pub ord: i64,
    pub qfmt: String,
    pub afmt: String,
    pub bqfmt: String,
    pub bafmt: String,
    pub did: Option<i64>,
    pub bfont: String,
    pub bsize: i64,
    pub id: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelField {
    pub name: String,
    pub ord: i64,
    pub sticky: bool,
    pub rtl: bool,
    pub font: String,
    pub size: i64,
    pub description: String,
    #[serde(rename = "plainText")]
    pub plain_text: bool,
    pub collapsed: bool,
    #[serde(rename = "excludeFromSearch")]
    pub exclude_from_search: bool,
    pub id: i64,
    // Unknown type
    pub tag: Option<i64>,
    #[serde(rename = "preventDeletion")]
    pub prevent_deletion: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Font {
    pub font: String,
    pub size: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelCreator {
    #[serde(rename = "modelName")]
    pub model_name: String,
    #[serde(rename = "inOrderFields")]
    pub in_order_fields: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub css: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "isCloze")]
    pub is_cloze: Option<bool>,
    #[serde(rename = "cardTemplates")]
    pub card_templates: Vec<ModelTemplateCreator>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelTemplateCreator {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "Name")]
    pub name: Option<String>,
    #[serde(rename = "Front")]
    pub front: String,
    #[serde(rename = "Back")]
    pub back: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelTemplateShort {
    #[serde(rename = "Front")]
    pub front: String,
    #[serde(rename = "Back")]
    pub back: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelFindAndReplaceRequest {
    #[serde(rename = "modelName")]
    pub model_name: String,
    #[serde(rename = "findText")]
    pub find_text: String,
    #[serde(rename = "replaceText")]
    pub replacement_text: String,
    #[serde(rename = "front")]
    pub replace_front: bool,
    #[serde(rename = "back")]
    pub replace_back: bool,
    #[serde(rename = "css")]
    pub replace_css: bool,
}
