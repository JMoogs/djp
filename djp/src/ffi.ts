import { invoke } from "@tauri-apps/api/core";

export const getDictionaryMetadata = () => {
  return invoke("get_dictionary_metadata");
}

export const loadYomitanDictionary = (path: String) => {
  return invoke("load_yomitan_dictionary", { dictionaryPath: path });
}
