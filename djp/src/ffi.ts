import { invoke } from "@tauri-apps/api/core";

export const getDictionaryMetadata = (): Promise<DictionaryMetadata> => {
  return invoke("get_dictionary_metadata");
};

export const setSourceOrder = (order: number[]): Promise<void> => {
  return invoke("set_source_order", { order: order });
};

export const loadYomitanDictionary = (path: string): Promise<void> => {
  return invoke("load_yomitan_dictionary", { dictionaryPath: path });
};

export function lookupKanji(kanji: string): Promise<KanjiInfo> {
  return invoke("lookup_kanji", { kanji: kanji });
}

export function lookupKanjiByReading(reading: string): Promise<KanjiInfo[]> {
  return invoke("lookup_kanji_by_reading", { reading: reading });
}

export const lookupKanjiByMeaning = (meaning: string): Promise<KanjiInfo[]> => {
  return invoke("lookup_kanji_by_meaning", { meaning: meaning });
};

export const lookupTerm = (term: string): Promise<TermInfo> => {
  return invoke("lookup_term", { term: term });
};

export const lookupTermByReading = (reading: string): Promise<TermInfo[]> => {
  return invoke("lookup_term_by_reading", { reading: reading });
};

export const lookupTermByMeaning = (meaning: string): Promise<TermInfo[]> => {
  return invoke("lookup_term_by_meaning", { meaning: meaning });
};

export const lookupAll = (term: string): Promise<TermOrKanji[]> => {
  return invoke("lookup_all", { term: term });
};

export const scanText = (text: string): Promise<ScanSegment[]> => {
  return invoke("scan_text", { text: text });
};

export const getTermHtml = (term: TermMeaning): Promise<string> => {
  return invoke("get_term_html", { term: term });
};

export const removeDictionary = (sourceId: number): Promise<void> => {
  return invoke("remove_dictionary", { sourceId: sourceId });
};

export const getAnkiDeckNames = (): Promise<string[]> => {
  return invoke("get_anki_deck_names");
};

export const getAnkiModelNames = (): Promise<string[]> => {
  return invoke("get_anki_model_names");
};

export const getAnkiModelFields = (modelName: string): Promise<string[]> => {
  return invoke("get_anki_model_fields", { modelName: modelName });
};

export const saveAnkiFieldMapping = (
  mapping: AnkiFieldMapping,
): Promise<void> => {
  return invoke("save_anki_field_mapping", { mapping: mapping });
};

export const getAnkiFieldMappings = (): Promise<AnkiFieldMapping[]> => {
  return invoke("get_anki_field_mappings");
};

export const deleteAnkiFieldMapping = (modelName: string): Promise<void> => {
  return invoke("delete_anki_field_mapping", { modelName: modelName });
};

export const addNoteToAnki = (
  deckName: string,
  modelName: string,
  card: AnkiCardInfo,
): Promise<void> => {
  return invoke("add_note_to_anki", {
    deckName: deckName,
    modelName: modelName,
    card: card,
  });
};

export const getCardInfoFromTerm = (term: TermInfo): Promise<AnkiCardInfo> => {
  return invoke("get_card_info_from_term", { term: term });
};

export const setAnkiTargetDeck = (deck: string) => {
  return invoke("set_anki_target_deck", { deck: deck });
};

export const setAnkiTargetModel = (model: string) => {
  return invoke("set_anki_target_model", { model: model });
};

export const getAnkiTargetDeck = (): Promise<string | null> => {
  return invoke("get_anki_target_deck");
};

export const getAnkiTargetModel = (): Promise<string | null> => {
  return invoke("get_anki_target_model");
};

export const getTheme = (): Promise<string | null> => {
  return invoke("get_theme");
};

export const setTheme = (theme?: string): Promise<{ theme: string | null }> => {
  return invoke("set_theme", { theme: theme });
};
