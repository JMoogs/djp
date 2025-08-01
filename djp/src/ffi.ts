import { invoke } from "@tauri-apps/api/core";

export const getDictionaryMetadata = (): Promise<DictionaryMetadata> => {
  return invoke("get_dictionary_metadata");
};

export const setSourceOrder = (order: number[]): Promise<void> => {
  return invoke("set_source_order", { order: order });
};

export const loadYomitanDictionary = (path: String) => {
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

export const getTermHtml = (term: TermMeaning): Promise<string> => {
  return invoke("get_term_html", { term: term });
};

export const loadConfig = (): Promise<Config> => {
  return invoke("load_config");
};

export const saveConfig = (config: Config): Promise<void> => {
  return invoke("save_config", { config: config });
};

export const removeDictionary = (sourceId: number): Promise<void> => {
  return invoke("remove_dictionary", { sourceId: sourceId });
};
