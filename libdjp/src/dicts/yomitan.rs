use bincode::{Decode, Encode};
use rayon::prelude::*;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use thiserror::Error;

/// A yomitan dictionary.
/// A dictionary must always contain an index file, and may contain any number of other files
#[derive(Clone, Debug)]
pub struct YomitanDict {
    pub(crate) index: DictionaryIndex,
    pub(crate) kanji_bank: KanjiBank,
    pub(crate) kanji_meta_bank: KanjiMetaBank,
    pub(crate) tag_bank: TagBank,
    pub(crate) term_bank: TermBank,
    pub(crate) term_meta_bank: TermMetaBank,
    // For now try with assets being stored in memory. If this becomes a problem store them on disk instead. Problem: Where to store them? They shouldn't be long lived and should be deleted after being imported into a `Dictionary` structure.
    pub(crate) assets: HashMap<String, Vec<u8>>,
}

#[derive(Debug, Error)]
pub enum DictError {
    #[error("file not found")]
    FileNotFound,
    #[error("the dictionary has no index file")]
    NoIndexFile,
    #[error("the dictionary has more than one index file")]
    MultipleIndexFiles,
    #[error("failed to serialize dictionary: {0}")]
    SerializationError(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("zip error: {0}")]
    ZipError(#[from] zip::result::ZipError),
}

impl YomitanDict {
    /// Create a new dictionary from a yomitan zip file
    ///
    /// This function is parallelized and may use about 50-70mb of memory for a dictionary such as JMDict.
    // TODO: Add loading for assets (images) that may be used within the dictionary.
    pub fn from_zip<P: AsRef<Path>>(file: P) -> Result<Self, DictError> {
        let file_path = file.as_ref();
        tracing::info!("Loading Yomitan dictionary from zip file: {:?}", file_path);

        let file = std::fs::File::open(file_path)?;
        let mut archive = zip::ZipArchive::new(file)?;

        // Name, Contents
        let mut json_files_data: Vec<(String, Vec<u8>)> = Vec::new();
        // Non-JSON files, such as images
        let mut non_json_files_data: HashMap<String, Vec<u8>> = HashMap::new();

        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            if file.is_file() && file.name().ends_with(".json") {
                let mut contents = Vec::new();
                file.read_to_end(&mut contents)?;
                let name = file.name().to_string();
                json_files_data.push((name, contents));
            } else if file.is_file() {
                // Images and other non-json content
                let mut contents = Vec::new();
                file.read_to_end(&mut contents)?;
                non_json_files_data.insert(file.name().to_string(), contents);
            }
        }

        let parsed: Vec<Result<YomitanDictParseType, DictError>> = json_files_data
            .par_iter()
            .map(|(name, contents)| {
                if name == "index.json" {
                    Ok(YomitanDictParseType::Index(serde_json::from_slice(
                        contents,
                    )?))
                } else if name.starts_with("kanji_bank") {
                    Ok(YomitanDictParseType::KanjiBank(serde_json::from_slice(
                        contents,
                    )?))
                } else if name.starts_with("kanji_meta") {
                    Ok(YomitanDictParseType::KanjiMetaBank(serde_json::from_slice(
                        contents,
                    )?))
                } else if name.starts_with("tag") {
                    Ok(YomitanDictParseType::TagBank(serde_json::from_slice(
                        contents,
                    )?))
                } else if name.starts_with("term_bank") {
                    Ok(YomitanDictParseType::TermBank(serde_json::from_slice(
                        contents,
                    )?))
                } else if name.starts_with("term_meta") {
                    Ok(YomitanDictParseType::TermMetaBank(serde_json::from_slice(
                        contents,
                    )?))
                } else {
                    tracing::debug!("Skipping unrecognized file: {}", name);
                    Ok(YomitanDictParseType::Unknown)
                }
            })
            .collect();

        let mut index: Option<DictionaryIndex> = None;
        let mut kanji_banks = Vec::new();
        let mut kanji_meta_banks = Vec::new();
        let mut tag_banks = Vec::new();
        let mut term_banks = Vec::new();
        let mut term_meta_banks = Vec::new();

        for res in parsed {
            match res? {
                YomitanDictParseType::Index(dictionary_index) => {
                    if index.is_some() {
                        return Err(DictError::MultipleIndexFiles);
                    } else {
                        index = Some(dictionary_index);
                    }
                }
                YomitanDictParseType::KanjiBank(kanji_bank) => {
                    kanji_banks.extend(kanji_bank.0);
                }
                YomitanDictParseType::KanjiMetaBank(kanji_meta_bank) => {
                    kanji_meta_banks.extend(kanji_meta_bank.0);
                }
                YomitanDictParseType::TagBank(tag_bank) => {
                    tag_banks.extend(tag_bank.0);
                }
                YomitanDictParseType::TermBank(term_bank) => {
                    term_banks.extend(term_bank.0);
                }
                YomitanDictParseType::TermMetaBank(term_meta_bank) => {
                    term_meta_banks.extend(term_meta_bank.0);
                }
                YomitanDictParseType::Unknown => (),
            }
        }

        if index.is_none() {
            return Err(DictError::NoIndexFile);
        }

        tracing::info!(
            "Loaded Yomitan dictionary: {}",
            index.as_ref().unwrap().title
        );

        Ok(Self {
            index: index.unwrap(),
            kanji_bank: KanjiBank(kanji_banks),
            kanji_meta_bank: KanjiMetaBank(kanji_meta_banks),
            tag_bank: TagBank(tag_banks),
            term_bank: TermBank(term_banks),
            term_meta_bank: TermMetaBank(term_meta_banks),
            assets: non_json_files_data,
        })
    }
}

enum YomitanDictParseType {
    Index(DictionaryIndex),
    KanjiBank(KanjiBank),
    KanjiMetaBank(KanjiMetaBank),
    TagBank(TagBank),
    TermBank(TermBank),
    TermMetaBank(TermMetaBank),
    Unknown,
}

/// https://github.com/yomidevs/yomitan/blob/master/ext/data/schemas/dictionary-index-schema.json
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DictionaryIndex {
    /// Title of the dictionary.
    pub(crate) title: String,
    /// Revision of the dictionary. This value is displayed, and used to check for dictionary updates.
    pub(crate) revision: String,
    /// Minimum version of Yomitan that is compatible with this dictionary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) minimum_yomitan_version: Option<String>,
    /// Whether or not this dictionary contains sequencing information for related terms.
    #[serde(default)]
    pub(crate) sequenced: bool,
    /// Format of data found in the JSON data files.
    #[serde(alias = "version")]
    pub(crate) format: i32,
    /// Creator of the dictionary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) author: Option<String>,
    /// Whether this dictionary contains links to its latest version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) is_updatable: Option<bool>,
    /// URL for the index file of the latest revision of the dictionary, used to check for updates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) index_url: Option<String>,
    /// URL for the download of the latest revision of the dictionary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) download_url: Option<String>,
    /// URL for the source of the dictionary, displayed in the dictionary details.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) url: Option<String>,
    /// Description of the dictionary data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    /// Attribution information for the dictionary data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) attribution: Option<String>,
    /// Language of the terms in the dictionary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_language: Option<String>,
    /// Main language of the definitions in the dictionary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) frequency_mode: Option<super::FrequencyMode>,
    /// Tag information for terms and kanji. This object is obsolete and individual tag files should be used instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tag_meta: Option<HashMap<String, TagInfo>>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TagInfo {
    /// Category for the tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) category: Option<String>,
    /// Sorting order for the tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) order: Option<i32>,
    /// Notes for the tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) notes: Option<String>,
    /// Score used to determine popularity. Negative values are more rare and positive values are more frequent. This score is also used to sort search results.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) score: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct KanjiBank(pub(crate) Vec<KanjiCharacter>);

#[derive(Serialize, Deserialize, Debug, Clone)]
/// Kanji character.
/// String of space-separated onyomi readings for the kanji character. An empty string is treated as no readings.
/// String of space-separated kunyomi readings for the kanji character. An empty string is treated as no readings.
/// String of space-separated tags for the kanji character. An empty string is treated as no tags.
/// Array of meanings for the kanji character.
/// Various stats for the kanji character.
pub(crate) struct KanjiCharacter(
    pub(crate) String,
    pub(crate) String,
    pub(crate) String,
    pub(crate) String,
    pub(crate) Vec<String>,
    pub(crate) HashMap<String, String>,
);

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct KanjiMetaBank(pub(crate) Vec<KanjiMeta>);

#[derive(Serialize, Deserialize, Debug, Clone)]
/// Kanji character.
/// Type of data. "freq" corresponds to frequency information.
/// Data for the character.
pub(crate) struct KanjiMeta(
    pub(crate) String,
    pub(crate) String,
    pub(crate) FrequencyData,
);

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum FrequencyData {
    SingleValue(FrequencyValue),
    ComplexValue(FrequencyComplex),
}

impl FrequencyData {
    pub(crate) fn get_integer(&self) -> Option<u32> {
        match self {
            FrequencyData::SingleValue(FrequencyValue::Number(n)) => Some(*n),
            FrequencyData::SingleValue(FrequencyValue::String(s)) => s.parse().ok(),
            FrequencyData::ComplexValue(FrequencyComplex { value, .. }) => Some(*value),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum FrequencyValue {
    String(String),
    Number(u32),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct FrequencyComplex {
    /// The frequency value.
    pub(crate) value: u32,
    /// The display value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) display_value: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct TagBank(pub(crate) Vec<Tag>);

#[derive(Serialize, Deserialize, Debug, Clone)]
/// Tag name.
/// Category for the tag.
/// Sorting order for the tag.
/// Notes for the tag.
/// Score used to determine popularity. Negative values are more rare and positive values are more frequent. This score is also used to sort search results.
pub(crate) struct Tag(
    pub(crate) String,
    pub(crate) String,
    pub(crate) i32,
    pub(crate) String,
    pub(crate) i32,
);

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct TermBank(pub(crate) Vec<Term>);

#[derive(Serialize, Deserialize, Debug, Clone)]
/// The text for the term.
/// Reading of the term, or an empty string if the reading is the same as the term.
/// String of space-separated tags for the definition. An empty string is treated as no tags.
/// String of space-separated rule identifiers for the definition which is used to validate deinflection. An empty string should be used for words which aren't inflected.
/// Score used to determine popularity. Negative values are more rare and positive values are more frequent. This score is also used to sort search results.
/// Array of definitions for the term.
/// Sequence number for the term. Terms with the same sequence number can be shown together when the "resultOutputMode" option is set to "merge".
/// String of space-separated tags for the term. An empty string is treated as no tags.
pub(crate) struct Term(
    #[serde(serialize_with = "ser_replace_unicode_escapes")] pub(crate) String,
    #[serde(serialize_with = "ser_replace_unicode_escapes")] pub(crate) String,
    pub(crate) Option<String>,
    pub(crate) String,
    pub(crate) i32,
    pub(crate) Vec<YTTermDefinition>,
    pub(crate) i64,
    pub(crate) String,
);

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum YTTermDefinition {
    /// Single definition for the term.
    SingleDefinition(String),
    /// Single detailed definition for the term.
    DetailedDefinition(DetailedTermDefinition),
    /// Deinflection of the term to an uninflected term.
    Deinflection(TermDeinflection),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type")]
#[serde(rename_all = "camelCase")]
pub(crate) enum DetailedTermDefinition {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "structured-content")]
    StructuredContent { content: StructuredContent },
    #[serde(rename = "image")]
    Image {
        path: String,
        width: Option<f64>,
        height: Option<f64>,
        title: Option<String>,
        alt: Option<String>,
        description: Option<String>,
        #[serde(default)]
        pixelated: bool,
        #[serde(default = "serde_return_auto")]
        image_rendering: String,
        #[serde(default = "serde_return_auto")]
        appearance: String,
        #[serde(default = "serde_return_true")]
        background: bool,
        #[serde(default)]
        collapsed: bool,
        #[serde(default)]
        collapsible: bool,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum StructuredContent {
    TextNode(String),
    ChildContent(Vec<StructuredContent>),
    ContentNode(ContentNode),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "tag")]
pub(crate) enum ContentNode {
    #[serde(rename = "br")]
    EmptyTag {
        data: Option<HashMap<String, String>>,
    },
    #[serde(rename = "ruby")]
    RubyTag(Box<GenericContainer>),
    #[serde(rename = "rt")]
    RtTag(Box<GenericContainer>),
    #[serde(rename = "rp")]
    RpTag(Box<GenericContainer>),
    #[serde(rename = "table")]
    TableTag(Box<GenericContainer>),
    #[serde(rename = "thead")]
    TheadTag(Box<GenericContainer>),
    #[serde(rename = "tbody")]
    TbodyTag(Box<GenericContainer>),
    #[serde(rename = "tfoot")]
    TfootTag(Box<GenericContainer>),
    #[serde(rename = "tr")]
    TrTag(Box<GenericContainer>),
    #[serde(rename = "th")]
    ThTag(Box<TableTag>),
    #[serde(rename = "td")]
    TdTag(Box<TableTag>),
    #[serde(rename = "span")]
    SpanTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "div")]
    DivTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "ol")]
    OlTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "ul")]
    UlTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "li")]
    LiTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "details")]
    DetailsTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "summary")]
    SummaryTag(Box<ConfigurableStyleTag>),
    #[serde(rename = "a")]
    LinkTag(Box<LinkTag>),
    #[serde(rename = "img")]
    ImageTag(Box<ImageTag>),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct GenericContainer {
    pub(crate) content: Option<StructuredContent>,
    pub(crate) data: Option<HashMap<String, String>>,
    pub(crate) lang: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct ImageTag {
    pub(crate) data: Option<HashMap<String, String>>,
    pub(crate) path: String,
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) title: Option<String>,
    pub(crate) alt: Option<String>,
    pub(crate) description: Option<String>,
    #[serde(default)]
    pub(crate) pixelated: bool,
    #[serde(default = "serde_return_auto")]
    pub(crate) image_rendering: String,
    #[serde(default = "serde_return_auto")]
    pub(crate) appearance: String,
    #[serde(default = "serde_return_true")]
    pub(crate) background: bool,
    #[serde(default)]
    pub(crate) collapsed: bool,
    #[serde(default)]
    pub(crate) collapsible: bool,
    pub(crate) vertical_align: Option<String>,
    pub(crate) border: Option<String>,
    pub(crate) border_radius: Option<String>,
    pub(crate) size_units: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct LinkTag {
    pub(crate) content: Option<StructuredContent>,
    pub(crate) href: String,
    pub(crate) lang: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct ConfigurableStyleTag {
    pub(crate) content: Option<StructuredContent>,
    pub(crate) data: Option<HashMap<String, String>>,
    pub(crate) lang: Option<String>,
    pub(crate) style: Option<Style>,
    pub(crate) title: Option<String>,
    pub(crate) open: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TableTag {
    pub(crate) content: Option<StructuredContent>,
    pub(crate) data: Option<HashMap<String, String>>,
    pub(crate) lang: Option<String>,
    pub(crate) col_span: Option<u32>,
    pub(crate) row_span: Option<u32>,
    pub(crate) style: Option<Style>,
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash, Encode, Decode,
)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Style {
    #[serde(default = "serde_return_normal")]
    pub(crate) font_style: String,
    #[serde(default = "serde_return_normal")]
    pub(crate) font_weight: String,
    #[serde(default = "serde_return_medium")]
    pub(crate) font_size: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) color: Option<String>,
    /// This is marked as required in the schema but is not provided in the example
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) background_color: Option<String>,
    #[serde(default)]
    pub(crate) text_decoration_line: DecorationLine,
    #[serde(default = "serde_return_solid")]
    pub(crate) text_decoration_style: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) text_decoration_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) border_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) border_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) border_width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) border_radius: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) clip_path: Option<String>,
    #[serde(default = "serde_return_baseline")]
    pub(crate) vertical_align: String,
    #[serde(default = "serde_return_start")]
    pub(crate) text_align: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) text_emphasis: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) text_shadow: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub(crate) margin_top: Option<NumberOrString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub(crate) margin_right: Option<NumberOrString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub(crate) margin_bottom: Option<NumberOrString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub(crate) margin_left: Option<NumberOrString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) padding_top: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) padding_right: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) padding_bottom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) padding_left: Option<String>,
    #[serde(default = "serde_return_normal")]
    pub(crate) word_break: String,
    #[serde(default = "serde_return_normal")]
    pub(crate) white_space: String,
    #[serde(default = "serde_return_auto")]
    pub(crate) cursor: String,
    #[serde(default = "serde_return_disc")]
    pub(crate) list_style_type: String,
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash, Encode, Decode,
)]
#[serde(untagged)]
pub(crate) enum DecorationLine {
    Single(String),
    Multiple(Vec<String>),
}

impl Default for DecorationLine {
    fn default() -> Self {
        DecorationLine::Single("none".to_string())
    }
}

impl DecorationLine {
    pub fn get_space_separated(&self) -> String {
        match self {
            DecorationLine::Single(s) => s.clone(),
            DecorationLine::Multiple(v) => v.join(" "),
        }
    }
}

#[derive(Debug, Clone, PartialEq, PartialOrd, Serialize, Deserialize, Encode, Decode)]
#[serde(untagged)]
pub(crate) enum NumberOrString {
    Number(f64),
    String(String),
}

impl std::hash::Hash for NumberOrString {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            NumberOrString::Number(f) => f.to_bits().hash(state),
            NumberOrString::String(s) => s.hash(state),
        }
    }
}

impl Eq for NumberOrString {}

impl Ord for NumberOrString {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // This is a simplified comparison; you may need more complex logic
        // depending on how you use the ordering.
        self.partial_cmp(other).unwrap_or(std::cmp::Ordering::Equal)
    }
}

impl Default for NumberOrString {
    fn default() -> Self {
        NumberOrString::Number(0.0)
    }
}

impl NumberOrString {
    pub fn get_value(&self) -> String {
        match self {
            NumberOrString::Number(n) => n.to_string(),
            NumberOrString::String(s) => s.clone(),
        }
    }
}

#[inline(always)]
fn serde_return_auto() -> String {
    "auto".to_string()
}

#[inline(always)]
fn serde_return_disc() -> String {
    "disc".to_string()
}

#[inline(always)]
fn serde_return_start() -> String {
    "start".to_string()
}

#[inline(always)]
fn serde_return_baseline() -> String {
    "baseline".to_string()
}

#[inline(always)]
fn serde_return_solid() -> String {
    "solid".to_string()
}

#[inline(always)]
fn serde_return_normal() -> String {
    "normal".to_string()
}

#[inline(always)]
fn serde_return_medium() -> String {
    "medium".to_string()
}

#[inline(always)]
fn serde_return_true() -> bool {
    true
}

/// The uninflected term.
/// A chain of inflection rules that produced the inflected term
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct TermDeinflection(pub(crate) String, pub(crate) Vec<String>);

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct TermMetaBank(pub(crate) Vec<TermMeta>);

/// The text for the term.
/// Type of data. "freq" corresponds to frequency information; "pitch" corresponds to pitch information. "ipa" corresponds to IPA transcription.
/// Data
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct TermMeta(
    pub(crate) String,
    pub(crate) String,
    pub(crate) TermMetaObject,
);

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum TermMetaObject {
    Freq(TermFrequency),
    Pitch(PitchData),
    Ipa(IpaData),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum TermFrequency {
    OnlyFrequency(FrequencyComplex),
    ReadingAndFrequency {
        reading: String,
        frequency: FrequencyComplex,
    },
    ReadingFreqSimple {
        reading: String,
        frequency: u32,
    },
    Number(u32),
    /// Sometimes the frequency is provided as a string or is provided with the total terms in the
    /// dictionary
    Text(String),
}

impl TermFrequency {
    pub(crate) fn get_integer(&self) -> Option<u32> {
        match self {
            TermFrequency::OnlyFrequency(FrequencyComplex { value, .. }) => Some(*value),
            TermFrequency::ReadingAndFrequency { frequency, .. } => Some(frequency.value),
            TermFrequency::ReadingFreqSimple { frequency, .. } => Some(*frequency),
            TermFrequency::Number(n) => Some(*n),
            TermFrequency::Text(s) => s.parse().ok(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct PitchData {
    /// Reading for the term.
    pub(crate) reading: String,
    pub(crate) pitches: Vec<Pitch>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct Pitch {
    /// Mora position of the pitch accent downstep. A value of 0 indicates that the word does not have a downstep (heiban).
    pub(crate) position: u32,
    pub(crate) nasal: Option<OneOrVec<u32>>,
    pub(crate) devoice: Option<OneOrVec<u32>>,
    pub(crate) tags: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum OneOrVec<T> {
    One(T),
    Vec(Vec<T>),
}

impl<T> Default for OneOrVec<T> {
    fn default() -> Self {
        OneOrVec::Vec(Vec::new())
    }
}

impl<T> From<OneOrVec<T>> for Vec<T> {
    fn from(oov: OneOrVec<T>) -> Self {
        match oov {
            OneOrVec::One(t) => vec![t],
            OneOrVec::Vec(v) => v,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct IpaData {
    /// Reading for the term.
    pub(crate) reading: String,
    /// List of different IPA transcription information for the term and reading combination.
    pub(crate) transcriptions: Vec<IpaTranscription>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct IpaTranscription {
    /// IPA transcription for the term.
    pub(crate) ipa: String,
    /// List of tags for this IPA transcription.
    pub(crate) tags: Option<Vec<String>>,
}

fn ser_replace_unicode_escapes<S>(text: &str, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    // Replace unicode escapes with their actual characters
    let s = replace_unicode_escapes(text);
    serializer.serialize_str(&s)
}

/// Replace unicode escape sequences with their actual characters
fn replace_unicode_escapes(s: &str) -> String {
    // Match \uXXXX unicode escapes
    let re = regex::Regex::new(r"\\u([0-9a-fA-F]{4})").unwrap();
    let s = re.replace_all(s, |caps: &regex::Captures| {
        let hex_code = &caps[1];
        let code = u32::from_str_radix(hex_code, 16).unwrap();
        std::char::from_u32(code).unwrap().to_string()
    });
    s.to_string()
}

#[cfg(test)]
mod test {
    use super::replace_unicode_escapes;

    #[test]
    fn test_replace_unicode_escapes() {
        let text = r#"\u3042\u3044\u3046\u3048\u304a"#;
        let expected = r#"あいうえお"#;
        assert_eq!(replace_unicode_escapes(text), expected);
    }
}
