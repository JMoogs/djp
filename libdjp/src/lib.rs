#![allow(dead_code)]

pub mod anki;
pub mod dicts;
pub mod utils;

#[cfg(test)]
mod tests {
    use crate::dicts::{Dictionary, YomitanDict};
    use tracing_test::traced_test;

    #[test]
    #[traced_test]
    fn dicts_test() {
        let mut dict_paths = Vec::new();
        // Try loading the every dictionary in the folder to yomitan
        for entry in std::fs::read_dir("./resources/dictionaries").unwrap() {
            let entry = entry.unwrap();
            if entry.path().extension().map_or(false, |ext| ext == "zip") {
                dict_paths.push(entry.path());
            }
        }

        let mut dict = Dictionary::load_or_create("djpdict").unwrap();

        // ... then into the dictionary
        for d in dict_paths {
            let yomitan_dict = YomitanDict::from_zip(&d);
            match yomitan_dict {
                Ok(yomitan_dict) => {
                    dict.add_yomitan(yomitan_dict).unwrap();
                }
                Err(e) => {
                    tracing::error!("Failed to load dictionary from {:?}: {}", d, e);
                }
            }
        }
    }

    #[test]
    #[traced_test]
    fn test_yomitan_loading() {
        let mut dict_paths = Vec::new();
        // Try loading the every dictionary in the folder to yomitan
        for entry in std::fs::read_dir("./resources/dictionaries").unwrap() {
            let entry = entry.unwrap();
            if entry.path().extension().map_or(false, |ext| ext == "zip") {
                dict_paths.push(entry.path());
            }
        }

        // Try loading on 8 threads
        let chunk_size = (dict_paths.len() + 7) / 8;

        let chunks: Vec<_> = dict_paths.chunks(chunk_size).collect();
        let mut handles = Vec::new();
        for chunk in chunks {
            let chunk = chunk.to_vec();
            let handle = std::thread::spawn(move || {
                for path in chunk {
                    let yomitan_dict = YomitanDict::from_zip(&path);
                    match yomitan_dict {
                        Ok(_) => (),
                        Err(e) => {
                            tracing::error!("Failed to load dictionary from {:?}: {}", path, e);
                            panic!()
                        }
                    }
                }
            });
            handles.push(handle);
        }

        for handle in handles {
            handle.join().unwrap();
        }
    }
}
