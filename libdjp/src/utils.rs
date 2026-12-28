use std::{
    collections::{HashMap, VecDeque},
    sync::LazyLock,
};

/// Check if a character is a CJK ideograph
pub fn is_cjk_ideograph(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c)
}

pub fn is_hiragana(c: char) -> bool {
    ('\u{3040}'..='\u{309F}').contains(&c)
}

pub fn is_katakana(c: char) -> bool {
    ('\u{30A0}'..='\u{30FF}').contains(&c)
}

pub fn is_kana(c: char) -> bool {
    is_hiragana(c) || is_katakana(c)
}

pub fn is_kana_str(s: &str) -> bool {
    s.chars().all(is_kana)
}

static KATAKANA_TO_HIRAGANA: LazyLock<HashMap<char, char>> =
    LazyLock::new(|| HIRAGANA_TO_KATAKANA.iter().map(|(k, v)| (*v, *k)).collect());

/// Convert a hiragana character to katakana
pub fn hiragana_to_katakana(c: char) -> char {
    *HIRAGANA_TO_KATAKANA.get(&c).unwrap_or(&c)
}

/// Convert a katakana character to hiragana
pub fn katakana_to_hiragana(c: char) -> char {
    *KATAKANA_TO_HIRAGANA.get(&c).unwrap_or(&c)
}

/// Convert a string of hiragana to katakana
pub fn hiragana_to_katakana_str(s: &str) -> String {
    s.chars().map(hiragana_to_katakana).collect()
}

/// Convert a string of katakana to hiragana
pub fn katakana_to_hiragana_str(s: &str) -> String {
    s.chars().map(katakana_to_hiragana).collect()
}

/// Convert a string of romaji to hiragana
pub fn romaji_to_hiragana(s: &str) -> String {
    let mut res = String::new();
    let mut buf = String::new();
    let mut chars = s.chars().collect::<VecDeque<char>>();

    loop {
        // We only want to convert 'n' to ん if the next character is not a vowel,
        // so add the next character to the buffer if it is a vowel. The same goes for 'y',
        // which starts にゃ, にゅ and にょ.
        if buf.eq_ignore_ascii_case("n")
            && let Some('a' | 'i' | 'u' | 'e' | 'o' | 'y' | 'A' | 'I' | 'U' | 'E' | 'O' | 'Y') =
                chars.front()
        {
            buf.push(chars.pop_front().unwrap());
        }
        let conv = try_convert(&buf);
        match conv {
            // If we can't convert the buffer retry with the next character added
            None => {
                if let Some(c) = chars.pop_front() {
                    buf.push(c);
                    continue;
                } else {
                    // We've reached the end of the string and are unable to convert the buffer so
                    // just append it to the result and return
                    res.push_str(&buf);
                    return res;
                }
            }
            Some(converted) => {
                res.push_str(&converted);
                buf.clear();
                if chars.is_empty() {
                    return res;
                }
            }
        }
    }
}

/// Try to convert romaji to hiragana, returning None if the conversion fails
///
/// This function expects a single mora as input, returning None if the input is not a valid mora.
///
/// A single 'n' will be converted to ん,
fn try_convert(s: &str) -> Option<String> {
    let r = match s.to_lowercase().as_str() {
        "" => None,
        // NOTE: Use japanese spaces instead of regular spaces?
        " " => Some(" "),
        "a" => Some("あ"),
        "i" => Some("い"),
        "u" => Some("う"),
        "e" => Some("え"),
        "o" => Some("お"),
        "ka" => Some("か"),
        "ki" => Some("き"),
        "ku" => Some("く"),
        "ke" => Some("け"),
        "ko" => Some("こ"),
        "sa" => Some("さ"),
        "shi" | "si" => Some("し"),
        "su" => Some("す"),
        "se" => Some("せ"),
        "so" => Some("そ"),
        "ta" => Some("た"),
        "chi" | "ti" => Some("ち"),
        "tsu" | "tu" => Some("つ"),
        "te" => Some("て"),
        "to" => Some("と"),
        "na" => Some("な"),
        "ni" => Some("に"),
        "nu" => Some("ぬ"),
        "ne" => Some("ね"),
        "no" => Some("の"),
        "ha" => Some("は"),
        "hi" => Some("ひ"),
        "fu" | "hu" => Some("ふ"),
        "he" => Some("へ"),
        "ho" => Some("ほ"),
        "ma" => Some("ま"),
        "mi" => Some("み"),
        "mu" => Some("む"),
        "me" => Some("め"),
        "mo" => Some("も"),
        "ya" => Some("や"),
        "yu" => Some("ゆ"),
        "yo" => Some("よ"),
        "ra" => Some("ら"),
        "ri" => Some("り"),
        "ru" => Some("る"),
        "re" => Some("れ"),
        "ro" => Some("ろ"),
        "wa" => Some("わ"),
        "wo" => Some("を"),
        "ga" => Some("が"),
        "gi" => Some("ぎ"),
        "gu" => Some("ぐ"),
        "ge" => Some("げ"),
        "go" => Some("ご"),
        "za" => Some("ざ"),
        "ji" | "zi" => Some("じ"),
        "zu" => Some("ず"),
        "ze" => Some("ぜ"),
        "zo" => Some("ぞ"),
        "da" => Some("だ"),
        "di" | "dzi" => Some("ぢ"),
        "du" | "dzu" => Some("づ"),
        "de" => Some("で"),
        "do" => Some("ど"),
        "ba" => Some("ば"),
        "bi" => Some("び"),
        "bu" => Some("ぶ"),
        "be" => Some("べ"),
        "bo" => Some("ぼ"),
        "pa" => Some("ぱ"),
        "pi" => Some("ぴ"),
        "pu" => Some("ぷ"),
        "pe" => Some("ぺ"),
        "po" => Some("ぽ"),
        "kya" => Some("きゃ"),
        "kyu" => Some("きゅ"),
        "kyo" => Some("きょ"),
        "sha" | "sya" => Some("しゃ"),
        "shu" | "syu" => Some("しゅ"),
        "sho" | "syo" => Some("しょ"),
        "cha" | "cya" => Some("ちゃ"),
        "chu" | "cyu" => Some("ちゅ"),
        "cho" | "cyo" => Some("ちょ"),
        "nya" => Some("にゃ"),
        "nyu" => Some("にゅ"),
        "nyo" => Some("にょ"),
        "hya" => Some("ひゃ"),
        "hyu" => Some("ひゅ"),
        "hyo" => Some("ひょ"),
        "mya" => Some("みゃ"),
        "myu" => Some("みゅ"),
        "myo" => Some("みょ"),
        "rya" => Some("りゃ"),
        "ryu" => Some("りゅ"),
        "ryo" => Some("りょ"),
        "gya" => Some("ぎゃ"),
        "gyu" => Some("ぎゅ"),
        "gyo" => Some("ぎょ"),
        "ja" | "jya" | "zya" => Some("じゃ"),
        "ju" | "jyu" | "zyu" => Some("じゅ"),
        "jo" | "jyo" | "zyo" => Some("じょ"),
        "bya" => Some("びゃ"),
        "byu" => Some("びゅ"),
        "byo" => Some("びょ"),
        "pya" => Some("ぴゃ"),
        "pyu" => Some("ぴゅ"),
        "pyo" => Some("ぴょ"),
        "xa" | "la" => Some("ぁ"),
        "xi" | "li" => Some("ぃ"),
        "xu" | "lu" => Some("ぅ"),
        "xe" | "le" => Some("ぇ"),
        "xo" | "lo" => Some("ぉ"),
        "xtsu" | "ltsu" | "xtu" | "ltu" => Some("っ"),
        "." => Some("。"),
        "," => Some("、"),
        "!" => Some("！"),
        "?" => Some("？"),
        "n" => Some("ん"),
        x if x.len() < 2 => None,
        // Hepburn doubles "ch" as "tch" (e.g. "matcha")
        x if x.starts_with("tch") => {
            let mut s = String::from('っ');
            s.push_str(&try_convert(&x[1..])?);
            return Some(s);
        }
        // Check for double consonants (e.g. "kka") to convert to small tsu (っ)
        x => {
            // At this point x.len() >= 2 (bytes). For pure ASCII romaji this guarantees
            // at least 2 characters, but guard against unexpected multi-byte input.
            let mut chars = x.chars();
            let first = chars
                .next()
                .expect("non-empty input guaranteed by match guard");
            let second = chars
                .next()
                .expect("multi-byte single character in romaji input");
            if first != second {
                return None;
            } else {
                let mut s = String::from('っ');
                s.push_str(&try_convert(&x[1..])?);
                return Some(s);
            }
        }
    };

    r.map(|s| s.to_string())
}

/// Convert a string of romaji to katakana
pub fn romaji_to_katakana(s: &str) -> String {
    hiragana_to_katakana_str(romaji_to_hiragana(s).as_str())
}

/// Convery a string of kana to hiragana or a string of romaji to hiragana. Returns None if the
/// input is not full kana or romaji.
pub fn all_to_hiragana(s: &str) -> Option<String> {
    if s.chars().all(is_kana) {
        Some(katakana_to_hiragana_str(s))
    } else if s.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(romaji_to_hiragana(s))
    } else {
        None
    }
}

static HIRAGANA_TO_KATAKANA: LazyLock<HashMap<char, char>> = LazyLock::new(|| {
    HashMap::from([
        ('あ', 'ア'),
        ('い', 'イ'),
        ('う', 'ウ'),
        ('え', 'エ'),
        ('お', 'オ'),
        ('か', 'カ'),
        ('き', 'キ'),
        ('く', 'ク'),
        ('け', 'ケ'),
        ('こ', 'コ'),
        ('さ', 'サ'),
        ('し', 'シ'),
        ('す', 'ス'),
        ('せ', 'セ'),
        ('そ', 'ソ'),
        ('た', 'タ'),
        ('ち', 'チ'),
        ('つ', 'ツ'),
        ('て', 'テ'),
        ('と', 'ト'),
        ('な', 'ナ'),
        ('に', 'ニ'),
        ('ぬ', 'ヌ'),
        ('ね', 'ネ'),
        ('の', 'ノ'),
        ('は', 'ハ'),
        ('ひ', 'ヒ'),
        ('ふ', 'フ'),
        ('へ', 'ヘ'),
        ('ほ', 'ホ'),
        ('ま', 'マ'),
        ('み', 'ミ'),
        ('む', 'ム'),
        ('め', 'メ'),
        ('も', 'モ'),
        ('や', 'ヤ'),
        ('ゆ', 'ユ'),
        ('よ', 'ヨ'),
        ('ら', 'ラ'),
        ('り', 'リ'),
        ('る', 'ル'),
        ('れ', 'レ'),
        ('ろ', 'ロ'),
        ('わ', 'ワ'),
        ('を', 'ヲ'),
        ('ん', 'ン'),
        ('が', 'ガ'),
        ('ぎ', 'ギ'),
        ('ぐ', 'グ'),
        ('げ', 'ゲ'),
        ('ご', 'ゴ'),
        ('ざ', 'ザ'),
        ('じ', 'ジ'),
        ('ず', 'ズ'),
        ('ぜ', 'ゼ'),
        ('ぞ', 'ゾ'),
        ('だ', 'ダ'),
        ('ぢ', 'ヂ'),
        ('づ', 'ヅ'),
        ('で', 'デ'),
        ('ど', 'ド'),
        ('ば', 'バ'),
        ('び', 'ビ'),
        ('ぶ', 'ブ'),
        ('べ', 'ベ'),
        ('ぼ', 'ボ'),
        ('ぱ', 'パ'),
        ('ぴ', 'ピ'),
        ('ぷ', 'プ'),
        ('ぺ', 'ペ'),
        ('ぽ', 'ポ'),
        ('っ', 'ッ'),
        ('ゃ', 'ャ'),
        ('ゅ', 'ュ'),
        ('ょ', 'ョ'),
        ('ー', 'ー'),
        ('ゐ', 'ヰ'),
        ('ゑ', 'ヱ'),
        ('ゔ', 'ヴ'),
        ('ゕ', 'ヵ'),
        ('ゖ', 'ヶ'),
        ('ゝ', 'ヽ'),
        ('ゞ', 'ヾ'),
    ])
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiragana_katakana_conversion() {
        let hiragana = vec![
            "こんにちは",
            "さようなら",
            "ありがとう",
            "おはようございます",
            "こんばんは",
            "すみません",
            "いらっしゃいませ",
            "いただきます",
            "ごちそうさまでした",
            "おめでとうございます",
        ];

        let katakana = vec![
            "コンニチハ",
            "サヨウナラ",
            "アリガトウ",
            "オハヨウゴザイマス",
            "コンバンハ",
            "スミマセン",
            "イラッシャイマセ",
            "イタダキマス",
            "ゴチソウサマデシタ",
            "オメデトウゴザイマス",
        ];

        for (h, k) in hiragana.iter().zip(katakana.iter()) {
            assert_eq!(hiragana_to_katakana_str(h), *k);
            assert_eq!(katakana_to_hiragana_str(k), *h);
        }
    }

    #[test]
    fn romaji_to_hiragana_conversion() {
        let romaji = vec![
            "konnichiha",
            "sayounara",
            "arigatou",
            "ohayougozaimasu",
            "konbanha",
            "sumimasen",
            "irasshaimase",
            "itadakimasu",
            "gochisousamadeshita",
            "omedetougozaimasu",
        ];

        let hiragana = vec![
            "こんにちは",
            "さようなら",
            "ありがとう",
            "おはようございます",
            "こんばんは",
            "すみません",
            "いらっしゃいませ",
            "いただきます",
            "ごちそうさまでした",
            "おめでとうございます",
        ];

        for (r, h) in romaji.iter().zip(hiragana.iter()) {
            assert_eq!(romaji_to_hiragana(r), *h);
        }

        assert_eq!(
            romaji_to_hiragana(
                "Mukashi, miyako no chikaku no mura ni taketori no okina to yobarete iru ojiisan ga imashita."
            ),
            "むかし、 みやこ の ちかく の むら に たけとり の おきな と よばれて いる おじいさん が いました。"
        )
    }

    #[test]
    fn romaji_gemination() {
        // A doubled consonant becomes a small tsu followed by the mora
        assert_eq!(romaji_to_hiragana("kitte"), "きって");
        assert_eq!(romaji_to_hiragana("gakkou"), "がっこう");
        assert_eq!(romaji_to_hiragana("zasshi"), "ざっし");
        assert_eq!(romaji_to_hiragana("kippu"), "きっぷ");
        assert_eq!(romaji_to_hiragana("issho"), "いっしょ");
        // Hepburn writes a doubled "ch" as "tch"
        assert_eq!(romaji_to_hiragana("matcha"), "まっちゃ");
        // A doubled n is not gemination, it is ん followed by an n-row mora
        assert_eq!(romaji_to_hiragana("onna"), "おんな");
        assert_eq!(romaji_to_hiragana("minna"), "みんな");
    }

    #[test]
    fn romaji_n_before_vowels_and_consonants() {
        // n followed by a vowel is an n-row mora
        assert_eq!(romaji_to_hiragana("kani"), "かに");
        assert_eq!(romaji_to_hiragana("neko"), "ねこ");
        assert_eq!(romaji_to_hiragana("nyuusu"), "にゅうす");
        assert_eq!(romaji_to_hiragana("konnyaku"), "こんにゃく");
        assert_eq!(romaji_to_hiragana("NEKO"), "ねこ");
        // n followed by a consonant, or at the end of the word, is ん
        assert_eq!(romaji_to_hiragana("kantan"), "かんたん");
        assert_eq!(romaji_to_hiragana("shinbun"), "しんぶん");
        assert_eq!(romaji_to_hiragana("hon"), "ほん");
        assert_eq!(romaji_to_hiragana("n"), "ん");
        // ん before a vowel has to be typed as "nn", otherwise the n joins the vowel
        assert_eq!(romaji_to_hiragana("tennin"), "てんにん");
        assert_eq!(romaji_to_hiragana("tenin"), "てにん");
    }

    #[test]
    fn romaji_long_vowels() {
        // Long vowels are written out the way they are spelled in kana
        assert_eq!(romaji_to_hiragana("toukyou"), "とうきょう");
        assert_eq!(romaji_to_hiragana("ookii"), "おおきい");
        assert_eq!(romaji_to_hiragana("sensei"), "せんせい");
        assert_eq!(romaji_to_hiragana("obaasan"), "おばあさん");
        assert_eq!(romaji_to_hiragana("juu"), "じゅう");
    }

    #[test]
    fn romaji_spelling_variants_and_case() {
        assert_eq!(romaji_to_hiragana("si"), romaji_to_hiragana("shi"));
        assert_eq!(romaji_to_hiragana("tu"), romaji_to_hiragana("tsu"));
        assert_eq!(romaji_to_hiragana("hu"), romaji_to_hiragana("fu"));
        assert_eq!(romaji_to_hiragana("zya"), romaji_to_hiragana("ja"));
        assert_eq!(romaji_to_hiragana("TOKYO"), "ときょ");
        assert_eq!(romaji_to_katakana("terebi"), "テレビ");
        // Letters that are not romaji are passed through unchanged
        assert_eq!(romaji_to_hiragana("dog"), "どg");
    }

    #[test]
    fn all_to_hiragana_accepts_kana_or_romaji_but_not_a_mix() {
        assert_eq!(all_to_hiragana("イヌ").as_deref(), Some("いぬ"));
        assert_eq!(all_to_hiragana("いぬ").as_deref(), Some("いぬ"));
        assert_eq!(all_to_hiragana("inu").as_deref(), Some("いぬ"));
        assert_eq!(all_to_hiragana("いnu"), None);
        assert_eq!(all_to_hiragana("犬"), None);
        assert_eq!(all_to_hiragana("to eat"), None);
    }
}
