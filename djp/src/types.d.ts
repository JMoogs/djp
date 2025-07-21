// Config file
interface Config {
  theme: string;
}

// A source for a definition
interface Source {
  title: string;
  description: string | null;
  source_id: number;
}

// The reading of a term
interface Reading {
  reading: string;
  source: Source;
}

interface DictionaryMetadata {
  created: string,
  path: string,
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
  onyomi: Reading[];
  kunyomi: Reading[];
  meanings: Meaning[];
  tags: Tag[];
  frequencies: Frequency[];
}

// Interface for formatted display data
interface FormattedKanjiSource {
  character: string,
  source: Source;
  onyomi: string[];
  kunyomi: string[];
  meanings: string[];
  tags: Tag[]
}

// Term Data
interface TermInfo {
  term: string;
  readings: Reading[];
  frequencies: Frequency[];
  definitions: any[]
  tags: Tag[];
  deinflection_rules: any[];
  pitch: any[];
  ipa: any[];
}

interface FormattedTermSource {
  term: string;
  source: Source;
  readings: string[];
  frequencies: Frequency[];
  html_definitions: string[];
  tags: Tag[];
  deinflection_rules: any[];
  pitch: any[];
  ipa: any[];
}

type TermOrKanji = { Term: TermInfo } | { Kanji: KanjiInfo };

interface KanjiCardProps {
  kanji: FormattedKanjiSource;
}

interface TermCardProps {
  term: FormattedTermSource;
}

interface TermFrequenciesProps {
  frequencies: Frequency[];
}

