mod dictionary;
mod dirs;

use std::sync::Mutex;

use libdjp::{
    anki::{ankiconnect::AnkiConnectClient, AnkiFieldMapping},
    dicts::{
        Dictionary, DictionaryMetadata, Info, KanjiInfo, Segment, SourceID, TermInfo, YomitanDict,
    },
};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Load our dictionary failing if it cannot be loaded
    let (dictionary, reader) = match dictionary::setup_dictionary() {
        Ok(dictionaries) => dictionaries,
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
                reader: Mutex::new(reader),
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
            scan_text,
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
    /// The read-write dictionary. Only importing, removing and reordering dictionaries lock it,
    /// and an import holds it for as long as it is writing to the database.
    pub dictionary: Mutex<Dictionary>,
    /// A read-only handle to the same dictionary, with its own SQLite connection, used by every
    /// lookup. The database is in WAL mode, so reading through it does not wait for the writer.
    pub reader: Mutex<Dictionary>,
    pub ankiconnect_client: AnkiConnectClient,
    pub config: Mutex<Config>,
}

/// The event the frontend listens to while a dictionary is being imported
const IMPORT_PROGRESS_EVENT: &str = "dictionary-import-progress";

/// The payload of `IMPORT_PROGRESS_EVENT`
#[derive(serde::Serialize, Clone)]
#[serde(tag = "stage", rename_all = "lowercase")]
enum ImportEvent {
    /// The zip is being opened and its index read. There is no count for this stage.
    Parsing,
    /// Entries are being read from the zip and written to the database. The counts are bytes
    /// of the dictionary's data files.
    Inserting { done: usize, total: usize },
}

/// Run a change to the dictionary on a thread for blocking work, then let the read-only handle
/// know about it.
///
/// Tauri runs commands that are not `async` on the main thread, the one that draws the window.
/// Anything slow has to leave it, or the window stops responding until the command returns.
async fn modify_dictionary<T: Send + 'static>(
    app: tauri::AppHandle,
    change: impl FnOnce(&mut Dictionary) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let result = change(&mut state.dictionary.lock().unwrap())?;
        state
            .reader
            .lock()
            .unwrap()
            .reload_metadata()
            .map_err(|err| err.to_string())?;
        Ok(result)
    })
    .await
    .map_err(|err| err.to_string())?
}

// The lookups below are marked `async` so that Tauri runs them on its thread pool instead of the
// main thread. They only lock `reader`, which is never held for longer than a lookup.

#[tauri::command(async)]
fn get_dictionary_metadata(state: tauri::State<'_, AppState>) -> DictionaryMetadata {
    state.reader.lock().unwrap().get_metadata().clone()
}

#[tauri::command]
async fn load_yomitan_dictionary(
    app: tauri::AppHandle,
    dictionary_path: String,
) -> Result<(), String> {
    // Opening the zip needs no access to the dictionary, so it is done before taking the lock.
    // The entries themselves are read a batch at a time during the import.
    let _ = app.emit(IMPORT_PROGRESS_EVENT, ImportEvent::Parsing);
    let yt_dict = tauri::async_runtime::spawn_blocking(move || {
        YomitanDict::from_zip(&dictionary_path).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;

    let events = app.clone();
    modify_dictionary(app, move |dict| {
        dict.add_yomitan_with_progress(yt_dict, |progress| {
            let _ = events.emit(
                IMPORT_PROGRESS_EVENT,
                ImportEvent::Inserting {
                    done: progress.done,
                    total: progress.total,
                },
            );
        })
        .map_err(|err| err.to_string())
    })
    .await
}

// A lookup that cannot read the database (the file is locked or damaged) returns the error to
// the frontend, where the promise is rejected, instead of taking the app down.

#[tauri::command(async)]
fn lookup_kanji(
    state: tauri::State<'_, AppState>,
    kanji: char,
) -> Result<Option<KanjiInfo>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_kanji(kanji).map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn lookup_kanji_by_reading(
    state: tauri::State<'_, AppState>,
    reading: String,
) -> Result<Vec<KanjiInfo>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_kanji_by_reading(&reading)
        .map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn lookup_kanji_by_meaning(
    state: tauri::State<'_, AppState>,
    meaning: String,
) -> Result<Vec<KanjiInfo>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_kanji_by_meaning(&meaning)
        .map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn lookup_term(
    state: tauri::State<'_, AppState>,
    term: String,
) -> Result<Option<TermInfo>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_term(&term).map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn lookup_term_by_reading(
    state: tauri::State<'_, AppState>,
    reading: String,
) -> Result<Vec<TermInfo>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_term_by_reading(&reading)
        .map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn lookup_term_by_meaning(
    state: tauri::State<'_, AppState>,
    meaning: String,
) -> Result<Vec<TermInfo>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_term_by_meaning(&meaning)
        .map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn lookup_all(state: tauri::State<'_, AppState>, term: String) -> Result<Vec<Info>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_lookup_all(&term).map_err(|err| err.to_string())
}

/// Split a sentence into dictionary words, for the frontend to show as words to click on
#[tauri::command(async)]
fn scan_text(state: tauri::State<'_, AppState>, text: String) -> Result<Vec<Segment>, String> {
    let dict = state.reader.lock().unwrap();
    dict.try_scan(&text).map_err(|err| err.to_string())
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
async fn remove_dictionary(app: tauri::AppHandle, source_id: SourceID) -> Result<(), String> {
    modify_dictionary(app, move |dict| {
        dict.remove_dict(source_id).map_err(|err| err.to_string())
    })
    .await
}

#[tauri::command]
async fn set_source_order(app: tauri::AppHandle, order: Vec<SourceID>) -> Result<(), String> {
    modify_dictionary(app, move |dict| {
        dict.set_source_order(order).map_err(|err| err.to_string())
    })
    .await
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
    if let Some(existing) = config
        .anki_field_mappings
        .iter_mut()
        .find(|m| m.model_name == mapping.model_name)
    {
        *existing = mapping;
    } else {
        config.anki_field_mappings.push(mapping);
    }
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
