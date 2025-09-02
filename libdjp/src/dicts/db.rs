use rusqlite::Connection;

use super::{DictionaryError, KanjiInfoInner, SourceID, TagInfoIndex, TagInfoInner, TermInfoInner};

/// Initialize the database with the necessary tables
pub(crate) fn init_database(conn: &Connection) -> Result<(), DictionaryError> {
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

/// Get a kanji entry from the database by its kanji character, reconstructing from normalized tables.
pub(crate) fn get_kanji(
    conn: &Connection,
    kanji: &str,
) -> Result<Option<KanjiInfoInner>, DictionaryError> {
    let mut stmt = conn.prepare("SELECT kanji FROM Kanji WHERE kanji = ?")?;
    let mut rows = stmt.query([kanji])?;
    if rows.next()?.is_none() {
        return Ok(None);
    }

    // Onyomi readings
    let mut onyomi = Vec::new();
    let mut stmt = conn
        .prepare("SELECT reading FROM KanjiReadings WHERE kanji = ? AND reading_type = 'onyomi'")?;
    let mut rows = stmt.query([kanji])?;
    while let Some(row) = rows.next()? {
        let reading: String = row.get(0)?;
        onyomi.push(reading);
    }

    // Kunyomi readings
    let mut kunyomi = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT reading FROM KanjiReadings WHERE kanji = ? AND reading_type = 'kunyomi'",
    )?;
    let mut rows = stmt.query([kanji])?;
    while let Some(row) = rows.next()? {
        let reading: String = row.get(0)?;
        kunyomi.push(reading);
    }

    // Meanings (with source_id)
    let mut meanings = Vec::new();
    let mut stmt = conn.prepare("SELECT meaning, source_id FROM KanjiMeanings WHERE kanji = ?")?;
    let mut rows = stmt.query([kanji])?;
    while let Some(row) = rows.next()? {
        let meaning: String = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        meanings.push(crate::dicts::source::SourcedInfo {
            info: meaning,
            source_id: SourceID(source_id as u16),
        });
    }

    // Tags (with source_id)
    let mut tags = Vec::new();
    let mut stmt = conn.prepare("SELECT tag, source_id FROM KanjiTags WHERE kanji = ?")?;
    let mut rows = stmt.query([kanji])?;
    while let Some(row) = rows.next()? {
        let tag: String = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        tags.push(crate::dicts::source::SourcedInfo {
            info: tag,
            source_id: SourceID(source_id as u16),
        });
    }

    // Frequencies (with source_id)
    let mut frequencies = Vec::new();
    let mut stmt =
        conn.prepare("SELECT frequency, source_id FROM KanjiFrequencies WHERE kanji = ?")?;
    let mut rows = stmt.query([kanji])?;
    while let Some(row) = rows.next()? {
        let frequency: u32 = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        frequencies.push(crate::dicts::source::SourcedInfo {
            info: frequency,
            source_id: SourceID(source_id as u16),
        });
    }

    // Reconstruct KanjiInfoInner
    let kanji_info = KanjiInfoInner {
        kanji: kanji.to_string(),
        onyomi,
        kunyomi,
        tags,
        meanings,
        frequencies,
    };

    Ok(Some(kanji_info))
}

/// Get all kanji entries from the database that have the provided reading.
///
/// The reading is expected to be in hiragana.
pub(crate) fn get_kanji_with_reading(
    conn: &Connection,
    reading: &str,
) -> Result<Vec<KanjiInfoInner>, DictionaryError> {
    let mut results = Vec::new();
    // Use a JOIN to get all kanji with the given reading, then reconstruct KanjiInfoInner for each unique kanji
    let mut stmt = conn.prepare(
        "SELECT DISTINCT k.kanji
         FROM Kanji k
         INNER JOIN KanjiReadings kr ON k.kanji = kr.kanji
         WHERE kr.reading = ?",
    )?;
    let mut rows = stmt.query([reading])?;
    let mut seen = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        let kanji: String = row.get(0)?;
        if !seen.contains(&kanji) {
            if let Some(kanji_info) = get_kanji(conn, &kanji)? {
                results.push(kanji_info);
            }
            seen.insert(kanji);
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

    // Use a JOIN to get all kanji where any meaning matches, then return full KanjiInfoInner for each unique kanji
    let mut stmt = conn.prepare(
        "SELECT DISTINCT k.kanji
         FROM Kanji k
         INNER JOIN KanjiMeanings km ON k.kanji = km.kanji
         WHERE km.meaning = ?",
    )?;
    let mut rows = stmt.query([meaning])?;
    let mut seen = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        let kanji: String = row.get(0)?;
        if !seen.contains(&kanji) {
            if let Some(kanji_info) = get_kanji(conn, &kanji)? {
                results.push(kanji_info);
            }
            seen.insert(kanji);
        }
    }

    Ok(results)
}

/// Get a term entry from the database.
pub(crate) fn get_term(
    conn: &Connection,
    term: &str,
) -> Result<Option<TermInfoInner>, DictionaryError> {
    // Check if term exists
    let mut stmt = conn.prepare("SELECT term FROM Terms WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    if rows.next()?.is_none() {
        return Ok(None);
    }

    // Definitions
    let mut definitions = Vec::new();
    let mut stmt =
        conn.prepare("SELECT def_type, value, source_id FROM TermDefinitions WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let value: Vec<u8> = row.get(1)?;
        let source_id: i64 = row.get(2)?;
        // Deserialize TermDefinition (assume bincode for now)
        let def: super::TermDefinition = bincode::decode_from_slice(&value, BINCODE_CONFIGURATION)
            .map_err(|_| DictionaryError::BincodeError)?
            .0;
        definitions.push(crate::dicts::source::SourcedInfo {
            info: def,
            source_id: SourceID(source_id as u16),
        });
    }

    // Frequencies
    let mut frequencies = Vec::new();
    let mut stmt =
        conn.prepare("SELECT frequency, source_id FROM TermFrequencies WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let freq: u32 = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        frequencies.push(crate::dicts::source::SourcedInfo {
            info: freq,
            source_id: SourceID(source_id as u16),
        });
    }

    // Readings
    let mut readings = Vec::new();
    let mut stmt = conn.prepare("SELECT reading FROM TermReadings WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let reading: String = row.get(0)?;
        readings.push(reading);
    }

    // Definition tags
    let mut definition_tags = Vec::new();
    let mut stmt = conn.prepare("SELECT tag, source_id FROM DefinitionTags WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let tag: String = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        definition_tags.push(crate::dicts::source::SourcedInfo {
            info: tag,
            source_id: SourceID(source_id as u16),
        });
    }

    // Term tags
    let mut term_tags = Vec::new();
    let mut stmt = conn.prepare("SELECT tag, source_id FROM TermTags WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let tag: String = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        term_tags.push(crate::dicts::source::SourcedInfo {
            info: tag,
            source_id: SourceID(source_id as u16),
        });
    }

    // Deinflection rules
    let mut deinflection_rules = Vec::new();
    let mut stmt = conn.prepare("SELECT rule, source_id FROM DeinflectionRules WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let rule: String = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        deinflection_rules.push(crate::dicts::source::SourcedInfo {
            info: rule,
            source_id: SourceID(source_id as u16),
        });
    }

    // Pitch
    let mut pitch = Vec::new();
    let mut stmt = conn.prepare("SELECT reading, downstep_position, devoiced_sounds, nasal_sounds FROM TermPitch WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let reading: String = row.get(0)?;
        let downstep_position: Option<u32> = row.get(1)?;
        let devoiced_sounds: Option<String> = row.get(2)?;
        let nasal_sounds: Option<String> = row.get(3)?;
        let pitch_info = super::PitchInfo {
            downstep_position: downstep_position.unwrap_or(0),
            devoiced_sounds: devoiced_sounds
                .as_deref()
                .unwrap_or("")
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
                .collect(),
            nasal_sounds: nasal_sounds
                .as_deref()
                .unwrap_or("")
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
                .collect(),
        };
        pitch.push((reading, pitch_info));
    }

    // IPA
    let mut ipa = Vec::new();
    let mut stmt = conn.prepare("SELECT reading, ipa FROM TermIpa WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let reading: String = row.get(0)?;
        let ipa_str: String = row.get(1)?;
        ipa.push((reading, ipa_str));
    }

    // Sort info
    let mut sort_info = Vec::new();
    let mut stmt = conn.prepare("SELECT sort_value, source_id FROM TermSortInfo WHERE term = ?")?;
    let mut rows = stmt.query([term])?;
    while let Some(row) = rows.next()? {
        let sort_value: i32 = row.get(0)?;
        let source_id: i64 = row.get(1)?;
        sort_info.push(crate::dicts::source::SourcedInfo {
            info: sort_value,
            source_id: SourceID(source_id as u16),
        });
    }

    let term_info = TermInfoInner {
        term: term.to_string(),
        definitions,
        frequencies,
        readings,
        definition_tags,
        term_tags,
        deinflection_rules,
        pitch,
        ipa,
        sort_info,
    };

    Ok(Some(term_info))
}

/// Get all term entries from the database that have the provided reading.
///
/// The reading is expected to be in hiragana.
pub(crate) fn get_term_with_reading(
    conn: &Connection,
    reading: &str,
) -> Result<Vec<TermInfoInner>, DictionaryError> {
    let mut results = Vec::new();
    // Use a JOIN to get all terms with the given reading, then reconstruct TermInfoInner for each unique term
    let mut stmt = conn.prepare(
        "SELECT DISTINCT t.term
         FROM Terms t
         INNER JOIN TermReadings tr ON t.term = tr.term
         WHERE tr.reading = ?",
    )?;
    let mut rows = stmt.query([reading])?;
    let mut seen = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        let term: String = row.get(0)?;
        if !seen.contains(&term) {
            if let Some(term_info) = get_term(conn, &term)? {
                results.push(term_info);
            }
            seen.insert(term);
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

    // Only search Simple definitions (def_type = 'Simple'), using the indexed lowercase value
    let mut stmt = conn.prepare(
        "SELECT DISTINCT t.term
         FROM Terms t
         INNER JOIN TermDefinitions td ON t.term = td.term
         WHERE td.def_type = 'Simple' AND td.simple_index = ?",
    )?;
    let mut rows = stmt.query([meaning])?;
    let mut seen = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        let term: String = row.get(0)?;
        if !seen.contains(&term) {
            if let Some(term_info) = get_term(conn, &term)? {
                results.push(term_info);
            }
            seen.insert(term);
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

/// Inserts or updates a kanji entry in the database using normalized tables.
pub(crate) fn merge_kanji(
    conn: &Connection,
    new_data: KanjiInfoInner,
) -> Result<(), DictionaryError> {
    let kanji = new_data.kanji.clone();

    // Insert or ignore the kanji character into Kanji table
    conn.execute(
        "INSERT OR IGNORE INTO Kanji (kanji) VALUES (?)",
        [kanji.as_str()],
    )?;

    // Insert onyomi readings (ignore if already exists)
    for onyomi in &new_data.onyomi {
        conn.execute(
            "INSERT OR IGNORE INTO KanjiReadings (kanji, reading, reading_type) VALUES (?, ?, ?)",
            (kanji.as_str(), onyomi, "onyomi"),
        )?;
    }

    // Insert kunyomi readings (ignore if already exists)
    for kunyomi in &new_data.kunyomi {
        conn.execute(
            "INSERT OR IGNORE INTO KanjiReadings (kanji, reading, reading_type) VALUES (?, ?, ?)",
            (kanji.as_str(), kunyomi, "kunyomi"),
        )?;
    }

    // Insert meanings (ignore if already exists)
    for sourced_meaning in &new_data.meanings {
        conn.execute(
            "INSERT OR IGNORE INTO KanjiMeanings (kanji, meaning, source_id) VALUES (?, ?, ?)",
            (
                kanji.as_str(),
                &sourced_meaning.info,
                sourced_meaning.source_id.0,
            ),
        )?;
    }

    // Insert tags (ignore if already exists)
    for sourced_tag in &new_data.tags {
        // Ensure tag exists in Tags table
        let tag_info_inner = TagInfoInner {
            name: sourced_tag.info.clone(),
            category: None,
            relevance: 0,
            description: None,
        };
        // Ignore error if already exists
        let _ = add_tag(conn, sourced_tag.source_id, tag_info_inner);
        conn.execute(
            "INSERT OR IGNORE INTO KanjiTags (kanji, tag, source_id) VALUES (?, ?, ?)",
            (kanji.as_str(), &sourced_tag.info, sourced_tag.source_id.0),
        )?;
    }

    // Insert frequencies (ignore if already exists)
    for sourced_freq in &new_data.frequencies {
        conn.execute(
            "INSERT OR IGNORE INTO KanjiFrequencies (kanji, frequency, source_id) VALUES (?, ?, ?)",
            (kanji.as_str(), sourced_freq.info, sourced_freq.source_id.0),
        )?;
    }

    Ok(())
}

/// Inserts or updates a term entry in the database.
pub(crate) fn merge_term(
    conn: &Connection,
    new_data: TermInfoInner,
) -> Result<(), DictionaryError> {
    let term = new_data.term.clone();

    conn.execute(
        "INSERT OR IGNORE INTO Terms (term) VALUES (?)",
        [term.as_str()],
    )?;

    // Insert readings
    for reading in &new_data.readings {
        // Certain dictionaries just add "freq" or "pitch" as readings, filter those out
        // Maybe this is a bug in DJP with incorrect serialization?
        // Also filter out empty readings, or readings that are the same as the term
        if reading.is_empty() || reading == "freq" || reading == "pitch" || reading == &term {
            continue;
        }
        conn.execute(
            "INSERT OR IGNORE INTO TermReadings (term, reading) VALUES (?, ?)",
            (term.as_str(), reading),
        )?;
    }

    // Insert definitions
    for sourced_def in &new_data.definitions {
        let (def_type, simple_index) = match &sourced_def.info {
            super::TermDefinition::Simple(s) => ("Simple", Some(super::prepare_for_indexing(s))),
            super::TermDefinition::Image(_) => ("Image", None),
            super::TermDefinition::Deinflection { .. } => ("Deinflection", None),
            super::TermDefinition::Complex(_) => ("Complex", None),
        };
        let value = bincode::encode_to_vec(&sourced_def.info, BINCODE_CONFIGURATION)
            .expect("Failed to encode TermDefinition");
        conn.execute(
            "INSERT OR IGNORE INTO TermDefinitions (term, def_type, value, source_id, simple_index) VALUES (?, ?, ?, ?, ?)",
            (
                term.as_str(),
                def_type,
                value,
                sourced_def.source_id.0,
                simple_index.as_deref(),
            ),
        )?;
    }

    // Insert frequencies
    for sourced_freq in &new_data.frequencies {
        conn.execute(
            "INSERT OR IGNORE INTO TermFrequencies (term, frequency, source_id) VALUES (?, ?, ?)",
            (term.as_str(), sourced_freq.info, sourced_freq.source_id.0),
        )?;
    }

    // Insert definition tags
    for sourced_tag in &new_data.definition_tags {
        // Ensure tag exists in Tags table
        let tag_info_inner = TagInfoInner {
            name: sourced_tag.info.clone(),
            category: None,
            relevance: 0,
            description: None,
        };
        let _ = add_tag(conn, sourced_tag.source_id, tag_info_inner);
        conn.execute(
            "INSERT OR IGNORE INTO DefinitionTags (term, tag, source_id) VALUES (?, ?, ?)",
            (term.as_str(), &sourced_tag.info, sourced_tag.source_id.0),
        )?;
    }

    // Insert term tags
    for sourced_tag in &new_data.term_tags {
        // Ensure tag exists in Tags table
        let tag_info_inner = TagInfoInner {
            name: sourced_tag.info.clone(),
            category: None,
            relevance: 0,
            description: None,
        };
        let _ = add_tag(conn, sourced_tag.source_id, tag_info_inner);
        conn.execute(
            "INSERT OR IGNORE INTO TermTags (term, tag, source_id) VALUES (?, ?, ?)",
            (term.as_str(), &sourced_tag.info, sourced_tag.source_id.0),
        )?;
    }

    // Insert deinflection rules
    for sourced_rule in &new_data.deinflection_rules {
        conn.execute(
            "INSERT OR IGNORE INTO DeinflectionRules (term, rule, source_id) VALUES (?, ?, ?)",
            (term.as_str(), &sourced_rule.info, sourced_rule.source_id.0),
        )?;
    }

    // Insert pitch info
    for (reading, pitch_info) in &new_data.pitch {
        let devoiced_sounds_str = pitch_info
            .devoiced_sounds
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let nasal_sounds_str = pitch_info
            .nasal_sounds
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        conn.execute(
            "INSERT OR IGNORE INTO TermPitch (term, reading, downstep_position, devoiced_sounds, nasal_sounds) VALUES (?, ?, ?, ?, ?)",
            (
                term.as_str(),
                reading,
                pitch_info.downstep_position as u32,
                devoiced_sounds_str,
                nasal_sounds_str,
            ),
        )?;
    }

    // Insert IPA info
    for (reading, ipa_str) in &new_data.ipa {
        conn.execute(
            "INSERT OR IGNORE INTO TermIpa (term, reading, ipa) VALUES (?, ?, ?)",
            (term.as_str(), reading, ipa_str),
        )?;
    }

    // Insert sort info
    for sourced_sort in &new_data.sort_info {
        conn.execute(
            "INSERT OR IGNORE INTO TermSortInfo (term, sort_value, source_id) VALUES (?, ?, ?)",
            (term.as_str(), sourced_sort.info, sourced_sort.source_id.0),
        )?;
    }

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
