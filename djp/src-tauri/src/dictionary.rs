pub fn setup_dictionary() -> Result<libdjp::dicts::Dictionary, String> {
    let data_dir = crate::dirs::get_data_dir();
    if let Some(path) = data_dir {
        let dict_path = path.join("dictionary");
        match libdjp::dicts::Dictionary::load_or_create(&dict_path) {
            Ok(dict) => Ok(dict),
            Err(e) => Err(format!("Failed to create dictionary: {}", e)),
        }
    } else {
        Err("Failed to get data directory".to_string())
    }
}
