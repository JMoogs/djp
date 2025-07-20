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

export const isSingleCJKCharacter = (str: string): boolean => {
  return str.length === 1 && /[\u3000-\u303F\u3040-\u309F\u30A0-\u30FF\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF\uFF00-\uFFEF]/.test(str);
};
