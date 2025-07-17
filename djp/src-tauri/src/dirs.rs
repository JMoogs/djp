use std::path::PathBuf;

use directories::ProjectDirs;

fn get_project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("com", "djp", "djp")
}

pub fn get_data_dir() -> Option<PathBuf> {
    Some(get_project_dirs()?.data_local_dir().to_path_buf())
}

pub fn get_config_dir() -> Option<PathBuf> {
    Some(get_project_dirs()?.config_local_dir().to_path_buf())
}
