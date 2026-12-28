use libdjp::dicts::Dictionary;

/// Open the dictionary twice: a read-write handle for imports, removals and reordering, and a
/// read-only handle for lookups.
///
/// They are separate SQLite connections, so a lookup never waits for an import (see `AppState`).
pub fn setup_dictionary() -> Result<(Dictionary, Dictionary), String> {
    let data_dir = crate::dirs::get_data_dir().ok_or("Failed to get data directory")?;
    let dict_path = data_dir.join("dictionary");

    // The read-write handle goes first: it creates the dictionary or upgrades an old one
    let writer = Dictionary::load_or_create(&dict_path)
        .map_err(|e| format!("Failed to create dictionary: {}", e))?;
    let reader = Dictionary::open_read_only(&dict_path)
        .map_err(|e| format!("Failed to open dictionary for reading: {}", e))?;

    Ok((writer, reader))
}
