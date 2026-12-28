use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, types::FromSql};

use super::{
    DictionaryError, KanjiInfoInner, SourceID, TagInfoInner, TermInfoInner, source::SourcedInfo,
};

/// The schema version this build reads and writes, stored in `PRAGMA user_version`.
///
/// Each migration below moves the database up by one version, so the version is simply the
/// number of migrations that have been applied.
pub(crate) const SCHEMA_VERSION: i64 = 3;

/// How many prepared statements a connection keeps. A term lookup alone uses eleven, an import
/// about twenty, and rusqlite's default of 16 would have them evicting each other.
const STATEMENT_CACHE_CAPACITY: usize = 64;

/// Settings applied to every connection. None of these are stored in the database file apart
/// from the journal mode, so they have to be set each time a connection is opened.
pub(crate) fn configure_connection(
    conn: &Connection,
    read_only: bool,
) -> Result<(), DictionaryError> {
    conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE_CAPACITY);
    // Wait for a lock rather than failing: the desktop app and djpserver share one database file
    conn.busy_timeout(Duration::from_secs(5))?;
    // The page cache, in KiB (the default is 2 MiB). It is a limit, not an allocation: a
    // connection only uses what it has read.
    //
    // 64 MiB keeps the index pages an import touches in memory. A reader gets 256 MiB: with 64,
    // a sample of 5,000 terms did not fit, and a profile of 8 reading threads showed 28% of
    // their time in `pread`, fetching pages back from the operating system. With 256 MiB one
    // thread does 77,000 exact lookups a second instead of 60,000, and 12 threads 296,000
    // instead of 133,000.
    let cache_kib = if read_only { 256 * 1024 } else { 64 * 1024 };
    conn.pragma_update(None, "cache_size", -cache_kib)?;
    if !read_only {
        // WAL: readers see a consistent snapshot while a writer is active, so lookups keep
        // working during an import
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // With WAL, NORMAL only syncs at checkpoints. A power cut can lose the last commit but
        // cannot corrupt the database, and a lost import can simply be repeated
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        // An import writes the whole dictionary to the WAL file before it is copied into the
        // database. Without a limit the file stays that size (over 1 GiB) until the app closes.
        conn.pragma_update(None, "journal_size_limit", 64 * 1024 * 1024)?;
    }
    Ok(())
}

/// SQLite ignores `FOREIGN KEY ... ON DELETE CASCADE` unless this is switched on per connection.
///
/// It is separate from `configure_connection` because it has to be off while a migration
/// rebuilds tables.
pub(crate) fn enable_foreign_keys(conn: &Connection) -> Result<(), DictionaryError> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

pub(crate) fn schema_version(conn: &Connection) -> Result<i64, DictionaryError> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

/// Create the tables, or upgrade the tables of an older version in place.
///
/// All outstanding migrations run in one transaction together with the version bump, so a
/// database is never left half way between two versions. A database written before versions
/// were tracked reports version 0 and already has the v1 tables, for which `create_schema_v1`
/// is a no-op.
pub(crate) fn init_database(conn: &mut Connection) -> Result<(), DictionaryError> {
    // The usual case: nothing to do, and nothing is written
    if schema_version(conn)? == SCHEMA_VERSION {
        return Ok(());
    }

    // Take the write lock before looking at the version again. The desktop app and djpserver
    // share the file, and the other one may be half way through this same upgrade.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = schema_version(&tx)?;
    if version > SCHEMA_VERSION {
        return Err(DictionaryError::Other(format!(
            "the dictionary database is version {version}, but this build only understands up to version {SCHEMA_VERSION}"
        )));
    }
    if version < 1 {
        create_schema_v1(&tx)?;
    }
    if version < 2 {
        tracing::info!("Upgrading the dictionary database to schema version 2");
        migrate_to_v2(&tx)?;
    }
    if version < 3 {
        tracing::info!("Upgrading the dictionary database to schema version 3");
        migrate_to_v3(&tx)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;

    if version < 2 {
        // The rebuilt tables leave the pages of the old ones unused inside the file. VACUUM
        // hands them back; it cannot run inside a transaction, and nothing is lost if it fails.
        if let Err(e) = conn.execute_batch("VACUUM") {
            tracing::warn!("Could not compact the database after the upgrade: {e}");
        }
    }

    Ok(())
}

/// Version 1: the original normalised layout
pub(super) fn create_schema_v1(conn: &Connection) -> Result<(), DictionaryError> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS Kanji (
            kanji TEXT PRIMARY KEY NOT NULL
        )",
        (),
    )?;

    // KanjiMeanings: kanji <-> meaning (one kanji, many meanings, with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS KanjiMeanings (
            kanji TEXT NOT NULL,
            meaning TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (kanji, meaning, source_id),
            FOREIGN KEY (kanji) REFERENCES Kanji(kanji) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_kanji_meanings_meaning ON KanjiMeanings(meaning)",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_kanji_meanings_kanji ON KanjiMeanings(kanji)",
        (),
    )?;

    // KanjiTags: kanji <-> tag (one kanji, many tags, with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS KanjiTags (
            kanji TEXT NOT NULL,
            tag TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (kanji, tag, source_id),
            FOREIGN KEY (kanji) REFERENCES Kanji(kanji) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_kanji_tags_kanji ON KanjiTags(kanji)",
        (),
    )?;

    // KanjiFrequencies: kanji <-> frequency (one kanji, many frequencies, with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS KanjiFrequencies (
            kanji TEXT NOT NULL,
            frequency INTEGER NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (kanji, source_id),
            FOREIGN KEY (kanji) REFERENCES Kanji(kanji) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_kanji_frequencies_kanji ON KanjiFrequencies(kanji)",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS Terms (
            term TEXT PRIMARY KEY NOT NULL
        )",
        (),
    )?;

    // TermDefinitions: term <-> definition (with type, value, source_id)
    // type: string ("Simple", "Image", "Deinflection", "Complex")
    // value: serialized JSON/bincode
    // simple_index: lowercase string for searching Simple definitions, NULL otherwise
    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermDefinitions (
            term TEXT NOT NULL,
            def_type TEXT NOT NULL,
            value BLOB NOT NULL,
            source_id INTEGER NOT NULL,
            simple_index TEXT,
            PRIMARY KEY (term, def_type, value, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_definitions_term ON TermDefinitions(term)",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_definitions_simple_index ON TermDefinitions(simple_index)",
        (),
    )?;

    // TermFrequencies: term <-> frequency (with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermFrequencies (
            term TEXT NOT NULL,
            frequency INTEGER NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, frequency, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_frequencies_term ON TermFrequencies(term)",
        (),
    )?;

    // TermTags: term <-> tag (with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermTags (
            term TEXT NOT NULL,
            tag TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, tag, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_tags_term ON TermTags(term)",
        (),
    )?;

    // DefinitionTags: term <-> tag (for definition tags, with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS DefinitionTags (
            term TEXT NOT NULL,
            tag TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, tag, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_definition_tags_term ON DefinitionTags(term)",
        (),
    )?;

    // DeinflectionRules: term <-> rule (with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS DeinflectionRules (
            term TEXT NOT NULL,
            rule TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, rule, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_deinflection_rules_term ON DeinflectionRules(term)",
        (),
    )?;

    // Pitch: term <-> reading <-> pitch info (downstep, devoiced, nasal)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermPitch (
            term TEXT NOT NULL,
            reading TEXT NOT NULL,
            downstep_position INTEGER,
            devoiced_sounds TEXT,
            nasal_sounds TEXT,
            PRIMARY KEY (term, reading),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_pitch_term ON TermPitch(term)",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_pitch_reading ON TermPitch(reading)",
        (),
    )?;

    // IPA: term <-> reading <-> ipa string
    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermIpa (
            term TEXT NOT NULL,
            reading TEXT NOT NULL,
            ipa TEXT NOT NULL,
            PRIMARY KEY (term, reading, ipa),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_ipa_term ON TermIpa(term)",
        (),
    )?;

    // SortInfo: term <-> sort value (with source_id)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermSortInfo (
            term TEXT NOT NULL,
            sort_value INTEGER NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, sort_value, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_sort_info_term ON TermSortInfo(term)",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS Tags (
            tag TEXT NOT NULL,
            sourceid INTEGER NOT NULL,
            data BLOB NOT NULL
        );",
        (),
    )?;
    conn.execute("CREATE INDEX IF NOT EXISTS idx_tags_tag ON Tags(tag)", ())?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS KanjiReadings (
            kanji TEXT NOT NULL,
            reading TEXT NOT NULL,
            reading_type TEXT NOT NULL,
            PRIMARY KEY (kanji, reading, reading_type),
            FOREIGN KEY (kanji) REFERENCES Kanji(kanji) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_kanji_readings_reading ON KanjiReadings(reading)",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_kanji_readings_kanji ON KanjiReadings(kanji)",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS TermReadings (
            term TEXT NOT NULL,
            reading TEXT NOT NULL,
            PRIMARY KEY (term, reading),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        )",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_readings_reading ON TermReadings(reading)",
        (),
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_term_readings_term ON TermReadings(term)",
        (),
    )?;

    Ok(())
}

/// Version 2:
///
/// - `TermReadings`, `KanjiReadings`, `TermPitch` and `TermIpa` gain a `source_id`, so that
///   everything a dictionary contributed can be removed again.
/// - `TermPitch` allows several pitch patterns for one reading. The old primary key of
///   `(term, reading)` kept only the first.
/// - `TermDefinitions` gets an integer primary key. The old key contained the definition blob,
///   which made SQLite store every definition twice (once in the table, once in the key's index).
/// - `Tags` gets a primary key. Without one `INSERT OR REPLACE` never replaced anything, and the
///   table collected one row per use of a tag.
/// - Indexes on a column that is already the first column of the table's primary key are dropped.
/// - The FTS5 tables behind "search by meaning" are added and filled.
///
/// The old tables are renamed, copied into the new layout and dropped. SQLite cannot change a
/// primary key in place.
fn migrate_to_v2(conn: &Connection) -> Result<(), DictionaryError> {
    conn.execute_batch(
        "
        ALTER TABLE Tags RENAME TO Tags_old;
        CREATE TABLE Tags (
            tag TEXT NOT NULL,
            sourceid INTEGER NOT NULL,
            data BLOB NOT NULL,
            PRIMARY KEY (sourceid, tag)
        );
        -- Of the duplicates the longest row wins: a real tag bank entry has a category and a
        -- description, a placeholder has neither
        INSERT OR REPLACE INTO Tags (tag, sourceid, data)
            SELECT tag, sourceid, data FROM Tags_old ORDER BY length(data), rowid DESC;
        DROP TABLE Tags_old;

        ALTER TABLE TermReadings RENAME TO TermReadings_old;
        CREATE TABLE TermReadings (
            term TEXT NOT NULL,
            reading TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, reading, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        );
        -- The old table did not record where a reading came from. Readings were only ever written
        -- by term bank entries, and each of those also wrote a TermSortInfo row with its source, so
        -- a reading is attributed to every source that has an entry for the term.
        INSERT OR IGNORE INTO TermReadings (term, reading, source_id)
            SELECT r.term, r.reading, s.source_id
            FROM TermReadings_old r JOIN TermSortInfo s ON s.term = r.term;
        INSERT OR IGNORE INTO TermReadings (term, reading, source_id)
            SELECT term, reading, 0 FROM TermReadings_old
            WHERE term NOT IN (SELECT term FROM TermSortInfo);
        DROP TABLE TermReadings_old;
        CREATE INDEX idx_term_readings_reading ON TermReadings(reading, term);

        ALTER TABLE KanjiReadings RENAME TO KanjiReadings_old;
        CREATE TABLE KanjiReadings (
            kanji TEXT NOT NULL,
            reading TEXT NOT NULL,
            reading_type TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (kanji, reading, reading_type, source_id),
            FOREIGN KEY (kanji) REFERENCES Kanji(kanji) ON DELETE CASCADE
        );
        -- As above: attributed to every source that has meanings or tags for the kanji
        INSERT OR IGNORE INTO KanjiReadings (kanji, reading, reading_type, source_id)
            SELECT r.kanji, r.reading, r.reading_type, s.source_id
            FROM KanjiReadings_old r JOIN (
                SELECT kanji, source_id FROM KanjiMeanings
                UNION SELECT kanji, source_id FROM KanjiTags
            ) s ON s.kanji = r.kanji;
        INSERT OR IGNORE INTO KanjiReadings (kanji, reading, reading_type, source_id)
            SELECT kanji, reading, reading_type, 0 FROM KanjiReadings_old
            WHERE kanji NOT IN (SELECT kanji FROM KanjiReadings);
        DROP TABLE KanjiReadings_old;
        CREATE INDEX idx_kanji_readings_reading ON KanjiReadings(reading, kanji);

        -- Pitch and IPA come from dictionaries that wrote no other sourced rows, so there is
        -- nothing to work their source out from. Existing rows get source 0 (unknown) and stay
        -- until the term itself goes, which is what happened to them before.
        ALTER TABLE TermPitch RENAME TO TermPitch_old;
        CREATE TABLE TermPitch (
            term TEXT NOT NULL,
            reading TEXT NOT NULL,
            downstep_position INTEGER,
            devoiced_sounds TEXT,
            nasal_sounds TEXT,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, reading, downstep_position, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        );
        INSERT INTO TermPitch
            SELECT term, reading, downstep_position, devoiced_sounds, nasal_sounds, 0
            FROM TermPitch_old;
        DROP TABLE TermPitch_old;

        ALTER TABLE TermIpa RENAME TO TermIpa_old;
        CREATE TABLE TermIpa (
            term TEXT NOT NULL,
            reading TEXT NOT NULL,
            ipa TEXT NOT NULL,
            source_id INTEGER NOT NULL,
            PRIMARY KEY (term, reading, ipa, source_id),
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        );
        INSERT INTO TermIpa SELECT term, reading, ipa, 0 FROM TermIpa_old;
        DROP TABLE TermIpa_old;

        ALTER TABLE TermDefinitions RENAME TO TermDefinitions_old;
        CREATE TABLE TermDefinitions (
            id INTEGER PRIMARY KEY,
            term TEXT NOT NULL,
            def_type TEXT NOT NULL,
            value BLOB NOT NULL,
            source_id INTEGER NOT NULL,
            FOREIGN KEY (term) REFERENCES Terms(term) ON DELETE CASCADE
        );
        INSERT INTO TermDefinitions (term, def_type, value, source_id)
            SELECT term, def_type, value, source_id FROM TermDefinitions_old ORDER BY rowid;
        DROP TABLE TermDefinitions_old;
        CREATE INDEX idx_term_definitions_term ON TermDefinitions(term);

        -- Each of these duplicated the first column of its table's primary key
        DROP INDEX IF EXISTS idx_kanji_meanings_kanji;
        DROP INDEX IF EXISTS idx_kanji_tags_kanji;
        DROP INDEX IF EXISTS idx_kanji_frequencies_kanji;
        DROP INDEX IF EXISTS idx_term_frequencies_term;
        DROP INDEX IF EXISTS idx_term_tags_term;
        DROP INDEX IF EXISTS idx_definition_tags_term;
        DROP INDEX IF EXISTS idx_deinflection_rules_term;
        DROP INDEX IF EXISTS idx_term_sort_info_term;
        -- Meanings are now searched through the FTS tables
        DROP INDEX IF EXISTS idx_kanji_meanings_meaning;

        -- One row per gloss, holding the gloss as `index_text` reduces it. `porter` stems
        -- English, so 'eating' finds 'to eat'. `unicode61` splits on anything that is not a
        -- letter or digit and folds case and diacritics.
        CREATE VIRTUAL TABLE TermMeaningIndex USING fts5(
            term UNINDEXED,
            source_id UNINDEXED,
            text,
            tokenize = 'porter unicode61'
        );
        CREATE VIRTUAL TABLE KanjiMeaningIndex USING fts5(
            kanji UNINDEXED,
            source_id UNINDEXED,
            text,
            tokenize = 'porter unicode61'
        );
        ",
    )?;

    // Fill the search indexes from the existing rows. The term glosses are inside bincode
    // blobs, so this is done from Rust.
    let mut select =
        conn.prepare("SELECT kanji, source_id, meaning FROM KanjiMeanings ORDER BY rowid")?;
    let mut insert = conn.prepare(INSERT_KANJI_MEANING)?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let kanji: String = row.get(0)?;
        let source_id: u16 = row.get(1)?;
        let meaning: String = row.get(2)?;
        insert.execute((kanji, source_id, super::index_text(&meaning)))?;
    }

    let mut select =
        conn.prepare("SELECT term, value, source_id FROM TermDefinitions ORDER BY id")?;
    let mut insert = conn.prepare(INSERT_TERM_MEANING)?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let term: String = row.get(0)?;
        let value: Vec<u8> = row.get(1)?;
        let source_id: u16 = row.get(2)?;
        for gloss in decode_definition(&value)?.glosses() {
            insert.execute((&term, source_id, super::index_text(&gloss)))?;
        }
    }

    Ok(())
}

const INSERT_TERM_MEANING: &str =
    "INSERT INTO TermMeaningIndex (term, source_id, text) VALUES (?, ?, ?)";
const INSERT_KANJI_MEANING: &str =
    "INSERT INTO KanjiMeaningIndex (kanji, source_id, text) VALUES (?, ?, ?)";

fn decode_definition(value: &[u8]) -> Result<super::TermDefinition, DictionaryError> {
    Ok(bincode::decode_from_slice(value, BINCODE_CONFIGURATION)
        .map_err(|_| DictionaryError::BincodeError)?
        .0)
}

/// Run a query that takes one text parameter and collect its rows.
///
/// The statement is compiled once per connection and reused from rusqlite's statement cache.
fn query_all<T>(
    conn: &Connection,
    sql: &str,
    key: &str,
    map: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>, DictionaryError> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map([key], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Read a row of `(value, source_id)`
fn sourced<T: FromSql>(row: &rusqlite::Row) -> rusqlite::Result<SourcedInfo<T>> {
    sourced_at(row, 0)
}

/// Read `(value, source_id)` from the two columns starting at `column`
fn sourced_at<T: FromSql>(row: &rusqlite::Row, column: usize) -> rusqlite::Result<SourcedInfo<T>> {
    Ok(SourcedInfo {
        info: row.get(column)?,
        source_id: SourceID(row.get(column + 1)?),
    })
}

/// Read a term's frequency from the four `TermFrequencies` columns starting at `column`
fn term_frequency_at(
    row: &rusqlite::Row,
    column: usize,
) -> rusqlite::Result<SourcedInfo<super::TermFrequency>> {
    Ok(SourcedInfo {
        info: super::TermFrequency {
            value: row.get(column)?,
            reading: row.get(column + 1)?,
            of_reading: row.get(column + 2)?,
        },
        source_id: SourceID(row.get(column + 3)?),
    })
}

/// Read `(reading, pitch)` from the four `TermPitch` columns starting at `column`
fn pitch_at(row: &rusqlite::Row, column: usize) -> rusqlite::Result<(String, super::PitchInfo)> {
    let reading: String = row.get(column)?;
    let downstep_position: Option<u32> = row.get(column + 1)?;
    let devoiced_sounds: Option<String> = row.get(column + 2)?;
    let nasal_sounds: Option<String> = row.get(column + 3)?;
    let positions = |s: Option<String>| -> Vec<u32> {
        s.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .filter_map(|s| s.parse::<u32>().ok())
            .collect()
    };
    Ok((
        reading,
        super::PitchInfo {
            downstep_position: downstep_position.unwrap_or(0),
            devoiced_sounds: positions(devoiced_sounds),
            nasal_sounds: positions(nasal_sounds),
        },
    ))
}

/// Get a kanji entry from the database by its kanji character, reconstructing from normalized tables.
///
/// Rows come back in the order they were inserted, so the first meaning listed by a dictionary
/// stays first.
pub(crate) fn get_kanji(
    conn: &Connection,
    kanji: &str,
) -> Result<Option<KanjiInfoInner>, DictionaryError> {
    let exists = conn
        .prepare_cached("SELECT 1 FROM Kanji WHERE kanji = ?")?
        .exists([kanji])?;
    if !exists {
        return Ok(None);
    }

    // The same reading from two dictionaries is only listed once
    let readings = |reading_type: &'static str| -> Result<Vec<String>, DictionaryError> {
        let mut stmt = conn.prepare_cached(
            "SELECT reading FROM KanjiReadings WHERE kanji = ? AND reading_type = ?
             GROUP BY reading ORDER BY MIN(rowid)",
        )?;
        let rows = stmt.query_map((kanji, reading_type), |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    };

    Ok(Some(KanjiInfoInner {
        kanji: kanji.to_string(),
        onyomi: readings("onyomi")?,
        kunyomi: readings("kunyomi")?,
        tags: query_all(
            conn,
            "SELECT tag, source_id FROM KanjiTags WHERE kanji = ? ORDER BY rowid",
            kanji,
            sourced,
        )?,
        meanings: query_all(
            conn,
            "SELECT meaning, source_id FROM KanjiMeanings WHERE kanji = ? ORDER BY rowid",
            kanji,
            sourced,
        )?,
        frequencies: query_all(
            conn,
            "SELECT frequency, source_id FROM KanjiFrequencies WHERE kanji = ? ORDER BY rowid",
            kanji,
            sourced,
        )?,
    }))
}

/// Get all kanji entries from the database that have the provided reading.
///
/// The reading is expected to be in hiragana. Its katakana form is matched as well, because
/// dictionaries write onyomi in katakana.
pub(crate) fn get_kanji_with_reading(
    conn: &Connection,
    reading: &str,
) -> Result<Vec<KanjiInfoInner>, DictionaryError> {
    let katakana = crate::utils::hiragana_to_katakana_str(reading);
    let kanji: Vec<String> = conn
        .prepare_cached("SELECT DISTINCT kanji FROM KanjiReadings WHERE reading IN (?, ?)")?
        .query_map((reading, katakana), |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    get_all_kanji(conn, &kanji)
}

/// Load the full entry for each of the given kanji, keeping their order, one query at a time
/// per kanji. `get_all_kanji` returns the same with one query per table.
#[cfg(test)]
pub(crate) fn get_all_kanji_one_by_one(
    conn: &Connection,
    kanji: &[String],
) -> Result<Vec<KanjiInfoInner>, DictionaryError> {
    let mut results = Vec::with_capacity(kanji.len());
    for k in kanji {
        if let Some(kanji_info) = get_kanji(conn, k)? {
            results.push(kanji_info);
        }
    }
    Ok(results)
}

/// Load the full entry for each of the given kanji, keeping their order. A kanji that is listed
/// twice is returned once.
///
/// Like `get_terms`, this runs one query per table for all the kanji together.
pub(crate) fn get_all_kanji(
    conn: &Connection,
    kanji: &[String],
) -> Result<Vec<KanjiInfoInner>, DictionaryError> {
    if let [only] = kanji {
        return Ok(get_kanji(conn, only)?.into_iter().collect());
    }
    let keys = KeySet::new(conn, "Kanji", "kanji", kanji)?;
    let mut entries: Vec<KanjiInfoInner> = keys
        .found()
        .map(|k| KanjiInfoInner::new(k.to_string()))
        .collect();

    keys.each_row(
        conn,
        "SELECT kanji, reading, reading_type FROM KanjiReadings",
        "GROUP BY kanji, reading, reading_type ORDER BY MIN(rowid)",
        |i, row| {
            let reading = row.get(1)?;
            match row.get_ref(2)?.as_str()? {
                "onyomi" => entries[i].onyomi.push(reading),
                "kunyomi" => entries[i].kunyomi.push(reading),
                _ => (),
            }
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT kanji, tag, source_id FROM KanjiTags",
        "ORDER BY rowid",
        |i, row| {
            entries[i].tags.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT kanji, meaning, source_id FROM KanjiMeanings",
        "ORDER BY rowid",
        |i, row| {
            entries[i].meanings.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT kanji, frequency, source_id FROM KanjiFrequencies",
        "ORDER BY rowid",
        |i, row| {
            entries[i].frequencies.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;

    Ok(entries)
}

/// Get a term entry from the database.
///
/// Rows come back in the order they were inserted, so definitions keep the order their
/// dictionary listed them in.
pub(crate) fn get_term(
    conn: &Connection,
    term: &str,
) -> Result<Option<TermInfoInner>, DictionaryError> {
    let exists = conn
        .prepare_cached("SELECT 1 FROM Terms WHERE term = ?")?
        .exists([term])?;
    if !exists {
        return Ok(None);
    }

    let blobs: Vec<SourcedInfo<Vec<u8>>> = query_all(
        conn,
        "SELECT value, source_id FROM TermDefinitions WHERE term = ? ORDER BY id",
        term,
        sourced,
    )?;
    let mut definitions = Vec::with_capacity(blobs.len());
    for blob in blobs {
        definitions.push(SourcedInfo {
            info: decode_definition(&blob.info)?,
            source_id: blob.source_id,
        });
    }

    // The same pitch pattern from two dictionaries is only listed once
    let pitch = query_all(
        conn,
        "SELECT reading, downstep_position, devoiced_sounds, nasal_sounds FROM TermPitch
         WHERE term = ?
         GROUP BY reading, downstep_position, devoiced_sounds, nasal_sounds ORDER BY MIN(rowid)",
        term,
        |row| pitch_at(row, 0),
    )?;

    Ok(Some(TermInfoInner {
        term: term.to_string(),
        definitions,
        frequencies: query_all(
            conn,
            "SELECT frequency, reading, of_reading, source_id FROM TermFrequencies
             WHERE term = ? ORDER BY rowid",
            term,
            |row| term_frequency_at(row, 0),
        )?,
        readings: query_all(
            conn,
            "SELECT reading FROM TermReadings WHERE term = ? GROUP BY reading ORDER BY MIN(rowid)",
            term,
            |row| row.get(0),
        )?,
        definition_tags: query_all(
            conn,
            "SELECT tag, source_id FROM DefinitionTags WHERE term = ? ORDER BY rowid",
            term,
            sourced,
        )?,
        term_tags: query_all(
            conn,
            "SELECT tag, source_id FROM TermTags WHERE term = ? ORDER BY rowid",
            term,
            sourced,
        )?,
        deinflection_rules: query_all(
            conn,
            "SELECT rule, source_id FROM DeinflectionRules WHERE term = ? ORDER BY rowid",
            term,
            sourced,
        )?,
        pitch,
        ipa: query_all(
            conn,
            "SELECT reading, ipa FROM TermIpa WHERE term = ? GROUP BY reading, ipa ORDER BY MIN(rowid)",
            term,
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?,
        sort_info: query_all(
            conn,
            "SELECT sort_value, source_id FROM TermSortInfo WHERE term = ? ORDER BY rowid",
            term,
            sourced,
        )?,
    }))
}

/// Get all term entries from the database that have the provided reading.
///
/// The reading is expected to be in hiragana. Its katakana form is matched as well, because
/// dictionaries write the readings of loanwords in katakana.
pub(crate) fn get_term_with_reading(
    conn: &Connection,
    reading: &str,
) -> Result<Vec<TermInfoInner>, DictionaryError> {
    let katakana = crate::utils::hiragana_to_katakana_str(reading);
    let terms: Vec<String> = conn
        .prepare_cached("SELECT DISTINCT term FROM TermReadings WHERE reading IN (?, ?)")?
        .query_map((reading, katakana), |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    get_terms(conn, &terms)
}

/// Load the full entry for each of the given terms, keeping their order, one term at a time.
/// `get_terms` returns the same with one query per table instead of one per table and term.
#[cfg(test)]
pub(crate) fn get_terms_one_by_one(
    conn: &Connection,
    terms: &[String],
) -> Result<Vec<TermInfoInner>, DictionaryError> {
    let mut results = Vec::with_capacity(terms.len());
    for term in terms {
        if let Some(term_info) = get_term(conn, term)? {
            results.push(term_info);
        }
    }
    Ok(results)
}

/// Load the full entry for each of the given terms, keeping their order. A term that is listed
/// twice is returned once.
///
/// An entry is spread over ten tables. Loading the 50 results of a search one term at a time
/// (`get_term`) is 550 queries; here each table is queried once for all the terms and the rows
/// are handed out to their entries as they arrive. Every query sorts by rowid, as `get_term`
/// does, so the rows of each entry arrive in the same order and the result is identical.
pub(crate) fn get_terms(
    conn: &Connection,
    terms: &[String],
) -> Result<Vec<TermInfoInner>, DictionaryError> {
    if let [only] = terms {
        return Ok(get_term(conn, only)?.into_iter().collect());
    }
    let keys = KeySet::new(conn, "Terms", "term", terms)?;
    let mut entries: Vec<TermInfoInner> = keys
        .found()
        .map(|term| TermInfoInner::new(term.to_string()))
        .collect();

    // Decoding errors cannot be returned through the row callback, which speaks rusqlite's
    // error type, so the first is kept and returned afterwards
    let mut decode_error = None;
    keys.each_row(
        conn,
        "SELECT term, value, source_id FROM TermDefinitions",
        "ORDER BY id",
        |i, row| {
            match decode_definition(row.get_ref(1)?.as_blob()?) {
                Ok(info) => entries[i].definitions.push(SourcedInfo {
                    info,
                    source_id: SourceID(row.get(2)?),
                }),
                Err(e) => {
                    decode_error.get_or_insert(e);
                }
            }
            Ok(())
        },
    )?;
    if let Some(e) = decode_error {
        return Err(e);
    }

    keys.each_row(
        conn,
        "SELECT term, reading, downstep_position, devoiced_sounds, nasal_sounds FROM TermPitch",
        "GROUP BY term, reading, downstep_position, devoiced_sounds, nasal_sounds
         ORDER BY MIN(rowid)",
        |i, row| {
            entries[i].pitch.push(pitch_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, frequency, reading, of_reading, source_id FROM TermFrequencies",
        "ORDER BY rowid",
        |i, row| {
            entries[i].frequencies.push(term_frequency_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, reading FROM TermReadings",
        "GROUP BY term, reading ORDER BY MIN(rowid)",
        |i, row| {
            entries[i].readings.push(row.get(1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, tag, source_id FROM DefinitionTags",
        "ORDER BY rowid",
        |i, row| {
            entries[i].definition_tags.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, tag, source_id FROM TermTags",
        "ORDER BY rowid",
        |i, row| {
            entries[i].term_tags.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, rule, source_id FROM DeinflectionRules",
        "ORDER BY rowid",
        |i, row| {
            entries[i].deinflection_rules.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, reading, ipa FROM TermIpa",
        "GROUP BY term, reading, ipa ORDER BY MIN(rowid)",
        |i, row| {
            entries[i].ipa.push((row.get(1)?, row.get(2)?));
            Ok(())
        },
    )?;
    keys.each_row(
        conn,
        "SELECT term, sort_value, source_id FROM TermSortInfo",
        "ORDER BY rowid",
        |i, row| {
            entries[i].sort_info.push(sourced_at(row, 1)?);
            Ok(())
        },
    )?;

    Ok(entries)
}

/// The keys (terms or kanji) of a batch of entries being loaded together.
///
/// The keys are passed to SQLite as one parameter, a JSON array that `json_each` turns back
/// into rows. That keeps the text of each query the same however many keys there are, so each
/// is compiled once and reused; a `?` per key would be a different statement for every count.
struct KeySet<'a> {
    /// The keys as a JSON array
    json: String,
    /// The keys that exist, in the order they were asked for, each with its place in the result
    positions: std::collections::HashMap<&'a str, usize>,
    ordered: Vec<&'a str>,
    /// The name of the key column, which is the same in every table: `term` or `kanji`
    column: &'static str,
}

impl<'a> KeySet<'a> {
    /// `table` is the table that lists every key (`Terms` or `Kanji`) and `column` its key
    /// column. Keys that are not in it are dropped.
    fn new(
        conn: &Connection,
        table: &str,
        column: &'static str,
        keys: &'a [String],
    ) -> Result<Self, DictionaryError> {
        let json = serde_json::to_string(keys)?;
        let sql = format!(
            "SELECT {column} FROM {table} WHERE {column} IN (SELECT value FROM json_each(?1))"
        );
        let existing: std::collections::HashSet<String> = conn
            .prepare_cached(&sql)?
            .query_map([&json], |row| row.get(0))?
            .collect::<Result<_, _>>()?;

        let mut positions = std::collections::HashMap::new();
        let mut ordered = Vec::new();
        for key in keys {
            if existing.contains(key) && !positions.contains_key(key.as_str()) {
                positions.insert(key.as_str(), ordered.len());
                ordered.push(key.as_str());
            }
        }
        Ok(KeySet {
            json,
            positions,
            ordered,
            column,
        })
    }

    /// The keys that exist, in the order they were asked for
    fn found(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.ordered.iter().copied()
    }

    /// Run `select` (whose first column is the key) for the rows of these keys, in the order
    /// given by `order`, and call `add` with each row and the position of its entry.
    fn each_row(
        &self,
        conn: &Connection,
        select: &str,
        order: &str,
        mut add: impl FnMut(usize, &rusqlite::Row) -> rusqlite::Result<()>,
    ) -> Result<(), DictionaryError> {
        let sql = format!(
            "{select} WHERE {} IN (SELECT value FROM json_each(?1)) {order}",
            self.column
        );
        let mut stmt = conn.prepare_cached(&sql)?;
        let mut rows = stmt.query([&self.json])?;
        while let Some(row) = rows.next()? {
            let key = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
            if let Some(&position) = self.positions.get(key) {
                add(position, row)?;
            }
        }
        Ok(())
    }
}

/// Version 3: a term's frequency records the reading it was given with, and whether it is the
/// frequency of the term as written or of that reading written in kana.
///
/// Two columns are added in place; no table is rebuilt. Rows written before this version have
/// no reading recorded, so `mark_reading_ranks` goes by the readings the term dictionaries
/// give instead. That finds most of them (56,490 of the 61,693 terms with two ranks in the
/// benchmark dictionaries). Importing the frequency dictionary again finds the rest.
fn migrate_to_v3(conn: &Connection) -> Result<(), DictionaryError> {
    conn.execute_batch(
        "ALTER TABLE TermFrequencies ADD COLUMN reading TEXT;
         ALTER TABLE TermFrequencies ADD COLUMN of_reading INTEGER NOT NULL DEFAULT 0;",
    )?;
    mark_reading_ranks(conn, None)?;
    Ok(())
}

/// Work out which frequencies are those of a term's reading and not of the term as written,
/// for the dictionary `source`, or for every dictionary.
///
/// Some frequency dictionaries list a term twice: 行る (read やる) has 74,320, its own rank,
/// and 41, the rank of やる written in kana. Sorting by the 41 puts a rare spelling of a common
/// word above the common words. The second number is recognised by what it is: the same
/// dictionary gives the same number to the reading itself (やる has 41). The reading is the
/// one the dictionary gave with the number, or, where it gave none, any reading of the term.
///
/// This is run when a dictionary has been imported in full, because the entry for the reading
/// may come after the entry for the term.
pub(crate) fn mark_reading_ranks(
    conn: &Connection,
    source: Option<SourceID>,
) -> Result<usize, DictionaryError> {
    // Each `EXISTS` looks the reading up by the table's primary key (term, frequency, source)
    let changed = conn.execute(
        "UPDATE TermFrequencies SET of_reading = 1
         WHERE of_reading = 0 AND (?1 IS NULL OR source_id = ?1)
           AND CASE
               WHEN reading IS NOT NULL THEN reading <> term AND EXISTS (
                   SELECT 1 FROM TermFrequencies kana
                   WHERE kana.term = TermFrequencies.reading
                     AND kana.frequency = TermFrequencies.frequency
                     AND kana.source_id = TermFrequencies.source_id
               )
               ELSE EXISTS (
                   SELECT 1 FROM TermReadings r
                   JOIN TermFrequencies kana ON kana.term = r.reading
                   WHERE r.term = TermFrequencies.term
                     AND r.reading <> TermFrequencies.term
                     AND kana.frequency = TermFrequencies.frequency
                     AND kana.source_id = TermFrequencies.source_id
               )
           END",
        [source.map(|id| id.0)],
    )?;
    Ok(changed)
}

/// The frequency of `term` as written, as an SQL expression: its best rank, leaving out the
/// ranks of its reading (see `mark_reading_ranks`) unless it has no other, and leaving out the
/// dictionaries in the JSON array `occurrence_based`, whose numbers are counts and not ranks.
fn written_rank_sql(term: &str, occurrence_based: &str) -> String {
    format!(
        "(SELECT COALESCE(MIN(CASE WHEN f.of_reading = 0 THEN f.frequency END), MIN(f.frequency))
          FROM TermFrequencies f
          WHERE f.term = {term}
            AND f.source_id NOT IN (SELECT value FROM json_each({occurrence_based})))"
    )
}

/// The frequency of `term` when it is written in kana as `reading`, as an SQL expression: the
/// best of the ranks that `mark_reading_ranks` found to be those of the reading. Where the
/// dictionary said which reading a rank is for, only the ranks for this one count: 為る has one
/// for する and one for なる. A term with no such rank is ranked as it is written.
fn reading_rank_sql(term: &str, reading: &str, occurrence_based: &str) -> String {
    format!(
        "COALESCE(
            (SELECT MIN(f.frequency) FROM TermFrequencies f
             WHERE f.term = {term} AND f.of_reading = 1
               AND (f.reading IS NULL OR f.reading = {reading})
               AND f.source_id NOT IN (SELECT value FROM json_each({occurrence_based}))),
            {written})",
        written = written_rank_sql(term, occurrence_based)
    )
}

/// A term that a word could be, with one of the word classes its dictionaries give it
#[derive(Debug, Clone)]
pub(crate) struct WordClass {
    pub(crate) term: String,
    /// `v1`, `v5`, `adj-i`...
    pub(crate) class: String,
    /// The best rank the rank-based frequency dictionaries have for the term, if any: as
    /// written if the word is how the term is written, and as written in kana if the word is
    /// its reading. なる is far more often 成る than 鳴る, though 鳴る is the more common in
    /// kanji.
    pub(crate) frequency: Option<u32>,
}

/// The terms that are written `word` or read `word`, each with the word classes its
/// dictionaries give it. A term with no word class is not returned. Terms written `word`
/// come before terms read that way.
///
/// This is what deinflection is checked against: 食べました may only be traced back to 食べる
/// if 食べる is in a dictionary as a verb of the right kind.
///
/// The dictionaries listed in `occurrence_based` (a JSON array of source ids) are left out
/// of the frequency, as in `search_term_meanings` and for the same reason.
pub(crate) fn word_classes(
    conn: &Connection,
    word: &str,
    occurrence_based: &str,
) -> Result<Vec<WordClass>, DictionaryError> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT found.term, found.rule,
                CASE found.by_reading WHEN 0 THEN {written} ELSE {read} END
         FROM (
             SELECT 0 AS by_reading, term, rule FROM DeinflectionRules WHERE term = ?1
             UNION
             SELECT 1, d.term, d.rule FROM TermReadings r
             JOIN DeinflectionRules d ON d.term = r.term
             WHERE r.reading = ?1
         ) found
         ORDER BY found.by_reading, found.term, found.rule",
        written = written_rank_sql("found.term", "?2"),
        read = reading_rank_sql("found.term", "?1", "?2"),
    ))?;
    let rows = stmt.query_map((word, occurrence_based), |row| {
        Ok(WordClass {
            term: row.get(0)?,
            class: row.get(1)?,
            frequency: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// `word_classes` for many words in one query. `words` is a JSON array; each row comes with the
/// word it is for, in no particular order between words and in the order of `word_classes`
/// within one.
pub(crate) fn word_classes_of_all(
    conn: &Connection,
    words: &str,
    occurrence_based: &str,
) -> Result<Vec<(String, WordClass)>, DictionaryError> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT k.value, 0 AS by_reading, d.term, d.rule, {written}
         FROM json_each(?1) k JOIN DeinflectionRules d ON d.term = k.value
         UNION
         SELECT k.value, 1, d.term, d.rule, {read}
         FROM json_each(?1) k
         JOIN TermReadings r ON r.reading = k.value
         JOIN DeinflectionRules d ON d.term = r.term
         ORDER BY 1, 2, 3, 4",
        written = written_rank_sql("d.term", "?2"),
        read = reading_rank_sql("d.term", "k.value", "?2"),
    ))?;
    let rows = stmt.query_map((words, occurrence_based), |row| {
        Ok((
            row.get(0)?,
            WordClass {
                term: row.get(2)?,
                class: row.get(3)?,
                frequency: row.get(4)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// What `scan` needs to know about a piece of text that is a word
pub(crate) struct ScanWord {
    pub(crate) text: String,
    /// The best rank of the text as written, if any
    pub(crate) frequency: Option<u32>,
    /// Whether only dictionaries of names have it
    pub(crate) name_only: bool,
}

/// Which of `texts` (a JSON array) are words, in one query: terms with a definition, or
/// readings of one. `name_sources` is a JSON array of the dictionaries that hold only names.
pub(crate) fn scan_words(
    conn: &Connection,
    texts: &str,
    occurrence_based: &str,
    name_sources: &str,
) -> Result<Vec<ScanWord>, DictionaryError> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT k.value, {rank},
                NOT EXISTS (SELECT 1 FROM TermDefinitions d WHERE d.term = k.value
                            AND d.source_id NOT IN (SELECT value FROM json_each(?3)))
                AND NOT EXISTS (SELECT 1 FROM TermReadings r WHERE r.reading = k.value
                                AND r.source_id NOT IN (SELECT value FROM json_each(?3)))
         FROM json_each(?1) k
         WHERE EXISTS (SELECT 1 FROM TermDefinitions d WHERE d.term = k.value)
            OR EXISTS (SELECT 1 FROM TermReadings r WHERE r.reading = k.value)",
        rank = written_rank_sql("k.value", "?2")
    ))?;
    let rows = stmt.query_map((texts, occurrence_based, name_sources), |row| {
        Ok(ScanWord {
            text: row.get(0)?,
            frequency: row.get(1)?,
            name_only: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The dictionaries that hold only names of people, places and the like (JMnedict).
///
/// A dictionary does not say what kind it is. What it does say is what its tags are for: a
/// names dictionary is one whose tags are all in the category `name` (`surname`, `place`,
/// `given`...), where an ordinary dictionary has parts of speech among them.
pub(crate) fn name_sources(conn: &Connection) -> Result<Vec<SourceID>, DictionaryError> {
    let mut stmt = conn.prepare_cached("SELECT sourceid, data FROM Tags ORDER BY sourceid")?;
    let mut rows = stmt.query([])?;
    // For each dictionary: (tags that are for names, tags that are for something else)
    let mut counts: std::collections::BTreeMap<u16, (usize, usize)> = Default::default();
    while let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get(1)?;
        let count = counts.entry(row.get(0)?).or_default();
        match TagInfoInner::from_binary(&data)?.category.as_deref() {
            Some("name") => count.0 += 1,
            // A tag the dictionary uses but does not describe
            None | Some("") => {}
            Some(_) => count.1 += 1,
        }
    }
    Ok(counts
        .into_iter()
        .filter(|(_, (names, others))| *names > 0 && *others == 0)
        .map(|(source, _)| SourceID(source))
        .collect())
}

/// Whether `text` is a word: a term with a definition, or the reading of one.
///
/// A term without a definition is one that only a frequency or pitch dictionary lists.
pub(crate) fn is_word(conn: &Connection, text: &str) -> Result<bool, DictionaryError> {
    Ok(conn
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM TermDefinitions WHERE term = ?1)
                 OR EXISTS (SELECT 1 FROM TermReadings WHERE reading = ?1)",
        )?
        .query_row([text], |row| row.get(0))?)
}

/// The length in characters of the longest term
pub(crate) fn longest_term(conn: &Connection) -> Result<usize, DictionaryError> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(length(term)), 0) FROM Terms",
        [],
        |row| row.get(0),
    )?)
}

/// A row of a meaning index that matched a search
pub(crate) struct MeaningHit {
    /// The term or kanji the gloss belongs to
    pub(crate) key: String,
    /// The gloss that matched, as `index_text` stored it
    pub(crate) text: String,
    /// The best rank the rank-based frequency dictionaries have for the term as written, if any
    pub(crate) frequency: Option<u32>,
}

/// Turn what the user typed into an FTS5 query: every word must appear, in any order.
///
/// Each word is quoted, so nothing the user types (`-`, `*`, `:`, `AND`, `NEAR`...) can be read
/// as FTS5 query syntax. Returns `None` if there are no words to search for.
///
/// The `to` of an infinitive is left out (`to eat` searches for `eat`). It says nothing about
/// the meaning, and it is in so many glosses that scoring it makes the search several times slower.
fn fts_query(input: &str) -> Option<String> {
    let mut words: Vec<&str> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() > 1 && words[0].eq_ignore_ascii_case("to") {
        words.remove(0);
    }
    let quoted: Vec<String> = words.iter().map(|word| format!("\"{word}\"")).collect();
    (!quoted.is_empty()).then(|| quoted.join(" "))
}

/// Full-text search of term glosses. Returns the `limit` best rows, most relevant first
/// according to bm25, each with the term's frequency for the caller to rank by.
///
/// The frequency is the best rank any dictionary gives the term. `occurrence_based` lists the
/// frequency dictionaries that hold counts instead of ranks; their numbers run the other way
/// (higher is more common) and are left out.
pub(crate) fn search_term_meanings(
    conn: &Connection,
    query: &str,
    limit: usize,
    occurrence_based: &[SourceID],
) -> Result<Vec<MeaningHit>, DictionaryError> {
    let Some(query) = fts_query(query) else {
        return Ok(Vec::new());
    };
    let occurrence_based: Vec<u16> = occurrence_based.iter().map(|id| id.0).collect();
    // `rank` is FTS5's built-in bm25 score, lower is better
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT hit.term, hit.text, {}
         FROM (
             SELECT term, text, rank FROM TermMeaningIndex
             WHERE TermMeaningIndex MATCH ?1 ORDER BY rank LIMIT ?2
         ) hit
         ORDER BY hit.rank",
        written_rank_sql("hit.term", "?3")
    ))?;
    let rows = stmt.query_map(
        (
            query,
            limit as i64,
            serde_json::to_string(&occurrence_based)?,
        ),
        |row| {
            Ok(MeaningHit {
                key: row.get(0)?,
                text: row.get(1)?,
                frequency: row.get(2)?,
            })
        },
    )?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Full-text search of kanji meanings. Returns the `limit` best rows, most relevant first.
pub(crate) fn search_kanji_meanings(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<MeaningHit>, DictionaryError> {
    let Some(query) = fts_query(query) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare_cached(
        "SELECT kanji, text FROM KanjiMeaningIndex
         WHERE KanjiMeaningIndex MATCH ?1 ORDER BY rank LIMIT ?2",
    )?;
    let rows = stmt.query_map((query, limit as i64), |row| {
        Ok(MeaningHit {
            key: row.get(0)?,
            text: row.get(1)?,
            frequency: None,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Get a tag entry from the database by its source ID and tag name.
pub(crate) fn get_tag(
    conn: &Connection,
    source_id: SourceID,
    tag: &str,
) -> Result<Option<TagInfoInner>, DictionaryError> {
    let data: Option<Vec<u8>> = conn
        .prepare_cached("SELECT data FROM Tags WHERE sourceid = ? AND tag = ?")?
        .query_row((source_id.0, tag), |row| row.get(0))
        .optional()?;
    data.map(|data| TagInfoInner::from_binary(&data))
        .transpose()
}

/// Add a tag from a dictionary's tag bank, replacing any placeholder with the same name
pub(crate) fn add_tag(
    conn: &Connection,
    source_id: SourceID,
    tag: TagInfoInner,
) -> Result<(), DictionaryError> {
    let tag_data = tag.to_binary();
    conn.prepare_cached("INSERT OR REPLACE INTO Tags (tag, sourceid, data) VALUES (?, ?, ?)")?
        .execute((tag.name, source_id.0, tag_data))?;
    Ok(())
}

/// Make sure a tag used by an entry exists, for dictionaries whose tag bank does not describe it.
/// Does nothing if the tag is already there.
pub(crate) fn add_tag_placeholder(
    conn: &Connection,
    source_id: SourceID,
    name: &str,
) -> Result<(), DictionaryError> {
    let tag_data = TagInfoInner {
        name: name.to_string(),
        category: None,
        relevance: 0,
        description: None,
    }
    .to_binary();
    conn.prepare_cached("INSERT OR IGNORE INTO Tags (tag, sourceid, data) VALUES (?, ?, ?)")?
        .execute((name, source_id.0, tag_data))?;
    Ok(())
}

/// Delete everything a dictionary contributed, then any term or kanji that has nothing left.
///
/// No table has an index on `source_id`, so each delete scans its table. Removing a dictionary
/// is rare, and an index per table would make every import slower and the database larger.
pub(crate) fn remove_source(conn: &Connection, source_id: SourceID) -> Result<(), DictionaryError> {
    const KANJI_TABLES: [&str; 4] = [
        "KanjiReadings",
        "KanjiMeanings",
        "KanjiTags",
        "KanjiFrequencies",
    ];
    const TERM_TABLES: [&str; 9] = [
        "TermReadings",
        "TermDefinitions",
        "TermFrequencies",
        "TermTags",
        "DefinitionTags",
        "DeinflectionRules",
        "TermPitch",
        "TermIpa",
        "TermSortInfo",
    ];

    for table in KANJI_TABLES
        .iter()
        .chain(&TERM_TABLES)
        .chain(&["TermMeaningIndex", "KanjiMeaningIndex"])
    {
        conn.execute(
            &format!("DELETE FROM {table} WHERE source_id = ?"),
            [source_id.0],
        )?;
    }
    conn.execute("DELETE FROM Tags WHERE sourceid = ?", [source_id.0])?;

    // A term or kanji is only a key for the rows in the other tables. Once no table has a row
    // for it, it is gone.
    let no_rows_left = |tables: &[&str], key: &str, parent: &str| -> String {
        tables
            .iter()
            .map(|t| format!("NOT EXISTS (SELECT 1 FROM {t} WHERE {t}.{key} = {parent}.{key})"))
            .collect::<Vec<_>>()
            .join(" AND ")
    };
    conn.execute(
        &format!(
            "DELETE FROM Terms WHERE {}",
            no_rows_left(&TERM_TABLES, "term", "Terms")
        ),
        (),
    )?;
    conn.execute(
        &format!(
            "DELETE FROM Kanji WHERE {}",
            no_rows_left(&KANJI_TABLES, "kanji", "Kanji")
        ),
        (),
    )?;

    Ok(())
}

/// Inserts or updates a kanji entry in the database using normalized tables.
///
/// `source_id` is the dictionary the entry came from, recorded against its readings.
pub(crate) fn merge_kanji(
    conn: &Connection,
    source_id: SourceID,
    new_data: KanjiInfoInner,
) -> Result<(), DictionaryError> {
    let kanji = new_data.kanji.as_str();

    conn.prepare_cached("INSERT OR IGNORE INTO Kanji (kanji) VALUES (?)")?
        .execute([kanji])?;

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO KanjiReadings (kanji, reading, reading_type, source_id) VALUES (?, ?, ?, ?)",
    )?;
    for onyomi in &new_data.onyomi {
        stmt.execute((kanji, onyomi, "onyomi", source_id.0))?;
    }
    for kunyomi in &new_data.kunyomi {
        stmt.execute((kanji, kunyomi, "kunyomi", source_id.0))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO KanjiMeanings (kanji, meaning, source_id) VALUES (?, ?, ?)",
    )?;
    let mut index = conn.prepare_cached(INSERT_KANJI_MEANING)?;
    for meaning in &new_data.meanings {
        // Only index the meaning if it was not already there
        if stmt.execute((kanji, &meaning.info, meaning.source_id.0))? > 0 {
            index.execute((kanji, meaning.source_id.0, super::index_text(&meaning.info)))?;
        }
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO KanjiTags (kanji, tag, source_id) VALUES (?, ?, ?)",
    )?;
    for tag in &new_data.tags {
        stmt.execute((kanji, &tag.info, tag.source_id.0))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO KanjiFrequencies (kanji, frequency, source_id) VALUES (?, ?, ?)",
    )?;
    for frequency in &new_data.frequencies {
        stmt.execute((kanji, frequency.info, frequency.source_id.0))?;
    }

    Ok(())
}

/// Inserts or updates a term entry in the database.
///
/// `source_id` is the dictionary the entry came from, recorded against its readings, pitch and
/// IPA.
pub(crate) fn merge_term(
    conn: &Connection,
    source_id: SourceID,
    new_data: TermInfoInner,
) -> Result<(), DictionaryError> {
    let term = new_data.term.as_str();

    conn.prepare_cached("INSERT OR IGNORE INTO Terms (term) VALUES (?)")?
        .execute([term])?;

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO TermReadings (term, reading, source_id) VALUES (?, ?, ?)",
    )?;
    for reading in &new_data.readings {
        // A reading that is the same as the term adds nothing
        if reading.is_empty() || reading == term {
            continue;
        }
        stmt.execute((term, reading, source_id.0))?;
    }

    // The same definition from the same dictionary is only stored once. This used to be enforced
    // by a primary key over the whole row, which meant keeping a second copy of every blob.
    let mut stmt = conn.prepare_cached(
        "INSERT INTO TermDefinitions (term, def_type, value, source_id)
         SELECT ?1, ?2, ?3, ?4 WHERE NOT EXISTS (
             SELECT 1 FROM TermDefinitions
             WHERE term = ?1 AND source_id = ?4 AND def_type = ?2 AND value = ?3
         )",
    )?;
    let mut index = conn.prepare_cached(INSERT_TERM_MEANING)?;
    for definition in &new_data.definitions {
        let def_type = match &definition.info {
            super::TermDefinition::Simple(_) => "Simple",
            super::TermDefinition::Image(_) => "Image",
            super::TermDefinition::Deinflection { .. } => "Deinflection",
            super::TermDefinition::Complex(_) => "Complex",
        };
        let value = bincode::encode_to_vec(&definition.info, BINCODE_CONFIGURATION)
            .expect("Failed to encode TermDefinition");
        if stmt.execute((term, def_type, value, definition.source_id.0))? > 0 {
            for gloss in definition.info.glosses() {
                index.execute((term, definition.source_id.0, super::index_text(&gloss)))?;
            }
        }
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO TermFrequencies (term, frequency, source_id, reading)
         VALUES (?, ?, ?, ?)",
    )?;
    for frequency in &new_data.frequencies {
        stmt.execute((
            term,
            frequency.info.value,
            frequency.source_id.0,
            &frequency.info.reading,
        ))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO DefinitionTags (term, tag, source_id) VALUES (?, ?, ?)",
    )?;
    for tag in &new_data.definition_tags {
        stmt.execute((term, &tag.info, tag.source_id.0))?;
    }

    let mut stmt = conn
        .prepare_cached("INSERT OR IGNORE INTO TermTags (term, tag, source_id) VALUES (?, ?, ?)")?;
    for tag in &new_data.term_tags {
        stmt.execute((term, &tag.info, tag.source_id.0))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO DeinflectionRules (term, rule, source_id) VALUES (?, ?, ?)",
    )?;
    for rule in &new_data.deinflection_rules {
        stmt.execute((term, &rule.info, rule.source_id.0))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO TermPitch (term, reading, downstep_position, devoiced_sounds, nasal_sounds, source_id) VALUES (?, ?, ?, ?, ?, ?)",
    )?;
    for (reading, pitch_info) in &new_data.pitch {
        let positions = |sounds: &[u32]| -> String {
            sounds
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        };
        stmt.execute((
            term,
            reading,
            pitch_info.downstep_position,
            positions(&pitch_info.devoiced_sounds),
            positions(&pitch_info.nasal_sounds),
            source_id.0,
        ))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO TermIpa (term, reading, ipa, source_id) VALUES (?, ?, ?, ?)",
    )?;
    for (reading, ipa) in &new_data.ipa {
        stmt.execute((term, reading, ipa, source_id.0))?;
    }

    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO TermSortInfo (term, sort_value, source_id) VALUES (?, ?, ?)",
    )?;
    for sort in &new_data.sort_info {
        stmt.execute((term, sort.info, sort.source_id.0))?;
    }

    Ok(())
}

pub(super) const BINCODE_CONFIGURATION: bincode::config::Configuration =
    bincode::config::standard()
        .with_little_endian()
        .with_variable_int_encoding();

/// A trait for types that can be converted to and from a byte representation before being
/// stored and retrieved from the database.
pub(crate) trait BinaryType {
    fn from_binary(value: &[u8]) -> Result<Self, DictionaryError>
    where
        Self: Sized;
    fn to_binary(&self) -> Vec<u8>;
}

// Macro to implement BinaryType for a given type $T
macro_rules! impl_binary_type {
    ($T:ty) => {
        impl BinaryType for $T {
            fn from_binary(value: &[u8]) -> Result<Self, DictionaryError> {
                Ok(bincode::decode_from_slice(value, BINCODE_CONFIGURATION)
                    .map_err(|_| DictionaryError::BincodeError)?
                    .0)
            }

            fn to_binary(&self) -> Vec<u8> {
                bincode::encode_to_vec(self, BINCODE_CONFIGURATION)
                    .expect(concat!("Failed to encode ", stringify!($T)))
            }
        }
    };
}

impl_binary_type!(TagInfoInner);

#[cfg(test)]
mod tests {
    use super::fts_query;

    #[test]
    fn search_text_becomes_quoted_words() {
        assert_eq!(fts_query("dog").as_deref(), Some("\"dog\""));
        assert_eq!(fts_query("Hot  dog!").as_deref(), Some("\"Hot\" \"dog\""));
        // Query syntax is split apart or quoted, never passed through
        assert_eq!(
            fts_query("dog* OR -cat").as_deref(),
            Some("\"dog\" \"OR\" \"cat\"")
        );
        assert_eq!(
            fts_query("text:\"dog\"").as_deref(),
            Some("\"text\" \"dog\"")
        );
        // The infinitive marker is dropped, unless it is the whole search
        assert_eq!(fts_query("to eat").as_deref(), Some("\"eat\""));
        assert_eq!(fts_query("to").as_deref(), Some("\"to\""));
        assert_eq!(fts_query(""), None);
        assert_eq!(fts_query(" ()- "), None);
    }
}
