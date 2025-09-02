mod dictionary;
mod dirs;

use std::sync::Mutex;

use libdjp::{
    anki::{ankiconnect::AnkiConnectClient, AnkiFieldMapping},
    dicts::{DictionaryMetadata, Info, KanjiInfo, SourceID, TermInfo},
};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Load our dictionary failing if it cannot be loaded
    let dictionary = match dictionary::setup_dictionary() {
        Ok(dictionary) => dictionary,
        Err(e) => {
            eprintln!("Error setting up dictionary: {}", e);
            eprintln!("Exiting...");
            return;
        }
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(AppState {
                dictionary: Mutex::new(dictionary),
                ankiconnect_client: AnkiConnectClient::default(),
                config: Mutex::new(Config::load().unwrap_or_default()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_dictionary_metadata,
            load_yomitan_dictionary,
            lookup_kanji,
            lookup_kanji_by_reading,
            lookup_kanji_by_meaning,
            lookup_term,
            lookup_term_by_reading,
            lookup_term_by_meaning,
            lookup_all,
            get_term_html,
            remove_dictionary,
            set_source_order,
            get_anki_deck_names,
            get_anki_model_names,
            get_anki_model_fields,
            save_anki_field_mapping,
            get_anki_field_mappings,
            delete_anki_field_mapping,
            add_note_to_anki,
            get_card_info_from_term,
            get_anki_target_deck,
            set_anki_target_deck,
            get_anki_target_model,
            set_anki_target_model,
            get_theme,
            set_theme,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

pub struct AppState {
    pub dictionary: Mutex<libdjp::dicts::Dictionary>,
    pub ankiconnect_client: AnkiConnectClient,
    pub config: Mutex<Config>,
}

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn get_dictionary_metadata(state: tauri::State<'_, AppState>) -> DictionaryMetadata {
    let dict = &state.dictionary;
    dict.lock().unwrap().get_metadata().clone()
}

#[tauri::command]
fn load_yomitan_dictionary(
    state: tauri::State<'_, AppState>,
    dictionary_path: String,
) -> Result<(), String> {
    let mut dict = state.dictionary.lock().unwrap();
    println!("Locked dictionary for loading Yomitan dictionary");

    let yt_dict =
        libdjp::dicts::YomitanDict::from_zip(&dictionary_path).map_err(|err| err.to_string())?;
    println!("Loaded Yomitan dictionary from zip: {}", dictionary_path);

    dict.add_yomitan(yt_dict).map_err(|err| err.to_string())?;
    println!("Added Yomitan dictionary to the main dictionary");
    Ok(())
}

#[tauri::command]
fn lookup_kanji(state: tauri::State<'_, AppState>, kanji: char) -> Option<KanjiInfo> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_kanji(kanji)
}

#[tauri::command]
fn lookup_kanji_by_reading(state: tauri::State<'_, AppState>, reading: String) -> Vec<KanjiInfo> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_kanji_by_reading(&reading)
}

#[tauri::command]
fn lookup_kanji_by_meaning(state: tauri::State<'_, AppState>, meaning: String) -> Vec<KanjiInfo> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_kanji_by_meaning(&meaning)
}

#[tauri::command]
fn lookup_term(state: tauri::State<'_, AppState>, term: String) -> Option<TermInfo> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_term(&term)
}

#[tauri::command]
fn lookup_term_by_reading(state: tauri::State<'_, AppState>, reading: String) -> Vec<TermInfo> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_term_by_reading(&reading)
}

#[tauri::command]
fn lookup_term_by_meaning(state: tauri::State<'_, AppState>, meaning: String) -> Vec<TermInfo> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_term_by_meaning(&meaning)
}

#[tauri::command]
fn lookup_all(state: tauri::State<'_, AppState>, term: String) -> Vec<Info> {
    let dict = state.dictionary.lock().unwrap();
    dict.lookup_all(&term)
}

#[tauri::command]
fn get_term_html(term: libdjp::dicts::TermMeaning) -> String {
    term.get_definition_html()
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Config {
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    anki_field_mappings: Vec<AnkiFieldMapping>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_deck: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: None,
            anki_field_mappings: Vec::new(),
            output_model: None,
            output_deck: None,
        }
    }
}

impl Config {
    /// Save the configuration to the config file
    fn save(&self) -> Result<(), String> {
        let config_path = dirs::get_config_dir().ok_or("Failed to get config directory")?;
        let config_file = config_path.join("config.json");

        std::fs::create_dir_all(&config_path).map_err(|e| e.to_string())?;
        std::fs::write(
            &config_file,
            serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Load the configuration from the config file, or create a new one if it doesn't exist
    fn load() -> Result<Config, String> {
        let config_path = dirs::get_config_dir().ok_or("Failed to get config directory")?;
        let config_file = config_path.join("config.json");

        if !config_file.exists() {
            // Create a new config file with default values
            let default_config = Config::default();
            std::fs::create_dir_all(config_path).map_err(|e| e.to_string())?;
            std::fs::write(
                &config_file,
                serde_json::to_string_pretty(&default_config).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok(default_config)
        } else {
            // Load the existing config file
            let config_data = std::fs::read_to_string(config_file).map_err(|e| e.to_string())?;
            serde_json::from_str(&config_data).map_err(|e| e.to_string())
        }
    }
}

#[tauri::command]
fn remove_dictionary(state: tauri::State<'_, AppState>, source_id: SourceID) -> Result<(), String> {
    let mut dict = state.dictionary.lock().unwrap();
    dict.remove_dict(source_id).map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::command]
fn set_source_order(state: tauri::State<'_, AppState>, order: Vec<SourceID>) -> Result<(), String> {
    let mut dict = state.dictionary.lock().unwrap();
    dict.set_source_order(order.clone())
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::command]
async fn get_anki_deck_names(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    state
        .ankiconnect_client
        .deck_names()
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn get_anki_model_names(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    state
        .ankiconnect_client
        .model_names()
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn get_anki_model_fields(
    state: tauri::State<'_, AppState>,
    model_name: String,
) -> Result<Vec<String>, String> {
    state
        .ankiconnect_client
        .model_field_names(&model_name)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn get_anki_target_deck(state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    let config = state.config.lock().unwrap();
    Ok(config.output_deck.clone())
}

#[tauri::command]
async fn set_anki_target_deck(
    state: tauri::State<'_, AppState>,
    deck: String,
) -> Result<(), String> {
    let config = &mut state.config.lock().unwrap();
    config.output_deck = Some(deck);
    config.save()?;
    Ok(())
}

#[tauri::command]
async fn get_anki_target_model(
    state: tauri::State<'_, AppState>,
) -> Result<Option<String>, String> {
    let config = state.config.lock().unwrap();
    Ok(config.output_model.clone())
}

#[tauri::command]
async fn set_anki_target_model(
    state: tauri::State<'_, AppState>,
    model: String,
) -> Result<(), String> {
    let config = &mut state.config.lock().unwrap();
    config.output_model = Some(model);
    config.save()?;
    Ok(())
}

#[tauri::command]
async fn save_anki_field_mapping(
    state: tauri::State<'_, AppState>,
    mapping: AnkiFieldMapping,
) -> Result<(), String> {
    let config = &mut state.config.lock().unwrap();
    config.anki_field_mappings.push(mapping);
    config.save()?;
    Ok(())
}

#[tauri::command]
async fn get_anki_field_mappings(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<AnkiFieldMapping>, String> {
    let config = state.config.lock().unwrap();
    Ok(config.anki_field_mappings.clone())
}

#[tauri::command]
async fn delete_anki_field_mapping(
    state: tauri::State<'_, AppState>,
    model: String,
) -> Result<(), String> {
    let config = &mut state.config.lock().unwrap();
    config.anki_field_mappings.retain(|m| m.model_name != model);
    config.save()?;
    Ok(())
}

#[tauri::command]
async fn add_note_to_anki(
    state: tauri::State<'_, AppState>,
    deck_name: String,
    model_name: String,
    card: libdjp::anki::AnkiCardInfo,
) -> Result<(), String> {
    let mapping = {
        let config = state.config.lock().unwrap();
        config
            .anki_field_mappings
            .iter()
            .find(|m| m.model_name == model_name)
            .ok_or("No field mapping found for the specified model")?
            .clone()
    };
    libdjp::anki::add_card(&state.ankiconnect_client, &deck_name, &card, &mapping)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn get_card_info_from_term(term: TermInfo) -> libdjp::anki::AnkiCardInfo {
    libdjp::anki::AnkiCardInfo::from(term)
}

#[tauri::command]
fn get_theme(state: tauri::State<'_, AppState>) -> Option<String> {
    let config = state.config.lock().unwrap();
    config.theme.clone()
}

#[tauri::command]
fn set_theme(state: tauri::State<'_, AppState>, theme: Option<String>) -> Result<(), String> {
    let config = &mut state.config.lock().unwrap();
    config.theme = theme;
    config.save()?;
    Ok(())
}
