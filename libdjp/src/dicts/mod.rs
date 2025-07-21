//! This module provides dictionary functionality, including
//! loading dictionaries, looking up terms and kanji,
//! and managing dictionary data.
//!
//! The `Dictionary` struct serves as the main interface
//! for interacting with the dictionary.

/// Module for formatting dictionary entries
mod formatting;
mod source;
/// Module for handling dictionaries based on the Yomitan format
mod yomitan;

use serde::{Deserialize, Serialize};
use sled::Tree;
use std::{
    collections::HashMap,
    fmt::Debug,
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::{LazyLock, atomic::AtomicU64},
};
use yomitan::{
    ContentNode, DetailedTermDefinition, KanjiCharacter, StructuredContent, YTTermDefinition,
};

pub use formatting::ToHtml;
pub use source::SourceInfo;
pub use source::Sourced;
pub use yomitan::YomitanDict;

/// Dictionary error type
#[derive(Debug, thiserror::Error)]
pub enum DictionaryError {
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Sled error: {0}")]
    SledError(#[from] sled::Error),

    #[error("The path is invalid or does not exist")]
    InvalidPath,

    #[error("Yomitan dictionary error: {0}")]
    YomitanError(#[from] yomitan::DictError),
}

/// The type of frequency mode used in the dictionary
#[derive(Serialize, Deserialize, Copy, Clone, Debug)]
pub enum FrequencyMode {
    /// Frequency is based on the number of occurrences of the term in the source, i.e. a higher
    /// value means the term is more common
    #[serde(rename = "occurrence-based")]
    OccurrenceBased,
    /// Frequencies are ranked i.e. a frequency of 1 means the term is the most common,
    #[serde(rename = "rank-based")]
    RankBased,
}

/// A trait for types that can be converted to and from sled's byte representation before being
/// stored and retrieved from the database.
trait SledType {
    fn from_sled(value: &[u8]) -> Self;
    fn to_sled(&self) -> Vec<u8>;
}

/// An ID that is unique to a term or kanji, used to differentiate between different entries in the
/// same source for the same term or kanji
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ID(u64);
/// A counter used to create unique IDs
/// Start at the current UNIX timestamp shifted left by 32 bits to ensure uniqueness
static ID_COUNTER: LazyLock<AtomicU64> = LazyLock::new(|| {
    AtomicU64::new(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            << 32,
    )
});

impl ID {
    /// Create a new unique ID
    fn new() -> Self {
        ID(ID_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl From<u64> for ID {
    fn from(id: u64) -> Self {
        ID(id)
    }
}

/// An ID that is unique to a source, used to identify the source of a piece of information
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub struct SourceID(u16);

impl SourceID {
    fn new(dict: &mut Dictionary) -> Self {
        // Get the last source ID from the dictionary metadata and increment it
        let id = dict.metadata.last_source_id + 1;
        dict.metadata.last_source_id = id;
        // Save the metadata to persist the change
        dict.metadata.save().unwrap();

        SourceID(id)
    }
}

impl SledType for SourceID {
    fn from_sled(value: &[u8]) -> Self {
        SourceID(u16::from_be_bytes(value.try_into().unwrap()))
    }

    fn to_sled(&self) -> Vec<u8> {
        self.0.to_be_bytes().to_vec()
    }
}

impl From<u16> for SourceID {
    fn from(id: u16) -> Self {
        SourceID(id)
    }
}

/// Metadata for a dictionary, including creation time
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictionaryMetadata {
    /// The creation time of the dictionary as a UNIX timestamp
    pub created: String,
    /// The path to the dictionary directory
    pub path: PathBuf,
    /// The dictionaries that make up this dictionary
    pub dictionaries: Vec<DictionarySourceInfo>,
    last_source_id: u16,
}

impl DictionaryMetadata {
    pub fn new<P: AsRef<std::path::Path>>(path: P) -> Self {
        DictionaryMetadata {
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
                .to_string(),
            path: path.as_ref().to_path_buf(),
            dictionaries: Vec::new(),
            last_source_id: 0,
        }
    }

    pub fn save(&self) -> Result<(), DictionaryError> {
        let metadata_path = self.path.join("metadata.json");
        std::fs::write(metadata_path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// A set of dictionaries that can be used to look up kanji and terms
#[derive(Debug)]
pub struct Dictionary {
    metadata: DictionaryMetadata,
    /// The metadata of each source dictionary stored behind the ID of the source dictionary
    // kanji: HashMap<String, KanjiInfoInner>,
    kanji: Tree,
    // terms: HashMap<String, TermInfoInner>,
    terms: Tree,
    /// Indexed by tag name and source ID
    // tag_info: HashMap<(String, SourceID), TagInfoInner>,
    tag_info: Tree,
    /// The backing database
    backing_db: sled::Db,
    index: Index,
}

/// Key: reading/meaning, Value: Vec<kanji/term>
#[derive(Debug)]
struct Index {
    kanji_by_reading: Tree,
    kanji_by_meaning: Tree,
    terms_by_reading: Tree,
    terms_by_meaning: Tree,
}

impl Dictionary {
    /// Get the metadata of the dictionary
    pub fn get_metadata(&self) -> &DictionaryMetadata {
        &self.metadata
    }

    /// Get the names of the dictionaries in the collection
    pub fn get_dictionary_names(&self) -> Vec<&str> {
        self.metadata
            .dictionaries
            .iter()
            .map(|x| x.title.as_ref())
            .collect()
    }

    /// Load a dictionary from the given path, or create a new one if it does not exist
    ///
    /// Errors if something exists at the path that is not a dictionary
    pub fn load_or_create<P: AsRef<std::path::Path>>(path: P) -> Result<Self, DictionaryError> {
        if Self::exists(&path) {
            Self::load(path)
        } else {
            Self::new(path)
        }
    }

    /// Check if a dictionary exists at the given path
    pub fn exists<P: AsRef<std::path::Path>>(path: P) -> bool {
        // Ensure the path exists
        if !path.as_ref().exists() {
            return false;
        };

        // Ensure the path is a directory
        if !path.as_ref().is_dir() {
            return false;
        };

        // Check that we have a metadata file
        let metadata_path = path.as_ref().join("metadata.json");
        if !metadata_path.exists() {
            return false;
        };

        // Check we have a sled database file
        let sled_path = path.as_ref().join("dictionary.sled");
        if !sled_path.exists() {
            return false;
        };

        true
    }

    /// Load a dictionary from the given path
    pub fn load<P: AsRef<std::path::Path>>(path: P) -> Result<Self, DictionaryError> {
        // Ensure the dictionary exists and is a valid directory
        if !Self::exists(&path) {
            return Err(DictionaryError::InvalidPath);
        }

        let metadata_path = path.as_ref().join("metadata.json");
        let sled_path = path.as_ref().join("dictionary.sled");

        let metadata = std::fs::read_to_string(&metadata_path)?;
        let metadata: DictionaryMetadata = serde_json::from_str(&metadata)?;

        let backing_db = sled::open(sled_path)?;

        tracing::info!("Loaded dictionary from {}", path.as_ref().display());

        Ok(Dictionary {
            metadata,
            kanji: backing_db.open_tree("kanji")?,
            terms: backing_db.open_tree("terms")?,
            tag_info: backing_db.open_tree("tag_info")?,
            index: Index {
                kanji_by_reading: backing_db.open_tree("kanji_by_reading")?,
                kanji_by_meaning: backing_db.open_tree("kanji_by_meaning")?,
                terms_by_reading: backing_db.open_tree("terms_by_reading")?,
                terms_by_meaning: backing_db.open_tree("terms_by_meaning")?,
            },
            backing_db,
        })
    }

    /// Create a new dictionary at the given path
    ///
    /// Fails if the path already exists
    pub fn new<P: AsRef<std::path::Path>>(path: P) -> Result<Self, DictionaryError> {
        // Error if the path already exists
        if path.as_ref().exists() {
            return Err(DictionaryError::InvalidPath);
        }

        std::fs::create_dir_all(path.as_ref())?;

        // Write metadata
        let metadata = DictionaryMetadata::new(&path);
        std::fs::write(
            path.as_ref().join("metadata.json"),
            serde_json::to_string_pretty(&metadata).unwrap(),
        )?;

        // Create the sled database
        let sled_path = path.as_ref().join("dictionary.sled");
        let backing_db = sled::open(sled_path)?;

        tracing::info!("Created new dictionary at {}", path.as_ref().display());

        Ok(Dictionary {
            metadata,
            kanji: backing_db.open_tree("kanji")?,
            terms: backing_db.open_tree("terms")?,
            tag_info: backing_db.open_tree("tag_info")?,
            index: Index {
                kanji_by_reading: backing_db.open_tree("kanji_by_reading")?,
                kanji_by_meaning: backing_db.open_tree("kanji_by_meaning")?,
                terms_by_reading: backing_db.open_tree("terms_by_reading")?,
                terms_by_meaning: backing_db.open_tree("terms_by_meaning")?,
            },
            backing_db,
        })
    }

    /// Lookup a kanji character in the dictionary
    ///
    /// This function will only return exact matches for the character, and not any readings
    pub fn lookup_kanji(&self, character: char) -> Option<KanjiInfo> {
        KanjiInfo::from_dict(self, character)
    }

    /// Lookup a kanji character by its reading
    ///
    /// The reading may be in either kana or romaji. A mix of both is not supported, though a mix
    /// of hiragana and katakana is allowed
    pub fn lookup_kanji_by_reading(&self, reading: &str) -> Vec<KanjiInfo> {
        let Some(reading) = crate::utils::all_to_hiragana(reading) else {
            return Vec::new();
        };
        let Some(v) = self
            .index
            .kanji_by_reading
            .get(reading)
            .unwrap()
            .map(|x| VocabStore::from_sled(&x))
        else {
            return Vec::new();
        };

        // We know that we only have kanji characters in this vector so we can safely convert to
        // char

        v.iter()
            .map(|x| {
                x.chars()
                    .next()
                    .expect("We should have a single character vector at this point")
            })
            .map(|x| self.lookup_kanji(x))
            .filter(Option::is_some)
            .map(Option::unwrap)
            .collect()
    }

    /// Lookup a kanji character by its meaning in English
    pub fn lookup_kanji_by_meaning(&self, meaning: &str) -> Vec<KanjiInfo> {
        let meaning = prepare_for_indexing(meaning);
        let Some(v) = self
            .index
            .kanji_by_meaning
            .get(meaning)
            .unwrap()
            .map(|x| VocabStore::from_sled(&x))
        else {
            return Vec::new();
        };

        // We know that we only have kanji characters in this vector so we can safely convert to
        // char

        let results: Vec<KanjiInfo> = v
            .iter()
            .map(|x| {
                x.chars()
                    .next()
                    .expect("We should have a single character vector at this point")
            })
            .map(|x| self.lookup_kanji(x))
            .filter(Option::is_some)
            .map(Option::unwrap)
            .collect();

        // For some reason this function can return multiple of the same entry so we need to
        // deduplicate
        let mut seen = std::collections::HashSet::new();
        results
            .into_iter()
            .filter(|x| seen.insert(x.clone()))
            .collect()
    }

    /// Lookup a term in the dictionary
    pub fn lookup_term(&self, term: &str) -> Option<TermInfo> {
        TermInfo::from_dict(self, term)
    }

    pub fn lookup_term_by_reading(&self, term: &str) -> Vec<TermInfo> {
        let Some(term) = crate::utils::all_to_hiragana(term) else {
            return Vec::new();
        };
        let Some(v) = self
            .index
            .terms_by_reading
            .get(term)
            .unwrap()
            .map(|x| VocabStore::from_sled(&x))
        else {
            return Vec::new();
        };

        let results: Vec<TermInfo> = v
            .iter()
            .map(|x| self.lookup_term(&x))
            .filter(Option::is_some)
            .map(Option::unwrap)
            .collect();

        let mut seen = std::collections::HashSet::new();
        results
            .into_iter()
            .filter(|x| seen.insert(x.clone()))
            .collect()
    }

    pub fn lookup_term_by_meaning(&self, term: &str) -> Vec<TermInfo> {
        let term = prepare_for_indexing(term);
        let Some(v) = self
            .index
            .terms_by_meaning
            .get(term)
            .unwrap()
            .map(|x| VocabStore::from_sled(&x))
        else {
            return Vec::new();
        };

        let results: Vec<TermInfo> = v
            .iter()
            .map(|x| self.lookup_term(&x))
            .filter(Option::is_some)
            .map(Option::unwrap)
            .collect();

        let mut seen = std::collections::HashSet::new();
        results
            .into_iter()
            .filter(|x| seen.insert(x.clone()))
            .collect()
    }

    /// Lookup source info in the dictionary
    pub fn lookup_source_info(&self, id: SourceID) -> Option<SourceInfo> {
        let inf = self.lookup_source_info_inner(id)?;
        Some(SourceInfo {
            title: inf.title.clone(),
            description: inf.description.clone(),
            source_id: id,
        })
    }

    /// Lookup as a kanji or term and return any matches
    ///
    /// This function will only try finding matches by reading or meaning if an exact match isn't
    /// found for the search. An exception is made for term searches where the search was kana only
    pub fn lookup_all(&self, term: &str) -> Vec<Info> {
        let mut res = Vec::new();

        // First do kanji lookups

        // If we have a single character, and it's not a kana character, we only need to check by
        // kanji
        // NOTE: Use chars().count() since we're dealing with CJK characters
        if term.chars().count() == 1 && crate::utils::is_cjk_ideograph(term.chars().next().unwrap())
        {
            if let Some(c) = self
                .lookup_kanji(term.chars().next().unwrap())
                .map(Info::Kanji)
            {
                res.push(c);
            }
        } else {
            let reading = self.lookup_kanji_by_reading(term);
            if !reading.is_empty() {
                res.extend(reading.into_iter().map(Info::Kanji));
            }
            // If we had kana then don't bother trying meaning
            if !crate::utils::is_kana_str(term) {
                let meaning = self.lookup_kanji_by_meaning(term);
                if !meaning.is_empty() {
                    res.extend(meaning.into_iter().map(Info::Kanji));
                }
            }
        }

        // If we find an exact match for the search and we didn't just search kana then stop there
        if self.lookup_term(term).is_some() && !crate::utils::is_kana_str(term) {
            res.push(Info::Term(self.lookup_term(term).unwrap()));
        } else {
            if let Some(c) = self.lookup_term(term) {
                res.push(Info::Term(c));
            }

            let reading = self.lookup_term_by_reading(term);
            if !reading.is_empty() {
                res.extend(reading.into_iter().map(Info::Term));
            }
            // If we had kana then don't bother trying meaning again
            if !crate::utils::is_kana_str(term) {
                let meaning = self.lookup_term_by_meaning(term);
                if !meaning.is_empty() {
                    res.extend(meaning.into_iter().map(Info::Term));
                }
            }
        }

        // Remove duplicates in place
        let mut seen = std::collections::HashSet::new();
        res.retain(|x| seen.insert(x.clone()));
        res
    }

    fn lookup_kanji_inner(&self, character: char) -> Option<KanjiInfoInner> {
        // Needs to impl AsRef<[u8]> to be used with sled
        self.kanji
            .get(character.to_string())
            .ok()?
            .map(|x| KanjiInfoInner::from_sled(&x))
    }

    fn lookup_term_inner(&self, term: &str) -> Option<TermInfoInner> {
        self.terms
            .get(term)
            .ok()?
            .map(|x| TermInfoInner::from_sled(&x))
    }

    fn lookup_tag_inner(&self, tag_index: TagInfoIndex) -> Option<TagInfoInner> {
        self.tag_info
            .get(&tag_index.to_sled())
            .ok()?
            .map(|x| TagInfoInner::from_sled(&x))
    }

    /// Add a Yomitan dictionary to the collection
    pub fn with_yomitan(mut self, dict: YomitanDict) -> Result<Self, DictionaryError> {
        self.add_yomitan(dict)?;
        Ok(self)
    }

    /// Add a Yomitan dictionary to the collection
    pub fn add_yomitan(&mut self, dict: YomitanDict) -> Result<(), DictionaryError> {
        // Add the source info
        let source_info = dict.index.to_source_info(self);

        tracing::info!("Adding Yomitan dictionary '{}'...", source_info.title);

        // Check if we already have the dictionary, and if so, skip adding it
        for dict in self.metadata.dictionaries.iter() {
            // TODO: Check versions and replace older versions with newer ones
            if dict.title == source_info.title {
                tracing::info!(
                    "Dictionary '{}' already exists in the database, skipping...",
                    source_info.title
                );
                return Ok(());
            }
        }

        let source_id = source_info.id;
        self.metadata.dictionaries.push(source_info.clone());
        self.metadata.save()?;

        // Add kanji data
        for kanji in dict.kanji_bank.0 {
            let character = kanji.0.clone();
            let info = self
                .kanji
                .get(&character)?
                .map(|x| KanjiInfoInner::from_sled(&x));
            let mut info = info.unwrap_or(KanjiInfoInner::new(character.clone()));
            info.add_yomitan_kanji(source_id, kanji);
            self.kanji
                .insert(character.clone(), info.to_sled())
                .unwrap();
        }

        // Add kanji meta data
        for kanji in dict.kanji_meta_bank.0 {
            let character = kanji.0.clone();
            let info = self
                .kanji
                .get(&character)
                .unwrap()
                .map(|x| KanjiInfoInner::from_sled(&x));
            let mut info = info.unwrap_or(KanjiInfoInner::new(character.clone()));
            info.add_yomitan_kanji_meta(source_id, kanji);
            self.kanji
                .insert(character.clone(), info.to_sled())
                .unwrap();
        }

        // Add tag data
        for tag in dict.tag_bank.0 {
            let yomitan::Tag(name, category, relevance, description, _) = tag;
            // The ID of the tag is not important, so we just use a new ID
            let category = if category == "" { None } else { Some(category) };
            let description = if description == "" {
                None
            } else {
                Some(description)
            };
            self.tag_info
                .insert(
                    TagInfoIndex {
                        tag_name: name.clone(),
                        source_id,
                    }
                    .to_sled(),
                    TagInfoInner {
                        name,
                        category,
                        relevance,
                        description,
                    }
                    .to_sled(),
                )
                .unwrap();
        }

        // Add term data
        for term in dict.term_bank.0 {
            let t = term.0.clone();
            let info = self
                .terms
                .get(&t)
                .unwrap()
                .map(|x| TermInfoInner::from_sled(&x));
            let mut info = info.unwrap_or(TermInfoInner::new(t.clone()));
            info.add_yomitan_term(source_id, term);
            self.terms.insert(t.clone(), info.to_sled()).unwrap();
        }

        // Add term meta data
        for term in dict.term_meta_bank.0 {
            let t = term.0.clone();
            let info = self
                .terms
                .get(&t)
                .unwrap()
                .map(|x| TermInfoInner::from_sled(&x));
            let mut info = info.unwrap_or(TermInfoInner::new(t.clone()));
            info.add_yomitan_term_meta(source_id, term);
            self.terms.insert(t.clone(), info.to_sled()).unwrap();
        }

        tracing::info!("Added Yomitan dictionary '{}'", source_info.title,);

        self.update_index();

        Ok(())
    }

    pub fn remove_dict(&mut self, source_id: SourceID) -> Result<(), DictionaryError> {
        tracing::info!("Removing dictionary with ID {}", source_id.0);

        // Remove the source info
        self.metadata.dictionaries.retain(|x| x.id != source_id);
        self.metadata.save()?;

        // Remove kanji data + kanji meta data

        self.kanji.iter().for_each(|x| {
            if let Ok((character, details)) = x {
                let character = String::from_utf8(character.to_vec()).unwrap();
                let mut details = KanjiInfoInner::from_sled(&details);
                details.onyomi.retain(|x| x.get_source_id() != source_id);
                details.kunyomi.retain(|x| x.get_source_id() != source_id);
                details.tags.retain(|x| x.get_source_id() != source_id);
                details.meanings.retain(|x| x.get_source_id() != source_id);
                details
                    .frequencies
                    .retain(|x| x.get_source_id() != source_id);

                if details.onyomi.is_empty()
                    && details.kunyomi.is_empty()
                    && details.tags.is_empty()
                    && details.meanings.is_empty()
                    && details.frequencies.is_empty()
                {
                    self.kanji.remove(&character).unwrap();
                } else {
                    self.kanji.insert(character, details.to_sled()).unwrap();
                }
            }
        });

        // Remove tag data

        self.tag_info.iter().for_each(|x| {
            if let Ok((key, _)) = x {
                let tag_index = TagInfoIndex::from_sled(&key);
                if tag_index.source_id == source_id {
                    self.tag_info.remove(key).unwrap();
                }
            }
        });

        // Remove term data + term meta data

        self.terms.iter().for_each(|x| {
            if let Ok((term, details)) = x {
                let term = String::from_utf8(term.to_vec()).unwrap();
                let mut details = TermInfoInner::from_sled(&details);
                details.readings.retain(|x| x.get_source_id() != source_id);
                details
                    .definition_tags
                    .retain(|x| x.get_source_id() != source_id);
                details.term_tags.retain(|x| x.get_source_id() != source_id);
                details
                    .deinflection_rules
                    .retain(|x| x.get_source_id() != source_id);
                details
                    .definitions
                    .retain(|x| x.get_source_id() != source_id);
                details
                    .frequencies
                    .retain(|x| x.get_source_id() != source_id);
                details.pitch.retain(|x| x.get_source_id() != source_id);
                details.ipa.retain(|x| x.get_source_id() != source_id);
                details.sort_info.retain(|x| x.get_source_id() != source_id);

                if details.readings.is_empty()
                    && details.definition_tags.is_empty()
                    && details.term_tags.is_empty()
                    && details.deinflection_rules.is_empty()
                    && details.definitions.is_empty()
                    && details.frequencies.is_empty()
                    && details.pitch.is_empty()
                    && details.ipa.is_empty()
                    && details.sort_info.is_empty()
                {
                    self.terms.remove(&term).unwrap();
                } else {
                    self.terms.insert(term, details.to_sled()).unwrap();
                }
            }
        });

        tracing::info!("Removed dictionary with ID {}", source_id.0);

        self.rebuild_index();

        Ok(())
    }

    fn lookup_source_info_inner(&self, id: SourceID) -> Option<DictionarySourceInfo> {
        self.metadata
            .dictionaries
            .iter()
            .find(|x| x.id == id)
            .cloned()
    }

    /// Update the indexes for the dictionary
    fn update_index(&mut self) {
        self.kanji.iter().for_each(|x| {
            if let Ok((character, details)) = x {
                let character = String::from_utf8(character.to_vec()).unwrap();
                let details = KanjiInfoInner::from_sled(&details);
                details
                    .get_readings()
                    .iter()
                    .map(|s| crate::utils::all_to_hiragana(s))
                    .for_each(|r| {
                        if let Some(reading) = r {
                            let r = self.index.kanji_by_reading.get(&reading).unwrap();
                            match r {
                                None => {
                                    self.index
                                        .kanji_by_reading
                                        .insert(
                                            reading,
                                            VocabStore::from(vec![character.clone()]).to_sled(),
                                        )
                                        .unwrap();
                                }
                                Some(v) => {
                                    let mut v = VocabStore::from_sled(&v);
                                    v.push(character.clone());
                                    self.index
                                        .kanji_by_reading
                                        .insert(reading, v.to_sled())
                                        .unwrap();
                                }
                            }
                        }
                    });

                details.meanings.iter().for_each(|meaning| {
                    let prepared_meaning = prepare_for_indexing(&meaning.info);
                    let r = self.index.kanji_by_meaning.get(&prepared_meaning).unwrap();
                    match r {
                        None => {
                            self.index
                                .kanji_by_meaning
                                .insert(
                                    prepared_meaning.clone(),
                                    VocabStore::from(vec![character.clone()]).to_sled(),
                                )
                                .unwrap();
                        }
                        Some(v) => {
                            let mut v = VocabStore::from_sled(&v);
                            v.push(character.clone());
                            self.index
                                .kanji_by_meaning
                                .insert(prepared_meaning.clone(), v.to_sled())
                                .unwrap();
                        }
                    }
                })
            }
        });

        self.terms.iter().for_each(|x| {
            if let Ok((term, details)) = x {
                let term = String::from_utf8(term.to_vec()).unwrap();
                let details = TermInfoInner::from_sled(&details);
                details
                    .readings
                    .iter()
                    .map(|s| crate::utils::all_to_hiragana(s))
                    .for_each(|r| {
                        if let Some(reading) = r {
                            let r = self.index.terms_by_reading.get(&reading).unwrap();
                            match r {
                                None => {
                                    self.index
                                        .terms_by_reading
                                        .insert(
                                            reading,
                                            VocabStore::from(vec![term.clone()]).to_sled(),
                                        )
                                        .unwrap();
                                }
                                Some(v) => {
                                    let mut v = VocabStore::from_sled(&v);
                                    v.push(term.clone());
                                    self.index
                                        .terms_by_reading
                                        .insert(reading, v.to_sled())
                                        .unwrap();
                                }
                            }
                        }
                    });

                details.definitions.iter().for_each(|definition| {
                    if let TermDefinition::Simple(s) = &definition.info {
                        let prepared_meaning = prepare_for_indexing(s);
                        let r = self.index.terms_by_meaning.get(&prepared_meaning).unwrap();
                        match r {
                            None => {
                                self.index
                                    .terms_by_meaning
                                    .insert(
                                        prepared_meaning,
                                        VocabStore::from(vec![term.clone()]).to_sled(),
                                    )
                                    .unwrap();
                            }
                            Some(v) => {
                                let mut v = VocabStore::from_sled(&v);
                                v.push(term.clone());
                                self.index
                                    .terms_by_meaning
                                    .insert(prepared_meaning, v.to_sled())
                                    .unwrap();
                            }
                        }
                    }
                })
            }
        })
    }

    /// Rebuild the indexes for the dictionary
    ///
    /// This function normally should not be needed, as the indexes are updated whenever a new
    /// dictionary is added or removed.
    pub fn rebuild_index(&mut self) {
        self.index.kanji_by_reading.clear().unwrap();
        self.index.kanji_by_meaning.clear().unwrap();
        self.index.terms_by_reading.clear().unwrap();
        self.index.terms_by_meaning.clear().unwrap();

        self.update_index();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TagInfoInner {
    /// The name of the tag
    name: String,
    /// The category of the tag, e.g. "Frequency", "Heisig"
    category: Option<String>,
    /// The relevance of the tag, lower values are more relevant - can be negative
    relevance: i32,
    /// The description of the tag
    description: Option<String>,
}

impl SledType for TagInfoInner {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

/// Information about a dictionary source
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictionarySourceInfo {
    /// The ID of the source dictionary
    pub id: SourceID,
    /// The title of the source dictionary
    pub title: String,
    // The revision of the source dictionary
    pub revision: String,
    /// The author of the source dictionary
    pub author: Option<String>,
    /// The description of the source dictionary
    pub description: Option<String>,
    /// The frequency mode of the source dictionary
    pub frequency_mode: Option<FrequencyMode>,
}

impl yomitan::DictionaryIndex {
    /// Convert a Yomitan dictionary index to a DictionarySourceInfo
    pub fn to_source_info(self, dict: &mut Dictionary) -> DictionarySourceInfo {
        DictionarySourceInfo {
            id: SourceID::new(dict),
            title: self.title,
            revision: self.revision,
            author: self.author,
            description: self.description,
            frequency_mode: self.frequency_mode,
        }
    }
}

/// A wrapper around a piece of information that includes the source
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct SourcedInfo<T> {
    info: T,
    source_id: SourceID,
    unique_id: ID,
}

impl<T> SourcedInfo<T> {
    fn get_source_id(&self) -> SourceID {
        self.source_id
    }

    fn get_unique_id(&self) -> ID {
        self.unique_id
    }

    fn get_source_info<'a>(&self, dict: &Dictionary) -> Option<DictionarySourceInfo> {
        dict.lookup_source_info_inner(self.source_id)
    }
}

/// Implement Debug for SourcedInfo that only prints the info
impl<T: Debug> Debug for SourcedInfo<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(&self.info, f)
    }
}

impl<T> Deref for SourcedInfo<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.info
    }
}

impl<T> DerefMut for SourcedInfo<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.info
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KanjiInfoInner {
    /// The kanji character
    kanji: String,
    /// The onyomi readings of the kanji
    onyomi: Vec<SourcedInfo<String>>,
    /// The kunyomi readings of the kanji
    kunyomi: Vec<SourcedInfo<String>>,
    /// Tags associated with the kanji
    tags: Vec<SourcedInfo<String>>,
    /// The meanings of the kanji
    meanings: Vec<SourcedInfo<String>>,
    /// The frequency of the kanji
    frequencies: Vec<SourcedInfo<u32>>,
}

impl KanjiInfoInner {
    fn new(character: String) -> Self {
        KanjiInfoInner {
            kanji: character,
            onyomi: Vec::new(),
            kunyomi: Vec::new(),
            tags: Vec::new(),
            meanings: Vec::new(),
            frequencies: Vec::new(),
        }
    }

    fn get_readings(&self) -> Vec<&str> {
        self.onyomi
            .iter()
            .chain(self.kunyomi.iter())
            .map(|x| x.as_str())
            .collect()
    }

    fn add_yomitan_kanji(&mut self, source_id: SourceID, kanji: KanjiCharacter) {
        let KanjiCharacter(character, onyomi, kunyomi, tags, meanings, _) = kanji;
        let unique_id = ID::new();

        // Ensure data is being added to the correct kanji
        debug_assert_eq!(character, self.kanji);

        onyomi.split_whitespace().for_each(|onyomi| {
            self.onyomi.push(SourcedInfo {
                info: onyomi.to_string(),
                source_id,
                unique_id,
            });
        });

        kunyomi.split_whitespace().for_each(|kunyomi| {
            self.kunyomi.push(SourcedInfo {
                info: kunyomi.to_string(),
                source_id,
                unique_id,
            });
        });

        tags.split_whitespace().for_each(|tag| {
            self.tags.push(SourcedInfo {
                info: tag.to_string(),
                source_id,
                unique_id,
            });
        });

        meanings.into_iter().for_each(|meaning| {
            self.meanings.push(SourcedInfo {
                info: meaning.to_string(),
                source_id,
                unique_id,
            });
        });
    }

    fn add_yomitan_kanji_meta(&mut self, source_id: SourceID, kanji: yomitan::KanjiMeta) {
        let yomitan::KanjiMeta(character, _, frequency) = kanji;
        let unique_id = ID::new();

        // Ensure data is being added to the correct kanji
        debug_assert_eq!(character, self.kanji);

        if frequency.get_integer().is_some() {
            self.frequencies.push(SourcedInfo {
                info: frequency.get_integer().unwrap(),
                source_id,
                unique_id,
            });
        }
    }
}

impl SledType for KanjiInfoInner {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

/// An index of tag information
#[derive(Debug, Clone, Serialize, Deserialize)]
struct TagInfoIndex {
    tag_name: String,
    source_id: SourceID,
}

impl SledType for TagInfoIndex {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TermInfoInner {
    term: String,
    definitions: Vec<SourcedInfo<TermDefinition>>,
    frequencies: Vec<SourcedInfo<u32>>,
    readings: Vec<SourcedInfo<String>>,
    definition_tags: Vec<SourcedInfo<String>>,
    term_tags: Vec<SourcedInfo<String>>,
    deinflection_rules: Vec<SourcedInfo<String>>,
    // Reading paired with pitch
    pitch: Vec<SourcedInfo<(String, PitchInfo)>>,
    // Reading paired with ipa
    ipa: Vec<SourcedInfo<(String, String)>>,
    // How terms should be sorted
    sort_info: Vec<SourcedInfo<i32>>,
}

impl TermInfoInner {
    fn new(term: String) -> Self {
        TermInfoInner {
            term,
            frequencies: Vec::new(),
            definitions: Vec::new(),
            readings: Vec::new(),
            definition_tags: Vec::new(),
            term_tags: Vec::new(),
            deinflection_rules: Vec::new(),
            pitch: Vec::new(),
            ipa: Vec::new(),
            sort_info: Vec::new(),
        }
    }

    fn add_yomitan_term(&mut self, source_id: SourceID, term: yomitan::Term) {
        let yomitan::Term(
            term_name,
            maybe_reading,
            definition_tags,
            deinflection_rules,
            score,
            definitions,
            _,
            term_tags,
        ) = term;
        let unique_id = ID::new();

        // Ensure data is being added to the correct term
        debug_assert_eq!(term_name, self.term);

        // Reading field is left empty if the term is the same as the reading (i.e. we have a fully
        // kana term)
        if !maybe_reading.is_empty() {
            self.readings.push(SourcedInfo {
                info: maybe_reading,
                source_id,
                unique_id,
            });
        } else {
            self.readings.push(SourcedInfo {
                info: term_name.clone(),
                source_id,
                unique_id,
            });
        }

        definition_tags
            .unwrap_or_default()
            .split_whitespace()
            .for_each(|tag| {
                self.definition_tags.push(SourcedInfo {
                    info: tag.to_string(),
                    source_id,
                    unique_id,
                });
            });

        deinflection_rules.split_whitespace().for_each(|rule| {
            self.deinflection_rules.push(SourcedInfo {
                info: rule.to_string(),
                source_id,
                unique_id,
            });
        });

        self.sort_info.push(SourcedInfo {
            info: score,
            source_id,
            unique_id,
        });

        definitions.into_iter().for_each(|def| {
            self.definitions.push(SourcedInfo {
                info: TermDefinition::from(def),
                source_id,
                unique_id,
            });
        });

        term_tags.split_whitespace().for_each(|tag| {
            self.term_tags.push(SourcedInfo {
                info: tag.to_string(),
                source_id,
                unique_id,
            });
        });
    }

    fn add_yomitan_term_meta(&mut self, source_id: SourceID, term: yomitan::TermMeta) {
        let yomitan::TermMeta(term_name, _, metadata) = term;
        let unique_id = ID::new();
        // Ensure data is being added to the correct term
        debug_assert_eq!(term_name, self.term);

        match metadata {
            yomitan::TermMetaObject::Freq(term_frequency) => {
                if term_frequency.get_integer().is_some() {
                    self.frequencies.push(SourcedInfo {
                        info: term_frequency.get_integer().unwrap(),
                        source_id,
                        unique_id,
                    });
                }
            }
            yomitan::TermMetaObject::Pitch(pitch_data) => {
                for pitch in pitch_data.pitches {
                    let p: PitchInfo = PitchInfo {
                        downstep_position: pitch.position,
                        devoiced_sounds: pitch.devoice.unwrap_or_default().into(),
                        nasal_sounds: pitch.nasal.unwrap_or_default().into(),
                    };
                    self.pitch.push(SourcedInfo {
                        info: (pitch_data.reading.clone(), p),
                        source_id,
                        unique_id,
                    });
                }
            }
            yomitan::TermMetaObject::Ipa(ipa_data) => {
                for transcription in ipa_data.transcriptions {
                    self.ipa.push(SourcedInfo {
                        info: (ipa_data.reading.clone(), transcription.ipa),
                        source_id,
                        unique_id,
                    });
                }
            }
        }
    }
}

impl TermInfoInner {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct PitchInfo {
    /// The position of the downstep. 0 indicates no downstep (and therefore 1 is character 1, etc.)
    downstep_position: u32,
    devoiced_sounds: Vec<u32>,
    nasal_sounds: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
enum TermDefinition {
    /// A simple string definition
    Simple(String),
    /// An image definition
    Image(DictImage),
    // A deinflection rule
    Deinflection {
        deinflection_rules: Vec<String>,
        uninflected: String,
    },
    // A more complex definition for a term
    Complex(ComplexContent),
}

impl From<YTTermDefinition> for TermDefinition {
    fn from(def: YTTermDefinition) -> Self {
        match def {
            YTTermDefinition::SingleDefinition(s) => TermDefinition::Simple(s),
            YTTermDefinition::Deinflection(deinf) => TermDefinition::Deinflection {
                deinflection_rules: deinf.1,
                uninflected: deinf.0,
            },
            YTTermDefinition::DetailedDefinition(details) => match details {
                DetailedTermDefinition::Text { text } => return TermDefinition::Simple(text),
                DetailedTermDefinition::Image {
                    path,
                    width,
                    height,
                    title,
                    alt,
                    description,
                    pixelated,
                    image_rendering,
                    appearance,
                    background,
                    collapsed,
                    collapsible,
                } => TermDefinition::Image(DictImage {
                    path,
                    width: width.map(|x| x as u32),
                    height: height.map(|x| x as u32),
                    title,
                    alt,
                    description,
                    pixelated,
                    image_rendering,
                    appearance,
                    is_background_image: background,
                    collapsed,
                    collapsible,
                    vertical_align: None,
                    border: None,
                    border_radius: None,
                    size_units: None,
                }),
                DetailedTermDefinition::StructuredContent { content } => {
                    TermDefinition::Complex(ComplexContent::from(content))
                }
            },
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ComplexContent {
    /// The language of the content
    lang: Option<String>,
    /// Extra data for the content
    data: Option<HashMap<String, String>>,
    /// The style of the content
    style: Option<yomitan::Style>,
    /// The title of the content
    title: Option<String>,
    /// Type specific data
    type_data: ComplexContentType,
    /// The content
    content: Option<Box<ComplexContent>>,
    /// Any child content
    children: Option<Box<Vec<ComplexContent>>>,
    /// Unknown
    open: Option<bool>,
}

impl std::hash::Hash for ComplexContent {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.lang.hash(state);
        self.style.hash(state);
        self.title.hash(state);
        self.type_data.hash(state);
        self.content.hash(state);
        self.children.hash(state);
        self.open.hash(state);
    }
}

impl PartialOrd for ComplexContent {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self == other {
            return Some(std::cmp::Ordering::Equal);
        }
        if self.lang != other.lang {
            return self.lang.partial_cmp(&other.lang);
        }
        if self.style != other.style {
            return self.style.partial_cmp(&other.style);
        }
        if self.title != other.title {
            return self.title.partial_cmp(&other.title);
        }
        if self.type_data != other.type_data {
            return self.type_data.partial_cmp(&other.type_data);
        }
        if self.content != other.content {
            return self.content.partial_cmp(&other.content);
        }
        if self.children != other.children {
            return self.children.partial_cmp(&other.children);
        }
        if self.open != other.open {
            return self.open.partial_cmp(&other.open);
        }
        return Some(std::cmp::Ordering::Equal);
    }
}

impl Ord for ComplexContent {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.partial_cmp(other).unwrap()
    }
}

impl ComplexContent {
    fn from_string(s: &str) -> Self {
        let mut a = Self::default();
        a.type_data = ComplexContentType::String(s.to_string());
        a
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum ComplexContentType {
    String(String),
    /// The href of the link
    Link(String),
    Image {
        image: DictImage,
    },
    Spacing,
    OrderedList,
    UnorderedList,
    ListItem,
    Details,
    Summary,
    Span,
    Div,
    Ruby,
    Rt,
    Rp,
    Table,
    Thead,
    Tbody,
    Tfoot,
    Tr,
    Td {
        col_span: Option<u32>,
        row_span: Option<u32>,
    },
    Th {
        col_span: Option<u32>,
        row_span: Option<u32>,
    },
    #[default]
    Unknown,
}

impl From<StructuredContent> for ComplexContent {
    fn from(value: StructuredContent) -> Self {
        match value {
            StructuredContent::TextNode(s) => ComplexContent::from_string(&s),
            StructuredContent::ChildContent(c) => {
                let mut res = ComplexContent::default();
                res.children = Some(Box::new(c.into_iter().map(ComplexContent::from).collect()));
                res
            }
            StructuredContent::ContentNode(content_node) => match content_node {
                ContentNode::LinkTag(x) => {
                    let yomitan::LinkTag {
                        href,
                        lang,
                        content,
                    } = *x;
                    ComplexContent {
                        lang,
                        type_data: ComplexContentType::Link(href),
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        ..Default::default()
                    }
                }
                ContentNode::ImageTag(image_tag) => {
                    let yomitan::ImageTag {
                        path,
                        width,
                        height,
                        title,
                        alt,
                        description,
                        pixelated,
                        image_rendering,
                        appearance,
                        collapsed,
                        collapsible,
                        data,
                        background,
                        vertical_align,
                        border,
                        border_radius,
                        size_units,
                    } = *image_tag;
                    ComplexContent {
                        type_data: ComplexContentType::Image {
                            image: DictImage {
                                path,
                                width: width.map(|x| x as u32),
                                height: height.map(|x| x as u32),
                                title,
                                alt,
                                description,
                                pixelated,
                                image_rendering,
                                appearance,
                                is_background_image: background,
                                collapsed,
                                collapsible,
                                vertical_align,
                                border,
                                border_radius,
                                size_units,
                            },
                        },
                        data,
                        ..Default::default()
                    }
                }
                ContentNode::EmptyTag { data } => ComplexContent {
                    type_data: ComplexContentType::Spacing,
                    data,
                    ..Default::default()
                },
                ContentNode::RubyTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Ruby,
                        ..Default::default()
                    }
                }
                ContentNode::RtTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Rt,
                        ..Default::default()
                    }
                }
                ContentNode::RpTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Rp,
                        ..Default::default()
                    }
                }
                ContentNode::TableTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Table,
                        ..Default::default()
                    }
                }
                ContentNode::TheadTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Thead,
                        ..Default::default()
                    }
                }
                ContentNode::TbodyTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Tbody,
                        ..Default::default()
                    }
                }
                ContentNode::TfootTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Tfoot,
                        ..Default::default()
                    }
                }
                ContentNode::TrTag(generic_container) => {
                    let yomitan::GenericContainer {
                        data,
                        lang,
                        content,
                    } = *generic_container;
                    ComplexContent {
                        data,
                        lang,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Tr,
                        ..Default::default()
                    }
                }
                ContentNode::ThTag(table_tag) => {
                    let yomitan::TableTag {
                        data,
                        lang,
                        content,
                        col_span,
                        row_span,
                        style,
                    } = *table_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Th { col_span, row_span },
                        ..Default::default()
                    }
                }
                ContentNode::TdTag(table_tag) => {
                    let yomitan::TableTag {
                        data,
                        lang,
                        content,
                        col_span,
                        row_span,
                        style,
                    } = *table_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Td { col_span, row_span },
                        ..Default::default()
                    }
                }
                ContentNode::SpanTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Span,
                        ..Default::default()
                    }
                }
                ContentNode::DivTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Div,
                        ..Default::default()
                    }
                }
                ContentNode::OlTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::OrderedList,
                        ..Default::default()
                    }
                }
                ContentNode::UlTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::UnorderedList,
                        ..Default::default()
                    }
                }
                ContentNode::LiTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::ListItem,
                        ..Default::default()
                    }
                }
                ContentNode::DetailsTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Details,
                        ..Default::default()
                    }
                }
                ContentNode::SummaryTag(configurable_style_tag) => {
                    let yomitan::ConfigurableStyleTag {
                        data,
                        lang,
                        content,
                        style,
                        title,
                        open,
                    } = *configurable_style_tag;
                    ComplexContent {
                        data,
                        lang,
                        style,
                        title,
                        open,
                        content: content.map(|x| Box::new(ComplexContent::from(x))),
                        type_data: ComplexContentType::Summary,
                        ..Default::default()
                    }
                }
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
struct DictImage {
    path: String,
    width: Option<u32>,
    height: Option<u32>,
    title: Option<String>,
    alt: Option<String>,
    description: Option<String>,
    pixelated: bool,
    image_rendering: String,
    appearance: String,
    is_background_image: bool,
    collapsed: bool,
    collapsible: bool,
    vertical_align: Option<String>,
    border: Option<String>,
    border_radius: Option<String>,
    size_units: Option<String>,
}

/// Information about a kanji character
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct KanjiInfo {
    /// The kanji character
    character: String,
    /// The onyomi readings of the kanji
    onyomi: Vec<Reading>,
    /// The kunyomi readings of the kanji
    kunyomi: Vec<Reading>,
    /// The meanings of the kanji
    meanings: Vec<Meaning>,
    /// Tags associated with the kanji
    tags: Vec<TagInfo>,
    /// The frequencies of the kanji
    frequencies: Vec<Frequency>,
}

impl KanjiInfo {
    /// Get the kanji character
    pub fn get_character(&self) -> &str {
        &self.character
    }

    /// Get all onyomi readings of the kanji
    pub fn get_onyomi(&self) -> Vec<Reading> {
        self.onyomi.clone()
    }

    /// Get all kunyomi readings of the kanji
    pub fn get_kunyomi(&self) -> Vec<Reading> {
        self.kunyomi.clone()
    }

    /// Get all readings of the kanji, both onyomi and kunyomi
    pub fn get_readings(&self) -> Vec<Reading> {
        self.onyomi
            .iter()
            .chain(self.kunyomi.iter())
            .map(|x| x.clone())
            .collect()
    }

    /// Get all meanings of the kanji
    pub fn get_meanings(&self) -> Vec<Meaning> {
        self.meanings.clone()
    }

    /// Get all tags associated with the kanji
    pub fn get_tags(&self) -> Vec<TagInfo> {
        self.tags.clone()
    }

    /// Get all frequencies of the kanji
    pub fn get_frequencies(&self) -> Vec<Frequency> {
        self.frequencies.clone()
    }

    /// Deduplicate the readings, meanings, tags, and frequencies
    fn dedup(&mut self) {
        self.onyomi.sort();
        self.onyomi.dedup();

        self.kunyomi.sort();
        self.kunyomi.dedup();

        self.meanings.sort();
        self.meanings.dedup();

        self.tags.sort();
        self.tags.dedup();

        self.frequencies.sort();
        self.frequencies.dedup();
    }

    /// Create a `KanjiInfo` from the character and a dictionary to look up the info in
    fn from_dict(dict: &Dictionary, character: char) -> Option<Self> {
        let kanji_info_inner = dict.lookup_kanji_inner(character)?;

        let onyomi = kanji_info_inner
            .onyomi
            .clone()
            .into_iter()
            .map(|x| Reading {
                reading: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();
        let kunyomi = kanji_info_inner
            .kunyomi
            .clone()
            .into_iter()
            .map(|x| Reading {
                reading: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();

        let meanings = kanji_info_inner
            .meanings
            .clone()
            .into_iter()
            .map(|x| Meaning {
                meaning: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();

        let tags = kanji_info_inner
            .tags
            .clone()
            .into_iter()
            .map(|x| {
                let tag_info = dict
                    .lookup_tag_inner(TagInfoIndex {
                        tag_name: x.info,
                        source_id: x.source_id,
                    })
                    .expect("tag must exist here");
                TagInfo {
                    name: tag_info.name.clone(),
                    category: tag_info.category.clone(),
                    relevance: tag_info.relevance,
                    description: tag_info.description.clone(),
                    source: dict
                        .lookup_source_info(x.source_id)
                        .expect("source must exist here"),
                }
            })
            .collect();

        let frequencies = kanji_info_inner
            .frequencies
            .clone()
            .into_iter()
            .map(|x| Frequency {
                frequency: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();

        Some(KanjiInfo {
            character: character.to_string(),
            onyomi,
            kunyomi,
            meanings,
            tags,
            frequencies,
        })
        .map(|mut kanji_info| {
            kanji_info.dedup();
            kanji_info
        })
    }
}

/// A term in the dictionary, containing various information about it
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct TermInfo {
    /// The term itself
    term: String,
    /// Possible readings for the term
    readings: Vec<Reading>,
    /// Frequencies of the term
    frequencies: Vec<Frequency>,
    /// Definitions of the term
    definitions: Vec<TermMeaning>,
    /// Tags associated with the term
    tags: Vec<TagInfo>,
    /// Deinflection rules for the term
    deinflection_rules: Vec<DeinflectionRule>,
    /// Pitch information for the term
    pitch: Vec<Pitch>,
    /// IPA transcriptions for the term
    ipa: Vec<Ipa>,
}

impl TermInfo {
    /// Get the term as a string
    pub fn get_term(&self) -> &str {
        &self.term
    }

    /// Get all readings of the term
    pub fn get_readings(&self) -> Vec<Reading> {
        self.readings.clone()
    }

    /// Get all frequencies of the term
    pub fn get_frequencies(&self) -> Vec<Frequency> {
        self.frequencies.clone()
    }

    /// Get all definitions of the term
    pub fn get_meanings(&self) -> Vec<TermMeaning> {
        self.definitions.clone()
    }

    /// Get all tags associated with the term
    pub fn get_tags(&self) -> Vec<TagInfo> {
        self.tags.clone()
    }

    /// Get all deinflection rules for the term
    pub fn get_deinflection_rules(&self) -> Vec<DeinflectionRule> {
        self.deinflection_rules.clone()
    }

    /// Get all pitch information for the term
    pub fn get_pitch(&self) -> Vec<Pitch> {
        self.pitch.clone()
    }

    /// Get all IPA transcriptions for the term
    pub fn get_ipa(&self) -> Vec<Ipa> {
        self.ipa.clone()
    }

    fn dedup(&mut self) {
        self.readings.sort();
        self.readings.dedup();

        self.frequencies.sort();
        self.frequencies.dedup();

        self.definitions.sort();
        self.definitions.dedup();

        self.tags.sort();
        self.tags.dedup();

        self.deinflection_rules.sort();
        self.deinflection_rules.dedup();

        self.pitch.sort();
        self.pitch.dedup();

        self.ipa.sort();
        self.ipa.dedup();
    }

    fn from_dict(dict: &Dictionary, term: &str) -> Option<Self> {
        let term_info_inner = dict.lookup_term_inner(term)?;

        let readings = term_info_inner
            .readings
            .clone()
            .into_iter()
            .map(|x| Reading {
                reading: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();

        let frequencies = term_info_inner
            .frequencies
            .clone()
            .into_iter()
            .map(|x| Frequency {
                frequency: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();

        let tags = term_info_inner
            .term_tags
            .clone()
            .into_iter()
            .map(|x| {
                let tag_info = dict
                    .lookup_tag_inner(TagInfoIndex {
                        tag_name: x.info,
                        source_id: x.source_id,
                    })
                    .expect("tag must exist here");
                TagInfo {
                    name: tag_info.name.clone(),
                    category: tag_info.category.clone(),
                    relevance: tag_info.relevance,
                    description: tag_info.description.clone(),
                    source: dict
                        .lookup_source_info(x.source_id)
                        .expect("source must exist here"),
                }
            })
            .collect();

        let deinflection_rules = term_info_inner
            .deinflection_rules
            .clone()
            .into_iter()
            .map(|x| DeinflectionRule {
                rule: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
            })
            .collect();

        let pitch = term_info_inner
            .pitch
            .clone()
            .into_iter()
            .map(|x| {
                let (reading, pitch) = x.info;
                Pitch {
                    reading,
                    source: dict
                        .lookup_source_info(x.source_id)
                        .expect("source must exist here"),
                    downstep_position: pitch.downstep_position,
                    devoiced_sounds: pitch.devoiced_sounds.clone(),
                    nasal_sounds: pitch.nasal_sounds.clone(),
                }
            })
            .collect();

        let ipa = term_info_inner
            .ipa
            .clone()
            .into_iter()
            .map(|x| {
                let (reading, ipa) = x.info;
                Ipa {
                    reading,
                    ipa,
                    source: dict
                        .lookup_source_info(x.source_id)
                        .expect("source must exist here"),
                }
            })
            .collect();

        let definitions = term_info_inner
            .definitions
            .clone()
            .into_iter()
            .map(|x| TermMeaning {
                definition: x.info,
                source: dict
                    .lookup_source_info(x.source_id)
                    .expect("source must exist here"),
                tags: term_info_inner
                    .definition_tags
                    .iter()
                    .filter(|y| y.unique_id == x.unique_id)
                    .map(|y| {
                        let tag_info = dict
                            .lookup_tag_inner(TagInfoIndex {
                                tag_name: y.info.clone(),
                                source_id: y.source_id,
                            })
                            .expect("tag must exist here");
                        TagInfo {
                            name: tag_info.name.clone(),
                            category: tag_info.category.clone(),
                            relevance: tag_info.relevance,
                            description: tag_info.description.clone(),
                            source: dict
                                .lookup_source_info(y.source_id)
                                .expect("source must exist here"),
                        }
                    })
                    .collect(),
            })
            .collect();

        Some(Self {
            term: term.to_string(),
            readings,
            frequencies,
            definitions,
            tags,
            deinflection_rules,
            pitch,
            ipa,
        })
        .map(|mut term_info| {
            term_info.dedup();
            term_info
        })
    }
}

/// IPA information for a term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct Ipa {
    /// The reading of the term this IPA is for
    reading: String,
    /// The IPA transcription
    ipa: String,
    source: SourceInfo,
}

/// Pitch information for a term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct Pitch {
    /// The reading of the term this pitch is for
    reading: String,
    /// The position of the downstep in the reading, 0 indicates no downstep
    downstep_position: u32,
    /// The positions of devoiced sounds in the reading
    devoiced_sounds: Vec<u32>,
    /// The positions of nasal sounds in the reading
    nasal_sounds: Vec<u32>,
    source: SourceInfo,
}

impl Pitch {
    /// Get the reading this pitch is for
    pub fn get_reading(&self) -> &str {
        &self.reading
    }

    /// Get the downstep position in the reading, 0 indicates no downstep
    pub fn get_downstep_position(&self) -> u32 {
        self.downstep_position
    }

    /// Get the positions of devoiced sounds in the reading
    pub fn get_devoiced_sounds(&self) -> Vec<u32> {
        self.devoiced_sounds.clone()
    }

    /// Get the positions of nasal sounds in the reading
    pub fn get_nasal_sounds(&self) -> Vec<u32> {
        self.nasal_sounds.clone()
    }
}

/// A rule for deinflecting a term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct DeinflectionRule {
    /// The rule for deinflecting the term
    pub rule: String,
    source: SourceInfo,
}

/// A meaning of a term, which may include a definition and tags
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct TermMeaning {
    definition: TermDefinition,
    source: SourceInfo,
    tags: Vec<TagInfo>,
}

impl TermMeaning {
    // TODO: Determine how to handle returning definitions - maybe only give options to return html
    // or some other format?

    /// Get the definition as a html string
    pub fn get_definition_html(&self) -> String {
        self.definition.to_html()
    }

    /// Get the tags associated with the term meaning
    pub fn get_tags(&self) -> Vec<TagInfo> {
        self.tags.clone()
    }
}

/// Information about a tag that can be applied to kanji or terms
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct TagInfo {
    /// The name of the tag
    pub name: String,
    /// The category of the tag, if any
    pub category: Option<String>,
    /// The relevance of the tag, higher is more relevant
    pub relevance: i32,
    /// A description of the tag, if any
    pub description: Option<String>,
    /// The source of the tag information
    source: SourceInfo,
}

/// A reading of a kanji character or term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct Reading {
    /// The reading
    pub reading: String,
    source: SourceInfo,
}

/// Frequency information for a kanji character or term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Frequency {
    frequency: u32,
    source: SourceInfo,
}

impl Frequency {
    /// The frequency of the term or kanji. This may be rank based or count based depending on the
    /// source.
    pub fn get_frequency(&self) -> u32 {
        self.frequency
    }
}

/// The meaning of a kanji character or term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Meaning {
    /// The meaning
    pub meaning: String,
    source: SourceInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VocabStore(Vec<String>);

impl SledType for VocabStore {
    fn from_sled(value: &[u8]) -> Self {
        serde_json::from_slice(value).unwrap()
    }

    fn to_sled(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap()
    }
}

impl From<Vec<String>> for VocabStore {
    fn from(v: Vec<String>) -> Self {
        VocabStore(v)
    }
}

impl Deref for VocabStore {
    type Target = Vec<String>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for VocabStore {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Information about a kanji or term in the dictionary
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub enum Info {
    /// Information about a kanji character
    Kanji(KanjiInfo),
    /// Information about a term
    Term(TermInfo),
}

/// Prepares a string for indexing by removing unnecessary characters and formatting
fn prepare_for_indexing(input: &str) -> String {
    // Remove any whitespace characters, punctuation, and convert to lowercase
    input
        .chars()
        .filter(|c| !c.is_whitespace())
        .filter(|c| !c.is_ascii_punctuation())
        .collect::<String>()
        .to_ascii_lowercase()
}
