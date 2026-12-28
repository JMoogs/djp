use std::path::PathBuf;

use directories::ProjectDirs;

/// Set `DJP_DATA_DIR` to keep the dictionary and the settings in a directory of your choosing
/// instead of the user's own, for example to try the app without touching a real dictionary.
///
/// Images inside dictionaries are served only from the usual location (see `assetProtocol` in
/// `tauri.conf.json`), so they do not show when this is set.
const DATA_DIR_VARIABLE: &str = "DJP_DATA_DIR";

fn get_override() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_VARIABLE)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

fn get_project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("com", "djp", "djp")
}

pub fn get_data_dir() -> Option<PathBuf> {
    get_override().or_else(|| Some(get_project_dirs()?.data_local_dir().to_path_buf()))
}

pub fn get_config_dir() -> Option<PathBuf> {
    get_override().or_else(|| Some(get_project_dirs()?.config_local_dir().to_path_buf()))
}
