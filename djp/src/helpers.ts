import { getTermHtml } from "./ffi";

/**
 * Formats raw Kanji data into a structure suitable for display,
 * grouping readings and meanings by their source.
 * @param kanjiData The raw Kanji data object.
 * @returns An array of FormattedKanjiSource objects.
 */
export const formatKanjiForDisplay = (kanjiData: KanjiInfo): FormattedKanjiSource[] => {
  const groupedBySource: { [key: number]: FormattedKanjiSource } = {};

  const ensureSourceGroupExists = (source: Source) => {
    const sourceId = source.source_id;
    if (!groupedBySource[sourceId]) {
      groupedBySource[sourceId] = {
        character: kanjiData.character,
        source: source,
        onyomi: [],
        kunyomi: [],
        meanings: [],
        tags: [],
      };
    }
  };

  kanjiData.onyomi.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].onyomi.push(item.reading);
  });

  kanjiData.kunyomi.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].kunyomi.push(item.reading);
  });

  kanjiData.meanings.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].meanings.push(item.meaning);
  });

  kanjiData.tags.forEach(tag => {
    ensureSourceGroupExists(tag.source);
    groupedBySource[tag.source.source_id].tags.push(tag);
  });

  // Convert the grouped object back to an array
  return Object.values(groupedBySource);
};

/**
 * Formats raw Term data into a structure suitable for display,
 * grouping readings, frequencies, and other information by their source.
 * @param termData The raw Term data object.
 * @returns An array of FormattedTermSource objects.
 */
export const formatTermForDisplay = async (termData: TermInfo): Promise<FormattedTermSource[]> => {
  const groupedBySource: { [key: number]: FormattedTermSource } = {};

  const ensureSourceGroupExists = (source: Source) => {
    const sourceId = source.source_id;
    if (!groupedBySource[sourceId]) {
      groupedBySource[sourceId] = {
        term: termData.term,
        source: source,
        readings: [],
        // We want to keep the frequency data for every entry
        frequencies: termData.frequencies,
        html_definitions: [],
        tags: [],
        deinflection_rules: [],
        pitch: [],
        ipa: [],
      };
    }
  };

  // Group readings by source
  termData.readings.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].readings.push(item.reading);
  });

  // Get HTML definitions
  const html = await getTermHtml(termData);
  // Group definitions by source
  html.forEach(item => {
    const source = item[0];
    const definitionHtml = item[1];
    ensureSourceGroupExists(source);
    groupedBySource[source.source_id].html_definitions.push(definitionHtml);
  })

  // Group tags by source
  termData.tags.forEach(tag => {
    ensureSourceGroupExists(tag.source);
    groupedBySource[tag.source.source_id].tags.push(tag);
  });

  // Group deinflection rules by source
  termData.deinflection_rules.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].deinflection_rules.push(item.rule);
  });

  // Group pitch by source
  termData.pitch.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].pitch.push(item.value);
  });

  // Group IPA by source
  termData.ipa.forEach(item => {
    ensureSourceGroupExists(item.source);
    groupedBySource[item.source.source_id].ipa.push(item.value);
  });


  return Object.values(groupedBySource);
};

export const isSingleCJKCharacter = (str: string): boolean => {
  return str.length === 1 && /[\u3000-\u303F\u3040-\u309F\u30A0-\u30FF\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF\uFF00-\uFFEF]/.test(str);
};
