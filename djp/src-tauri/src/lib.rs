mod dictionary;
mod dirs;

use std::sync::Mutex;

use libdjp::dicts::{DictionaryMetadata, Info, KanjiInfo, SourceID, TermInfo};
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
            save_config,
            load_config,
            remove_dictionary,
            set_source_order,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

pub struct AppState {
    pub dictionary: Mutex<libdjp::dicts::Dictionary>,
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
}

impl Default for Config {
    fn default() -> Self {
        Config { theme: None }
    }
}

#[tauri::command]
fn save_config(config: Config) -> Result<(), String> {
    let config_path = dirs::get_config_dir().ok_or("Failed to get config directory")?;
    let config_file = config_path.join("config.json");

    std::fs::create_dir_all(&config_path).map_err(|e| e.to_string())?;
    std::fs::write(
        &config_file,
        serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

/// Load the configuration from the file or create a new one if it doesn't exist
#[tauri::command]
fn load_config() -> Result<Config, String> {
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
