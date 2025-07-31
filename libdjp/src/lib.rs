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
    fn lookups_test() {
        let dict = Dictionary::load_or_create("djpdict").unwrap();

        let results = dict.lookup_term("日本語");
        println!("Results for '日本語': {:?}", results);

        let results = dict.lookup_term("英語");
        println!("Results for '英語': {:?}", results);

        let results = dict.lookup_kanji('日');
        println!("Results for '日': {:?}", results);

        let results = dict.lookup_kanji('語');
        println!("Results for '語': {:?}", results);
    }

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

        // Shorter test
        // let dict_paths = dict_paths.into_iter().take(10).collect::<Vec<_>>();

        let mut dict = Dictionary::load_or_create("djpdict").unwrap();

        let mut yomitan_dicts = Vec::new();

        // ... then into the dictionary
        for d in dict_paths {
            let yomitan_dict = YomitanDict::from_zip(&d);
            match yomitan_dict {
                Ok(yomitan_dict) => yomitan_dicts.push(yomitan_dict),
                Err(e) => {
                    tracing::error!("Failed to load dictionary from {:?}: {}", d, e);
                }
            }
        }

        tracing::info!("Loaded all dictionaries!");

        dict.add_yomitan_multiple(yomitan_dicts).unwrap();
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
