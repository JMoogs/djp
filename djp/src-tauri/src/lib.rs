mod dictionary;
mod dirs;

use std::sync::Mutex;

use libdjp::dicts::{DictionaryMetadata, Info, KanjiInfo, SourceInfo, Sourced, TermInfo, ToHtml};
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
            rebuild_dictionary_index,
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
fn get_term_html(term: TermInfo) -> Vec<(SourceInfo, String)> {
    term.get_meanings()
        .into_iter()
        .map(|meaning| (meaning.get_source().clone(), meaning.to_html()))
        .collect()
}

#[tauri::command]
fn rebuild_dictionary_index(state: tauri::State<'_, AppState>) -> () {
    let mut dict = state.dictionary.lock().unwrap();
    dict.rebuild_index();
}
