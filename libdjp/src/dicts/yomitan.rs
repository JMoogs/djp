use bincode::{Decode, Encode};
use rayon::prelude::*;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::Path;
use thiserror::Error;

/// How much JSON is read from the zip and parsed at a time, measured before parsing.
///
/// Parsed entries take several times the memory of their JSON, and up to three batches exist at
/// once during an import (one being parsed, one waiting, one being written). Files smaller than
/// this are grouped and parsed in parallel; a larger file is a batch of its own.
///
/// Writing to the database is what limits the speed of an import, not parsing, so the batch
/// size makes no measurable difference to the time and a small one costs nothing. Importing the
/// five benchmark dictionaries took 30 s (give or take a second) at every size tried, with a
/// peak memory of 0.4 GB at 1 MiB, 0.5 GB at 4 MiB, 0.8 GB at 8 MiB, 1.3 GB at 16 MiB and
/// 2.0 GB at 48 MiB.
const BATCH_BYTES: u64 = 4 * 1024 * 1024;

/// A Yomitan dictionary zip that has been opened but not yet read.
///
/// Opening reads only `index.json` and the list of files. The bank files, which hold the
/// entries, are read in batches while the dictionary is imported (see `read_batch`), so the
/// whole dictionary is never in memory at once.
#[derive(Debug)]
pub struct YomitanDict {
    pub(crate) index: DictionaryIndex,
    archive: zip::ZipArchive<std::fs::File>,
    /// The bank files in the order they are imported: by kind, then as listed in the zip
    banks: Vec<BankFile>,
    /// Positions in the zip of the files that are not JSON, such as images
    assets: Vec<usize>,
    /// How much JSON goes into one batch, `BATCH_BYTES` unless a test changes it
    pub(crate) batch_bytes: u64,
}

/// A bank file inside the zip
#[derive(Debug, Clone, Copy)]
pub(crate) struct BankFile {
    /// Position of the file in the zip
    position: usize,
    kind: BankKind,
    /// Size of the JSON once decompressed, as recorded in the zip's directory
    pub(crate) bytes: u64,
}

/// The kinds of bank file, in the order they are imported
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BankKind {
    Kanji,
    KanjiMeta,
    Tag,
    Term,
    TermMeta,
}

impl BankKind {
    fn of_file(name: &str) -> Option<Self> {
        if name.starts_with("kanji_bank") {
            Some(BankKind::Kanji)
        } else if name.starts_with("kanji_meta") {
            Some(BankKind::KanjiMeta)
        } else if name.starts_with("tag") {
            Some(BankKind::Tag)
        } else if name.starts_with("term_bank") {
            Some(BankKind::Term)
        } else if name.starts_with("term_meta") {
            Some(BankKind::TermMeta)
        } else {
            None
        }
    }
}

/// The parsed contents of one bank file
pub(crate) enum Bank {
    Kanji(Vec<KanjiCharacter>),
    KanjiMeta(Vec<KanjiMeta>),
    Tag(Vec<Tag>),
    Term(Vec<Term>),
    TermMeta(Vec<TermMeta>),
}

impl Bank {
    pub(crate) fn len(&self) -> usize {
        match self {
            Bank::Kanji(rows) => rows.len(),
            Bank::KanjiMeta(rows) => rows.len(),
            Bank::Tag(rows) => rows.len(),
            Bank::Term(rows) => rows.len(),
            Bank::TermMeta(rows) => rows.len(),
        }
    }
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
    /// Open a yomitan zip file and read its index.
    ///
    /// The entries are not read here. They are read, parsed and written a batch at a time when
    /// the dictionary is added with `Dictionary::add_yomitan`, which is also where a malformed
    /// bank file is reported.
    pub fn from_zip<P: AsRef<Path>>(file: P) -> Result<Self, DictError> {
        let file_path = file.as_ref();
        tracing::info!("Opening Yomitan dictionary zip file: {:?}", file_path);

        let file = std::fs::File::open(file_path)?;
        let mut archive = zip::ZipArchive::new(file)?;

        let mut index_position = None;
        let mut banks = Vec::new();
        let mut assets = Vec::new();
        for position in 0..archive.len() {
            // Reads the file's entry in the zip's directory, not its contents
            let file = archive.by_index_raw(position)?;
            if !file.is_file() {
                continue;
            }
            let name = file.name();
            if !name.ends_with(".json") {
                assets.push(position);
            } else if name == "index.json" {
                if index_position.is_some() {
                    return Err(DictError::MultipleIndexFiles);
                }
                index_position = Some(position);
            } else if let Some(kind) = BankKind::of_file(name) {
                banks.push(BankFile {
                    position,
                    kind,
                    bytes: file.size(),
                });
            } else {
                tracing::debug!("Skipping unrecognized file: {}", name);
            }
        }
        // A stable sort: files of one kind stay in the order the zip lists them
        banks.sort_by_key(|bank| bank.kind);

        let Some(index_position) = index_position else {
            return Err(DictError::NoIndexFile);
        };
        let mut contents = Vec::new();
        archive
            .by_index(index_position)?
            .read_to_end(&mut contents)?;
        let index: DictionaryIndex = serde_json::from_slice(&contents)?;

        tracing::info!("Opened Yomitan dictionary: {}", index.title);

        Ok(Self {
            index,
            archive,
            banks,
            assets,
            batch_bytes: BATCH_BYTES,
        })
    }

    /// The bank files, split into the batches they are read in. Each batch is as many
    /// consecutive files as fit in `batch_bytes`, and at least one.
    pub(crate) fn batches(&self) -> Vec<Vec<BankFile>> {
        let mut batches: Vec<Vec<BankFile>> = Vec::new();
        let mut batch_bytes = 0;
        for bank in &self.banks {
            match batches.last_mut() {
                Some(batch) if batch_bytes + bank.bytes <= self.batch_bytes => {
                    batch.push(*bank);
                    batch_bytes += bank.bytes;
                }
                _ => {
                    batches.push(vec![*bank]);
                    batch_bytes = bank.bytes;
                }
            }
        }
        batches
    }

    /// Read a batch of bank files from the zip and parse them.
    ///
    /// The zip is read by one thread, because a zip archive has a single read position. The
    /// files are then parsed in parallel, which is where the time goes. Each file's JSON is
    /// freed as soon as it has been parsed.
    pub(crate) fn read_batch(&mut self, files: &[BankFile]) -> Result<Vec<Bank>, DictError> {
        let mut raw: Vec<(BankKind, Vec<u8>)> = Vec::with_capacity(files.len());
        for bank in files {
            let mut contents = Vec::new();
            self.archive
                .by_index(bank.position)?
                .read_to_end(&mut contents)?;
            raw.push((bank.kind, contents));
        }

        raw.into_par_iter()
            .map(|(kind, contents)| {
                Ok(match kind {
                    BankKind::Kanji => Bank::Kanji(serde_json::from_slice(&contents)?),
                    BankKind::KanjiMeta => Bank::KanjiMeta(serde_json::from_slice(&contents)?),
                    BankKind::Tag => Bank::Tag(serde_json::from_slice(&contents)?),
                    BankKind::Term => Bank::Term(serde_json::from_slice(&contents)?),
                    BankKind::TermMeta => Bank::TermMeta(serde_json::from_slice(&contents)?),
                })
            })
            .collect()
    }

    /// Call `write` with the path and contents of each file in the zip that is not JSON
    /// (images and so on), one file at a time.
    pub(crate) fn for_each_asset<E: From<DictError>>(
        &mut self,
        mut write: impl FnMut(&str, &[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut contents = Vec::new();
        for &position in &self.assets {
            let mut file = self.archive.by_index(position).map_err(DictError::from)?;
            contents.clear();
            file.read_to_end(&mut contents).map_err(DictError::from)?;
            write(file.name(), &contents)?;
        }
        Ok(())
    }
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

// The variants are named after the HTML tags they stand for
#[allow(clippy::enum_variant_names)]
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "tag")]
pub(crate) enum ContentNode {
    #[serde(rename = "br")]
    EmptyTag {
        data: Option<BTreeMap<String, String>>,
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
    pub(crate) data: Option<BTreeMap<String, String>>,
    pub(crate) lang: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct ImageTag {
    pub(crate) data: Option<BTreeMap<String, String>>,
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
    pub(crate) data: Option<BTreeMap<String, String>>,
    pub(crate) lang: Option<String>,
    // Boxed: a `Style` is around 800 bytes and most nodes have none
    pub(crate) style: Option<Box<Style>>,
    pub(crate) title: Option<String>,
    pub(crate) open: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TableTag {
    pub(crate) content: Option<StructuredContent>,
    pub(crate) data: Option<BTreeMap<String, String>>,
    pub(crate) lang: Option<String>,
    pub(crate) col_span: Option<u32>,
    pub(crate) row_span: Option<u32>,
    // Boxed: a `Style` is around 800 bytes and most nodes have none
    pub(crate) style: Option<Box<Style>>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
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
    /// Numbers sort before strings, and numbers by `f64::total_cmp` so that the order is total
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (NumberOrString::Number(a), NumberOrString::Number(b)) => a.total_cmp(b),
            (NumberOrString::String(a), NumberOrString::String(b)) => a.cmp(b),
            (NumberOrString::Number(_), NumberOrString::String(_)) => std::cmp::Ordering::Less,
            (NumberOrString::String(_), NumberOrString::Number(_)) => std::cmp::Ordering::Greater,
        }
    }
}

impl PartialOrd for NumberOrString {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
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

    /// The reading the frequency was given with, if it was given with one
    pub(crate) fn get_reading(&self) -> Option<&str> {
        match self {
            TermFrequency::ReadingAndFrequency { reading, .. }
            | TermFrequency::ReadingFreqSimple { reading, .. } => Some(reading),
            _ => None,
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
