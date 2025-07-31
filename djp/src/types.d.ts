// Config file
interface Config {
  theme: string;
}

// A source for a definition
// Rust: `SourceInfo`
interface Source {
  title: string;
  description: string | null;
  source_id: number;
}

interface DictionaryMetadata {
  created: string;
  path: string;
  dictionaries: DictionaryInfo[];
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
  pitch: any[];
  ipa: any[];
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
