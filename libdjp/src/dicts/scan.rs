//! Splitting a sentence into dictionary words.
//!
//! Japanese is written without spaces, so before the words of a sentence can be looked up they
//! have to be found. Many splits are possible: 朝起きると can be 朝 + 起きる + と, or 朝起き
//! (a word too: rising early) + る + と. `scan` finds every piece of the sentence that is a
//! dictionary word or an inflected form of one, gives each a cost, and takes the split whose
//! pieces cost the least in total.
//!
//! # The cost of a piece
//!
//! The cost is how surprising the piece is: the negative logarithm of how likely the word is.
//! Frequency dictionaries give a word's rank, and by Zipf's law a word's share of a text is
//! about proportional to one over its rank, so a word of rank `r` costs `ln(r)` plus a
//! constant. Adding the costs of the pieces is multiplying their likelihoods, so the cheapest
//! split is the likeliest sequence of words when each is taken on its own. Nothing here looks
//! at grammar or at which words follow which.
//!
//! The constant is what every piece costs just for being a piece (`PIECE_COST`). It decides
//! between one long word and several short ones: 図書館 against 図書 + 館.

use serde::{Deserialize, Serialize};

use std::collections::{HashMap, HashSet};

use super::{Dictionary, DictionaryError, Inflection, db, or_nothing};

/// What every piece costs before its word is looked at, in nats.
///
/// With none, a common word is split into commoner ones (はなし into は + なし, 田中 into
/// 田 + 中). With a high one, a long rare word swallows common short ones. On the hand-split
/// sentences in `examples/segmentation.txt`, values from 0 to 6 all get 23 to 25 of the first
/// 36 exactly right, so the result does not hang on this number; 3 is the one value tried that
/// made no wrong boundary there, and 0 does clearly worse on the sentences written in kana.
const PIECE_COST: f64 = 3.0;

/// The cost of a word no frequency dictionary ranks: that of rank 300,000, a little beyond
/// the last rank in the largest frequency dictionary tried (about 250,000). Not being listed
/// among a quarter of a million words is itself a sign of a rare one.
const UNRANKED_COST: f64 = 12.6;

/// Added for a word that only a dictionary of names has. There are several hundred thousand
/// names, most as rare as any word, and many are short runs of kana that turn up inside
/// ordinary sentences by accident. Without it, a name with no rank ties with a word with no
/// rank. (Changing it makes no difference to the hand-split sentences.)
const NAME_ONLY_COST: f64 = 6.0;

/// Added for an inflected form. Where a piece is both a word as it stands and an inflected
/// form of another, the word as it stands should win unless the other is much more common:
/// みたい is "like", not 見る with たい, unless something says otherwise.
const INFLECTED_COST: f64 = 2.0;

/// The cost of a character that is part of no word. More than any word costs, so a character
/// is only left over when no split covers it.
const UNMATCHED_COST: f64 = 30.0;

/// How `scan` chooses among the possible splits
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMethod {
    /// The split whose pieces cost the least in total. This is what `scan` uses.
    LowestCost,
    /// At each position, the longest piece that is a word. Kept to compare against: it is what
    /// `scan` did before, and what most pop-up dictionaries do.
    LongestMatch,
}

/// What a scan needs to know about the dictionaries. Worked out on the first scan and kept
/// until the dictionaries change.
#[derive(Debug)]
pub(crate) struct Settings {
    /// How many characters a word is looked for in: the length of the longest term plus room
    /// for an inflection, capped.
    window: usize,
    /// The dictionaries that hold only names, as a JSON array of their ids
    name_sources: String,
}

/// The cheapest reading of a piece of text that is a word
struct Reading {
    cost: f64,
    term: String,
    inflection: Option<Inflection>,
}

fn word_cost(frequency: Option<u32>) -> f64 {
    PIECE_COST + frequency.map_or(UNRANKED_COST, |rank| f64::from(rank.max(1)).ln())
}

/// The most characters a single word is looked for in.
///
/// The window is the length of the longest term in the dictionary plus room for an
/// inflection, up to this cap. In the benchmark dictionaries 99.9% of terms are 16 characters
/// or shorter; the few longer ones are whole phrases and proverbs.
const MAX_WINDOW: usize = 16;

/// How much longer than its dictionary form an inflected word can be. The longest endings in
/// ordinary writing are around ten characters (食べ + させられたくなかった).
const INFLECTION_ROOM: usize = 10;

/// A piece of scanned text: a word, or the text between words
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    /// Where the piece starts in the text, counted in characters (not bytes)
    pub start: usize,
    /// Where it ends, exclusive
    pub end: usize,
    /// The piece of text itself
    pub text: String,
    /// The dictionary term to look up for this piece. `None` for text that is not a word:
    /// punctuation, Latin letters, or characters no dictionary has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    /// How the piece is inflected, when it is not the dictionary form itself
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inflection: Option<Inflection>,
}

/// Whether a character can be part of a Japanese word. A word is never looked for across
/// anything else (punctuation, spaces, Latin letters, digits).
fn is_word_char(c: char) -> bool {
    crate::utils::is_kana(c) || crate::utils::is_cjk_ideograph(c) || c == '々'
}

impl Dictionary {
    /// Split `text` into dictionary words. Never fails: see `lookup_kanji`.
    pub fn scan(&self, text: &str) -> Vec<Segment> {
        or_nothing(self.try_scan(text))
    }

    /// Split `text` into dictionary words, returning an error if the database cannot be read.
    ///
    /// The pieces cover the text exactly. A piece that is a word carries the term to look up,
    /// and how it is inflected if it is; anything else (punctuation, Latin letters, characters
    /// no dictionary has) is returned as a piece without a term. See the top of this file for
    /// how the split is chosen.
    pub fn try_scan(&self, text: &str) -> Result<Vec<Segment>, DictionaryError> {
        Ok(self.try_scan_with(text, ScanMethod::LowestCost)?.0)
    }

    /// `try_scan` by the method given, also returning how many database queries it took. For
    /// the benchmark and the tests, which compare the two methods.
    pub fn try_scan_with(
        &self,
        text: &str,
        method: ScanMethod,
    ) -> Result<(Vec<Segment>, usize), DictionaryError> {
        let _snapshot = self.read_snapshot()?;
        let settings = self.scan_settings()?;
        let chars: Vec<char> = text.chars().collect();
        let mut queries = 0;
        let mut segments: Vec<Segment> = Vec::new();

        // A word never runs across punctuation, spaces, Latin letters or digits, so the text is
        // taken one run of Japanese characters at a time
        let mut position = 0;
        while position < chars.len() {
            let is_word = is_word_char(chars[position]);
            let length = chars[position..]
                .iter()
                .take_while(|c| is_word_char(**c) == is_word)
                .count();
            let run = &chars[position..position + length];
            if !is_word || settings.window == 0 {
                push_unmatched(&mut segments, position, run);
                position += length;
                continue;
            }

            let pieces = match method {
                ScanMethod::LowestCost => self.cheapest_split(run, settings, &mut queries)?,
                ScanMethod::LongestMatch => self.longest_matches(run, settings, &mut queries)?,
            };
            for piece in pieces {
                let text = &chars[position..position + piece.length];
                match piece.term {
                    Some(term) => segments.push(Segment {
                        start: position,
                        end: position + piece.length,
                        text: text.iter().collect(),
                        term: Some(term),
                        inflection: piece.inflection,
                    }),
                    None => push_unmatched(&mut segments, position, text),
                }
                position += piece.length;
            }
        }
        Ok((segments, queries))
    }

    /// The split of a run of Japanese characters whose pieces cost the least in total.
    ///
    /// Two queries find every piece that is a word, whatever the length of the run: one for
    /// the pieces themselves, one for the dictionary forms the pieces could be inflections of.
    /// Then `best[i]`, the least cost of splitting the first `i` characters, is worked out
    /// from left to right: it is the least of `best[j]` plus the cost of a piece from `j` to
    /// `i`, over every such piece.
    fn cheapest_split(
        &self,
        run: &[char],
        settings: &Settings,
        queries: &mut usize,
    ) -> Result<Vec<Chosen>, DictionaryError> {
        let occurrence_based = self.occurrence_based_json()?;
        let piece_at =
            |start: usize, length: usize| -> String { run[start..start + length].iter().collect() };
        let lengths_at = |start: usize| 1..=settings.window.min(run.len() - start);

        // Every piece of the run a word could be, and for the ones that could be inflected
        // forms, the dictionary forms they could come from
        let mut texts: HashSet<String> = HashSet::new();
        for start in 0..run.len() {
            for length in lengths_at(start) {
                texts.insert(piece_at(start, length));
            }
        }
        let mut bases: HashSet<String> = HashSet::new();
        for text in &texts {
            // An inflected form ends in hiragana
            if text.chars().last().is_some_and(crate::utils::is_hiragana) {
                bases.extend(
                    crate::deinflect::candidates(text)
                        .into_iter()
                        .map(|c| c.term),
                );
            }
        }

        *queries += 2;
        let words: HashMap<String, db::ScanWord> = db::scan_words(
            &self.database,
            &serde_json::to_string(&texts)?,
            &occurrence_based,
            &settings.name_sources,
        )?
        .into_iter()
        .map(|word| (word.text.clone(), word))
        .collect();
        let mut classes: HashMap<String, Vec<db::WordClass>> = HashMap::new();
        for (base, class) in db::word_classes_of_all(
            &self.database,
            &serde_json::to_string(&bases)?,
            &occurrence_based,
        )? {
            classes.entry(base).or_default().push(class);
        }

        // The cheapest reading of each piece that is a word: the word as it stands, or the
        // likeliest word it is an inflected form of
        let mut readings: HashMap<String, Reading> = HashMap::new();
        for text in texts {
            let mut reading = words.get(&text).map(|word| Reading {
                cost: word_cost(word.frequency) + if word.name_only { NAME_ONLY_COST } else { 0.0 },
                term: text.clone(),
                inflection: None,
            });
            if text.chars().last().is_some_and(crate::utils::is_hiragana) {
                let deinflected = super::accepted_deinflections(&text, |base| {
                    Ok(classes.get(base).cloned().unwrap_or_default())
                })?;
                if let Some(likeliest) = deinflected.into_iter().next() {
                    let cost = word_cost(likeliest.frequency) + INFLECTED_COST;
                    if reading.as_ref().is_none_or(|word| cost < word.cost) {
                        reading = Some(Reading {
                            cost,
                            term: likeliest.term,
                            inflection: Some(likeliest.inflection),
                        });
                    }
                }
            }
            if let Some(reading) = reading {
                readings.insert(text, reading);
            }
        }

        // best[i]: the least cost of the first i characters, and the length of the piece that
        // ends there
        let mut best: Vec<(f64, usize)> = vec![(f64::INFINITY, 0); run.len() + 1];
        best[0] = (0.0, 0);
        for start in 0..run.len() {
            let so_far = best[start].0;
            // A character that is part of no word. Always possible, so every position is
            // reached. A word of one character is cheaper, and replaces it below.
            if so_far + UNMATCHED_COST < best[start + 1].0 {
                best[start + 1] = (so_far + UNMATCHED_COST, 1);
            }
            for length in lengths_at(start) {
                if let Some(reading) = readings.get(&piece_at(start, length))
                    && so_far + reading.cost < best[start + length].0
                {
                    best[start + length] = (so_far + reading.cost, length);
                }
            }
        }

        // Walk back from the end along the pieces that were chosen
        let mut chosen = Vec::new();
        let mut end = run.len();
        while end > 0 {
            let length = best[end].1;
            end -= length;
            // A piece of one character with no reading is one that is part of no word
            chosen.push(match readings.get(&piece_at(end, length)) {
                Some(reading) => Chosen {
                    length,
                    term: Some(reading.term.clone()),
                    inflection: reading.inflection.clone(),
                },
                None => Chosen {
                    length,
                    term: None,
                    inflection: None,
                },
            });
        }
        chosen.reverse();
        Ok(chosen)
    }

    /// The longest-match split of a run of Japanese characters: at each position the longest
    /// piece that is a word, or failing that an inflected form of one. 日本語学校 is 日本語 +
    /// 学校 even though 日本 and 語学 are words too. It asks the database about one piece at a
    /// time, longest first, and stops at the first that is a word.
    fn longest_matches(
        &self,
        run: &[char],
        settings: &Settings,
        queries: &mut usize,
    ) -> Result<Vec<Chosen>, DictionaryError> {
        let mut chosen = Vec::new();
        let mut position = 0;
        while position < run.len() {
            let mut matched = Chosen {
                length: 1,
                term: None,
                inflection: None,
            };
            for length in (1..=settings.window.min(run.len() - position)).rev() {
                let piece: String = run[position..position + length].iter().collect();
                *queries += 1;
                if db::is_word(&self.database, &piece)? {
                    matched = Chosen {
                        length,
                        term: Some(piece),
                        inflection: None,
                    };
                    break;
                }
                let deinflected = self.deinflect_counting_queries(&piece, queries)?;
                if let Some((term, inflection)) = deinflected.into_iter().next() {
                    matched = Chosen {
                        length,
                        term: Some(term),
                        inflection: Some(inflection),
                    };
                    break;
                }
            }
            position += matched.length;
            chosen.push(matched);
        }
        Ok(chosen)
    }

    /// What a scan needs to know about the dictionaries.
    ///
    /// Finding the longest term reads the whole list of terms, so this is done once per handle
    /// and remembered until the dictionaries change.
    fn scan_settings(&self) -> Result<&Settings, DictionaryError> {
        if let Some(settings) = self.scan_settings.get() {
            return Ok(settings);
        }
        let window = match db::longest_term(&self.database)? {
            0 => 0,
            longest => (longest + INFLECTION_ROOM).min(MAX_WINDOW),
        };
        let name_sources: Vec<u16> = db::name_sources(&self.database)?
            .iter()
            .map(|id| id.0)
            .collect();
        Ok(self.scan_settings.get_or_init(|| Settings {
            window,
            name_sources: serde_json::to_string(&name_sources).unwrap_or_else(|_| "[]".into()),
        }))
    }
}

/// A piece of a run that a split settled on
struct Chosen {
    /// Its length in characters
    length: usize,
    /// The term to look up, or `None` for a character that is part of no word
    term: Option<String>,
    inflection: Option<Inflection>,
}

/// Add text that is not a word to the segments. Neighbouring text of the kind is one piece.
fn push_unmatched(segments: &mut Vec<Segment>, start: usize, text: &[char]) {
    match segments.last_mut() {
        Some(last) if last.term.is_none() => {
            last.text.extend(text);
            last.end += text.len();
        }
        _ => segments.push(Segment {
            start,
            end: start + text.len(),
            text: text.iter().collect(),
            term: None,
            inflection: None,
        }),
    }
}
