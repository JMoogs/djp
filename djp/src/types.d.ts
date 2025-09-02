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
