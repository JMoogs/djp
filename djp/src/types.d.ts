// A source for a definition
// Rust: `SourceInfo`
interface Source {
  title: string;
  description: string | null;
  source_id: number;
}

// Rust: `DictionaryMetadata`
interface DictionaryMetadata {
  created: string;
  path: string;
  dictionaries: DictionaryInfo[];
  // The order sources should display, a list of source IDs
  source_order: number[];
  last_source_id: number;
}

// Sent by the backend while a dictionary is being imported
// Rust: `ImportEvent`
type ImportProgress =
  | { stage: "parsing" }
  | { stage: "inserting"; done: number; total: number };

interface DictionaryInfo {
  id: number;
  title: string;
  revision: string;
  author: string;
  description: string | null;
  frequency_mode: string | null;
}

// The meaning of a term
interface Meaning {
  meaning: string;
  source: Source;
}

// Tags associated with a term
// Rust: `TagInfo`
interface Tag {
  name: string;
  category: string;
  relevance: number;
  description: string;
  source: Source;
}

interface Frequency {
  frequency: number;
  // Set when the number is for the term's reading written in kana, not for the term as written
  of_reading?: boolean;
  source: Source;
}

// Kanji Data
interface KanjiInfo {
  character: string;
  onyomi: string[];
  kunyomi: string[];
  meanings: Meaning[];
  tags: Tag[];
  frequencies: Frequency[];
}

// Term Data
// Rust: `TermInfo`
interface TermInfo {
  term: string;
  readings: string[];
  frequencies: Frequency[];
  definitions: TermMeaning[];
  tags: Tag[];
  deinflection_rules: any[];
  pitch: Pitch[];
  ipa: any[];
  // Present when the term was found by undoing the inflection of what was typed
  inflection?: Inflection;
}

// A piece of a scanned sentence: a word, or the text between words
// Rust: `Segment`
interface ScanSegment {
  // Position in the text, in characters
  start: number;
  end: number;
  text: string;
  // The dictionary term to look up. Absent for text that is not a word.
  term?: string;
  inflection?: Inflection;
}

// How a word that was looked up relates to the dictionary word it was traced back to
// Rust: `Inflection`
interface Inflection {
  // The word as it was typed: 食べました
  inflected: string;
  // Its dictionary form: 食べる
  base: string;
  // The inflections on the dictionary form, in the order they were added: ["polite past"]
  reasons: string[];
}

// Rust: `Pitch`
interface Pitch {
  reading: string;
  downstep_position: number;
  devoiced_sounds: number[];
  nasal_sounds: number[];
}

// Rust: `TermMeaning`
interface TermMeaning {
  definition: any;
  source: Source;
  tags: Tag[];
}

// Rust: `TermDefinition`
type TermDefinition =
  | { Simple: string }
  | { Image: any }
  | { Deinflection: any }
  | { Complex: any };

type TermOrKanji = { Term: TermInfo } | { Kanji: KanjiInfo };

interface KanjiCardProps {
  kanji: KanjiInfo;
}

interface TermCardProps {
  term: TermInfo;
}

interface TermFrequenciesProps {
  frequencies: Frequency[];
}

interface PreFetchedDefinition {
  source: Source;
  html: string;
}

// Rust: `AnkiFieldMapping`
interface AnkiFieldMapping {
  model_name: string;
  expression: string;
  context_sentence?: string;
  context_sentence_furigana?: string;
  context_sentence_translation?: string;
  furigana?: string;
  expression_audio?: string;
  expression_image?: string;
  expression_video?: string;
  source_url?: string;
  source_title?: string;
  frequencies?: string;
  frequency_average?: string;
  pitch?: string;
  meanings?: string;
}

/*
 * Information needed to create an Anki card
 * Rust: `AnkiCardInfo`
 */
interface AnkiCardInfo {
  expression: string;
  context_sentence?: string;
  context_sentence_furigana?: string;
  context_sentence_translation?: string;
  furigana?: string;
  expression_audio?: any;
  expression_image?: any;
  expression_video?: any;
  source_url?: string;
  source_title?: string;
  frequencies: any[];
  pitch: any[];
  meanings: string[];
  tags: string[];
}
