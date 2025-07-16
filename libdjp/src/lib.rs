#![allow(dead_code)]

pub mod anki;
pub mod dicts;
pub mod utils;

#[cfg(test)]
#[allow(unused_imports)]
mod tests {
    use crate::dicts::{Dictionary, ToHtml, YomitanDict};
    use std::io::Write;

    #[test]
    fn dicts_test() {
        // println!("Loading dictionary...");
        // let ytd = YomitanDict::from_zip(
        //     "./resources/dictionaries/[Kanji] KANJIDIC (English) (Recommended).zip",
        // )
        // .unwrap();
        //
        // println!("Loading additional dictionaries...");
        // let ytd2 =
        //     YomitanDict::from_zip("./resources/dictionaries/[Bilingual] JMdict Extra.zip").unwrap();
        //
        // println!("Loading more dictionaries...");
        // let ytd3 = YomitanDict::from_zip("./resources/dictionaries/[Freq] CC100.zip").unwrap();
        //
        // println!("Loading final dictionary...");
        // let ytd4 = YomitanDict::from_zip("./resources/dictionaries/[Freq] JPDB (Recommended).zip")
        //     .unwrap();
        //
        // let dict = Dictionary::new("dict.sled")
        //     .with_yomitan(ytd)
        //     .with_yomitan(ytd2)
        //     .with_yomitan(ytd3)
        //     .with_yomitan(ytd4);
        //
        // println!("DONE");

        let dict = Dictionary::new("dict.sled");

        // let res = dict.lookup_kanji("一");
        // println!("{:#?}", res);
        println!("-----------------------------");

        let res = dict.lookup_term("日本語").unwrap();

        println!("{:#?}", res);

        println!("-----------------------------");

        let definitions = res.get_meanings();

        for definition in definitions {
            println!("{}", definition.to_html());
            println!("-----------------------------");
        }

        //
        // let a: &crate::dicts::TermMeaning = &res.get_definitions().into_iter().next().unwrap();
        // let json = serde_json::to_string(a).unwrap();
        // println!("{}", json);
    }
}
