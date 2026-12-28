//! Tests for the dictionary. Each test builds its own small Yomitan dictionaries in a temporary
//! directory, so they need no files from outside the repository and leave nothing behind.

use super::*;
use serde_json::json;
use std::io::Write;
use std::path::Path;
use tempfile::TempDir;

/// Write a Yomitan dictionary zip made of the given JSON files, plus one image asset
fn write_zip(path: &Path, files: &[(&str, serde_json::Value)]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, contents) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(contents.to_string().as_bytes()).unwrap();
    }
    zip.start_file("img/a.png", options).unwrap();
    zip.write_all(b"not really a png").unwrap();
    zip.finish().unwrap();
}

/// A dictionary with one of everything: terms, a tag bank, frequency, pitch and IPA metadata,
/// kanji and kanji frequency
fn words_dict(dir: &Path) -> YomitanDict {
    // Structured content in the style of Jitendex: the gloss list is marked, and next to it
    // is an example sentence that must not be searchable as a meaning of the word
    let school = json!({"type": "structured-content", "content": [
        {"tag": "ul", "data": {"content": "glossary"}, "content": [
            {"tag": "li", "content": "school"},
            {"tag": "li", "content": ["place of ", {"tag": "span", "content": "learning"}]}
        ]},
        {"tag": "div", "data": {"content": "example"}, "content": "the dog ate my homework"}
    ]});
    let path = dir.join("words.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Words", "format": 3, "revision": "1", "author": "tester"}),
            ),
            (
                "tag_bank_1.json",
                json!([
                    ["n", "partOfSpeech", 0, "noun", 0],
                    ["common", "frequent", -5, "common word", 0]
                ]),
            ),
            (
                "term_bank_1.json",
                json!([
                    [
                        "犬",
                        "いぬ",
                        "n",
                        "",
                        10,
                        ["dog (Canis lupus familiaris)", "canine"],
                        1,
                        "common"
                    ],
                    ["食べる", "たべる", "v1", "v1", 5, ["to eat"], 2, ""],
                    ["熱狗", "ホットドッグ", "n", "", 1, ["hot dog"], 3, ""],
                    ["盲導犬", "もうどうけん", "n", "", 0, ["guide dog"], 4, ""],
                    ["学校", "がっこう", "n", "", 0, [school], 5, ""],
                    ["ねこ", "", "n", "", 0, ["cat"], 6, ""]
                ]),
            ),
            (
                "term_meta_bank_1.json",
                json!([
                    ["犬", "freq", {"value": 100, "displayValue": "100"}],
                    ["熱狗", "freq", 5000],
                    ["食べる", "pitch", {"reading": "たべる", "pitches": [
                        {"position": 2},
                        {"position": 0, "devoice": [1], "nasal": 2}
                    ]}],
                    ["犬", "ipa", {"reading": "いぬ", "transcriptions": [{"ipa": "[inɯ]"}]}]
                ]),
            ),
            (
                "kanji_bank_1.json",
                json!([
                    ["犬", "ケン", "いぬ", "jouyou", ["dog", "hound"], {}],
                    ["猫", "ビョウ", "ねこ", "jouyou", ["cat"], {}]
                ]),
            ),
            ("kanji_meta_bank_1.json", json!([["犬", "freq", 300]])),
        ],
    );
    YomitanDict::from_zip(&path).unwrap()
}

/// A second dictionary that overlaps with the first on 犬
fn names_dict(dir: &Path) -> YomitanDict {
    let path = dir.join("names.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Names", "format": 3, "revision": "1"}),
            ),
            (
                "term_bank_1.json",
                json!([
                    ["犬", "いぬ", "name", "", 0, ["Inu (surname)"], 9, ""],
                    ["山田", "やまだ", "name", "", 0, ["Yamada"], 10, ""]
                ]),
            ),
            (
                "kanji_bank_1.json",
                json!([["犬", "ケン", "", "", ["dog (animal)"], {}]]),
            ),
        ],
    );
    YomitanDict::from_zip(&path).unwrap()
}

/// A frequency-only dictionary
fn freq_dict(dir: &Path) -> YomitanDict {
    let path = dir.join("freq.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Freq", "format": 3, "revision": "1", "frequencyMode": "rank-based"}),
            ),
            (
                "term_meta_bank_1.json",
                json!([["熱狗", "freq", 5], ["食べる", "freq", 7]]),
            ),
        ],
    );
    YomitanDict::from_zip(&path).unwrap()
}

/// A temporary directory and an empty dictionary inside it
fn new_dictionary() -> (TempDir, Dictionary) {
    let dir = TempDir::new().unwrap();
    let dict = Dictionary::new(dir.path().join("dict")).unwrap();
    (dir, dict)
}

fn terms(results: &[TermInfo]) -> Vec<&str> {
    results.iter().map(|t| t.term.as_str()).collect()
}

fn count(dict: &Dictionary, table: &str) -> i64 {
    dict.database
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// Every table that holds dictionary data
const TABLES: [&str; 18] = [
    "Terms",
    "TermReadings",
    "TermDefinitions",
    "TermFrequencies",
    "TermTags",
    "DefinitionTags",
    "DeinflectionRules",
    "TermPitch",
    "TermIpa",
    "TermSortInfo",
    "TermMeaningIndex",
    "Kanji",
    "KanjiReadings",
    "KanjiMeanings",
    "KanjiTags",
    "KanjiFrequencies",
    "KanjiMeaningIndex",
    "Tags",
];

#[test]
fn import_and_exact_lookup() {
    let (dir, mut dict) = new_dictionary();
    let mut progress = Vec::new();
    dict.add_yomitan_with_progress(words_dict(dir.path()), |p| progress.push(p))
        .unwrap();

    // Progress is counted in bytes of bank file. It only goes up, and ends at the total.
    let total = progress[0].total;
    assert!(total > 0);
    assert!(progress.iter().all(|p| p.total == total));
    assert_eq!(progress.last().unwrap().done, total);
    assert!(progress.windows(2).all(|w| w[0].done < w[1].done));
    assert!(progress.len() > 5, "progress is reported within a file");

    let metadata = dict.get_metadata();
    assert_eq!(metadata.dictionaries.len(), 1);
    assert_eq!(metadata.dictionaries[0].title, "Test Words");
    assert_eq!(metadata.dictionaries[0].id, SourceID(1));
    assert_eq!(metadata.source_order, vec![SourceID(1)]);

    let inu = dict.lookup_term("犬").expect("犬 was imported");
    assert_eq!(inu.readings, vec!["いぬ"]);
    assert_eq!(
        inu.definitions
            .iter()
            .map(|d| d.definition.clone())
            .collect::<Vec<_>>(),
        vec![
            TermDefinition::Simple("dog (Canis lupus familiaris)".to_string()),
            TermDefinition::Simple("canine".to_string()),
        ]
    );
    assert!(
        inu.definitions
            .iter()
            .all(|d| d.source.title == "Test Words")
    );
    assert_eq!(inu.frequencies.len(), 1);
    assert_eq!(inu.frequencies[0].frequency, 100);
    assert_eq!(inu.ipa.len(), 1);
    assert_eq!(inu.ipa[0].ipa, "[inɯ]");

    // Tags are resolved against the tag bank
    assert_eq!(inu.tags.len(), 1);
    assert_eq!(inu.tags[0].name, "common");
    assert_eq!(inu.tags[0].category.as_deref(), Some("frequent"));
    assert_eq!(inu.tags[0].relevance, -5);
    let definition_tags = inu.definitions[0].get_tags();
    assert_eq!(definition_tags.len(), 1);
    assert_eq!(definition_tags[0].description.as_deref(), Some("noun"));

    // A tag the tag bank does not describe still resolves, without details
    let taberu = dict.lookup_term("食べる").unwrap();
    let v1 = &taberu.definitions[0].get_tags()[0];
    assert_eq!((v1.name.as_str(), v1.category.as_deref()), ("v1", None));
    assert_eq!(taberu.deinflection_rules[0].rule, "v1");

    // Both pitch patterns of the reading are kept
    assert_eq!(taberu.pitch.len(), 2);
    assert_eq!(taberu.pitch[0].get_downstep_position(), 2);
    assert_eq!(taberu.pitch[1].get_downstep_position(), 0);
    assert_eq!(taberu.pitch[1].get_devoiced_sounds(), vec![1]);
    assert_eq!(taberu.pitch[1].get_nasal_sounds(), vec![2]);

    // A kana-only term has no separate reading, and the metadata type is not stored as one
    assert!(dict.lookup_term("ねこ").unwrap().readings.is_empty());
    assert_eq!(count(&dict, "TermReadings"), 5);

    assert!(dict.lookup_term("存在しない").is_none());

    let kanji = dict.lookup_kanji('犬').expect("犬 was imported");
    assert_eq!(kanji.get_onyomi(), vec!["ケン"]);
    assert_eq!(kanji.get_kunyomi(), vec!["いぬ"]);
    assert_eq!(
        kanji
            .meanings
            .iter()
            .map(|m| m.meaning.as_str())
            .collect::<Vec<_>>(),
        vec!["dog", "hound"]
    );
    assert_eq!(kanji.tags[0].name, "jouyou");
    assert_eq!(kanji.frequencies[0].frequency, 300);
    assert!(dict.lookup_kanji('鳥').is_none());

    // One Tags row per tag, however many entries use it
    assert_eq!(count(&dict, "Tags"), 4);

    // The asset was unpacked into the folder of its source
    assert!(dir.path().join("dict/assets/1/img/a.png").exists());
}

#[test]
fn lookup_by_reading() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();

    // Hiragana, katakana and romaji all find the same entry
    assert_eq!(terms(&dict.lookup_term_by_reading("いぬ")), vec!["犬"]);
    assert_eq!(terms(&dict.lookup_term_by_reading("イヌ")), vec!["犬"]);
    assert_eq!(terms(&dict.lookup_term_by_reading("inu")), vec!["犬"]);
    assert_eq!(
        terms(&dict.lookup_term_by_reading("taberu")),
        vec!["食べる"]
    );
    assert_eq!(terms(&dict.lookup_term_by_reading("gakkou")), vec!["学校"]);
    // A reading the dictionary wrote in katakana is found from hiragana and romaji too
    assert_eq!(
        terms(&dict.lookup_term_by_reading("ほっとどっぐ")),
        vec!["熱狗"]
    );
    assert_eq!(
        terms(&dict.lookup_term_by_reading("hottodoggu")),
        vec!["熱狗"]
    );
    assert!(dict.lookup_term_by_reading("いぬい").is_empty());
    // Mixed kana and romaji is not a reading
    assert!(dict.lookup_term_by_reading("いnu").is_empty());

    // Onyomi are stored in katakana, kunyomi in hiragana
    for reading in ["ken", "けん", "ケン", "inu"] {
        let kanji = dict.lookup_kanji_by_reading(reading);
        assert_eq!(kanji.len(), 1, "{reading}");
        assert_eq!(kanji[0].get_character(), "犬");
    }
    assert_eq!(
        dict.lookup_kanji_by_reading("ねこ")[0].get_character(),
        "猫"
    );
}

#[test]
fn lookup_by_meaning_is_full_text_and_ranked() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();

    // A word inside a longer gloss matches. 犬 is first because its gloss is "dog" once the
    // bracketed part is ignored; 熱狗 is ahead of 盲導犬 because it has a frequency.
    // 学校 only mentions a dog in an example sentence, which is not indexed.
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("dog")),
        vec!["犬", "熱狗", "盲導犬"]
    );

    // Case and word order do not matter, every word has to match
    assert_eq!(terms(&dict.lookup_term_by_meaning("DOG hot")), vec!["熱狗"]);
    assert!(dict.lookup_term_by_meaning("dog cat").is_empty());

    // Stemming: other forms of a word match, and the "to" of an infinitive is optional
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("eating")),
        vec!["食べる"]
    );
    assert_eq!(terms(&dict.lookup_term_by_meaning("eat")), vec!["食べる"]);
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("to eat")),
        vec!["食べる"]
    );
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("dogs hot")),
        vec!["熱狗"]
    );

    // Glosses inside structured content are found, including text split across child nodes
    assert_eq!(terms(&dict.lookup_term_by_meaning("school")), vec!["学校"]);
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("place of learning")),
        vec!["学校"]
    );
    assert!(dict.lookup_term_by_meaning("homework").is_empty());
    // Notes in brackets are not indexed, so they do not dilute the ranking
    assert!(dict.lookup_term_by_meaning("canis").is_empty());

    // Nothing the user types is treated as query syntax
    for query in [
        "", "   ", "\"", "dog OR", "NOT", "dog*", "(dog", "text:dog", "-",
    ] {
        let _ = dict.lookup_term_by_meaning(query);
    }
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("\"dog\" (hot)")),
        vec!["熱狗"]
    );

    let kanji = dict.lookup_kanji_by_meaning("dog");
    assert_eq!(kanji.len(), 1);
    assert_eq!(kanji[0].get_character(), "犬");
    assert_eq!(
        dict.lookup_kanji_by_meaning("hounds")[0].get_character(),
        "犬"
    );
}

#[test]
fn exact_gloss_ranks_above_a_more_frequent_partial_match() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    // 熱狗 ("hot dog") now has rank 5, far more common than 犬 at rank 100
    dict.add_yomitan(freq_dict(dir.path())).unwrap();

    assert_eq!(
        terms(&dict.lookup_term_by_meaning("dog")),
        vec!["犬", "熱狗", "盲導犬"]
    );
}

#[test]
fn lookup_all_puts_direct_matches_before_meaning_matches() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();

    let term_names = |results: Vec<Info>| -> Vec<String> {
        results
            .into_iter()
            .filter_map(|info| match info {
                Info::Term(t) => Some(t.term),
                Info::Kanji(_) => None,
            })
            .collect()
    };

    // An English word goes through the meaning search
    assert_eq!(
        term_names(dict.lookup_all("dog")),
        vec!["犬", "熱狗", "盲導犬"]
    );
    // Romaji is tried as a reading
    assert_eq!(term_names(dict.lookup_all("inu")), vec!["犬"]);
    // An exact match on a word with kanji returns just that word
    assert_eq!(term_names(dict.lookup_all("学校")), vec!["学校"]);

    // A single kanji returns the character and the word
    let results = dict.lookup_all("犬");
    assert!(
        results
            .iter()
            .any(|i| matches!(i, Info::Kanji(k) if k.get_character() == "犬"))
    );
    assert!(
        results
            .iter()
            .any(|i| matches!(i, Info::Term(t) if t.term == "犬"))
    );
    // An English word also searches kanji meanings
    assert!(
        dict.lookup_all("cat")
            .iter()
            .any(|i| matches!(i, Info::Kanji(k) if k.get_character() == "猫"))
    );
}

#[test]
fn dictionaries_merge_with_per_source_attribution() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan_multiple(vec![words_dict(dir.path()), names_dict(dir.path())])
        .unwrap();

    let ids: Vec<SourceID> = dict
        .get_metadata()
        .dictionaries
        .iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(ids, vec![SourceID(1), SourceID(2)]);

    // One entry for 犬, holding the definitions of both dictionaries in import order
    let inu = dict.lookup_term("犬").unwrap();
    let by_source: Vec<(&str, u16)> = inu
        .definitions
        .iter()
        .map(|d| (d.source.title.as_str(), d.source.source_id.0))
        .collect();
    assert_eq!(
        by_source,
        vec![("Test Words", 1), ("Test Words", 1), ("Test Names", 2)]
    );
    // Both gave the reading いぬ, it is listed once
    assert_eq!(inu.readings, vec!["いぬ"]);
    // A definition only shows the tags of its own dictionary
    assert_eq!(inu.definitions[0].get_tags()[0].name, "n");
    assert_eq!(inu.definitions[2].get_tags()[0].name, "name");

    let kanji = dict.lookup_kanji('犬').unwrap();
    let meanings: Vec<(&str, &str)> = kanji
        .meanings
        .iter()
        .map(|m| (m.meaning.as_str(), m.source.title.as_str()))
        .collect();
    assert_eq!(
        meanings,
        vec![
            ("dog", "Test Words"),
            ("hound", "Test Words"),
            ("dog (animal)", "Test Names")
        ]
    );
    assert_eq!(kanji.get_onyomi(), vec!["ケン"]);
}

#[test]
fn source_order_is_validated_and_persisted() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan_multiple(vec![words_dict(dir.path()), names_dict(dir.path())])
        .unwrap();
    assert_eq!(
        dict.get_metadata().source_order,
        vec![SourceID(1), SourceID(2)]
    );

    // Unknown IDs and incomplete orders are rejected and change nothing
    assert!(dict.set_source_order(vec![SourceID(2)]).is_err());
    assert!(
        dict.set_source_order(vec![SourceID(2), SourceID(7)])
            .is_err()
    );
    assert_eq!(
        dict.get_metadata().source_order,
        vec![SourceID(1), SourceID(2)]
    );

    dict.set_source_order(vec![SourceID(2), SourceID(1)])
        .unwrap();
    drop(dict);

    // The order survives a restart
    let dict = Dictionary::load(dir.path().join("dict")).unwrap();
    assert_eq!(
        dict.get_metadata().source_order,
        vec![SourceID(2), SourceID(1)]
    );
    assert_eq!(
        dict.get_dictionary_names(),
        vec!["Test Words", "Test Names"]
    );
}

#[test]
fn importing_a_dictionary_twice_is_a_no_op() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    let before: Vec<i64> = TABLES.iter().map(|t| count(&dict, t)).collect();

    dict.add_yomitan(words_dict(dir.path())).unwrap();

    let after: Vec<i64> = TABLES.iter().map(|t| count(&dict, t)).collect();
    assert_eq!(before, after);
    assert_eq!(dict.get_metadata().dictionaries.len(), 1);
    assert_eq!(dict.get_metadata().source_order, vec![SourceID(1)]);
    // The skipped import did not use up a source ID
    assert_eq!(dict.get_metadata().last_source_id, 1);
    assert_eq!(dict.lookup_term("犬").unwrap().definitions.len(), 2);
}

#[test]
fn removing_a_dictionary_removes_everything_it_added() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan_multiple(vec![
        words_dict(dir.path()),
        names_dict(dir.path()),
        freq_dict(dir.path()),
    ])
    .unwrap();

    dict.remove_dict(SourceID(1)).unwrap();

    // 犬 is still in "Test Names", with only what that dictionary gave it
    let inu = dict.lookup_term("犬").unwrap();
    assert_eq!(inu.definitions.len(), 1);
    assert_eq!(inu.definitions[0].source.title, "Test Names");
    assert_eq!(inu.readings, vec!["いぬ"]);
    assert!(inu.frequencies.is_empty());
    assert!(inu.ipa.is_empty());
    assert!(inu.tags.is_empty());

    // 食べる still has a frequency from "Test Freq", but its reading and pitch are gone
    let taberu = dict.lookup_term("食べる").unwrap();
    assert!(taberu.readings.is_empty());
    assert!(taberu.pitch.is_empty());
    assert!(taberu.definitions.is_empty());
    assert_eq!(taberu.frequencies[0].frequency, 7);
    assert!(dict.lookup_term_by_reading("たべる").is_empty());

    // Terms and kanji nothing else refers to are gone, from the search index too
    assert!(dict.lookup_term("学校").is_none());
    assert!(dict.lookup_term("ねこ").is_none());
    assert!(dict.lookup_kanji('猫').is_none());
    assert!(dict.lookup_term_by_meaning("dog").is_empty());
    assert!(dict.lookup_term_by_meaning("school").is_empty());
    let kanji = dict.lookup_kanji('犬').unwrap();
    assert_eq!(kanji.meanings.len(), 1);
    assert_eq!(kanji.meanings[0].source.title, "Test Names");
    assert!(kanji.get_kunyomi().is_empty());
    assert_eq!(dict.lookup_kanji_by_meaning("dog").len(), 1);
    assert!(dict.lookup_kanji_by_meaning("hound").is_empty());

    // The metadata, the source order and the assets follow
    let ids: Vec<SourceID> = dict
        .get_metadata()
        .dictionaries
        .iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(ids, vec![SourceID(2), SourceID(3)]);
    assert_eq!(
        dict.get_metadata().source_order,
        vec![SourceID(2), SourceID(3)]
    );
    assert!(!dir.path().join("dict/assets/1").exists());
    // The remaining dictionaries can still be reordered
    dict.set_source_order(vec![SourceID(3), SourceID(2)])
        .unwrap();

    // A removed dictionary can be imported again, under a new ID
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    assert_eq!(dict.lookup_term("犬").unwrap().definitions.len(), 3);
    assert_eq!(
        dict.get_metadata().dictionaries.last().unwrap().id,
        SourceID(4)
    );

    // Removing every dictionary leaves every table empty
    for id in [2, 3, 4] {
        dict.remove_dict(SourceID(id)).unwrap();
    }
    for table in TABLES {
        assert_eq!(count(&dict, table), 0, "{table} still has rows");
    }
    assert!(dict.lookup_all("犬").is_empty());
    assert!(dict.get_metadata().dictionaries.is_empty());
}

#[test]
fn failed_import_leaves_no_trace() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(names_dict(dir.path())).unwrap();
    let rows_before: Vec<i64> = TABLES.iter().map(|t| count(&dict, t)).collect();

    // Make the import fail part of the way through: the kanji and tags are written first, then
    // the first term fails because one of its tables is missing
    dict.database
        .execute_batch("ALTER TABLE TermSortInfo RENAME TO Hidden")
        .unwrap();
    let result = dict.add_yomitan(words_dict(dir.path()));
    assert!(matches!(result, Err(DictionaryError::SQLiteError(_))));
    dict.database
        .execute_batch("ALTER TABLE Hidden RENAME TO TermSortInfo")
        .unwrap();

    // Nothing was written to the database
    let rows_after: Vec<i64> = TABLES.iter().map(|t| count(&dict, t)).collect();
    assert_eq!(rows_before, rows_after);
    assert!(dict.lookup_kanji('猫').is_none());

    // The metadata does not mention the dictionary, in memory or on disk
    assert_eq!(dict.get_dictionary_names(), vec!["Test Names"]);
    assert_eq!(dict.get_metadata().last_source_id, 1);
    let on_disk: DictionaryMetadata = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("dict/metadata.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(on_disk.dictionaries.len(), 1);
    assert_eq!(on_disk.source_order, vec![SourceID(1)]);

    // Its assets were cleaned up
    assert!(!dir.path().join("dict/assets/2").exists());

    // And the same dictionary imports cleanly afterwards
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    assert_eq!(
        dict.get_dictionary_names(),
        vec!["Test Names", "Test Words"]
    );
    assert!(dict.lookup_kanji('猫').is_some());
}

/// A dictionary spread over several bank files, listed in the zip out of order
fn split_dict(dir: &Path, last_file: serde_json::Value) -> YomitanDict {
    let path = dir.join("split.zip");
    write_zip(
        &path,
        &[
            (
                "term_meta_bank_1.json",
                json!([["一", "freq", 1], ["二", "freq", 2]]),
            ),
            (
                "term_bank_1.json",
                json!([["一", "いち", "n", "", 0, ["one"], 1, ""]]),
            ),
            (
                "index.json",
                json!({"title": "Test Split", "format": 3, "revision": "1"}),
            ),
            (
                "term_bank_2.json",
                json!([
                    ["二", "に", "n", "", 0, ["two"], 2, ""],
                    ["一", "ひと", "n", "", 0, ["single"], 3, ""]
                ]),
            ),
            (
                "tag_bank_1.json",
                json!([["n", "partOfSpeech", 0, "noun", 0]]),
            ),
            ("term_bank_3.json", last_file),
        ],
    );
    let mut dict = YomitanDict::from_zip(&path).unwrap();
    // One file per batch, so that the import really is spread over several batches
    dict.batch_bytes = 1;
    dict
}

#[test]
fn import_in_batches_keeps_the_order_of_the_files() {
    let (dir, mut dict) = new_dictionary();
    let three = json!([["三", "さん", "n", "", 0, ["three"], 4, ""]]);
    let split = split_dict(dir.path(), three);
    // Tag bank, three term banks, one term meta bank
    assert_eq!(split.batches().len(), 5);
    dict.add_yomitan(split).unwrap();

    assert_eq!(count(&dict, "Terms"), 3);
    // Definitions and readings are in the order of the bank files, then of the entries
    let one = dict.lookup_term("一").unwrap();
    assert_eq!(one.readings, vec!["いち", "ひと"]);
    assert_eq!(
        one.definitions
            .iter()
            .map(|d| d.definition.clone())
            .collect::<Vec<_>>(),
        vec![
            TermDefinition::Simple("one".into()),
            TermDefinition::Simple("single".into())
        ]
    );
    assert_eq!(one.frequencies[0].frequency, 1);
    // The tag bank was read, wherever it was in the zip
    assert_eq!(
        one.definitions[0].tags[0].description.as_deref(),
        Some("noun")
    );
    assert!(dict.lookup_term("三").is_some());
}

#[test]
fn a_bad_file_in_a_later_batch_rolls_back_the_earlier_batches() {
    let (dir, mut dict) = new_dictionary();
    // The last term bank is not a list of terms. By the time it is read, the tag bank and
    // the first two term banks have been written inside the transaction.
    let split = split_dict(dir.path(), json!([["三", "さん"]]));
    let result = dict.add_yomitan(split);
    assert!(matches!(result, Err(DictionaryError::YomitanError(_))));

    for table in TABLES {
        assert_eq!(count(&dict, table), 0, "{table} has rows");
    }
    assert!(dict.get_metadata().dictionaries.is_empty());
    assert!(!dir.path().join("dict/assets/1").exists());

    // The corrected dictionary then imports
    let three = json!([["三", "さん", "n", "", 0, ["three"], 4, ""]]);
    dict.add_yomitan(split_dict(dir.path(), three)).unwrap();
    assert_eq!(count(&dict, "Terms"), 3);
}

#[test]
fn loading_entries_together_gives_the_same_as_one_by_one() {
    let (dir, mut dict) = new_dictionary();
    // Three dictionaries that overlap, so entries have rows from several sources in most tables
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    dict.add_yomitan(names_dict(dir.path())).unwrap();
    dict.add_yomitan(freq_dict(dir.path())).unwrap();
    let three = json!([["三", "さん", "n", "", 0, ["three"], 4, ""]]);
    dict.add_yomitan(split_dict(dir.path(), three)).unwrap();
    // The same pitch and reading again from another source, which the queries have to merge
    dict.database
        .execute_batch(
            "INSERT OR IGNORE INTO TermPitch SELECT term, reading, downstep_position, devoiced_sounds, nasal_sounds, 9 FROM TermPitch;
             INSERT OR IGNORE INTO TermReadings SELECT term, reading, 9 FROM TermReadings;
             INSERT OR IGNORE INTO TermIpa SELECT term, reading, ipa, 9 FROM TermIpa;
             INSERT OR IGNORE INTO KanjiReadings SELECT kanji, reading, reading_type, 9 FROM KanjiReadings;",
        )
        .unwrap();

    let column = |sql: &str| -> Vec<String> {
        let mut stmt = dict.database.prepare(sql).unwrap();
        let rows = stmt.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let all_terms = column("SELECT term FROM Terms ORDER BY term");
    let all_kanji = column("SELECT kanji FROM Kanji ORDER BY kanji");
    assert!(all_terms.len() >= 9 && all_kanji.len() >= 2);

    // Every order and size matters: the result has to follow the order asked for, not the
    // order of the tables. So: forwards, backwards, every prefix, and with keys that are missing.
    let with_missing = |keys: &[String]| -> Vec<String> {
        let mut keys = keys.to_vec();
        keys.insert(1, "存在しない".to_string());
        keys.push("x".to_string());
        keys
    };
    let reversed = |keys: &[String]| keys.iter().rev().cloned().collect::<Vec<_>>();
    let mut term_lists = vec![
        all_terms.clone(),
        reversed(&all_terms),
        with_missing(&all_terms),
        vec!["存在しない".to_string(), "x".to_string()],
        Vec::new(),
    ];
    term_lists.extend((1..all_terms.len()).map(|n| reversed(&all_terms[..n])));
    for terms in &term_lists {
        let together = db::get_terms(&dict.database, terms).unwrap();
        let one_by_one = db::get_terms_one_by_one(&dict.database, terms).unwrap();
        assert_eq!(together, one_by_one, "terms {terms:?}");
    }
    // The entries really do have something in the tables being compared
    let inu = &db::get_terms(&dict.database, &all_terms).unwrap()
        [all_terms.iter().position(|t| t == "犬").unwrap()];
    assert_eq!(inu.definitions.len(), 3);
    assert_eq!((inu.frequencies.len(), inu.ipa.len()), (1, 1));
    assert_eq!(inu.sort_info.len(), 2);

    for kanji in [
        all_kanji.clone(),
        reversed(&all_kanji),
        with_missing(&all_kanji),
        all_kanji[..1].to_vec(),
        Vec::new(),
    ] {
        let together = db::get_all_kanji(&dict.database, &kanji).unwrap();
        let one_by_one = db::get_all_kanji_one_by_one(&dict.database, &kanji).unwrap();
        assert_eq!(together, one_by_one, "kanji {kanji:?}");
    }

    // A key listed twice is loaded once
    let twice = vec!["犬".to_string(), "ねこ".to_string(), "犬".to_string()];
    let loaded = db::get_terms(&dict.database, &twice).unwrap();
    assert_eq!(
        loaded.iter().map(|t| t.term.as_str()).collect::<Vec<_>>(),
        vec!["犬", "ねこ"]
    );
}

#[test]
fn a_repeated_definition_is_stored_once_whatever_its_data_attributes() {
    // Structured content with several `data` attributes, listed twice for each of 40 terms.
    // The second copy is recognised by comparing encoded bytes, so the encoding has to be
    // the same every time. When `data` was a HashMap it was not, and some copies got through.
    let definition = json!({"type": "structured-content", "content": {
        "tag": "div",
        "data": {"content": "glossary", "class": "a", "sense": "1", "pos": "n", "extra": "x"},
        "content": "meaning"
    }});
    let terms: Vec<serde_json::Value> = (0..40)
        .flat_map(|i| {
            let term = json!([
                format!("語{i}"),
                "ご",
                "n",
                "",
                0,
                [definition.clone()],
                i,
                ""
            ]);
            [term.clone(), term]
        })
        .collect();
    let (dir, mut dict) = new_dictionary();
    let path = dir.path().join("repeats.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Repeats", "format": 3, "revision": "1"}),
            ),
            ("term_bank_1.json", json!(terms)),
        ],
    );
    dict.add_yomitan(YomitanDict::from_zip(&path).unwrap())
        .unwrap();
    assert_eq!(count(&dict, "TermDefinitions"), 40);
    assert_eq!(count(&dict, "TermMeaningIndex"), 40);
}

#[test]
fn a_database_error_is_reported_and_does_not_panic() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();

    // A tag whose stored bytes cannot be decoded
    dict.database
        .execute("UPDATE Tags SET data = x'ff' WHERE tag = 'n'", [])
        .unwrap();
    assert!(matches!(
        dict.try_lookup_term("犬"),
        Err(DictionaryError::BincodeError)
    ));
    assert!(dict.lookup_term("犬").is_none());

    // A table that cannot be read at all, as with a damaged file
    dict.database
        .execute_batch("ALTER TABLE TermDefinitions RENAME TO Hidden")
        .unwrap();
    assert!(matches!(
        dict.try_lookup_term("犬"),
        Err(DictionaryError::SQLiteError(_))
    ));
    assert!(matches!(
        dict.try_lookup_term_by_reading("いぬ"),
        Err(DictionaryError::SQLiteError(_))
    ));
    assert!(matches!(
        dict.try_lookup_all("いぬ"),
        Err(DictionaryError::SQLiteError(_))
    ));
    // The plain lookups log the error and find nothing
    assert!(dict.lookup_term("犬").is_none());
    assert!(dict.lookup_term_by_reading("いぬ").is_empty());
    assert!(dict.lookup_all("犬").is_empty());
    // Kanji do not touch the missing table
    assert!(dict.try_lookup_kanji('猫').unwrap().is_some());
}

#[test]
fn occurrence_counts_sort_the_other_way_from_ranks() {
    let (dir, mut dict) = new_dictionary();
    let write = |name: &str, files: &[(&str, serde_json::Value)]| {
        let path = dir.path().join(name);
        write_zip(&path, files);
        YomitanDict::from_zip(&path).unwrap()
    };
    // Four words read こう, all meaning "thing"
    dict.add_yomitan(write(
        "words.zip",
        &[
            (
                "index.json",
                json!({"title": "Words", "format": 3, "revision": "1"}),
            ),
            (
                "term_bank_1.json",
                json!([
                    ["甲", "こう", "n", "", 0, ["thing"], 1, ""],
                    ["乙", "こう", "n", "", 0, ["thing"], 2, ""],
                    ["丙", "こう", "n", "", 0, ["thing"], 3, ""],
                    ["丁", "こう", "n", "", 0, ["thing"], 4, ""]
                ]),
            ),
        ],
    ))
    .unwrap();
    // Counts: 丙 was seen 9000 times and 甲 5 times, so 丙 is the more common
    dict.add_yomitan(write(
        "counts.zip",
        &[
            (
                "index.json",
                json!({"title": "Counts", "format": 3, "revision": "1", "frequencyMode": "occurrence-based"}),
            ),
            (
                "term_meta_bank_1.json",
                json!([["甲", "freq", 5], ["丙", "freq", 9000], ["乙", "freq", 1]]),
            ),
        ],
    ))
    .unwrap();
    // Ranks: 乙 is the 300th most common word. Nothing ranks the others.
    dict.add_yomitan(write(
        "ranks.zip",
        &[
            (
                "index.json",
                json!({"title": "Ranks", "format": 3, "revision": "1", "frequencyMode": "rank-based"}),
            ),
            ("term_meta_bank_1.json", json!([["乙", "freq", 300]])),
        ],
    ))
    .unwrap();

    let found = |query: &str| -> Vec<String> {
        dict.lookup_all(query)
            .into_iter()
            .filter_map(|info| match info {
                Info::Term(t) => Some(t.term),
                Info::Kanji(_) => None,
            })
            .collect()
    };
    // Ranked first, then by count with the highest first, then the word nobody counted.
    // Treating the counts as ranks would have put 乙 (1), 甲 (5) and then 丙 (9000).
    assert_eq!(found("こう"), vec!["乙", "丙", "甲", "丁"]);
    // The search by meaning ranks by rank-based frequency only: 乙 first, and the others in
    // the order of the search index, not by their counts read as ranks
    assert_eq!(found("thing"), vec!["乙", "甲", "丙", "丁"]);
}

#[test]
fn the_word_asked_for_comes_before_kanji_found_by_meaning() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    // A kanji whose meaning, in a Japanese kanji dictionary, is the word being looked up
    let path = dir.path().join("kanji.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Kanji", "format": 3, "revision": "1"}),
            ),
            (
                "kanji_bank_1.json",
                json!([["喫", "キツ", "", "", ["食う。食べる。"], {}]]),
            ),
        ],
    );
    dict.add_yomitan(YomitanDict::from_zip(&path).unwrap())
        .unwrap();

    let results = dict.lookup_all("食べる");
    assert!(matches!(&results[0], Info::Term(t) if t.term == "食べる"));
    assert!(matches!(&results[1], Info::Kanji(k) if k.character == "喫"));
    assert_eq!(results.len(), 2);
}

/// A dictionary of words with the classes deinflection needs: verbs of each kind, an
/// adjective, and nouns that happen to look like inflected forms
fn grammar_dict(dir: &Path) -> YomitanDict {
    let path = dir.join("grammar.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Grammar", "format": 3, "revision": "1"}),
            ),
            (
                "term_bank_1.json",
                json!([
                    ["食べる", "たべる", "v1", "v1", 0, ["to eat"], 1, ""],
                    ["行く", "いく", "v5", "v5", 0, ["to go"], 2, ""],
                    ["行う", "おこなう", "v5", "v5", 0, ["to carry out"], 3, ""],
                    ["書く", "かく", "v5", "v5", 0, ["to write"], 4, ""],
                    ["切る", "きる", "v5", "v5", 0, ["to cut"], 5, ""],
                    ["着る", "きる", "v1", "v1", 0, ["to wear"], 6, ""],
                    ["来る", "くる", "vk", "vk", 0, ["to come"], 7, ""],
                    ["する", "", "vs", "vs", 0, ["to do"], 8, ""],
                    ["高い", "たかい", "adj-i", "adj-i", 0, ["high"], 9, ""],
                    // Nouns: no word class
                    ["北", "きた", "n", "", 0, ["north"], 10, ""],
                    ["高さ", "たかさ", "n", "", 0, ["height"], 11, ""],
                    ["食べ物", "たべもの", "n", "", 0, ["food"], 12, ""],
                    // A verb whose dictionary does not say what kind of verb it is
                    ["寝る", "ねる", "", "", 0, ["to sleep"], 13, ""],
                    // A noun that takes する, marked in the rules as older dictionaries do,
                    // and one marked inside its definition, as Jitendex does
                    ["勉強", "べんきょう", "n", "vs", 0, ["study"], 15, ""],
                    ["掃除", "そうじ", "", "", 0, [{"type": "structured-content", "content": [
                        {"tag": "span", "data": {"code": "n"}, "content": "noun"},
                        {"tag": "span", "data": {"code": "vs"}, "content": "suru"},
                        {"tag": "ul", "data": {"content": "glossary"}, "content": [
                            {"tag": "li", "content": "cleaning"}
                        ]}
                    ]}], 16, ""],
                    ["出来る", "できる", "v1", "v1", 0, ["to be able to"], 17, ""],
                    ["水", "みず", "n", "", 0, ["water"], 18, ""],
                    ["見る", "みる", "v1", "v1", 0, ["to see"], 19, ""],
                    ["必ず", "かならず", "adv", "", 0, ["without fail"], 20, ""],
                    ["死ぬ", "しぬ", "v5", "v5", 0, ["to die"], 21, ""]
                ]),
            ),
        ],
    );
    YomitanDict::from_zip(&path).unwrap()
}

/// What `text` deinflects to: each term with the chain of inflections, joined
fn deinflected(dict: &Dictionary, text: &str) -> Vec<(String, String)> {
    dict.try_lookup_deinflected(text)
        .unwrap()
        .into_iter()
        .map(|t| {
            let reasons = t.get_inflection().unwrap().reasons.join(", ");
            (t.term, reasons)
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(term, reasons)| (term.to_string(), reasons.to_string()))
        .collect()
}

#[test]
fn inflected_words_are_traced_back_to_dictionary_words() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();

    let cases: [(&str, &[(&str, &str)]); 14] = [
        ("食べました", &[("食べる", "polite past")]),
        (
            "食べられない",
            &[("食べる", "passive or potential, negative")],
        ),
        (
            "食べさせられなかった",
            &[("食べる", "causative, passive or potential, negative, past")],
        ),
        ("高くなかった", &[("高い", "negative, past")]),
        ("書いて", &[("書く", "te-form")]),
        (
            "書かせられた",
            &[("書く", "causative, passive or potential, past")],
        ),
        // 行って is the te-form of both 行く and 行う
        ("行って", &[("行う", "te-form"), ("行く", "te-form")]),
        ("行きたい", &[("行く", "want to (たい)")]),
        ("来なかった", &[("来る", "negative, past")]),
        ("しました", &[("する", "polite past")]),
        // Written in kana, the word is found through its reading
        ("たべました", &[("食べる", "polite past")]),
        ("たかくない", &[("高い", "negative")]),
        // Romaji is read as kana
        ("tabemashita", &[("食べる", "polite past")]),
        ("ikanai", &[("行く", "negative")]),
    ];
    for (text, expected) in cases {
        assert_eq!(deinflected(&dict, text), pairs(expected), "{text}");
    }

    // The inflection records what was looked up and the dictionary form in the same script
    let found = dict.lookup_deinflected("たべました");
    assert_eq!(
        found[0].get_inflection(),
        Some(&Inflection {
            inflected: "たべました".to_string(),
            base: "たべる".to_string(),
            reasons: vec!["polite past".to_string()],
        })
    );
    // The entry is complete, as from any other lookup
    assert_eq!(found[0].readings, vec!["たべる"]);
    assert_eq!(found[0].definitions.len(), 1);
}

/// A frequency dictionary in the shape of the JPDB one: a word written in kanji is listed with
/// its own rank and with the rank of its reading written in kana, and the kana spelling is
/// listed too. With it comes 行る, a rare spelling of the very common やる.
fn ranks_dict(dir: &Path) -> YomitanDict {
    let with_reading =
        |reading: &str, rank: u32| json!({"reading": reading, "frequency": {"value": rank}});
    let path = dir.join("ranks.zip");
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Ranks", "format": 3, "revision": "1", "frequencyMode": "rank-based"}),
            ),
            (
                "term_bank_1.json",
                json!([["行る", "やる", "v5", "v5", 0, ["to go"], 14, ""]]),
            ),
            (
                "term_meta_bank_1.json",
                json!([
                    ["行く", "freq", with_reading("いく", 20)],
                    ["行く", "freq", with_reading("いく", 50)],
                    ["いく", "freq", 50],
                    // The reading's rank comes before the entry for the reading itself
                    ["行る", "freq", with_reading("やる", 2)],
                    ["行る", "freq", with_reading("やる", 9000)],
                    ["やる", "freq", 2],
                    ["行う", "freq", with_reading("おこなう", 400)],
                    // Given without a reading: the readings of 書く are in the other dictionary
                    ["書く", "freq", 30],
                    ["書く", "freq", 7],
                    ["かく", "freq", 7],
                    // Its only number, so it counts even though たべる has the same
                    ["食べる", "freq", with_reading("たべる", 1)],
                    ["たべる", "freq", 1]
                ]),
            ),
        ],
    );
    YomitanDict::from_zip(&path).unwrap()
}

/// Every frequency of every term: (term, frequency, whether it is the rank of the reading)
fn frequency_rows(dict: &Dictionary) -> Vec<(String, u32, bool)> {
    dict.database
        .prepare("SELECT term, frequency, of_reading FROM TermFrequencies ORDER BY 1, 2")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect()
}

#[test]
fn the_rank_of_a_reading_is_told_apart_from_the_rank_of_the_word() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();
    dict.add_yomitan(ranks_dict(dir.path())).unwrap();

    let of_reading: Vec<(String, u32)> = frequency_rows(&dict)
        .into_iter()
        .filter(|(_, _, of_reading)| *of_reading)
        .map(|(term, frequency, _)| (term, frequency))
        .collect();
    assert_eq!(
        of_reading,
        vec![
            ("書く".to_string(), 7),
            ("行く".to_string(), 50),
            ("行る".to_string(), 2),
            ("食べる".to_string(), 1),
        ]
    );

    // The entry says which is which
    let yaru = dict.lookup_term("行る").unwrap();
    let ranks: Vec<(u32, bool)> = yaru
        .frequencies
        .iter()
        .map(|f| (f.frequency, f.of_reading))
        .collect();
    assert_eq!(ranks, vec![(2, true), (9000, false)]);

    // Searching by meaning: 行る is not ranked 2 because やる is
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("go")),
        vec!["行く", "行る"]
    );
    // A term whose only rank is that of its reading is still ranked by it
    assert_eq!(
        commonness(&dict.lookup_term("食べる").unwrap().frequencies, &[]),
        Commonness::Rank(1)
    );
    assert_eq!(commonness(&yaru.frequencies, &[]), Commonness::Rank(9000));
}

#[test]
fn the_more_common_word_comes_first_when_a_form_is_ambiguous() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();
    // Without frequencies the two keep the order they were found in
    assert_eq!(
        deinflected(&dict, "行って"),
        pairs(&[("行う", "te-form"), ("行く", "te-form")])
    );

    dict.add_yomitan(ranks_dict(dir.path())).unwrap();
    assert_eq!(
        deinflected(&dict, "行って"),
        pairs(&[
            ("行く", "te-form"),
            ("行う", "te-form"),
            ("行る", "te-form")
        ])
    );
    // A scan keeps the likeliest
    assert_eq!(dict.scan("行って")[0].term.as_deref(), Some("行く"));
}

#[test]
fn a_version_2_database_is_upgraded_in_place() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();
    dict.add_yomitan(ranks_dict(dir.path())).unwrap();
    let imported = frequency_rows(&dict);

    // Put the frequencies back the way version 2 stored them
    dict.database
        .execute_batch(
            "ALTER TABLE TermFrequencies DROP COLUMN reading;
             ALTER TABLE TermFrequencies DROP COLUMN of_reading;
             PRAGMA user_version = 2;",
        )
        .unwrap();
    drop(dict);
    let path = dir.path().join("dict");

    // A read-only handle refuses the old layout instead of misreading it
    assert!(Dictionary::open_read_only(&path).is_err());

    let dict = Dictionary::load(&path).unwrap();
    assert_eq!(db::schema_version(&dict.database).unwrap(), 3);
    // Version 2 did not record the reading a frequency was given with. The readings of the
    // terms are known all the same, so the upgrade reaches what a fresh import does.
    assert_eq!(frequency_rows(&dict), imported);
    assert_eq!(
        terms(&dict.lookup_term_by_meaning("go")),
        vec!["行く", "行る"]
    );
    // And the database can be read and added to as usual
    assert!(Dictionary::open_read_only(&path).is_ok());
    let mut dict = dict;
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    assert_eq!(dict.lookup_term("犬").unwrap().frequencies.len(), 1);
}

#[test]
fn nouns_with_suru_and_the_rarer_forms_are_traced_back() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();

    let cases: [(&str, &[(&str, &str)]); 12] = [
        ("勉強しました", &[("勉強", "noun + する, polite past")]),
        (
            "勉強している",
            &[("勉強", "noun + する, progressive (ている)")],
        ),
        // Marked inside the definition only
        ("掃除した", &[("掃除", "noun + する, past")]),
        (
            "掃除できない",
            &[("掃除", "noun + する, potential, negative")],
        ),
        // できる is a word, and the potential of する
        (
            "できない",
            &[("出来る", "negative"), ("する", "potential, negative")],
        ),
        ("食べさした", &[("食べる", "causative (short), past")]),
        ("書かす", &[("書く", "causative (short)")]),
        ("食べず", &[("食べる", "negative (ず)")]),
        ("行かぬ", &[("行く", "negative (ぬ)")]),
        ("見ず", &[("見る", "negative (ず)")]),
        ("せずに", &[("する", "without doing (ずに)")]),
        ("こず", &[("来る", "negative (ず)")]),
    ];
    for (text, expected) in cases {
        assert_eq!(deinflected(&dict, text), pairs(expected), "{text}");
    }

    // 食べ物 and 北 are nouns, but not ones that take する
    for text in ["食べ物する", "食べ物した", "北している", "高さできる"] {
        assert_eq!(deinflected(&dict, text), pairs(&[]), "{text}");
    }
    // A verb is not a noun that takes する
    assert_eq!(deinflected(&dict, "食べるする"), pairs(&[]));
    assert_eq!(deinflected(&dict, "書くした"), pairs(&[]));
    // みず is water, not 見ず; 必ず and 死ぬ are themselves
    for text in ["みず", "必ず", "死ぬ", "しぬ"] {
        assert_eq!(deinflected(&dict, text), pairs(&[]), "{text}");
    }
    // The old negative takes the stem ない does: 着る is ichidan, so きらず is 切る only
    assert_eq!(
        deinflected(&dict, "きらず"),
        pairs(&[("切る", "negative (ず)")])
    );

    // What the dictionary says inside the definition is kept with the entry
    let souji = dict.lookup_term("掃除").unwrap();
    let rules: Vec<&str> = souji
        .deinflection_rules
        .iter()
        .map(|rule| rule.rule.as_str())
        .collect();
    assert_eq!(rules, vec!["vs"]);
}

#[test]
fn an_inflection_must_fit_the_word_class_in_the_dictionary() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();

    // 切る (godan) and 着る (ichidan) are both read きる. Only the class tells their forms apart.
    assert_eq!(deinflected(&dict, "きった"), pairs(&[("切る", "past")]));
    assert_eq!(
        deinflected(&dict, "きらない"),
        pairs(&[("切る", "negative")])
    );
    assert_eq!(deinflected(&dict, "きない"), pairs(&[("着る", "negative")]));
    // きた is the past of 着る and of 来る, but not of 切る, and the noun 北 is not an inflection
    assert_eq!(
        deinflected(&dict, "きた"),
        pairs(&[("着る", "past"), ("来る", "past")])
    );

    for not_a_form in [
        // Godan endings on an ichidan verb, and the other way round
        "食べった",
        "食べらない",
        "書きる",
        "書た",
        // 行く does not contract the way other verbs in く do
        "行いた",
        "行いて",
        // Verb endings on an adjective and adjective endings on a verb
        "高ます",
        "高た",
        "食べくない",
        "食べかった",
        // Nothing follows a finished form
        "食べたます",
        "高かったない",
        // The noun 高さ is a word of its own and takes no adjective endings
        "高さくない",
        // Words that are not inflected at all
        "食べ物",
        "北",
        "",
        "dog",
        // 寝る is a verb, but its dictionary does not say which kind, so nothing vouches for 寝た
        "寝た",
    ] {
        assert_eq!(deinflected(&dict, not_a_form), vec![], "{not_a_form:?}");
    }
}

#[test]
fn lookup_all_finds_the_dictionary_form_and_says_how_it_was_inflected() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();

    let results = dict.lookup_all("食べました");
    assert_eq!(results.len(), 1);
    let Info::Term(term) = &results[0] else {
        panic!("expected a term");
    };
    assert_eq!(term.term, "食べる");
    // This is what the API returns, for a client to show "食べました ← polite past of 食べる"
    assert_eq!(
        serde_json::to_value(term).unwrap()["inflection"],
        json!({"inflected": "食べました", "base": "食べる", "reasons": ["polite past"]})
    );

    // A word found as it is typed has no inflection, and the field is left out of the JSON
    let results = dict.lookup_all("食べる");
    let Info::Term(term) = &results[0] else {
        panic!("expected a term");
    };
    assert_eq!(term.get_inflection(), None);
    assert!(
        serde_json::to_value(term)
            .unwrap()
            .get("inflection")
            .is_none()
    );
    // ...and an entry without the field, as an older client would send it, still reads
    let mut value = serde_json::to_value(term).unwrap();
    value.as_object_mut().unwrap().remove("inflection");
    assert_eq!(&serde_json::from_value::<TermInfo>(value).unwrap(), term);

    // きた: the word read that way first, then the verbs it is the past of
    let found: Vec<(String, bool)> = dict
        .lookup_all("きた")
        .into_iter()
        .filter_map(|info| match info {
            Info::Term(t) => Some((t.term.clone(), t.get_inflection().is_some())),
            Info::Kanji(_) => None,
        })
        .collect();
    assert_eq!(
        found,
        vec![
            ("北".to_string(), false),
            ("着る".to_string(), true),
            ("来る".to_string(), true)
        ]
    );

    // 高さ is both a noun in the dictionary and a form of 高い. The exact match is returned
    // and, because it is not in kana, nothing else is looked for.
    let results = dict.lookup_all("高さ");
    assert_eq!(results.len(), 1);
    assert!(matches!(&results[0], Info::Term(t) if t.term == "高さ"));
}

/// Words that overlap, so that taking the first or the shortest match gives the wrong split
fn sentence_dict(dir: &Path) -> YomitanDict {
    let path = dir.join("sentence.zip");
    let noun = |term: &str, reading: &str, i: i64| json!([term, reading, "n", "", 0, ["x"], i, ""]);
    write_zip(
        &path,
        &[
            (
                "index.json",
                json!({"title": "Test Sentence", "format": 3, "revision": "1"}),
            ),
            (
                "term_bank_1.json",
                json!([
                    noun("日", "ひ", 1),
                    noun("日本", "にほん", 2),
                    noun("日本語", "にほんご", 3),
                    noun("語", "ご", 4),
                    noun("語学", "ごがく", 5),
                    noun("学校", "がっこう", 6),
                    noun("校", "こう", 7),
                    noun("私", "わたし", 8),
                    noun("は", "", 9),
                    noun("を", "", 10),
                    noun("で", "", 11),
                    noun("食べ物", "たべもの", 12),
                    noun("物", "もの", 13),
                    noun("コーヒー", "", 14),
                    ["食べる", "たべる", "v1", "v1", 0, ["to eat"], 15, ""],
                    ["勉強", "べんきょう", "n", "vs", 0, ["study"], 16, ""],
                    ["する", "", "vs", "vs", 0, ["to do"], 17, ""],
                    ["飲む", "のむ", "v5", "v5", 0, ["to drink"], 18, ""],
                    ["高い", "たかい", "adj-i", "adj-i", 0, ["high"], 19, ""]
                ]),
            ),
            // 学 is known to a frequency dictionary only: it has no definition, so it is not a word
            ("term_meta_bank_1.json", json!([["学", "freq", 50]])),
        ],
    );
    YomitanDict::from_zip(&path).unwrap()
}

/// The pieces of a scan as `text→term`, or just `text` for a piece that is not a word
fn pieces(dict: &Dictionary, text: &str) -> Vec<String> {
    dict.try_scan(text)
        .unwrap()
        .into_iter()
        .map(|segment| match segment.term {
            Some(term) if term == segment.text => segment.text,
            Some(term) => format!("{}→{term}", segment.text),
            None => format!("[{}]", segment.text),
        })
        .collect()
}

/// The pieces of a longest-match scan, as `pieces` gives them
fn longest_match_pieces(dict: &Dictionary, text: &str) -> Vec<String> {
    let (segments, _) = dict.try_scan_with(text, ScanMethod::LongestMatch).unwrap();
    segments
        .into_iter()
        .map(|segment| match segment.term {
            Some(term) if term == segment.text => segment.text,
            Some(term) => format!("{}→{term}", segment.text),
            None => format!("[{}]", segment.text),
        })
        .collect()
}

#[test]
fn scanning_prefers_fewer_and_longer_words() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(sentence_dict(dir.path())).unwrap();

    // 日 and 日本 are words, and so is 語学, but 日本語 + 学校 is two pieces where
    // 日本 + 語学 + 校 is three. No word here has a rank, so only the number of pieces counts.
    assert_eq!(pieces(&dict, "日本語学校"), vec!["日本語", "学校"]);
    assert_eq!(pieces(&dict, "語学校"), vec!["語", "学校"]);
    // 学 is not a word. Longest match takes 日本語 and is left with it; the cheapest split
    // looks further and finds one that covers everything.
    assert_eq!(
        longest_match_pieces(&dict, "日本語学"),
        vec!["日本語", "[学]"]
    );
    assert_eq!(pieces(&dict, "日本語学"), vec!["日本", "語学"]);
    // Where nothing covers a character it is left over, and the rest is still split
    assert_eq!(pieces(&dict, "学日本"), vec!["[学]", "日本"]);
    // The same word twice in one run
    assert_eq!(
        pieces(&dict, "日本語は日本語で"),
        vec!["日本語", "は", "日本語", "で"]
    );

    // Inflected forms count as pieces: 食べませんでした is one word, not 食べ + ません...,
    // and 食べ物 is the noun, not a form of 食べる followed by 物
    assert_eq!(
        pieces(&dict, "私は日本語学校で食べ物を食べませんでした。"),
        vec![
            "私",
            "は",
            "日本語",
            "学校",
            "で",
            "食べ物",
            "を",
            "食べませんでした→食べる",
            "[。]"
        ]
    );
    assert_eq!(
        pieces(&dict, "コーヒーを飲んで勉強した"),
        vec!["コーヒー", "を", "飲んで→飲む", "勉強した→勉強"]
    );
    // A word written in kana is matched through its reading
    assert_eq!(
        pieces(&dict, "たかくないにほんご"),
        vec!["たかくない→高い", "にほんご"]
    );
}

/// 朝起き (rising early) is a word, and so are 朝, 起きる, る and と. With them come how common
/// each is, and あさお, which only a dictionary of names has.
fn morning_dicts(dir: &Path) -> [YomitanDict; 2] {
    let words = dir.join("morning.zip");
    write_zip(
        &words,
        &[
            (
                "index.json",
                json!({"title": "Morning", "format": 3, "revision": "1", "frequencyMode": "rank-based"}),
            ),
            (
                "tag_bank_1.json",
                json!([["n", "partOfSpeech", 0, "noun", 0]]),
            ),
            (
                "term_bank_1.json",
                json!([
                    ["朝", "あさ", "n", "", 0, ["morning"], 1, ""],
                    ["朝起き", "あさおき", "n", "", 0, ["rising early"], 2, ""],
                    ["起きる", "おきる", "v1", "v1", 0, ["to get up"], 3, ""],
                    ["る", "", "n", "", 0, ["an old auxiliary"], 4, ""],
                    ["と", "", "n", "", 0, ["and; when"], 5, ""],
                    ["お", "", "n", "", 0, ["honorific prefix"], 6, ""],
                    ["茶", "ちゃ", "n", "", 0, ["tea"], 7, ""]
                ]),
            ),
            (
                "term_meta_bank_1.json",
                json!([
                    ["朝", "freq", 400],
                    ["朝起き", "freq", 15000],
                    ["起きる", "freq", 300],
                    ["と", "freq", 5],
                    ["お", "freq", 60],
                    ["茶", "freq", 900],
                    ["あさ", "freq", 8000]
                ]),
            ),
        ],
    );
    let names = dir.join("names.zip");
    write_zip(
        &names,
        &[
            (
                "index.json",
                json!({"title": "Names", "format": 3, "revision": "1"}),
            ),
            (
                "tag_bank_1.json",
                json!([["given", "name", 0, "given name", 0]]),
            ),
            (
                "term_bank_1.json",
                json!([
                    ["朝雄", "あさお", "given", "", 0, ["Asao"], 1, ""],
                    ["茶々", "ちゃちゃ", "given", "", 0, ["Chacha"], 2, ""]
                ]),
            ),
        ],
    );
    [
        YomitanDict::from_zip(&words).unwrap(),
        YomitanDict::from_zip(&names).unwrap(),
    ]
}

#[test]
fn scanning_weighs_how_common_each_word_is() {
    let (dir, mut dict) = new_dictionary();
    for part in morning_dicts(dir.path()) {
        dict.add_yomitan(part).unwrap();
    }

    // Both splits have three pieces. Longest match takes 朝起き and is left with る, which no
    // frequency dictionary ranks; 朝 and 起きる are both common.
    assert_eq!(
        longest_match_pieces(&dict, "朝起きると"),
        vec!["朝起き", "る", "と"]
    );
    assert_eq!(pieces(&dict, "朝起きると"), vec!["朝", "起きる", "と"]);
    // 朝起き is still found where it is the only way, or the best
    assert_eq!(pieces(&dict, "朝起き"), vec!["朝起き"]);

    // あさお is someone's name, and it is one piece where あさ + お is two. A word that only
    // a dictionary of names has costs more, so the ordinary words win...
    assert_eq!(db::name_sources(&dict.database).unwrap(), vec![SourceID(2)]);
    assert_eq!(pieces(&dict, "あさお茶"), vec!["あさ", "お", "茶"]);
    // ...unless the name is all there is
    assert_eq!(pieces(&dict, "茶々"), vec!["茶々"]);
    assert_eq!(pieces(&dict, "ちゃちゃ"), vec!["ちゃちゃ"]);
}

#[test]
fn a_scan_asks_the_database_twice_per_run_of_japanese_text() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(sentence_dict(dir.path())).unwrap();

    let text = "私は日本語学校で食べ物を食べませんでした。コーヒーを飲んで勉強した";
    let (cheapest, queries) = dict.try_scan_with(text, ScanMethod::LowestCost).unwrap();
    // Two runs, either side of the 。
    assert_eq!(queries, 4);
    let (longest, one_by_one) = dict.try_scan_with(text, ScanMethod::LongestMatch).unwrap();
    assert!(one_by_one > 50, "{one_by_one}");
    // On a sentence with one sensible reading the two methods agree, apart from the noun
    // with する, which the cheapest split keeps together
    let texts =
        |segments: &[Segment]| -> Vec<String> { segments.iter().map(|s| s.text.clone()).collect() };
    assert_eq!(texts(&cheapest)[..9], texts(&longest)[..9]);
}

#[test]
fn scan_segments_cover_the_text_and_carry_the_inflection() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(sentence_dict(dir.path())).unwrap();

    let text = "Hello、私は 食べられなかった!";
    let segments = dict.scan(text);

    // The pieces are in order, touch each other and add up to the text. Offsets count
    // characters: 、 is one, though it is three bytes.
    let chars: Vec<char> = text.chars().collect();
    let mut position = 0;
    for segment in &segments {
        assert_eq!(segment.start, position);
        assert!(segment.end > segment.start);
        assert_eq!(
            segment.text,
            chars[segment.start..segment.end].iter().collect::<String>()
        );
        position = segment.end;
    }
    assert_eq!(position, chars.len());

    // Text that is not Japanese is one piece without a term, however long
    assert_eq!(
        pieces(&dict, text),
        vec![
            "[Hello、]",
            "私",
            "は",
            "[ ]",
            "食べられなかった→食べる",
            "[!]"
        ]
    );
    let verb = &segments[4];
    assert_eq!((verb.start, verb.end), (9, 17));
    assert_eq!(
        verb.inflection.as_ref().unwrap().reasons,
        vec!["passive or potential", "negative", "past"]
    );
    // As JSON, for the API
    assert_eq!(
        serde_json::to_value(&segments[1]).unwrap(),
        json!({"start": 6, "end": 7, "text": "私", "term": "私"})
    );

    assert!(dict.scan("").is_empty());
    assert_eq!(pieces(&dict, "。。"), vec!["[。。]"]);
}

#[test]
fn the_scan_window_follows_the_dictionaries() {
    let (dir, mut dict) = new_dictionary();
    // Nothing to match in an empty dictionary
    assert_eq!(pieces(&dict, "日本語"), vec!["[日本語]"]);
    // The window was worked out for the empty dictionary. Importing has to reset it.
    dict.add_yomitan(sentence_dict(dir.path())).unwrap();
    assert_eq!(pieces(&dict, "日本語"), vec!["日本語"]);
}

#[test]
fn a_lookup_reads_one_snapshot_and_leaves_no_transaction_open() {
    let (dir, mut dict) = new_dictionary();
    dict.add_yomitan(grammar_dict(dir.path())).unwrap();
    let reader = Dictionary::open_read_only(dir.path().join("dict")).unwrap();

    for handle in [&dict, &reader] {
        // Each of these opens a read transaction, and `lookup_all` calls the others inside its own
        assert!(handle.lookup_term("食べる").is_some());
        assert!(!handle.lookup_all("たべました").is_empty());
        assert!(!handle.lookup_term_by_meaning("eat").is_empty());
        assert!(!handle.scan("食べました").is_empty());
        // A failed lookup closes its transaction too
        assert!(handle.lookup_kanji('犬').is_none());
        assert!(handle.database.is_autocommit());
    }

    // While a lookup holds its snapshot it does not see a change committed by another
    // connection; the next lookup does
    let snapshot = reader.read_snapshot().unwrap();
    assert!(reader.lookup_term("犬").is_none());
    dict.add_yomitan(words_dict(dir.path())).unwrap();
    assert!(reader.lookup_term("犬").is_none());
    drop(snapshot);
    let mut reader = reader;
    reader.reload_metadata().unwrap();
    assert!(reader.lookup_term("犬").is_some());
}

#[test]
fn assets_cannot_escape_the_dictionary_directory() {
    let (dir, dict) = new_dictionary();
    let metadata = dict.get_metadata();

    metadata
        .add_asset(SourceID(1), "../../escaped.txt", b"x")
        .unwrap();
    metadata
        .add_asset(SourceID(1), "/tmp/djp-escaped.txt", b"x")
        .unwrap();
    metadata.add_asset(SourceID(1), "img/ok.txt", b"x").unwrap();

    assert!(!dir.path().join("escaped.txt").exists());
    assert!(!dir.path().join("dict/escaped.txt").exists());
    assert!(dir.path().join("dict/assets/1/img/ok.txt").exists());
}

#[test]
fn read_only_handle_reads_alongside_the_writer() {
    let (dir, mut dict) = new_dictionary();
    let path = dir.path().join("dict");
    dict.add_yomitan(words_dict(dir.path())).unwrap();

    let mut reader = Dictionary::open_read_only(&path).unwrap();
    assert_eq!(
        terms(&reader.lookup_term_by_meaning("dog")),
        vec!["犬", "熱狗", "盲導犬"]
    );

    // The writer adds a dictionary. The reader sees the new rows straight away, but leaves out
    // what comes from a source its metadata does not list yet.
    dict.add_yomitan(names_dict(dir.path())).unwrap();
    assert_eq!(reader.lookup_term("犬").unwrap().definitions.len(), 2);
    assert!(reader.lookup_term("山田").unwrap().definitions.is_empty());

    reader.reload_metadata().unwrap();
    assert_eq!(reader.lookup_term("犬").unwrap().definitions.len(), 3);
    assert_eq!(reader.lookup_term("山田").unwrap().definitions.len(), 1);

    // While the writer is in the middle of a transaction (as it is for the whole of an import),
    // the reader is not blocked and does not see the uncommitted rows
    dict.database
        .execute_batch("BEGIN IMMEDIATE; INSERT INTO Terms VALUES ('未確定');")
        .unwrap();
    assert!(reader.lookup_term("未確定").is_none());
    assert_eq!(terms(&reader.lookup_term_by_reading("いぬ")), vec!["犬"]);
    dict.database.execute_batch("COMMIT").unwrap();
    assert!(reader.lookup_term("未確定").is_some());

    // A read-only handle cannot change anything, and a refused import leaves its metadata alone
    assert!(reader.add_yomitan(freq_dict(dir.path())).is_err());
    assert!(reader.remove_dict(SourceID(1)).is_err());
    assert_eq!(
        reader.get_dictionary_names(),
        vec!["Test Words", "Test Names"]
    );
    drop(reader);

    // The writer is unaffected
    assert_eq!(
        dict.get_dictionary_names(),
        vec!["Test Words", "Test Names"]
    );
    assert_eq!(dict.lookup_term("犬").unwrap().definitions.len(), 3);
}

#[test]
fn connection_settings_are_applied() {
    let (_dir, dict) = new_dictionary();
    let pragma = |name: &str| -> String {
        dict.database
            .query_row(&format!("PRAGMA {name}"), [], |row| {
                row.get::<_, rusqlite::types::Value>(0)
            })
            .map(|value| match value {
                rusqlite::types::Value::Integer(i) => i.to_string(),
                rusqlite::types::Value::Text(s) => s,
                other => format!("{other:?}"),
            })
            .unwrap()
    };
    assert_eq!(pragma("journal_mode"), "wal");
    assert_eq!(pragma("foreign_keys"), "1");
    assert_eq!(pragma("synchronous"), "1"); // NORMAL
    assert_eq!(pragma("user_version"), db::SCHEMA_VERSION.to_string());
}

/// Build a database the way djp did before schema versions existed: the v1 tables, a `Tags`
/// table with a row per use of a tag, readings and pitch without a source, and no search index
fn write_legacy_dictionary(path: &Path) {
    std::fs::create_dir_all(path.join("assets")).unwrap();
    std::fs::write(
        path.join("metadata.json"),
        json!({
            "created": "0",
            "path": path,
            "dictionaries": [
                {"id": 1, "title": "Old Words", "revision": "1", "author": null,
                 "description": null, "frequency_mode": null},
                {"id": 2, "title": "Old Pitch", "revision": "1", "author": null,
                 "description": null, "frequency_mode": null}
            ],
            "source_order": [1, 2],
            "last_source_id": 2
        })
        .to_string(),
    )
    .unwrap();

    let conn = Connection::open(path.join("dictionary.sqlite")).unwrap();
    db::create_schema_v1(&conn).unwrap();

    let blob = |definition: TermDefinition| -> Vec<u8> {
        bincode::encode_to_vec(definition, db::BINCODE_CONFIGURATION).unwrap()
    };
    let tag = |name: &str, category: Option<&str>| -> Vec<u8> {
        bincode::encode_to_vec(
            TagInfoInner {
                name: name.to_string(),
                category: category.map(str::to_string),
                relevance: 0,
                description: category.map(|_| "a noun".to_string()),
            },
            db::BINCODE_CONFIGURATION,
        )
        .unwrap()
    };
    let school = ComplexContent {
        children: Some(vec![ComplexContent::from_string("school")]),
        ..Default::default()
    };

    conn.execute_batch(
        "INSERT INTO Terms VALUES ('犬'), ('学校'), ('雨');
         INSERT INTO TermReadings VALUES ('犬', 'いぬ'), ('学校', 'がっこう'), ('雨', 'あめ');
         INSERT INTO TermSortInfo VALUES ('犬', 0, 1), ('学校', 0, 1);
         INSERT INTO TermFrequencies VALUES ('犬', 100, 1);
         INSERT INTO DefinitionTags VALUES ('犬', 'n', 1);
         -- 雨 only has pitch, from a pitch dictionary that left no other trace of its source
         INSERT INTO TermPitch VALUES ('雨', 'あめ', 1, '', '');
         INSERT INTO TermPitch VALUES ('犬', 'いぬ', 2, '', '');
         INSERT INTO TermIpa VALUES ('犬', 'いぬ', '[inɯ]');
         INSERT INTO Kanji VALUES ('犬');
         INSERT INTO KanjiReadings VALUES ('犬', 'ケン', 'onyomi'), ('犬', 'いぬ', 'kunyomi');
         INSERT INTO KanjiMeanings VALUES ('犬', 'dog', 1);",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO TermDefinitions VALUES ('犬', 'Simple', ?, 1, 'dog')",
        [blob(TermDefinition::Simple("dog".to_string()))],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO TermDefinitions VALUES ('学校', 'Complex', ?, 1, NULL)",
        [blob(TermDefinition::Complex(school))],
    )
    .unwrap();
    // The old code wrote a placeholder for every use of a tag, as well as the real tag
    for data in [
        tag("n", None),
        tag("n", Some("partOfSpeech")),
        tag("n", None),
    ] {
        conn.execute("INSERT INTO Tags VALUES ('n', 1, ?)", [data])
            .unwrap();
    }
}

#[test]
fn old_database_is_upgraded_in_place() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("dict");
    write_legacy_dictionary(&path);

    // A read-only handle refuses the old layout instead of misreading it
    assert!(Dictionary::open_read_only(&path).is_err());

    let dict = Dictionary::load(&path).unwrap();
    assert_eq!(
        db::schema_version(&dict.database).unwrap(),
        db::SCHEMA_VERSION
    );

    // The existing data reads back the same
    let inu = dict.lookup_term("犬").unwrap();
    assert_eq!(inu.readings, vec!["いぬ"]);
    assert_eq!(
        inu.definitions[0].definition,
        TermDefinition::Simple("dog".to_string())
    );
    assert_eq!(inu.frequencies[0].frequency, 100);
    assert_eq!(inu.pitch[0].get_downstep_position(), 2);
    assert_eq!(inu.ipa[0].ipa, "[inɯ]");
    assert_eq!(dict.lookup_kanji('犬').unwrap().get_onyomi(), vec!["ケン"]);

    // The duplicate tag rows are collapsed to the one with the details
    assert_eq!(count(&dict, "Tags"), 1);
    let tag = &inu.definitions[0].get_tags()[0];
    assert_eq!(tag.category.as_deref(), Some("partOfSpeech"));

    // The search index was built from the existing definitions and kanji meanings
    assert_eq!(terms(&dict.lookup_term_by_meaning("dog")), vec!["犬"]);
    assert_eq!(terms(&dict.lookup_term_by_meaning("school")), vec!["学校"]);
    assert_eq!(dict.lookup_kanji_by_meaning("dog").len(), 1);

    // Readings were attributed to the dictionary that has the entry...
    let source = |table: &str, key: &str, value: &str| -> i64 {
        dict.database
            .query_row(
                &format!("SELECT source_id FROM {table} WHERE {key} = ?"),
                [value],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(source("TermReadings", "term", "犬"), 1);
    assert_eq!(source("KanjiReadings", "reading", "ケン"), 1);
    // ...and what could not be attributed is marked as unknown
    assert_eq!(source("TermReadings", "term", "雨"), 0);
    assert_eq!(source("TermPitch", "term", "雨"), 0);

    // Opening it again does not run the upgrade twice
    drop(dict);
    let mut dict = Dictionary::load(&path).unwrap();
    assert_eq!(count(&dict, "TermMeaningIndex"), 2);

    // New imports and removal work on the upgraded database
    dict.add_yomitan(freq_dict(dir.path())).unwrap();
    assert_eq!(
        dict.get_metadata().dictionaries.last().unwrap().id,
        SourceID(3)
    );
    dict.remove_dict(SourceID(1)).unwrap();
    assert!(dict.lookup_term("学校").is_none());
    assert!(dict.lookup_term_by_reading("いぬ").is_empty());
    assert!(dict.lookup_kanji('犬').is_none());
    assert!(dict.lookup_term_by_meaning("dog").is_empty());
    // Pitch of unknown origin is kept, as the old version kept it
    assert_eq!(dict.lookup_term("雨").unwrap().pitch.len(), 1);
    assert_eq!(dict.lookup_term("犬").unwrap().pitch.len(), 1);
}

#[test]
fn newer_database_is_refused() {
    let (dir, dict) = new_dictionary();
    dict.database
        .pragma_update(None, "user_version", db::SCHEMA_VERSION + 1)
        .unwrap();
    drop(dict);

    assert!(Dictionary::load(dir.path().join("dict")).is_err());
}

#[test]
fn glosses_of_structured_content() {
    let node = |type_data, content: Vec<ComplexContent>| ComplexContent {
        type_data,
        children: Some(content),
        ..Default::default()
    };
    let text = ComplexContent::from_string;

    // Furigana is not part of the text
    let ruby = node(
        ComplexContentType::Ruby,
        vec![text("犬"), node(ComplexContentType::Rt, vec![text("いぬ")])],
    );
    assert_eq!(ruby.text(), "犬");

    // Without a marked glossary, the whole text is one gloss
    let plain = node(
        ComplexContentType::Div,
        vec![text("a  dog"), text("or hound")],
    );
    assert_eq!(
        TermDefinition::Complex(plain).glosses(),
        vec!["a dog or hound"]
    );

    assert!(
        TermDefinition::Complex(ComplexContent::default())
            .glosses()
            .is_empty()
    );
    assert!(
        TermDefinition::Deinflection {
            deinflection_rules: vec![],
            uninflected: "食べる".to_string()
        }
        .glosses()
        .is_empty()
    );
}

#[test]
fn meaning_hits_are_ranked_exact_then_frequency_then_relevance() {
    fn hit(key: &str, text: &str, frequency: Option<u32>) -> db::MeaningHit {
        db::MeaningHit {
            key: key.to_string(),
            text: text.to_string(),
            frequency,
        }
    }
    // In bm25 order, as the database returns them
    let hits = vec![
        hit("stem-only", "dogged", Some(1)),
        hit("rare", "hot dog", None),
        hit("common", "hot dog", Some(10)),
        hit("exact-rare", &index_text("Dog (animal)"), Some(9000)),
        hit("common", "dog food", Some(10)),
        hit("exact-common", "dog", Some(50)),
        hit("uncommon", "big dog", Some(700)),
    ];
    assert_eq!(
        rank_meaning_hits("dog", hits, 6),
        vec![
            "exact-common",
            "exact-rare",
            "common",
            "uncommon",
            "rare",
            "stem-only"
        ]
    );
    // "to eat" and "eat" are the same search
    let hits = vec![
        hit("noun", "eating", None),
        hit("verb", &index_text("to eat"), None),
    ];
    assert_eq!(rank_meaning_hits("To Eat", hits, 5), vec!["verb", "noun"]);

    assert_eq!(index_text("Dog (Canis lupus familiaris)"), "dog");
    assert_eq!(index_text("to  eat"), "eat");
    assert_eq!(index_text("to"), "to");
    assert_eq!(index_text("(obsolete) cat (animal (pet))"), "cat");
    // A gloss that is nothing but a note is kept whole
    assert_eq!(index_text("(Honorific)"), "(honorific)");
}
