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

// Kanji Data
interface KanjiInfo {
  character: string;
  onyomi: Reading[];
  kunyomi: Reading[];
  meanings: Meaning[];
  tags: Tag[];
  frequencies: any[];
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

interface KanjiCardProps {
  kanji: FormattedKanjiSource;
}
