#![allow(dead_code)]

pub mod anki;
pub mod dicts;
pub mod utils;

#[cfg(test)]
#[allow(unused_imports)]
mod tests {
    use crate::dicts::{Dictionary, ToHtml, YomitanDict};
    use std::io::Write;
    use tracing_test::traced_test;

    #[test]
    #[traced_test]
    fn dicts_test() {
        // let res = dict.lookup_term("日本語").unwrap();
        //
        // println!("{:#?}", res);
        //
        // println!("-----------------------------");
        //
        // let definitions = res.get_meanings();
        //
        // for definition in definitions {
        //     println!("{}", definition.to_html());
        //     println!("-----------------------------");
        // }

        //
        // let a: &crate::dicts::TermMeaning = &res.get_definitions().into_iter().next().unwrap();
        // let json = serde_json::to_string(a).unwrap();
        // println!("{}", json);
        //

        let mut dict = Dictionary::load_or_create("djpdict").unwrap();

        let kanjidic = YomitanDict::from_zip(
            "./resources/dictionaries/[Kanji] KANJIDIC (English) (Recommended).zip",
        )
        .unwrap();
        dict.add_yomitan(kanjidic).unwrap();

        let jmdict =
            YomitanDict::from_zip("./resources/dictionaries/[Bilingual] JMdict Extra.zip").unwrap();
        dict.add_yomitan(jmdict).unwrap();

        let cc100 = YomitanDict::from_zip("./resources/dictionaries/[Freq] CC100.zip").unwrap();
        dict.add_yomitan(cc100).unwrap();

        let jpdb = YomitanDict::from_zip("./resources/dictionaries/[Freq] JPDB (Recommended).zip")
            .unwrap();
        dict.add_yomitan(jpdb).unwrap();

        let kanji = dict.lookup_kanji('一').unwrap();
        println!("------------------------------");
        println!("{:#?}", kanji);
    }
}
