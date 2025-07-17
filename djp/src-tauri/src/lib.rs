mod dictionary;
mod dirs;

use std::sync::Mutex;

use libdjp::dicts::{DictionaryError, DictionaryMetadata};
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
            load_yomitan_dictionary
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
