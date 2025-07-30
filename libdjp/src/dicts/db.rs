use rusqlite::Connection;

use super::{DictionaryError, KanjiInfoInner, SourceID, TagInfoIndex, TagInfoInner, TermInfoInner};

/// Initialize the database with the necessary tables
pub(crate) fn init_database(conn: &Connection) -> Result<(), DictionaryError> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS Kanji (
            kanji TEXT PRIMARY KEY NOT NULL,
            data BLOB NOT NULL
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS Terms (
            term TEXT PRIMARY KEY NOT NULL,
            data BLOB NOT NULL
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS Tags (
            tag TEXT NOT NULL,
            sourceid INTEGER NOT NULL,
            data BLOB NOT NULL
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS KanjiByMeaning (
            meaning TEXT NOT NULL,
            data BLOB NOT NULL
            )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS KanjiByReading (
            reading TEXT NOT NULL,
            data BLOB NOT NULL
            )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermByMeaning (
            meaning TEXT NOT NULL,
            data BLOB NOT NULL
            )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermByReading (
            reading TEXT NOT NULL,
            data BLOB NOT NULL
            )",
        (),
    )?;

    Ok(())
}

/// Get a kanji entry from the database by its kanji character.
pub(crate) fn get_kanji(
    conn: &Connection,
    kanji: &str,
) -> Result<Option<KanjiInfoInner>, DictionaryError> {
    let mut stmt = conn.prepare("SELECT data FROM Kanji WHERE kanji = ?")?;
    let mut rows = stmt.query([kanji])?;
    if let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let kanji_info = KanjiInfoInner::from_binary(&data);
        Ok(Some(kanji_info))
    } else {
        Ok(None)
    }
}

/// Get all kanji entries from the database that have the provided reading.
///
/// The reading is expected to be in hiragana.
pub(crate) fn get_kanji_with_reading(
    conn: &Connection,
    reading: &str,
) -> Result<Vec<KanjiInfoInner>, DictionaryError> {
    let mut results = Vec::new();
    let mut stmt = conn.prepare("SELECT data FROM KanjiByReading WHERE reading = ?")?;
    let mut rows = stmt.query([reading])?;
    while let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let kanji = Vec::<String>::from_binary(&data);
        for k in kanji {
            let mut stmt = conn.prepare("SELECT data FROM Kanji WHERE kanji = ?")?;
            let mut kanji_rows = stmt.query([k])?;
            while let Some(kanji_row) = kanji_rows.next()? {
                let kanji_data: Vec<u8> = kanji_row.get(0)?;
                let kanji_info = KanjiInfoInner::from_binary(&kanji_data);
                results.push(kanji_info);
            }
        }
    }

    Ok(results)
}

/// Get all kanji entries from the database that have the provided meaning.
///
/// It's expected that the meaning is already prepared for indexing
pub(crate) fn get_kanji_with_meaning(
    conn: &Connection,
    meaning: &str,
) -> Result<Vec<KanjiInfoInner>, DictionaryError> {
    let mut results = Vec::new();

    let mut stmt = conn.prepare("SELECT data FROM KanjiByMeaning WHERE meaning = ?")?;
    let mut rows = stmt.query([meaning])?;
    while let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let kanji = Vec::<String>::from_binary(&data);
        for k in kanji {
            let mut stmt = conn.prepare("SELECT data FROM Kanji WHERE kanji = ?")?;
            let mut kanji_rows = stmt.query([k])?;
            while let Some(kanji_row) = kanji_rows.next()? {
                let kanji_data: Vec<u8> = kanji_row.get(0)?;
                let kanji_info = KanjiInfoInner::from_binary(&kanji_data);
                results.push(kanji_info);
            }
        }
    }

    Ok(results)
}

/// Get a term entry from the database.
pub(crate) fn get_term(
    conn: &Connection,
    kanji: &str,
) -> Result<Option<TermInfoInner>, DictionaryError> {
    let mut stmt = conn.prepare("SELECT data FROM Terms WHERE term = ?")?;
    let mut rows = stmt.query([kanji])?;
    if let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let term_info = TermInfoInner::from_binary(&data);
        Ok(Some(term_info))
    } else {
        Ok(None)
    }
}

/// Get all term entries from the database that have the provided reading.
///
/// The reading is expected to be in hiragana.
pub(crate) fn get_term_with_reading(
    conn: &Connection,
    reading: &str,
) -> Result<Vec<TermInfoInner>, DictionaryError> {
    let mut results = Vec::new();
    let mut stmt = conn.prepare("SELECT data FROM TermByReading WHERE reading = ?")?;
    let mut rows = stmt.query([reading])?;
    while let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let term = Vec::<String>::from_binary(&data);
        for t in term {
            let mut stmt = conn.prepare("SELECT data FROM Terms WHERE term = ?")?;
            let mut term_rows = stmt.query([t])?;
            while let Some(term_row) = term_rows.next()? {
                let term_data: Vec<u8> = term_row.get(0)?;
                let term_info = TermInfoInner::from_binary(&term_data);
                results.push(term_info);
            }
        }
    }

    Ok(results)
}

/// Get all term entries from the database that have the provided meaning.
///
/// It's expected that the meaning is already prepared for indexing
pub(crate) fn get_term_with_meaning(
    conn: &Connection,
    meaning: &str,
) -> Result<Vec<TermInfoInner>, DictionaryError> {
    let mut results = Vec::new();

    let mut stmt = conn.prepare("SELECT data FROM TermByMeaning WHERE meaning = ?")?;
    let mut rows = stmt.query([meaning])?;
    while let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let term = Vec::<String>::from_binary(&data);
        for k in term {
            let mut stmt = conn.prepare("SELECT data FROM Terms WHERE term = ?")?;
            let mut term_rows = stmt.query([k])?;
            while let Some(term_row) = term_rows.next()? {
                let term_data: Vec<u8> = term_row.get(0)?;
                let term_info = TermInfoInner::from_binary(&term_data);
                results.push(term_info);
            }
        }
    }

    Ok(results)
}

/// Get a tag entry from the database by its source ID and tag name.
pub(crate) fn get_tag(
    conn: &Connection,
    source_id: SourceID,
    tag: &str,
) -> Result<Option<TagInfoInner>, DictionaryError> {
    let mut stmt = conn.prepare("SELECT data FROM Tags WHERE sourceid = ? AND tag = ?")?;
    let mut rows = stmt.query((source_id.0, tag))?;
    if let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(0)?;
        let tag_info = TagInfoInner::from_binary(&data);
        Ok(Some(tag_info))
    } else {
        Ok(None)
    }
}

pub(crate) fn add_tag(
    conn: &Connection,
    source_id: SourceID,
    tag: TagInfoInner,
) -> Result<(), DictionaryError> {
    let tag_data = tag.to_binary();
    conn.execute(
        "INSERT OR REPLACE INTO Tags (tag, sourceid, data) VALUES (?, ?, ?)",
        (tag.name, source_id.0, tag_data),
    )?;
    Ok(())
}

pub(crate) fn remove_tags_by_source_id(
    conn: &Connection,
    source_id: SourceID,
) -> Result<(), DictionaryError> {
    conn.execute("DELETE FROM Tags WHERE sourceid = ?", [source_id.0])?;
    Ok(())
}

/// Inserts or updates a kanji entry in the database.
pub(crate) fn merge_kanji(
    conn: &Connection,
    new_data: KanjiInfoInner,
) -> Result<(), DictionaryError> {
    let kanji = new_data.kanji.clone();

    let existing_kanji = get_kanji(&conn, &kanji)?;

    let new_data = match existing_kanji {
        Some(mut existing) => {
            // Merge the existing data with the new data
            existing.merge(new_data);
            existing.to_binary()
        }
        None => new_data.to_binary(),
    };

    conn.execute(
        "INSERT OR REPLACE INTO Kanji (kanji, data) VALUES (?, ?)",
        (kanji, new_data),
    )?;

    Ok(())
}

/// Inserts or updates a term entry in the database.
pub(crate) fn merge_term(
    conn: &Connection,
    new_data: TermInfoInner,
) -> Result<(), DictionaryError> {
    let term = new_data.term.clone();

    let existing_term = get_term(&conn, &term)?;

    let new_data = match existing_term {
        Some(mut existing) => {
            // Merge the existing data with the new data
            existing.merge(new_data);
            existing.to_binary()
        }
        None => new_data.to_binary(),
    };

    conn.execute(
        "INSERT OR REPLACE INTO Terms (term, data) VALUES (?, ?)",
        (term, new_data),
    )?;

    Ok(())
}

pub(crate) enum IndexType {
    KanjiByMeaning,
    KanjiByReading,
    TermByMeaning,
    TermByReading,
}
/// Inserts or updates an index in the database
pub(crate) fn merge_index(
    conn: &Connection,
    index_type: IndexType,
    key: &str,
    data: Vec<String>,
) -> Result<(), DictionaryError> {
    let table_name = match index_type {
        IndexType::KanjiByMeaning => "KanjiByMeaning",
        IndexType::KanjiByReading => "KanjiByReading",
        IndexType::TermByMeaning => "TermByMeaning",
        IndexType::TermByReading => "TermByReading",
    };

    let mut existing_data = match index_type {
        IndexType::TermByReading | IndexType::KanjiByReading => {
            let mut stmt = conn.prepare(&format!(
                "SELECT data FROM {} WHERE reading = ?",
                table_name
            ))?;
            let mut rows = stmt.query([key])?;
            if let Some(row) = rows.next()? {
                let data: Vec<u8> = row.get(0)?;
                Vec::<String>::from_binary(&data)
            } else {
                Vec::new()
            }
        }
        IndexType::TermByMeaning | IndexType::KanjiByMeaning => {
            let mut stmt = conn.prepare(&format!(
                "SELECT data FROM {} WHERE meaning = ?",
                table_name
            ))?;
            let mut rows = stmt.query([key])?;
            if let Some(row) = rows.next()? {
                let data: Vec<u8> = row.get(0)?;
                Vec::<String>::from_binary(&data)
            } else {
                Vec::new()
            }
        }
    };

    existing_data.extend(data);
    let new_data = existing_data.to_binary();

    match index_type {
        IndexType::KanjiByMeaning | IndexType::TermByMeaning => {
            conn.execute(
                &format!(
                    "INSERT OR REPLACE INTO {} (meaning, data) VALUES (?, ?)",
                    table_name
                ),
                (key, new_data),
            )?;
        }
        IndexType::KanjiByReading | IndexType::TermByReading => {
            conn.execute(
                &format!(
                    "INSERT OR REPLACE INTO {} (reading, data) VALUES (?, ?)",
                    table_name
                ),
                (key, new_data),
            )?;
        }
    }

    Ok(())
}

pub(crate) fn clear_all_indexes(conn: &Connection) -> Result<(), DictionaryError> {
    conn.execute("DELETE FROM KanjiByMeaning", [])?;
    conn.execute("DELETE FROM KanjiByReading", [])?;
    conn.execute("DELETE FROM TermByMeaning", [])?;
    conn.execute("DELETE FROM TermByReading", [])?;
    Ok(())
}

const BINCODE_CONFIGURATION: bincode::config::Configuration = bincode::config::standard()
    .with_little_endian()
    .with_variable_int_encoding();

/// A trait for types that can be converted to and from sled's byte representation before being
/// stored and retrieved from the database.
pub(crate) trait BinaryType {
    fn from_binary(value: &[u8]) -> Self;
    fn to_binary(&self) -> Vec<u8>;
}

// Macro to implement BinaryType for a given type $T
macro_rules! impl_binary_type {
    ($T:ty) => {
        impl BinaryType for $T {
            fn from_binary(value: &[u8]) -> Self {
                bincode::decode_from_slice(value, BINCODE_CONFIGURATION)
                    .expect(concat!("Failed to decode ", stringify!($T)))
                    .0
            }

            fn to_binary(&self) -> Vec<u8> {
                bincode::encode_to_vec(self, BINCODE_CONFIGURATION)
                    .expect(concat!("Failed to encode ", stringify!($T)))
            }
        }
    };
}

impl_binary_type!(String);
impl_binary_type!(SourceID);
impl_binary_type!(TagInfoInner);
impl_binary_type!(KanjiInfoInner);
impl_binary_type!(TermInfoInner);
impl_binary_type!(TagInfoIndex);
impl_binary_type!(Vec<String>);
