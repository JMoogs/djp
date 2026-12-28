//! Working out which dictionary word an inflected word comes from: 食べました → 食べる.
//!
//! This module only knows grammar. It has a table of rules, each of which undoes one inflection
//! by replacing the end of a word (`ました` → `る`), and it applies them repeatedly to produce
//! every base form the word could have: 食べさせられなかった → 食べさせられない → 食べさせられる →
//! 食べさせる → 食べる.
//!
//! Most of what it produces is not a word. A rule cannot tell that 食べました comes from 食べる
//! and not from 食ぶ, which would also give 食べました if it existed. So every candidate carries
//! the word classes it would have to belong to for the inflection to be grammatical, and the
//! caller keeps a candidate only if the dictionary has it as a word of one of those classes
//! (see `Dictionary::try_lookup_deinflected`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::LazyLock;

/// A set of word classes, as a bit set
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WordClasses(u8);

impl WordClasses {
    /// Ichidan verbs: 食べる, 見る
    pub const V1: Self = Self(1);
    /// Godan verbs: 書く, 話す, 買う
    pub const V5: Self = Self(1 << 1);
    /// する and the verbs that end in it: 愛する
    pub const VS: Self = Self(1 << 2);
    /// 来る
    pub const VK: Self = Self(1 << 3);
    /// Adjectives ending in い: 高い
    pub const ADJ_I: Self = Self(1 << 4);
    /// Nouns that become verbs with する: 勉強 in 勉強する. Dictionaries mark them `vs`, the
    /// same as the verbs that end in する.
    pub const SURU_NOUN: Self = Self(1 << 6);
    /// Not a class of word: the mark of a form that nothing more can be added to, such as
    /// a past tense. A rule that makes one is only tried on the word as it was typed.
    const FINAL: Self = Self(1 << 5);
    /// What is known about a word before any rule has been applied: nothing
    const ANY: Self = Self(u8::MAX);

    fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Whether a word that a dictionary gives this rule identifier belongs to one of the
    /// classes. Yomitan dictionaries use `v1`, `v5` (some add the row: `v5k`), `vs`, `vk` and
    /// `adj-i`.
    pub fn accepts(self, rule_identifier: &str) -> bool {
        let class = match rule_identifier {
            "v1" => Self::V1,
            "vs" => Self(Self::VS.0 | Self::SURU_NOUN.0),
            "vk" => Self::VK,
            "adj-i" => Self::ADJ_I,
            other if other.starts_with("v5") => Self::V5,
            _ => return false,
        };
        self.intersects(class)
    }
}

/// One way of undoing an inflection
#[derive(Debug)]
struct Rule {
    /// What the inflection is called, for showing to the user
    name: &'static str,
    /// The end of the inflected word
    suffix: String,
    /// What to put in its place to get the word it was made from
    replacement: String,
    /// The class of the inflected word. 食べない is made from a verb but inflects as an
    /// adjective (食べなかった), so the rule for ない has `ADJ_I` here.
    form: WordClasses,
    /// The class of the word it was made from
    base: WordClasses,
    /// The rule does not apply if the word has one of these characters before the suffix
    not_after: &'static str,
    /// The rule does not apply if all that is left before the suffix is one hiragana. For the
    /// old negatives in ず and ぬ: みず is 水 and いぬ is 犬 far more often than they are 見ず
    /// and 居ぬ. Written with the kanji (見ず) the form is not in doubt.
    not_after_one_kana: bool,
}

/// A word that the text could be an inflection of
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The base form
    pub term: String,
    /// The classes the base form has to belong to. If the dictionary does not list the word
    /// under one of them, the inflection is not a real one.
    pub classes: WordClasses,
    /// The inflections that were undone, in the order they were added to the base form:
    /// `["causative", "passive", "negative", "past"]` for 食べさせられなかった.
    pub reasons: Vec<&'static str>,
}

/// How many inflections one word can have stacked up. The longest chains in ordinary writing
/// have five or six (食べさせられたくなかった).
const MAX_DEPTH: usize = 8;

/// A limit on the candidates for one word, so that no input can make the search run away.
/// Real words produce a few dozen at most.
const MAX_CANDIDATES: usize = 256;

/// Every base form `text` could be an inflection of, the ones reached by the fewest rules
/// first. `text` itself is not included.
///
/// This is a breadth-first search. Each step takes a form found so far and tries every rule
/// whose suffix it ends with, provided the rule makes a word of a class that the form is
/// required to be. That requirement is what links the steps of a chain: after `なかった` is
/// undone to `ない`, only rules that produce an adjective are tried, and `ない` is one.
pub fn candidates(text: &str) -> Vec<Candidate> {
    struct State {
        text: String,
        classes: WordClasses,
        /// The rules undone to get here, outermost first
        rules: Vec<&'static str>,
    }

    let mut found = Vec::new();
    let mut seen: HashSet<(String, WordClasses)> = HashSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(State {
        text: text.to_string(),
        classes: WordClasses::ANY,
        rules: Vec::new(),
    });

    while let Some(state) = queue.pop_front() {
        if state.rules.len() >= MAX_DEPTH {
            continue;
        }
        let Some(last) = state.text.chars().last() else {
            continue;
        };
        for rule in RULES.by_last_char.get(&last).into_iter().flatten() {
            if !rule.form.intersects(state.classes) {
                continue;
            }
            let Some(stem) = state.text.strip_suffix(rule.suffix.as_str()) else {
                continue;
            };
            if stem
                .chars()
                .last()
                .is_some_and(|c| rule.not_after.contains(c))
            {
                continue;
            }
            let mut stem_chars = stem.chars();
            if rule.not_after_one_kana
                && stem_chars.next().is_some_and(crate::utils::is_hiragana)
                && stem_chars.next().is_none()
            {
                continue;
            }
            let base = format!("{stem}{}", rule.replacement);
            // する on its own is not a noun with する
            if base.is_empty() {
                continue;
            }
            if !seen.insert((base.clone(), rule.base)) {
                continue;
            }
            if found.len() >= MAX_CANDIDATES {
                return found;
            }
            let mut rules = state.rules.clone();
            rules.push(rule.name);
            found.push(Candidate {
                term: base.clone(),
                classes: rule.base,
                reasons: rules.iter().rev().copied().collect(),
            });
            queue.push_back(State {
                text: base,
                classes: rule.base,
                rules,
            });
        }
    }
    found
}

struct Rules {
    /// The rules, grouped by the last character of their suffix so that a word is only
    /// compared with the few dozen rules it could end with
    by_last_char: HashMap<char, Vec<Rule>>,
}

static RULES: LazyLock<Rules> = LazyLock::new(|| {
    let mut by_last_char: HashMap<char, Vec<Rule>> = HashMap::new();
    for rule in build_rules() {
        let last = rule.suffix.chars().last().expect("a rule has a suffix");
        by_last_char.entry(last).or_default().push(rule);
    }
    Rules { by_last_char }
});

/// The endings of the godan verbs, one row per final kana of the dictionary form.
///
/// A godan verb changes its last kana to the same consonant with another vowel (書く: 書か,
/// 書き, 書け, 書こ), and before て and た it contracts in a way that depends on the row
/// (書いて, 読んで, 待って).
struct GodanRow {
    /// Dictionary form ending
    u: &'static str,
    /// Before ない, れる, せる
    a: &'static str,
    /// Before ます, たい
    i: &'static str,
    /// Before ば, and the potential
    e: &'static str,
    /// Before う
    o: &'static str,
    /// Before て and た
    te_stem: &'static str,
    /// Whether て and た become で and だ
    voiced: bool,
}

const GODAN_ROWS: [GodanRow; 9] = [
    GodanRow {
        u: "う",
        a: "わ",
        i: "い",
        e: "え",
        o: "お",
        te_stem: "っ",
        voiced: false,
    },
    GodanRow {
        u: "く",
        a: "か",
        i: "き",
        e: "け",
        o: "こ",
        te_stem: "い",
        voiced: false,
    },
    GodanRow {
        u: "ぐ",
        a: "が",
        i: "ぎ",
        e: "げ",
        o: "ご",
        te_stem: "い",
        voiced: true,
    },
    GodanRow {
        u: "す",
        a: "さ",
        i: "し",
        e: "せ",
        o: "そ",
        te_stem: "し",
        voiced: false,
    },
    GodanRow {
        u: "つ",
        a: "た",
        i: "ち",
        e: "て",
        o: "と",
        te_stem: "っ",
        voiced: false,
    },
    GodanRow {
        u: "ぬ",
        a: "な",
        i: "に",
        e: "ね",
        o: "の",
        te_stem: "ん",
        voiced: true,
    },
    GodanRow {
        u: "ぶ",
        a: "ば",
        i: "び",
        e: "べ",
        o: "ぼ",
        te_stem: "ん",
        voiced: true,
    },
    GodanRow {
        u: "む",
        a: "ま",
        i: "み",
        e: "め",
        o: "も",
        te_stem: "ん",
        voiced: true,
    },
    GodanRow {
        u: "る",
        a: "ら",
        i: "り",
        e: "れ",
        o: "ろ",
        te_stem: "っ",
        voiced: false,
    },
];

/// What can follow the stem that ます attaches to (食べ, 書き): the ending, the class of the
/// result and the name of the inflection
const AFTER_MASU_STEM: [(&str, WordClasses, &str); 11] = [
    ("ます", WordClasses::FINAL, "polite"),
    ("ました", WordClasses::FINAL, "polite past"),
    ("ません", WordClasses::FINAL, "polite negative"),
    ("ませんでした", WordClasses::FINAL, "polite negative past"),
    ("ましょう", WordClasses::FINAL, "polite volitional"),
    ("なさい", WordClasses::FINAL, "polite imperative"),
    ("ながら", WordClasses::FINAL, "while (ながら)"),
    ("たい", WordClasses::ADJ_I, "want to (たい)"),
    ("やすい", WordClasses::ADJ_I, "easy to (やすい)"),
    ("にくい", WordClasses::ADJ_I, "hard to (にくい)"),
    ("すぎる", WordClasses::V1, "too much (すぎる)"),
];

/// What can follow the stem that ない attaches to (食べ, 書か)
const AFTER_NEGATIVE_STEM: [(&str, WordClasses, &str); 2] = [
    ("ない", WordClasses::ADJ_I, "negative"),
    ("ないで", WordClasses::FINAL, "negative te-form (ないで)"),
];

/// The older negatives, on the same stem as ない (食べず, 書かぬ; する has せず): the ending
/// and the name. Nothing more is added to them.
const OLD_NEGATIVES: [(&str, &str); 3] = [
    ("ず", "negative (ず)"),
    ("ずに", "without doing (ずに)"),
    ("ぬ", "negative (ぬ)"),
];

/// What can follow the stem that て and た attach to (食べ, 書い, 読ん). Written with て and
/// た; for the verbs that voice them (読んで) they are changed to で, だ and じゃ.
const AFTER_TE_STEM: [(&str, WordClasses, &str); 9] = [
    ("た", WordClasses::FINAL, "past"),
    ("て", WordClasses::FINAL, "te-form"),
    ("たら", WordClasses::FINAL, "conditional (たら)"),
    ("たり", WordClasses::FINAL, "たり form"),
    (
        "てください",
        WordClasses::FINAL,
        "polite request (てください)",
    ),
    ("ている", WordClasses::V1, "progressive (ている)"),
    ("てる", WordClasses::V1, "progressive (てる)"),
    ("てしまう", WordClasses::V5, "completion (てしまう)"),
    ("ちゃう", WordClasses::V5, "completion (ちゃう)"),
];

/// The endings of an adjective in い, each replacing the い: the ending, the class of the
/// result and the name
const ADJECTIVE_ENDINGS: [(&str, WordClasses, &str); 10] = [
    ("くない", WordClasses::ADJ_I, "negative"),
    ("かった", WordClasses::FINAL, "past"),
    ("くて", WordClasses::FINAL, "te-form"),
    ("く", WordClasses::FINAL, "adverbial (く)"),
    ("ければ", WordClasses::FINAL, "conditional (ば)"),
    ("かったら", WordClasses::FINAL, "conditional (たら)"),
    ("かったり", WordClasses::FINAL, "たり form"),
    ("さ", WordClasses::FINAL, "noun form (さ)"),
    ("そう", WordClasses::FINAL, "looks (そう)"),
    ("すぎる", WordClasses::V1, "too much (すぎる)"),
];

fn voice(ending: &str) -> String {
    ending
        .replacen("ちゃ", "じゃ", 1)
        .replacen('て', "で", 1)
        .replacen('た', "だ", 1)
}

fn build_rules() -> Vec<Rule> {
    let mut rules = Vec::new();
    let mut add = |name: &'static str,
                   suffix: String,
                   replacement: &str,
                   form: WordClasses,
                   base: WordClasses| {
        rules.push(Rule {
            name,
            suffix,
            replacement: replacement.to_string(),
            form,
            base,
            not_after: "",
            not_after_one_kana: false,
        });
    };
    use WordClasses as C;

    // ---- Ichidan verbs: everything attaches to the word without its る
    for (ending, form, name) in AFTER_MASU_STEM
        .iter()
        .chain(&AFTER_NEGATIVE_STEM)
        .chain(&AFTER_TE_STEM)
    {
        add(name, ending.to_string(), "る", *form, C::V1);
    }
    add("passive or potential", "られる".into(), "る", C::V1, C::V1);
    add("potential (colloquial)", "れる".into(), "る", C::V1, C::V1);
    add("causative", "させる".into(), "る", C::V1, C::V1);
    add("volitional", "よう".into(), "る", C::FINAL, C::V1);
    add("conditional (ば)", "れば".into(), "る", C::FINAL, C::V1);
    add("imperative", "ろ".into(), "る", C::FINAL, C::V1);
    add("imperative", "よ".into(), "る", C::FINAL, C::V1);
    // 食べさす for 食べさせる. It inflects as a godan verb in す: 食べさした.
    add("causative (short)", "さす".into(), "る", C::V5, C::V1);

    // ---- Godan verbs: one set of rules per row
    for row in &GODAN_ROWS {
        for (ending, form, name) in &AFTER_MASU_STEM {
            add(name, format!("{}{ending}", row.i), row.u, *form, C::V5);
        }
        for (ending, form, name) in &AFTER_NEGATIVE_STEM {
            add(name, format!("{}{ending}", row.a), row.u, *form, C::V5);
        }
        add("passive", format!("{}れる", row.a), row.u, C::V1, C::V5);
        add("causative", format!("{}せる", row.a), row.u, C::V1, C::V5);
        add(
            "causative passive",
            format!("{}される", row.a),
            row.u,
            C::V1,
            C::V5,
        );
        add("potential", format!("{}る", row.e), row.u, C::V1, C::V5);
        add("volitional", format!("{}う", row.o), row.u, C::FINAL, C::V5);
        add(
            "conditional (ば)",
            format!("{}ば", row.e),
            row.u,
            C::FINAL,
            C::V5,
        );
        add("imperative", row.e.to_string(), row.u, C::FINAL, C::V5);
        add(
            "causative (short)",
            format!("{}す", row.a),
            row.u,
            C::V5,
            C::V5,
        );
        for (ending, name) in &OLD_NEGATIVES {
            add(name, format!("{}{ending}", row.a), row.u, C::FINAL, C::V5);
        }
    }
    // The contracted forms before て and た are added last so that the exception can be
    // marked on them
    for row in &GODAN_ROWS {
        for (ending, form, name) in &AFTER_TE_STEM {
            let ending = if row.voiced {
                voice(ending)
            } else {
                ending.to_string()
            };
            rules.push(Rule {
                name,
                suffix: format!("{}{ending}", row.te_stem),
                replacement: row.u.to_string(),
                form: *form,
                base: C::V5,
                // 行く is the one verb in く that contracts like a verb in つ: 行って, not 行いて
                not_after: if row.u == "く" { "行逝" } else { "" },
                not_after_one_kana: false,
            });
        }
    }
    // The old negatives of ichidan verbs, added here for the same reason
    for (ending, name) in &OLD_NEGATIVES {
        rules.push(Rule {
            name,
            suffix: ending.to_string(),
            replacement: "る".to_string(),
            form: C::FINAL,
            base: C::V1,
            not_after: "",
            not_after_one_kana: true,
        });
    }
    let mut add = |name: &'static str,
                   suffix: String,
                   replacement: &str,
                   form: WordClasses,
                   base: WordClasses| {
        rules.push(Rule {
            name,
            suffix,
            replacement: replacement.to_string(),
            form,
            base,
            not_after: "",
            not_after_one_kana: false,
        });
    };
    for (ending, form, name) in &AFTER_TE_STEM {
        for (stem, verb) in [("行っ", "行く"), ("逝っ", "逝く"), ("いっ", "いく")] {
            add(name, format!("{stem}{ending}"), verb, *form, C::V5);
        }
    }

    // ---- する, and verbs ending in it. The stem is し except where noted.
    for (ending, form, name) in AFTER_MASU_STEM
        .iter()
        .chain(&AFTER_NEGATIVE_STEM)
        .chain(&AFTER_TE_STEM)
    {
        add(name, format!("し{ending}"), "する", *form, C::VS);
    }
    add("passive", "される".into(), "する", C::V1, C::VS);
    add("causative", "させる".into(), "する", C::V1, C::VS);
    add("volitional", "しよう".into(), "する", C::FINAL, C::VS);
    add("conditional (ば)", "すれば".into(), "する", C::FINAL, C::VS);
    add("imperative", "しろ".into(), "する", C::FINAL, C::VS);
    add("imperative", "せよ".into(), "する", C::FINAL, C::VS);
    add("causative (short)", "さす".into(), "する", C::V5, C::VS);
    // できる stands in for the potential of する, and inflects as an ichidan verb
    add("potential", "できる".into(), "する", C::V1, C::VS);
    add("potential", "出来る".into(), "する", C::V1, C::VS);
    for (ending, name) in &OLD_NEGATIVES {
        add(name, format!("せ{ending}"), "する", C::FINAL, C::VS);
    }
    // 勉強する is the noun 勉強 with する. Once a form has been traced back to something ending
    // in する, what is in front of it may be such a noun.
    add("noun + する", "する".into(), "", C::VS, C::SURU_NOUN);

    // ---- 来る. Written in kanji the stem does not change; in kana it is き, こ or く.
    for (kuru, masu_stem, negative_stem, ba_stem) in
        [("来る", "来", "来", "来"), ("くる", "き", "こ", "く")]
    {
        for (ending, form, name) in AFTER_MASU_STEM.iter().chain(&AFTER_TE_STEM) {
            add(name, format!("{masu_stem}{ending}"), kuru, *form, C::VK);
        }
        for (ending, form, name) in &AFTER_NEGATIVE_STEM {
            add(name, format!("{negative_stem}{ending}"), kuru, *form, C::VK);
        }
        for (ending, name) in &OLD_NEGATIVES {
            add(
                name,
                format!("{negative_stem}{ending}"),
                kuru,
                C::FINAL,
                C::VK,
            );
        }
        let stem = negative_stem;
        add(
            "passive or potential",
            format!("{stem}られる"),
            kuru,
            C::V1,
            C::VK,
        );
        add(
            "potential (colloquial)",
            format!("{stem}れる"),
            kuru,
            C::V1,
            C::VK,
        );
        add("causative", format!("{stem}させる"), kuru, C::V1, C::VK);
        add("volitional", format!("{stem}よう"), kuru, C::FINAL, C::VK);
        add("imperative", format!("{stem}い"), kuru, C::FINAL, C::VK);
        add(
            "conditional (ば)",
            format!("{ba_stem}れば"),
            kuru,
            C::FINAL,
            C::VK,
        );
    }

    // ---- Adjectives in い
    for (ending, form, name) in &ADJECTIVE_ENDINGS {
        add(name, ending.to_string(), "い", *form, C::ADJ_I);
    }

    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reasons for `text` being an inflection of `base` as a word of class `class`,
    /// if the rules allow it
    fn chain(text: &str, base: &str, class: &str) -> Option<Vec<&'static str>> {
        candidates(text)
            .into_iter()
            .find(|c| c.term == base && c.classes.accepts(class))
            .map(|c| c.reasons)
    }

    #[track_caller]
    fn assert_chain(text: &str, base: &str, class: &str, reasons: &[&str]) {
        assert_eq!(
            chain(text, base, class).as_deref(),
            Some(reasons),
            "{text} → {base} ({class})"
        );
    }

    #[test]
    fn ichidan_verbs() {
        let cases: [(&str, &[&str]); 22] = [
            ("食べます", &["polite"]),
            ("食べました", &["polite past"]),
            ("食べません", &["polite negative"]),
            ("食べませんでした", &["polite negative past"]),
            ("食べましょう", &["polite volitional"]),
            ("食べない", &["negative"]),
            ("食べなかった", &["negative", "past"]),
            ("食べないで", &["negative te-form (ないで)"]),
            ("食べなくて", &["negative", "te-form"]),
            ("食べた", &["past"]),
            ("食べて", &["te-form"]),
            ("食べたら", &["conditional (たら)"]),
            ("食べれば", &["conditional (ば)"]),
            ("食べよう", &["volitional"]),
            ("食べろ", &["imperative"]),
            ("食べられる", &["passive or potential"]),
            ("食べられない", &["passive or potential", "negative"]),
            ("食べさせる", &["causative"]),
            ("食べたい", &["want to (たい)"]),
            ("食べたくなかった", &["want to (たい)", "negative", "past"]),
            ("食べている", &["progressive (ている)"]),
            ("食べてしまった", &["completion (てしまう)", "past"]),
        ];
        for (text, reasons) in cases {
            assert_chain(text, "食べる", "v1", reasons);
        }
    }

    #[test]
    fn long_chains() {
        assert_chain(
            "食べさせられなかった",
            "食べる",
            "v1",
            &["causative", "passive or potential", "negative", "past"],
        );
        assert_chain(
            "食べさせられたくなかった",
            "食べる",
            "v1",
            &[
                "causative",
                "passive or potential",
                "want to (たい)",
                "negative",
                "past",
            ],
        );
        assert_chain(
            "書かせられました",
            "書く",
            "v5",
            &["causative", "passive or potential", "polite past"],
        );
        assert_chain(
            "読まされていた",
            "読む",
            "v5",
            &["causative passive", "progressive (ている)", "past"],
        );
        assert_chain(
            "行きたくなければ",
            "行く",
            "v5",
            &["want to (たい)", "negative", "conditional (ば)"],
        );
    }

    #[test]
    fn godan_verbs_change_their_last_kana() {
        // One verb per row: polite, negative, te-form, past, potential, volitional, conditional
        let verbs = [
            (
                "買う",
                [
                    "買います",
                    "買わない",
                    "買って",
                    "買った",
                    "買える",
                    "買おう",
                    "買えば",
                ],
            ),
            (
                "書く",
                [
                    "書きます",
                    "書かない",
                    "書いて",
                    "書いた",
                    "書ける",
                    "書こう",
                    "書けば",
                ],
            ),
            (
                "泳ぐ",
                [
                    "泳ぎます",
                    "泳がない",
                    "泳いで",
                    "泳いだ",
                    "泳げる",
                    "泳ごう",
                    "泳げば",
                ],
            ),
            (
                "話す",
                [
                    "話します",
                    "話さない",
                    "話して",
                    "話した",
                    "話せる",
                    "話そう",
                    "話せば",
                ],
            ),
            (
                "待つ",
                [
                    "待ちます",
                    "待たない",
                    "待って",
                    "待った",
                    "待てる",
                    "待とう",
                    "待てば",
                ],
            ),
            (
                "死ぬ",
                [
                    "死にます",
                    "死なない",
                    "死んで",
                    "死んだ",
                    "死ねる",
                    "死のう",
                    "死ねば",
                ],
            ),
            (
                "遊ぶ",
                [
                    "遊びます",
                    "遊ばない",
                    "遊んで",
                    "遊んだ",
                    "遊べる",
                    "遊ぼう",
                    "遊べば",
                ],
            ),
            (
                "読む",
                [
                    "読みます",
                    "読まない",
                    "読んで",
                    "読んだ",
                    "読める",
                    "読もう",
                    "読めば",
                ],
            ),
            (
                "帰る",
                [
                    "帰ります",
                    "帰らない",
                    "帰って",
                    "帰った",
                    "帰れる",
                    "帰ろう",
                    "帰れば",
                ],
            ),
        ];
        let names = [
            "polite",
            "negative",
            "te-form",
            "past",
            "potential",
            "volitional",
            "conditional (ば)",
        ];
        for (verb, forms) in verbs {
            for (form, name) in forms.iter().zip(names) {
                assert_chain(form, verb, "v5", &[name]);
            }
        }
        assert_chain("書かれる", "書く", "v5", &["passive"]);
        assert_chain("書かせる", "書く", "v5", &["causative"]);
        assert_chain("読んでいる", "読む", "v5", &["progressive (ている)"]);
        assert_chain(
            "読んじゃった",
            "読む",
            "v5",
            &["completion (ちゃう)", "past"],
        );
        assert_chain("買ったら", "買う", "v5", &["conditional (たら)"]);
        // Dictionaries that name the row use `v5k` and so on
        assert_chain("書いた", "書く", "v5k", &["past"]);
    }

    #[test]
    fn iku_contracts_like_a_verb_in_tsu() {
        assert_chain("行って", "行く", "v5", &["te-form"]);
        assert_chain("行った", "行く", "v5", &["past"]);
        assert_chain("行ったら", "行く", "v5", &["conditional (たら)"]);
        assert_chain("行っている", "行く", "v5", &["progressive (ている)"]);
        assert_chain("いって", "いく", "v5", &["te-form"]);
        // The regular contraction of a verb in く is not accepted for it
        assert_eq!(chain("行いて", "行く", "v5"), None);
        assert_eq!(chain("行いた", "行く", "v5"), None);
        // 行って is also the te-form of 行う (おこなう), which is regular
        assert_chain("行って", "行う", "v5", &["te-form"]);
        // Other verbs in く are unaffected
        assert_chain("歩いて", "歩く", "v5", &["te-form"]);
    }

    #[test]
    fn suru_and_kuru() {
        let suru: [(&str, &[&str]); 10] = [
            ("します", &["polite"]),
            ("しました", &["polite past"]),
            ("しない", &["negative"]),
            ("して", &["te-form"]),
            ("した", &["past"]),
            ("される", &["passive"]),
            ("させる", &["causative"]),
            ("しよう", &["volitional"]),
            ("すれば", &["conditional (ば)"]),
            ("させられた", &["causative", "passive or potential", "past"]),
        ];
        for (text, reasons) in suru {
            assert_chain(text, "する", "vs", reasons);
        }
        assert_chain(
            "愛していた",
            "愛する",
            "vs",
            &["progressive (ている)", "past"],
        );

        let kuru: [(&str, &str, &[&str]); 10] = [
            ("来ます", "来る", &["polite"]),
            ("来ない", "来る", &["negative"]),
            ("来た", "来る", &["past"]),
            ("来て", "来る", &["te-form"]),
            ("来られる", "来る", &["passive or potential"]),
            ("来させる", "来る", &["causative"]),
            ("来よう", "来る", &["volitional"]),
            ("来れば", "来る", &["conditional (ば)"]),
            ("こない", "くる", &["negative"]),
            ("きました", "くる", &["polite past"]),
        ];
        for (text, base, reasons) in kuru {
            assert_chain(text, base, "vk", reasons);
        }
    }

    #[test]
    fn i_adjectives() {
        let cases: [(&str, &[&str]); 9] = [
            ("高くない", &["negative"]),
            ("高かった", &["past"]),
            ("高くなかった", &["negative", "past"]),
            ("高くて", &["te-form"]),
            ("高く", &["adverbial (く)"]),
            ("高ければ", &["conditional (ば)"]),
            ("高かったら", &["conditional (たら)"]),
            ("高さ", &["noun form (さ)"]),
            ("高すぎた", &["too much (すぎる)", "past"]),
        ];
        for (text, reasons) in cases {
            assert_chain(text, "高い", "adj-i", reasons);
        }
    }

    #[test]
    fn a_candidate_names_the_class_its_base_must_have() {
        // The rules alone cannot know that 食べる is not a godan verb. They offer 食べる for
        // 食べった, but only as a godan verb, which a dictionary will not confirm.
        assert!(chain("食べった", "食べる", "v5").is_some());
        assert_eq!(chain("食べった", "食べる", "v1"), None);
        // Likewise 書く is not an ichidan verb or an adjective
        assert_eq!(chain("書いた", "書く", "v1"), None);
        assert_eq!(chain("書いた", "書く", "adj-i"), None);
        // Adjective endings give an adjective, verb endings do not
        assert_eq!(chain("高かった", "高い", "v1"), None);
        assert_eq!(chain("高ます", "高い", "adj-i"), None);
        // A godan verb takes ない on its あ-row, not on the stem ます uses
        assert_eq!(chain("読みない", "読む", "v5"), None);
        // Classes the rules do not cover are never accepted
        assert!(!WordClasses::ANY.accepts("n"));
        assert!(!WordClasses::V1.accepts("vz"));
    }

    #[test]
    fn nouns_with_suru() {
        let cases: [(&str, &[&str]); 8] = [
            ("勉強する", &["noun + する"]),
            ("勉強しました", &["noun + する", "polite past"]),
            ("勉強している", &["noun + する", "progressive (ている)"]),
            ("勉強しなかった", &["noun + する", "negative", "past"]),
            (
                "勉強させられた",
                &["noun + する", "causative", "passive or potential", "past"],
            ),
            ("勉強できる", &["noun + する", "potential"]),
            (
                "勉強できなかった",
                &["noun + する", "potential", "negative", "past"],
            ),
            ("勉強せず", &["noun + する", "negative (ず)"]),
        ];
        for (text, reasons) in cases {
            // The dictionary marks such a noun `vs`
            assert_chain(text, "勉強", "vs", reasons);
            // A noun that is not marked, or a verb of another kind, is not accepted
            assert_eq!(chain(text, "勉強", "n"), None, "{text}");
            assert_eq!(chain(text, "勉強", "v1"), None, "{text}");
        }
        // The noun has to be followed by a form of する, not just by anything
        assert_eq!(chain("勉強", "勉強", "vs"), None);
        assert_eq!(chain("勉強した", "勉", "vs"), None);
        // する by itself is する, not a noun with nothing in it
        assert!(candidates("する").iter().all(|c| !c.term.is_empty()));
        assert!(candidates("した").iter().all(|c| !c.term.is_empty()));
        // できる is the potential of する, and a word of its own, which the dictionary decides
        assert_chain("できる", "する", "vs", &["potential"]);
        assert_chain("できない", "する", "vs", &["potential", "negative"]);
        assert_chain("できない", "できる", "v1", &["negative"]);
        assert_chain("出来ました", "する", "vs", &["potential", "polite past"]);
    }

    #[test]
    fn short_causatives() {
        assert_chain("食べさす", "食べる", "v1", &["causative (short)"]);
        assert_chain("食べさした", "食べる", "v1", &["causative (short)", "past"]);
        assert_chain("書かす", "書く", "v5", &["causative (short)"]);
        assert_chain("書かして", "書く", "v5", &["causative (short)", "te-form"]);
        assert_chain("待たせる", "待つ", "v5", &["causative"]);
        assert_chain("待たす", "待つ", "v5", &["causative (short)"]);
        assert_chain(
            "勉強さす",
            "勉強",
            "vs",
            &["noun + する", "causative (short)"],
        );
        // The stem is the one ない takes, and the class decides which that is
        assert_eq!(chain("書きす", "書く", "v5"), None);
        assert_eq!(chain("食べらす", "食べる", "v1"), None);
        assert_eq!(chain("書かさす", "書く", "v1"), None);
        // 話す is a verb in す, not the short causative of a verb 話る... unless there is one
        assert_eq!(chain("話す", "話す", "v5"), None);
        assert_eq!(chain("話す", "話る", "v5"), None);
    }

    #[test]
    fn old_negatives() {
        assert_chain("食べず", "食べる", "v1", &["negative (ず)"]);
        assert_chain("食べずに", "食べる", "v1", &["without doing (ずに)"]);
        assert_chain("食べぬ", "食べる", "v1", &["negative (ぬ)"]);
        assert_chain("書かず", "書く", "v5", &["negative (ず)"]);
        assert_chain("買わずに", "買う", "v5", &["without doing (ずに)"]);
        assert_chain("知らぬ", "知る", "v5", &["negative (ぬ)"]);
        assert_chain("せず", "する", "vs", &["negative (ず)"]);
        assert_chain("せぬ", "する", "vs", &["negative (ぬ)"]);
        assert_chain("来ず", "来る", "vk", &["negative (ず)"]);
        assert_chain("こずに", "くる", "vk", &["without doing (ずに)"]);
        assert_chain(
            "食べさせられず",
            "食べる",
            "v1",
            &["causative", "passive or potential", "negative (ず)"],
        );

        // The stem is the one ない takes: 書きず and しず are not forms
        assert_eq!(chain("書きず", "書く", "v5"), None);
        assert_eq!(chain("しず", "する", "vs"), None);
        assert_eq!(chain("しぬ", "する", "vs"), None);
        // Nothing follows them
        assert_eq!(chain("食べずた", "食べる", "v1"), None);
        assert_eq!(chain("食べぬない", "食べる", "v1"), None);
        // One kana and ず or ぬ is a word of its own far more often: 水, 傷, 犬, 絹
        for (text, verb) in [
            ("みず", "みる"),
            ("きず", "きる"),
            ("いぬ", "いる"),
            ("きぬ", "きる"),
        ] {
            assert_eq!(chain(text, verb, "v1"), None, "{text}");
        }
        // With the kanji there is no doubt, and a longer stem in kana is fine
        assert_chain("見ず", "見る", "v1", &["negative (ず)"]);
        assert_chain("たべず", "たべる", "v1", &["negative (ず)"]);
        // 必ず and 死ぬ are only forms of verbs 必る and 死る, which no dictionary has
        assert!(candidates("必ず").iter().all(|c| c.term == "必る"));
        assert!(candidates("死ぬ").iter().all(|c| c.term == "死る"));
    }

    #[test]
    fn nothing_can_be_added_after_a_final_form() {
        // た, て and ます end a word: no rule applies to what they make
        assert_eq!(chain("食べたない", "食べる", "v1"), None);
        assert_eq!(chain("食べますた", "食べる", "v1"), None);
        assert_eq!(chain("食べてます", "食べる", "v5"), None);
        // (食べてない is a real form: the contracted progressive 食べてる, made negative)
        assert_chain(
            "食べてない",
            "食べる",
            "v1",
            &["progressive (てる)", "negative"],
        );
        assert_eq!(chain("高かったない", "高い", "adj-i"), None);
        // An adjective ending cannot follow a verb form that is not an adjective
        assert_eq!(chain("食べるくない", "食べる", "v1"), None);
    }

    #[test]
    fn the_search_is_bounded() {
        assert!(candidates("").is_empty());
        assert!(candidates("dog").is_empty());
        assert!(candidates("犬").is_empty());
        // Endings that can be undone again and again stop at the limits
        let long = format!("食べ{}", "させられ".repeat(40));
        assert!(candidates(&long).len() <= MAX_CANDIDATES);
        let long = "られる".repeat(200);
        assert!(candidates(&long).len() <= MAX_CANDIDATES);
        // An ordinary word produces few candidates
        assert!(candidates("食べさせられなかった").len() < 40);
    }
}
