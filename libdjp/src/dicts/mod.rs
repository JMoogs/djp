//! This module provides dictionary functionality, including
//! loading dictionaries, looking up terms and kanji,
//! and managing dictionary data.
//!
//! The `Dictionary` struct serves as the main interface
//! for interacting with the dictionary.

/// Module for the SQLite database
mod db;
/// Module for formatting dictionary entries
mod formatting;
/// Module for splitting sentences into words
mod scan;
mod source;
#[cfg(test)]
mod tests;
/// Module for handling dictionaries based on the Yomitan format
mod yomitan;

use crate::dicts::source::SourcedInfo;
use bincode::{Decode, Encode};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Debug, path::PathBuf};
use yomitan::{
    ContentNode, DetailedTermDefinition, KanjiCharacter, StructuredContent, YTTermDefinition,
};

pub use formatting::ToHtml;
pub use scan::{ScanMethod, Segment};
pub use source::SourceInfo;
pub use source::Sourced;
pub use yomitan::YomitanDict;

/// Dictionary error type
#[derive(Debug, thiserror::Error)]
pub enum DictionaryError {
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),
    #[error("Bincode error")]
    BincodeError,
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("SQlite error: {0}")]
    SQLiteError(#[from] rusqlite::Error),
    #[error("The path is invalid or does not exist")]
    InvalidPath,
    #[error("Yomitan dictionary error: {0}")]
    YomitanError(#[from] yomitan::DictError),
    #[error("Error: {0}")]
    Other(String),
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

/// An ID that is unique to a source, used to identify the source of a piece of information
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, Encode, Decode,
)]
pub struct SourceID(u16);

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
    /// The order sources should display in
    pub source_order: Vec<SourceID>,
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
            source_order: Vec::new(),
        }
    }

    /// Save the metadata to the dictionary directory as `metadata.json`
    ///
    /// The file is written next to the real one and then renamed over it. A rename replaces the
    /// file in one step, so a crash can never leave a half-written `metadata.json` behind.
    pub fn save(&self) -> Result<(), DictionaryError> {
        let metadata_path = self.path.join("metadata.json");
        let temporary_path = self.path.join("metadata.json.tmp");
        std::fs::write(&temporary_path, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&temporary_path, &metadata_path)?;
        Ok(())
    }

    /// Set the source order of the dictionaries
    fn set_source_order(&mut self, order: Vec<SourceID>) -> Result<(), DictionaryError> {
        // Ensure the order is valid
        if order
            .iter()
            .any(|id| !self.dictionaries.iter().any(|d| d.id == *id))
        {
            return Err(DictionaryError::Other(String::from(
                "Invalid source order: some IDs do not exist in the dictionary",
            )));
        }
        if order.len() != self.dictionaries.len() {
            return Err(DictionaryError::Other(String::from(
                "Invalid source order: the order length does not match the number of dictionaries",
            )));
        }
        self.source_order = order;
        self.save()?;
        Ok(())
    }

    /// The directory holding the assets (images and so on) of one source
    fn assets_dir(&self, source: SourceID) -> PathBuf {
        self.path.join("assets").join(source.0.to_string())
    }

    /// Add an asset to the dictionary
    fn add_asset<P: AsRef<std::path::Path>>(
        &self,
        source: SourceID,
        file_path: P,
        data: &[u8],
    ) -> Result<(), DictionaryError> {
        // A zip can name its files anything, including `../../somewhere/else`. Only plain
        // relative paths are written, so an archive cannot place files outside its own folder.
        let is_plain_relative = file_path
            .as_ref()
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !is_plain_relative {
            tracing::warn!(
                "Skipping asset with an unsafe path: {:?}",
                file_path.as_ref()
            );
            return Ok(());
        }

        let source_path = self.assets_dir(source);
        if !source_path.exists() {
            std::fs::create_dir_all(&source_path)?;
        }

        let file_path = source_path.join(file_path);
        // Create the file tree up to the file path
        if let Some(parent) = file_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Write the asset to the assets directory
        std::fs::write(&file_path, data)?;
        Ok(())
    }

    /// Get the full path to an asset in the dictionary. Returns none if no asset exists at the path
    fn get_asset_path<P: AsRef<std::path::Path>>(
        &self,
        source: SourceID,
        file_path: P,
    ) -> Option<PathBuf> {
        let file_path = self.assets_dir(source).join(file_path);
        if file_path.exists() {
            Some(file_path)
        } else {
            None
        }
    }
}

/// How far along an import is, counted in bytes of the dictionary's (uncompressed) data files.
///
/// Entries are read from the zip as the import goes, so their number is not known in advance;
/// the sizes of the files are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ImportProgress {
    /// Bytes whose entries have been written so far
    pub done: usize,
    /// Bytes of data files in the dictionary
    pub total: usize,
}

/// How many terms or kanji a search by meaning returns
const MEANING_RESULTS: usize = 50;

/// How many of the best full-text matches are ranked to pick those results from
const MEANING_CANDIDATES: usize = 500;

/// A set of dictionaries that can be used to look up kanji and terms
#[derive(Debug)]
pub struct Dictionary {
    /// Dictionary Metadata
    metadata: DictionaryMetadata,
    /// The Sqlite database connection
    database: Connection,
    /// What `scan` needs to know about the dictionaries, once it has been worked out. Cleared
    /// when the dictionaries change.
    scan_settings: std::cell::OnceCell<scan::Settings>,
}

impl Dictionary {
    /// Get the metadata of the dictionary
    pub fn get_metadata(&self) -> &DictionaryMetadata {
        &self.metadata
    }

    /// Set the source order of the dictionaries
    pub fn set_source_order(&mut self, order: Vec<SourceID>) -> Result<(), DictionaryError> {
        self.metadata.set_source_order(order)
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

        // Check we have an sqlite database
        let db_path = path.as_ref().join("dictionary.sqlite");
        if !db_path.exists() {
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
        let database_path = path.as_ref().join("dictionary.sqlite");

        let metadata = std::fs::read_to_string(&metadata_path)?;
        let metadata: DictionaryMetadata = serde_json::from_str(&metadata)?;

        let mut db = Connection::open(&database_path)?;
        db::configure_connection(&db, false)?;
        // Upgrades a database written by an older version of djp
        db::init_database(&mut db)?;
        db::enable_foreign_keys(&db)?;

        tracing::info!("Loaded dictionary from {}", path.as_ref().display());

        Ok(Dictionary {
            metadata,
            database: db,
            scan_settings: std::cell::OnceCell::new(),
        })
    }

    /// Open an existing dictionary for lookups only.
    ///
    /// The database is in WAL mode, so any number of read-only handles can look things up at the
    /// same time, and they are not blocked while another handle imports a dictionary. Each handle
    /// has its own connection because a SQLite connection cannot be shared between threads.
    ///
    /// A read-only handle keeps its own copy of the metadata. Call `reload_metadata` after
    /// another handle adds, removes or reorders dictionaries. Until then it leaves out anything
    /// from a dictionary it does not know about.
    pub fn open_read_only<P: AsRef<std::path::Path>>(path: P) -> Result<Self, DictionaryError> {
        if !Self::exists(&path) {
            return Err(DictionaryError::InvalidPath);
        }

        let metadata = std::fs::read_to_string(path.as_ref().join("metadata.json"))?;
        let metadata: DictionaryMetadata = serde_json::from_str(&metadata)?;

        let db = Connection::open_with_flags(
            path.as_ref().join("dictionary.sqlite"),
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db::configure_connection(&db, true)?;
        // A read-only connection cannot upgrade the schema
        let version = db::schema_version(&db)?;
        if version != db::SCHEMA_VERSION {
            return Err(DictionaryError::Other(format!(
                "the dictionary database is version {version} but version {} is required; open it with `Dictionary::load` once to upgrade it",
                db::SCHEMA_VERSION
            )));
        }

        Ok(Dictionary {
            metadata,
            database: db,
            scan_settings: std::cell::OnceCell::new(),
        })
    }

    /// Read `metadata.json` again, picking up changes made through another handle
    pub fn reload_metadata(&mut self) -> Result<(), DictionaryError> {
        let metadata = std::fs::read_to_string(self.metadata.path.join("metadata.json"))?;
        self.metadata = serde_json::from_str(&metadata)?;
        self.scan_settings.take();
        Ok(())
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

        // Create the database
        let database_path = path.as_ref().join("dictionary.sqlite");
        let mut database = Connection::open(&database_path)?;
        db::configure_connection(&database, false)?;
        db::init_database(&mut database)?;
        db::enable_foreign_keys(&database)?;

        // Create an assets directory
        let assets_path = path.as_ref().join("assets");
        std::fs::create_dir_all(&assets_path)?;

        tracing::info!("Created new dictionary at {}", path.as_ref().display());

        Ok(Dictionary {
            metadata,
            database,
            scan_settings: std::cell::OnceCell::new(),
        })
    }

    /// Lookup a kanji character in the dictionary
    ///
    /// This function will only return exact matches for the character, and not any readings.
    ///
    /// Like the other `lookup_*` functions this never fails: if the database cannot be read
    /// (locked by another process for longer than the timeout, or damaged) the error is logged
    /// and the lookup finds nothing. Use the `try_lookup_*` function of the same name to be
    /// told about the error instead.
    pub fn lookup_kanji(&self, character: char) -> Option<KanjiInfo> {
        or_nothing(self.try_lookup_kanji(character))
    }

    /// Lookup a kanji character by its reading
    ///
    /// The reading may be in either kana or romaji. A mix of both is not supported, though a mix
    /// of hiragana and katakana is allowed
    pub fn lookup_kanji_by_reading(&self, reading: &str) -> Vec<KanjiInfo> {
        or_nothing(self.try_lookup_kanji_by_reading(reading))
    }

    /// Lookup kanji by meaning, with a full-text search of the meanings.
    ///
    /// Every word of the search has to appear in a meaning. Kanji with a meaning that is exactly
    /// the search come first, the rest are in order of relevance (bm25).
    pub fn lookup_kanji_by_meaning(&self, meaning: &str) -> Vec<KanjiInfo> {
        or_nothing(self.try_lookup_kanji_by_meaning(meaning))
    }

    /// Lookup a term in the dictionary
    pub fn lookup_term(&self, term: &str) -> Option<TermInfo> {
        or_nothing(self.try_lookup_term(term))
    }

    /// Lookup terms by reading, in kana or romaji
    pub fn lookup_term_by_reading(&self, term: &str) -> Vec<TermInfo> {
        or_nothing(self.try_lookup_term_by_reading(term))
    }

    /// Lookup terms by meaning, with a full-text search of the definitions.
    ///
    /// Every word of the search has to appear in one gloss of the term; `eating` also finds
    /// `to eat` because words are stemmed. At most `MEANING_RESULTS` terms are returned, ordered by:
    ///
    /// 1. how well the gloss matches: a gloss that is exactly the search (`dog` finds
    ///    `dog (Canis familiaris)` before `hot dog`), then a gloss containing the words as typed,
    ///    then a gloss that only matches through stemming (`dogged`),
    /// 2. how common the term is, going by the rank-based frequency dictionaries,
    /// 3. relevance of the gloss (bm25).
    pub fn lookup_term_by_meaning(&self, term: &str) -> Vec<TermInfo> {
        or_nothing(self.try_lookup_term_by_meaning(term))
    }

    /// Lookup as a kanji or term and return any matches
    ///
    /// This function will only try finding matches by reading, by undoing inflection or by
    /// meaning if an exact match isn't found for the search. An exception is made for term
    /// searches where the search was kana only, in which case we still try the others.
    ///
    /// The order is: the word itself and words read that way (most common first), then the
    /// words it is an inflected form of, then words found by meaning.
    pub fn lookup_all(&self, term: &str) -> Vec<Info> {
        or_nothing(self.try_lookup_all(term))
    }

    /// `lookup_kanji`, returning an error if the database cannot be read
    pub fn try_lookup_kanji(&self, character: char) -> Result<Option<KanjiInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        db::get_kanji(&self.database, &character.to_string())?
            .map(|inner| KanjiInfo::from_inner(self, inner))
            .transpose()
    }

    /// `lookup_kanji_by_reading`, returning an error if the database cannot be read
    pub fn try_lookup_kanji_by_reading(
        &self,
        reading: &str,
    ) -> Result<Vec<KanjiInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let Some(reading) = crate::utils::all_to_hiragana(reading) else {
            return Ok(Vec::new());
        };
        db::get_kanji_with_reading(&self.database, &reading)?
            .into_iter()
            .map(|x| KanjiInfo::from_inner(self, x))
            .collect()
    }

    /// `lookup_kanji_by_meaning`, returning an error if the database cannot be read
    pub fn try_lookup_kanji_by_meaning(
        &self,
        meaning: &str,
    ) -> Result<Vec<KanjiInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let hits = db::search_kanji_meanings(&self.database, meaning, MEANING_CANDIDATES)?;
        let ranked = rank_meaning_hits(meaning, hits, MEANING_RESULTS);
        db::get_all_kanji(&self.database, &ranked)?
            .into_iter()
            .map(|x| KanjiInfo::from_inner(self, x))
            .collect()
    }

    /// `lookup_term`, returning an error if the database cannot be read
    pub fn try_lookup_term(&self, term: &str) -> Result<Option<TermInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        db::get_term(&self.database, term)?
            .map(|inner| TermInfo::from_inner(self, inner))
            .transpose()
    }

    /// `lookup_term_by_reading`, returning an error if the database cannot be read
    pub fn try_lookup_term_by_reading(&self, term: &str) -> Result<Vec<TermInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let Some(term) = crate::utils::all_to_hiragana(term) else {
            return Ok(Vec::new());
        };
        db::get_term_with_reading(&self.database, &term)?
            .into_iter()
            .map(|x| TermInfo::from_inner(self, x))
            .collect()
    }

    /// `lookup_term_by_meaning`, returning an error if the database cannot be read
    pub fn try_lookup_term_by_meaning(&self, term: &str) -> Result<Vec<TermInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let hits = db::search_term_meanings(
            &self.database,
            term,
            MEANING_CANDIDATES,
            &self.occurrence_based_sources(),
        )?;
        let ranked = rank_meaning_hits(term, hits, MEANING_RESULTS);
        db::get_terms(&self.database, &ranked)?
            .into_iter()
            .map(|x| TermInfo::from_inner(self, x))
            .collect()
    }

    /// Lookup the dictionary words that `text` is an inflected form of: 食べました finds 食べる.
    ///
    /// Each term found says how `text` was inflected (`TermInfo::get_inflection`). `text` may be
    /// in romaji, in which case it is read as kana.
    pub fn lookup_deinflected(&self, text: &str) -> Vec<TermInfo> {
        or_nothing(self.try_lookup_deinflected(text))
    }

    /// `lookup_deinflected`, returning an error if the database cannot be read
    pub fn try_lookup_deinflected(&self, text: &str) -> Result<Vec<TermInfo>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let found = self.deinflect(text)?;
        let keys: Vec<String> = found.iter().map(|(term, _)| term.clone()).collect();
        let mut terms = Vec::with_capacity(found.len());
        // `get_terms` returns the terms in the order asked for, which `found` is also in
        for (inner, (_, inflection)) in db::get_terms(&self.database, &keys)?.into_iter().zip(found)
        {
            let mut term = TermInfo::from_inner(self, inner)?;
            term.inflection = Some(inflection);
            terms.push(term);
        }
        Ok(terms)
    }

    /// The terms `text` is an inflected form of, each with how it was inflected.
    ///
    /// The rules in `deinflect` propose base forms; most are not words. A base form is kept
    /// only if a term is written or read that way and its dictionary says it belongs to a word
    /// class the last rule applies to. 食べった is turned down because 食べる is listed as an
    /// ichidan verb and った is only the past of godan verbs.
    ///
    /// The term reached by undoing the fewest inflections comes first. Where several are
    /// reached by the same number (行って is a form of both 行く and 行う), the most common
    /// comes first.
    fn deinflect(&self, text: &str) -> Result<Vec<(String, Inflection)>, DictionaryError> {
        self.deinflect_counting_queries(text, &mut 0)
    }

    /// `deinflect`, adding the number of database queries it makes to `queries`
    fn deinflect_counting_queries(
        &self,
        text: &str,
        queries: &mut usize,
    ) -> Result<Vec<(String, Inflection)>, DictionaryError> {
        // Romaji is read as kana. Anything else is taken as it is.
        let text = match text.chars().all(|c| c.is_ascii_alphabetic()) {
            true => crate::utils::romaji_to_hiragana(text),
            false => text.to_string(),
        };
        let occurrence_based = self.occurrence_based_json()?;
        let found = accepted_deinflections(&text, |word| {
            *queries += 1;
            db::word_classes(&self.database, word, &occurrence_based)
        })?;
        Ok(found
            .into_iter()
            .map(|found| (found.term, found.inflection))
            .collect())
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

    /// `lookup_all`, returning an error if the database cannot be read
    pub fn try_lookup_all(&self, term: &str) -> Result<Vec<Info>, DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let mut res = Vec::new();

        // Kanji lookups
        let chars: Vec<char> = term.chars().collect();
        if chars.len() == 1 && crate::utils::is_cjk_ideograph(chars[0]) {
            if let Some(c) = self.try_lookup_kanji(chars[0])? {
                res.push(Info::Kanji(c));
            }
        } else {
            let reading = self.try_lookup_kanji_by_reading(term)?;
            res.extend(reading.into_iter().map(Info::Kanji));
            if !crate::utils::is_kana_str(term) {
                let meaning = self.try_lookup_kanji_by_meaning(term)?;
                res.extend(meaning.into_iter().map(Info::Kanji));
            }
        }

        // Term lookups
        let term_is_kana = crate::utils::is_kana_str(term);
        if let Some(c) = self.try_lookup_term(term)? {
            if !term_is_kana {
                // If we found an exact match and it's not kana, skip further lookups. The word
                // that was asked for goes first, ahead of any kanji found through their
                // meanings (a kanji dictionary written in Japanese explains kanji with words).
                res.insert(0, Info::Term(c));
                let mut seen = std::collections::HashSet::new();
                res.retain(|x| seen.insert(x.clone()));
                return Ok(res);
            }
            res.push(Info::Term(c));
        }

        let reading = self.try_lookup_term_by_reading(term)?;
        res.extend(reading.into_iter().map(Info::Term));

        // Most common terms first, kanji and terms without a frequency last. The sort is
        // stable, so entries that tie keep the order they were found in.
        let occurrence_based = self.occurrence_based_sources();
        res.sort_by_key(|info| match info {
            Info::Term(t) => commonness(&t.frequencies, &occurrence_based),
            Info::Kanji(_) => Commonness::Unknown,
        });

        // What was typed may be an inflected word (食べました). The words it comes from go after
        // the matches on the word itself and its reading, each saying how it was inflected.
        // A word that is already in the results is not listed a second time.
        for term in self.try_lookup_deinflected(term)? {
            let listed = res
                .iter()
                .any(|info| matches!(info, Info::Term(t) if t.term == term.term));
            if !listed {
                res.push(Info::Term(term));
            }
        }

        // Matches on the word, its reading or its dictionary form stay ahead of matches on
        // meaning. The meaning matches are already ranked (see `lookup_term_by_meaning`), so
        // they are added after the sort to keep their order.
        if !term_is_kana {
            let meaning = self.try_lookup_term_by_meaning(term)?;
            res.extend(meaning.into_iter().map(Info::Term));
        }

        // Remove duplicates in place
        let mut seen = std::collections::HashSet::new();
        res.retain(|x| seen.insert(x.clone()));

        Ok(res)
    }

    /// Start a read transaction that lasts until the returned value is dropped, unless one is
    /// already open (a lookup made as part of another), in which case this does nothing.
    ///
    /// Without it every query is a transaction of its own, and a lookup is many queries. One
    /// transaction means the queries of a lookup all see the same state of the database, even
    /// if an import commits half way through, and the read lock on the database is taken once
    /// per lookup instead of once per query. That lock is a system call on a file all
    /// connections share, which is what limited scanning on several threads.
    fn read_snapshot(&self) -> Result<Option<rusqlite::Transaction<'_>>, DictionaryError> {
        if !self.database.is_autocommit() {
            return Ok(None);
        }
        Ok(Some(self.database.unchecked_transaction()?))
    }

    /// The frequency dictionaries that count occurrences, where a higher number means a more
    /// common word. All others are ranks, where 1 is the most common word. A dictionary that
    /// does not say which it is is taken to be a rank, which most are.
    fn occurrence_based_sources(&self) -> Vec<SourceID> {
        self.metadata
            .dictionaries
            .iter()
            .filter(|d| matches!(d.frequency_mode, Some(FrequencyMode::OccurrenceBased)))
            .map(|d| d.id)
            .collect()
    }

    /// `occurrence_based_sources` as a JSON array, the form the queries take it in
    fn occurrence_based_json(&self) -> Result<String, DictionaryError> {
        let ids: Vec<u16> = self
            .occurrence_based_sources()
            .iter()
            .map(|id| id.0)
            .collect();
        Ok(serde_json::to_string(&ids)?)
    }

    /// Look up the details of the tags an entry uses. A tag its source does not describe, or
    /// from a source the metadata does not list, is left out.
    fn lookup_tags(&self, tags: &[SourcedInfo<String>]) -> Result<Vec<TagInfo>, DictionaryError> {
        let mut found = Vec::with_capacity(tags.len());
        for tag in tags {
            found.extend(self.lookup_tag(&tag.info, tag.source_id)?);
        }
        Ok(found)
    }

    /// Look up the details of a tag used by an entry from the given source
    fn lookup_tag(
        &self,
        name: &str,
        source_id: SourceID,
    ) -> Result<Option<TagInfo>, DictionaryError> {
        let Some(source) = self.lookup_source_info(source_id) else {
            return Ok(None);
        };
        Ok(
            db::get_tag(&self.database, source_id, name)?.map(|tag| TagInfo {
                name: tag.name,
                category: tag.category,
                relevance: tag.relevance,
                description: tag.description,
                source,
            }),
        )
    }

    /// Add a Yomitan dictionary to the collection
    pub fn add_yomitan(&mut self, dict: YomitanDict) -> Result<(), DictionaryError> {
        self.add_yomitan_with_progress(dict, |_| ())
    }

    /// Add a Yomitan dictionary to the collection, reporting how far along the import is.
    ///
    /// `progress` is called about a hundred times over the course of the import.
    pub fn add_yomitan_with_progress(
        &mut self,
        dict: YomitanDict,
        mut progress: impl FnMut(ImportProgress),
    ) -> Result<(), DictionaryError> {
        self.add_yomitan_inner(dict, &mut progress)
    }

    /// Add multiple Yomitan dictionaries to the collection
    pub fn add_yomitan_multiple(&mut self, dicts: Vec<YomitanDict>) -> Result<(), DictionaryError> {
        for dict in dicts {
            self.add_yomitan(dict)?;
        }
        Ok(())
    }

    /// Add a Yomitan dictionary to the collection.
    ///
    /// Either the whole dictionary is added or nothing is. If anything fails, the database
    /// transaction is rolled back, the assets are deleted and the metadata is left as it was.
    fn add_yomitan_inner(
        &mut self,
        dict: YomitanDict,
        progress: &mut dyn FnMut(ImportProgress),
    ) -> Result<(), DictionaryError> {
        tracing::info!("Adding Yomitan dictionary '{}'...", dict.index.title);

        // Check if we already have the dictionary, and if so, skip adding it
        // Deduplication by title — version-aware updates are not yet implemented
        if self
            .metadata
            .dictionaries
            .iter()
            .any(|d| d.title == dict.index.title)
        {
            tracing::info!(
                "Dictionary '{}' already exists, skipping.",
                dict.index.title
            );
            return Ok(());
        }

        // The ID is only recorded in the metadata once the import has succeeded
        let source_id = SourceID(self.metadata.last_source_id + 1);

        self.scan_settings.take();
        let result = self.import_yomitan(source_id, dict, progress);
        if result.is_err() {
            // Assets are plain files and so are not covered by the database transaction
            let _ = std::fs::remove_dir_all(self.metadata.assets_dir(source_id));
        }
        result
    }

    fn import_yomitan(
        &mut self,
        source_id: SourceID,
        mut dict: YomitanDict,
        progress: &mut dyn FnMut(ImportProgress),
    ) -> Result<(), DictionaryError> {
        let source_info = dict.index.clone().into_source_info(source_id);

        // Assets are written first: the paths inside definitions are rewritten to point at them
        tracing::info!("Adding assets");
        let metadata = &self.metadata;
        dict.for_each_asset(|asset_path, asset_data| {
            metadata.add_asset(source_id, asset_path, asset_data)
        })?;
        tracing::info!("Finished adding assets");

        // The number of entries is not known until every file has been parsed, so progress is
        // measured in bytes of bank file, which the zip's directory lists up front
        let batches = dict.batches();
        let total: u64 = batches.iter().flatten().map(|bank| bank.bytes).sum();
        let mut reporter = ProgressReporter::new(total, progress);

        let tx = self.database.transaction()?;

        // Tags that entries use. Any the tag bank does not describe get a placeholder at the end.
        let mut used_tags = std::collections::HashSet::new();

        // One thread reads and parses the zip a batch at a time while this one writes to the
        // database. The channel holds a single batch: when the database is the slower side the
        // reader waits, so at most three batches are in memory (one being parsed, one in the
        // channel, one being written) however large the dictionary is.
        //
        // Everything is written inside the one transaction opened above. If a later batch fails
        // to parse or to insert, the error returns from here, the transaction is dropped without
        // a commit and SQLite rolls back every batch written so far.
        std::thread::scope(|scope| -> Result<(), DictionaryError> {
            let (sender, receiver) = std::sync::mpsc::sync_channel(1);
            scope.spawn(move || {
                for files in &batches {
                    let batch = dict.read_batch(files).map(|banks| {
                        let bytes = files.iter().map(|bank| bank.bytes);
                        banks.into_iter().zip(bytes).collect::<Vec<_>>()
                    });
                    let failed = batch.is_err();
                    // Sending fails once the receiving side has given up after an error
                    if sender.send(batch).is_err() || failed {
                        break;
                    }
                }
            });

            for batch in receiver {
                for (bank, bytes) in batch? {
                    reporter.start_file(bytes, bank.len());
                    import_bank(
                        &tx,
                        &self.metadata,
                        source_id,
                        bank,
                        &mut used_tags,
                        &mut reporter,
                    )?;
                    reporter.finish_file();
                }
            }
            Ok(())
        })?;

        for tag in &used_tags {
            db::add_tag_placeholder(&tx, source_id, tag)?;
        }
        db::mark_reading_ranks(&tx, Some(source_id))?;

        // The database and metadata.json cannot be committed as one, so the order is chosen to
        // fail safe. The metadata goes first: if the process dies between the two steps, the
        // metadata lists a dictionary with no entries, which is harmless and can be removed. The
        // other order would leave entries from a dictionary the metadata does not know about.
        let mut metadata = self.metadata.clone();
        metadata.dictionaries.push(source_info.clone());
        metadata.source_order.push(source_id);
        metadata.last_source_id = source_id.0;
        metadata.save()?;

        if let Err(e) = tx.commit() {
            // Put the old metadata back
            let _ = self.metadata.save();
            return Err(e.into());
        }
        self.metadata = metadata;

        tracing::info!("Added Yomitan dictionary '{}'", source_info.title);
        Ok(())
    }

    /// Remove a dictionary from the collection by its source ID
    ///
    /// Everything the dictionary contributed is deleted in one transaction, followed by any
    /// term or kanji that no remaining dictionary has anything for.
    ///
    /// The one exception is pitch and IPA data imported before sources were recorded for them
    /// (schema version 1): it has no known source and stays until its term is removed.
    pub fn remove_dict(&mut self, source_id: SourceID) -> Result<(), DictionaryError> {
        tracing::info!("Removing dictionary with ID {}", source_id.0);

        self.scan_settings.take();
        let tx = self.database.transaction()?;
        db::remove_source(&tx, source_id)?;
        tx.commit()?;

        // The metadata is saved after the commit for the same reason it is saved before the
        // commit when importing: if the process dies in between, the metadata lists a dictionary
        // with no entries, never the other way round.
        self.metadata.dictionaries.retain(|x| x.id != source_id);
        self.metadata.source_order.retain(|x| *x != source_id);
        self.metadata.save()?;

        let _ = std::fs::remove_dir_all(self.metadata.assets_dir(source_id));

        tracing::info!("Removed dictionary with ID {}", source_id.0);

        Ok(())
    }

    fn lookup_source_info_inner(&self, id: SourceID) -> Option<DictionarySourceInfo> {
        self.metadata
            .dictionaries
            .iter()
            .find(|x| x.id == id)
            .cloned()
    }
}

/// Write the entries of one parsed bank file. `used_tags` collects the tags the entries refer to.
fn import_bank(
    conn: &Connection,
    metadata: &DictionaryMetadata,
    source_id: SourceID,
    bank: yomitan::Bank,
    used_tags: &mut std::collections::HashSet<String>,
    reporter: &mut ProgressReporter,
) -> Result<(), DictionaryError> {
    match bank {
        yomitan::Bank::Kanji(rows) => {
            for kanji in rows {
                let kanji_info = KanjiInfoInner::from_yomitan_kanji(source_id, kanji);
                used_tags.extend(kanji_info.tags.iter().map(|t| t.info.clone()));
                db::merge_kanji(conn, source_id, kanji_info)?;
                reporter.entry_done();
            }
        }
        yomitan::Bank::KanjiMeta(rows) => {
            for kanji in rows {
                let kanji_info = KanjiInfoInner::from_yomitan_kanji_meta(source_id, kanji);
                db::merge_kanji(conn, source_id, kanji_info)?;
                reporter.entry_done();
            }
        }
        yomitan::Bank::Tag(rows) => {
            for tag in rows {
                let yomitan::Tag(name, category, relevance, description, _) = tag;
                let tag_info = TagInfoInner {
                    name,
                    category: (!category.is_empty()).then_some(category),
                    relevance,
                    description: (!description.is_empty()).then_some(description),
                };
                db::add_tag(conn, source_id, tag_info)?;
                reporter.entry_done();
            }
        }
        yomitan::Bank::Term(rows) => {
            for term in rows {
                let mut term_info = TermInfoInner::from_yomitan_term(source_id, term);
                for d in term_info.definitions.iter_mut() {
                    d.info.convert_asset_paths(metadata, source_id);
                }
                for tag in term_info.definition_tags.iter().chain(&term_info.term_tags) {
                    // Checked first so a tag is only cloned the first time it is seen
                    if !used_tags.contains(&tag.info) {
                        used_tags.insert(tag.info.clone());
                    }
                }
                db::merge_term(conn, source_id, term_info)?;
                reporter.entry_done();
            }
        }
        yomitan::Bank::TermMeta(rows) => {
            for term in rows {
                let term_info = TermInfoInner::from_yomitan_term_meta(source_id, term);
                db::merge_term(conn, source_id, term_info)?;
                reporter.entry_done();
            }
        }
    }
    Ok(())
}

/// Turns entries written into `ImportProgress` reports, about one for every 1% of the import.
///
/// Progress is counted in bytes of bank file. Within a file every entry counts as an equal
/// share of the file's bytes.
struct ProgressReporter<'a> {
    progress: &'a mut dyn FnMut(ImportProgress),
    total: u64,
    /// Bytes of the files that are finished
    finished: u64,
    /// Size and number of entries of the file being written, and how many of them are done
    file_bytes: u64,
    file_entries: u64,
    file_done: u64,
    /// What was last reported, so that the same figure is not reported twice
    reported: u64,
}

impl<'a> ProgressReporter<'a> {
    fn new(total: u64, progress: &'a mut dyn FnMut(ImportProgress)) -> Self {
        ProgressReporter {
            progress,
            total,
            finished: 0,
            file_bytes: 0,
            file_entries: 0,
            file_done: 0,
            reported: 0,
        }
    }

    fn start_file(&mut self, bytes: u64, entries: usize) {
        self.file_bytes = bytes;
        self.file_entries = entries as u64;
        self.file_done = 0;
    }

    fn entry_done(&mut self) {
        self.file_done += 1;
        let done = self.finished + self.file_bytes * self.file_done / self.file_entries.max(1);
        self.report(done);
    }

    fn finish_file(&mut self) {
        self.finished += self.file_bytes;
        self.report(self.finished);
    }

    fn report(&mut self, done: u64) {
        let step = (self.total / 100).max(1);
        if done >= self.reported + step || (done == self.total && done > self.reported) {
            self.reported = done;
            (self.progress)(ImportProgress {
                done: done as usize,
                total: self.total as usize,
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Encode, Decode)]
struct TagInfoInner {
    /// The name of the tag
    name: String,
    /// The category of the tag, e.g. "Frequency", "Heisig" (From RTK), "JLPT"
    category: Option<String>,
    /// The relevance of the tag, lower values are more relevant - can be negative
    relevance: i32,
    /// The description of the tag
    description: Option<String>,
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
    pub(crate) fn into_source_info(self, id: SourceID) -> DictionarySourceInfo {
        DictionarySourceInfo {
            id,
            title: self.title,
            revision: self.revision,
            author: self.author,
            description: self.description,
            frequency_mode: self.frequency_mode,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
struct KanjiInfoInner {
    /// The kanji character
    kanji: String,
    /// The onyomi readings of the kanji
    onyomi: Vec<String>,
    /// The kunyomi readings of the kanji
    kunyomi: Vec<String>,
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

    /// Create an instance of `KanjiInfoInner` from a yomitan `KanjiMeta`
    fn from_yomitan_kanji_meta(source: SourceID, kanji: yomitan::KanjiMeta) -> Self {
        let yomitan::KanjiMeta(character, _, frequency) = kanji;

        let mut c = KanjiInfoInner::new(character);

        if frequency.get_integer().is_some() {
            c.frequencies.push(SourcedInfo {
                info: frequency.get_integer().unwrap(),
                source_id: source,
            });
        }

        c
    }

    /// Create an instance of `KanjiInfoInner` from a yomitan `KanjiCharacter`
    fn from_yomitan_kanji(source: SourceID, kanji: KanjiCharacter) -> Self {
        let KanjiCharacter(character, onyomi, kunyomi, tags, meanings, _) = kanji;
        let mut c = KanjiInfoInner::new(character);
        onyomi.split_whitespace().for_each(|onyomi| {
            c.onyomi.push(onyomi.to_string());
        });

        kunyomi.split_whitespace().for_each(|kunyomi| {
            c.kunyomi.push(kunyomi.to_string());
        });

        tags.split_whitespace().for_each(|tag| {
            c.tags.push(SourcedInfo {
                info: tag.to_string(),
                source_id: source,
            });
        });

        meanings.into_iter().for_each(|meaning| {
            c.meanings.push(SourcedInfo {
                info: meaning.to_string(),
                source_id: source,
            });
        });

        c
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
struct TermInfoInner {
    term: String,
    definitions: Vec<SourcedInfo<TermDefinition>>,
    frequencies: Vec<SourcedInfo<TermFrequency>>,
    readings: Vec<String>,
    definition_tags: Vec<SourcedInfo<String>>,
    term_tags: Vec<SourcedInfo<String>>,
    deinflection_rules: Vec<SourcedInfo<String>>,
    // Reading paired with pitch
    pitch: Vec<(String, PitchInfo)>,
    // Reading paired with ipa
    ipa: Vec<(String, String)>,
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

    fn from_yomitan_term(source_id: SourceID, term: yomitan::Term) -> Self {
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
        let mut t = TermInfoInner::new(term_name.clone());

        // Reading field is left empty if the term is the same as the reading (i.e. we have a fully
        // kana term)
        if !maybe_reading.is_empty() {
            t.readings.push(maybe_reading);
        } else {
            t.readings.push(term_name.clone());
        }

        definition_tags
            .unwrap_or_default()
            .split_whitespace()
            .for_each(|tag| {
                t.definition_tags.push(SourcedInfo {
                    info: tag.to_string(),
                    source_id,
                });
            });

        deinflection_rules.split_whitespace().for_each(|rule| {
            t.deinflection_rules.push(SourcedInfo {
                info: rule.to_string(),
                source_id,
            });
        });

        t.sort_info.push(SourcedInfo {
            info: score,
            source_id,
        });

        definitions.into_iter().for_each(|def| {
            t.definitions.push(SourcedInfo {
                info: TermDefinition::from(def),
                source_id,
            });
        });

        // Jitendex does not list 勉強 as a word that takes する in its rules, which is where
        // deinflection looks. It says so inside the definition, in a label marked with the
        // JMdict code `vs`.
        let takes_suru = t
            .definitions
            .iter()
            .any(|definition| match &definition.info {
                TermDefinition::Complex(content) => content.has_data("code", "vs"),
                _ => false,
            });
        if takes_suru && !t.deinflection_rules.iter().any(|rule| rule.info == "vs") {
            t.deinflection_rules.push(SourcedInfo {
                info: "vs".to_string(),
                source_id,
            });
        }

        term_tags.split_whitespace().for_each(|tag| {
            t.term_tags.push(SourcedInfo {
                info: tag.to_string(),
                source_id,
            });
        });

        t
    }

    fn from_yomitan_term_meta(source_id: SourceID, term: yomitan::TermMeta) -> Self {
        // The second field is the kind of data ("freq", "pitch" or "ipa"), not a reading
        let yomitan::TermMeta(term_name, _, metadata) = term;
        let mut t = TermInfoInner::new(term_name);

        match metadata {
            yomitan::TermMetaObject::Freq(term_frequency) => {
                if let Some(value) = term_frequency.get_integer() {
                    t.frequencies.push(SourcedInfo {
                        info: TermFrequency {
                            value,
                            reading: term_frequency.get_reading().map(str::to_string),
                            // Worked out when the whole dictionary is in: see
                            // `db::mark_reading_ranks`
                            of_reading: false,
                        },
                        source_id,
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
                    t.pitch.push((pitch_data.reading.clone(), p));
                }
            }
            yomitan::TermMetaObject::Ipa(ipa_data) => {
                for transcription in ipa_data.transcriptions {
                    t.ipa.push((ipa_data.reading.clone(), transcription.ipa));
                }
            }
        };

        t
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Encode, Decode)]
struct PitchInfo {
    /// The position of the downstep. 0 indicates no downstep (and therefore 1 is character 1, etc.)
    downstep_position: u32,
    devoiced_sounds: Vec<u32>,
    nasal_sounds: Vec<u32>,
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash, Encode, Decode,
)]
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
                DetailedTermDefinition::Text { text } => TermDefinition::Simple(text),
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

impl TermDefinition {
    /// The text of this definition that "search by meaning" should find, one string per gloss.
    ///
    /// Structured content mixes the glosses with example sentences, cross references and
    /// attribution. Dictionaries built like Jitendex mark their gloss lists with
    /// `data: {"content": "glossary"}`, and for those only the list items are returned. Otherwise
    /// the whole text of the definition is one gloss.
    fn glosses(&self) -> Vec<String> {
        match self {
            TermDefinition::Simple(s) => vec![s.clone()],
            TermDefinition::Complex(c) => {
                let mut glosses = Vec::new();
                c.collect_glossary_items(false, &mut glosses);
                if glosses.is_empty() {
                    glosses.push(c.text());
                }
                glosses.retain(|gloss| !gloss.is_empty());
                glosses
            }
            TermDefinition::Image(_) | TermDefinition::Deinflection { .. } => Vec::new(),
        }
    }

    /// Convert asset paths into the format required for a DJP `Dictionary`
    fn convert_asset_paths(&mut self, dict: &DictionaryMetadata, source: SourceID) {
        match self {
            TermDefinition::Image(i) => {
                // If we have an asset in the dictionary with the same path, then we can use that.
                // No need to check for http or other paths as in those cases the get_asset_path function will return None
                if let Some(p) = dict.get_asset_path(source, &i.path) {
                    i.path = p.to_string_lossy().to_string();
                }
            }
            TermDefinition::Complex(c) => {
                c.convert_asset_paths(dict, source);
            }
            _ => (),
        }
    }
}

#[derive(
    Default,
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
struct ComplexContent {
    /// The language of the content
    lang: Option<String>,
    /// Extra data for the content.
    ///
    /// A sorted map, so that the same content always encodes to the same bytes: a definition is
    /// only stored once per dictionary, and that is decided by comparing its encoded form. A
    /// `HashMap` iterates in a different order each time it is built, and its encoding follows.
    /// Both encode as a length followed by the pairs, so older databases read back unchanged.
    data: Option<BTreeMap<String, String>>,
    /// The style of the content. Boxed, like the image below, because a `Style` is around
    /// 800 bytes and most nodes have none: unboxed, every node was 1176 bytes.
    style: Option<Box<yomitan::Style>>,
    /// The title of the content
    title: Option<String>,
    /// Type specific data
    type_data: ComplexContentType,
    /// The content
    content: Option<Box<ComplexContent>>,
    /// Any child content
    children: Option<Vec<ComplexContent>>,
    /// Unknown
    open: Option<bool>,
}

impl ComplexContent {
    /// The content and children of this node
    fn nested(&self) -> impl Iterator<Item = &ComplexContent> {
        self.content
            .iter()
            .map(|content| content.as_ref())
            .chain(self.children.iter().flat_map(|children| children.iter()))
    }

    /// All the text under this node, with single spaces between the pieces.
    ///
    /// Ruby annotations are left out, so a word with furigana reads as the word alone.
    fn text(&self) -> String {
        fn collect<'a>(node: &'a ComplexContent, pieces: &mut Vec<&'a str>) {
            match &node.type_data {
                ComplexContentType::String(s) => pieces.extend(s.split_whitespace()),
                ComplexContentType::Rt | ComplexContentType::Rp => return,
                _ => (),
            }
            for nested in node.nested() {
                collect(nested, pieces);
            }
        }
        let mut pieces = Vec::new();
        collect(self, &mut pieces);
        pieces.join(" ")
    }

    /// Whether this node or any under it has the data attribute `key` set to `value`
    fn has_data(&self, key: &str, value: &str) -> bool {
        self.data
            .as_ref()
            .and_then(|data| data.get(key))
            .is_some_and(|found| found == value)
            || self.nested().any(|nested| nested.has_data(key, value))
    }

    /// Find the lists marked as glossaries under this node and add the text of each of their
    /// items to `glosses`. `in_glossary` is whether an ancestor of this node was marked.
    fn collect_glossary_items(&self, in_glossary: bool, glosses: &mut Vec<String>) {
        let is_glossary = self
            .data
            .as_ref()
            .and_then(|data| data.get("content"))
            .is_some_and(|content| content == "glossary");
        let in_glossary = in_glossary || is_glossary;

        if in_glossary && self.type_data == ComplexContentType::ListItem {
            glosses.push(self.text());
            return;
        }
        for nested in self.nested() {
            nested.collect_glossary_items(in_glossary, glosses);
        }
    }

    fn from_string(s: &str) -> Self {
        ComplexContent {
            type_data: ComplexContentType::String(s.to_string()),
            ..Default::default()
        }
    }

    fn convert_asset_paths(&mut self, dict: &DictionaryMetadata, source: SourceID) {
        if let ComplexContentType::Image { ref mut image } = self.type_data {
            // If we have an asset in the dictionary with the same path, then we can use that.
            // No need to check for http or other paths as in those cases the get_asset_path function will return None
            if let Some(p) = dict.get_asset_path(source, &image.path) {
                image.path = p.to_string_lossy().to_string();
            }
        }

        if let Some(content) = &mut self.content {
            content.convert_asset_paths(dict, source);
        }

        if let Some(children) = &mut self.children {
            for child in children.iter_mut() {
                child.convert_asset_paths(dict, source);
            }
        }
    }
}

#[derive(
    Default,
    Debug,
    Clone,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Encode,
    Decode,
)]
enum ComplexContentType {
    String(String),
    /// The href of the link
    Link(String),
    Image {
        image: Box<DictImage>,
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
            StructuredContent::ChildContent(c) => ComplexContent {
                children: Some(c.into_iter().map(ComplexContent::from).collect()),
                ..Default::default()
            },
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
                            image: Box::new(DictImage {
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
                            }),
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

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash, Encode, Decode,
)]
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
    onyomi: Vec<String>,
    /// The kunyomi readings of the kanji
    kunyomi: Vec<String>,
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
    pub fn get_onyomi(&self) -> Vec<String> {
        self.onyomi.clone()
    }

    /// Get all kunyomi readings of the kanji
    pub fn get_kunyomi(&self) -> Vec<String> {
        self.kunyomi.clone()
    }

    /// Get all readings of the kanji, both onyomi and kunyomi
    pub fn get_readings(&self) -> Vec<String> {
        self.onyomi
            .iter()
            .chain(self.kunyomi.iter())
            .cloned()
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

    /// Create a `KanjiInfo` from `KanjiInfoInner` and a dictionary to get the source info from
    ///
    /// Anything from a source the dictionary's metadata does not list is left out. That can
    /// only happen on a read-only handle whose metadata is older than the database.
    fn from_inner(dict: &Dictionary, kanji: KanjiInfoInner) -> Result<Self, DictionaryError> {
        let meanings = kanji
            .meanings
            .into_iter()
            .filter_map(|x| {
                Some(Meaning {
                    meaning: x.info,
                    source: dict.lookup_source_info(x.source_id)?,
                })
            })
            .collect();

        let tags = dict.lookup_tags(&kanji.tags)?;

        let frequencies = kanji
            .frequencies
            .into_iter()
            .filter_map(|x| {
                Some(Frequency {
                    frequency: x.info,
                    of_reading: false,
                    source: dict.lookup_source_info(x.source_id)?,
                })
            })
            .collect();

        Ok(KanjiInfo {
            character: kanji.kanji,
            onyomi: kanji.onyomi,
            kunyomi: kanji.kunyomi,
            meanings,
            tags,
            frequencies,
        })
    }
}

/// A term in the dictionary, containing various information about it
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct TermInfo {
    /// The term itself
    pub(crate) term: String,
    /// Possible readings for the term
    pub(crate) readings: Vec<String>,
    /// Frequencies of the term
    pub(crate) frequencies: Vec<Frequency>,
    /// Definitions of the term
    pub(crate) definitions: Vec<TermMeaning>,
    /// Tags associated with the term
    pub(crate) tags: Vec<TagInfo>,
    /// Deinflection rules for the term
    pub(crate) deinflection_rules: Vec<DeinflectionRule>,
    /// Pitch information for the term
    pub(crate) pitch: Vec<Pitch>,
    /// IPA transcriptions for the term
    pub(crate) ipa: Vec<Ipa>,
    /// Set when the term was found by undoing the inflection of what was looked up
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) inflection: Option<Inflection>,
}

/// How a word that was looked up is related to the dictionary word it was traced back to
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct Inflection {
    /// The word as it was looked up: 食べました
    pub inflected: String,
    /// The dictionary form it comes from, written the way the lookup was: 食べる for 食べました,
    /// たべる for たべました
    pub base: String,
    /// The inflections on the dictionary form, in the order they were added:
    /// `["causative", "passive or potential", "negative", "past"]` for 食べさせられなかった
    pub reasons: Vec<String>,
}

impl TermInfo {
    /// How the word that was looked up was inflected, if this term was found by deinflection
    pub fn get_inflection(&self) -> Option<&Inflection> {
        self.inflection.as_ref()
    }

    /// Get the term as a string
    pub fn get_term(&self) -> &str {
        &self.term
    }

    /// Get all readings of the term
    pub fn get_readings(&self) -> Vec<String> {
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

    /// Create a `TermInfo` from `TermInfoInner` and a dictionary to get the source info from
    ///
    /// Anything from a source the dictionary's metadata does not list is left out. That can
    /// only happen on a read-only handle whose metadata is older than the database.
    fn from_inner(dict: &Dictionary, term: TermInfoInner) -> Result<Self, DictionaryError> {
        let frequencies = term
            .frequencies
            .into_iter()
            .filter_map(|x| {
                Some(Frequency {
                    frequency: x.info.value,
                    of_reading: x.info.of_reading,
                    source: dict.lookup_source_info(x.source_id)?,
                })
            })
            .collect();

        let tags = dict.lookup_tags(&term.term_tags)?;

        let deinflection_rules = term
            .deinflection_rules
            .into_iter()
            .filter_map(|x| {
                Some(DeinflectionRule {
                    rule: x.info,
                    source: dict.lookup_source_info(x.source_id)?,
                })
            })
            .collect();

        let pitch = term
            .pitch
            .into_iter()
            .map(|(reading, pitch)| Pitch {
                reading,
                downstep_position: pitch.downstep_position,
                devoiced_sounds: pitch.devoiced_sounds,
                nasal_sounds: pitch.nasal_sounds,
            })
            .collect();

        let ipa = term
            .ipa
            .into_iter()
            .map(|(reading, ipa)| Ipa { reading, ipa })
            .collect();

        // Looked up once per term, not once per definition
        let definition_tags = dict.lookup_tags(&term.definition_tags)?;

        let definitions = term
            .definitions
            .into_iter()
            .filter_map(|x| {
                let source = dict.lookup_source_info(x.source_id)?;
                Some(TermMeaning {
                    definition: x.info,
                    // A definition only carries the tags its own dictionary gave the term
                    tags: definition_tags
                        .iter()
                        .filter(|tag| tag.source.source_id == x.source_id)
                        .cloned()
                        .collect(),
                    source,
                })
            })
            .collect();

        Ok(Self {
            term: term.term,
            readings: term.readings,
            frequencies,
            definitions,
            tags,
            deinflection_rules,
            pitch,
            ipa,
            inflection: None,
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

/// Frequency information for a kanji character or term
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Frequency {
    pub(crate) frequency: u32,
    /// Set when the number is not about the term as written but about its reading written in
    /// kana: 行る (read やる) is listed with 41, which is how common やる is. See
    /// `db::mark_reading_ranks`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) of_reading: bool,
    pub(crate) source: SourceInfo,
}

/// A frequency as stored for a term
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
pub(crate) struct TermFrequency {
    pub(crate) value: u32,
    /// The reading the dictionary gave with the number, if it gave one
    pub(crate) reading: Option<String>,
    /// See `Frequency::of_reading`
    pub(crate) of_reading: bool,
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

/// Information about a kanji or term in the dictionary
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub enum Info {
    /// Information about a kanji character
    Kanji(KanjiInfo),
    /// Information about a term
    Term(TermInfo),
}

/// A dictionary term that a text is an inflected form of
pub(crate) struct Deinflected {
    pub(crate) term: String,
    /// The best rank of the term as written, if it has one
    pub(crate) frequency: Option<u32>,
    pub(crate) inflection: Inflection,
}

/// The terms `text` is an inflected form of, the likeliest first: see `Dictionary::deinflect`.
///
/// `classes_of` gives the terms written or read a given way with their word classes. A lookup
/// of one word asks the database for each; a scan has asked for all of them beforehand.
pub(crate) fn accepted_deinflections(
    text: &str,
    mut classes_of: impl FnMut(&str) -> Result<Vec<db::WordClass>, DictionaryError>,
) -> Result<Vec<Deinflected>, DictionaryError> {
    // (inflections undone, what was found)
    let mut found: Vec<(usize, Deinflected)> = Vec::new();
    for candidate in crate::deinflect::candidates(text) {
        for word in classes_of(&candidate.term)? {
            if candidate.classes.accepts(&word.class)
                && !found.iter().any(|(_, known)| known.term == word.term)
            {
                found.push((
                    candidate.reasons.len(),
                    Deinflected {
                        term: word.term,
                        frequency: word.frequency,
                        inflection: Inflection {
                            inflected: text.to_string(),
                            base: candidate.term.clone(),
                            reasons: candidate.reasons.iter().map(|r| r.to_string()).collect(),
                        },
                    },
                ));
            }
        }
    }
    // A stable sort: terms that tie stay in the order they were found
    found.sort_by_key(|(inflections, found)| (*inflections, found.frequency.unwrap_or(u32::MAX)));
    Ok(found.into_iter().map(|(_, found)| found).collect())
}

/// The result of a lookup, or nothing if it failed. The failure is logged.
fn or_nothing<T: Default>(result: Result<T, DictionaryError>) -> T {
    result.unwrap_or_else(|e| {
        tracing::error!("dictionary lookup failed: {e}");
        T::default()
    })
}

/// How common a term is, for sorting: smaller is more common.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Commonness {
    /// The best (lowest) rank any rank-based frequency dictionary gives the term as written
    Rank(u32),
    /// Only occurrence counts are known. They cannot be compared with ranks, so these terms
    /// come after the ranked ones, the highest count first.
    Occurrences(std::cmp::Reverse<u32>),
    /// No frequency dictionary has the term
    Unknown,
}

fn commonness(frequencies: &[Frequency], occurrence_based: &[SourceID]) -> Commonness {
    let is_count = |f: &&Frequency| occurrence_based.contains(&f.source.source_id);
    let ranks = || frequencies.iter().filter(|f| !is_count(f));
    // The rank of the term as written. The rank of its reading only counts if there is no other.
    let rank = ranks()
        .filter(|f| !f.of_reading)
        .map(|f| f.frequency)
        .min()
        .or_else(|| ranks().map(|f| f.frequency).min());
    let occurrences = frequencies
        .iter()
        .filter(is_count)
        .map(|f| f.frequency)
        .max();
    match (rank, occurrences) {
        (Some(rank), _) => Commonness::Rank(rank),
        (None, Some(count)) => Commonness::Occurrences(std::cmp::Reverse(count)),
        (None, None) => Commonness::Unknown,
    }
}

/// Order the rows a full-text search matched and return the terms (or kanji) they belong to,
/// best first and without duplicates.
///
/// `hits` arrive in bm25 order, which only knows about the text: a rare word whose whole gloss
/// is `dog` and the everyday word for dog score the same. So the order is decided by:
///
/// 1. how well the gloss matches: the gloss is exactly what was searched for, then the gloss
///    contains the words as typed, then the gloss only matches through stemming (`dog` also
///    finds `dogged`),
/// 2. how common the term is (lowest frequency value first, terms without one last),
/// 3. the bm25 order.
fn rank_meaning_hits(query: &str, hits: Vec<db::MeaningHit>, limit: usize) -> Vec<String> {
    let query = index_text(query);
    let query_words = words(&query);

    let mut ranked: Vec<(u8, u32, usize, String)> = hits
        .into_iter()
        .enumerate()
        .map(|(position, hit)| {
            let match_quality = if hit.text == query {
                0
            } else if query_words
                .iter()
                .all(|word| words(&hit.text).contains(word))
            {
                1
            } else {
                2
            };
            let frequency = hit.frequency.unwrap_or(u32::MAX);
            (match_quality, frequency, position, hit.key)
        })
        .collect();
    ranked.sort();

    // A term can match through several glosses, keep its best position
    let mut seen = std::collections::HashSet::new();
    ranked
        .into_iter()
        .map(|(_, _, _, key)| key)
        .filter(|key| seen.insert(key.clone()))
        .take(limit)
        .collect()
}

/// Split text into words the same way the search index does: on anything that is not a letter
/// or a digit
fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect()
}

/// The form of a gloss that goes into the search index, and that a search is compared with.
///
/// It is the gloss in lowercase, without anything in brackets and without the `to` of an
/// English infinitive: `Dog (Canis lupus familiaris)` is indexed as `dog` and `to eat` as `eat`.
///
/// bm25 scores a match lower the longer its text is. With the notes left in, the main sense of
/// 水, `water (esp. cool or cold)`, ranked 1446th of the 2103 glosses that mention water, far
/// behind `water toxemia`. The cost is that words inside brackets cannot be searched for.
fn index_text(gloss: &str) -> String {
    let mut depth = 0usize;
    let without_brackets: String = gloss
        .chars()
        .filter(|c| {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    return false;
                }
                _ => (),
            }
            depth == 0
        })
        .collect();
    let lowercase = without_brackets.to_lowercase();
    let mut words: Vec<&str> = lowercase.split_whitespace().collect();
    if words.len() > 1 && words[0] == "to" {
        words.remove(0);
    }
    if words.is_empty() {
        // The whole gloss was in brackets, keep it as it is
        return gloss.to_lowercase();
    }
    words.join(" ")
}
