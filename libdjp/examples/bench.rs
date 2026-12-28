//! Reproducible import + lookup benchmark.
//!
//! ```bash
//! cargo run --release --example bench                 # the standard set, if present
//! cargo run --release --example bench -- a.zip b.zip  # any Yomitan zips
//! ```
//!
//! Dictionaries are imported into a fresh temporary directory which is deleted at the end.
//! Paths that do not exist are skipped, so the benchmark runs on whatever is available.
//!
//! It only uses the public API of `libdjp`, plus a separate SQLite connection for counting
//! rows and sampling queries, so the same file can be run against older revisions.

use libdjp::dicts::{Dictionary, ScanMethod, YomitanDict};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The dictionaries used for the numbers in the README
const STANDARD_SET: &[&str] = &[
    "jitendex-yomitan.zip",
    "JMnedict.zip",
    "kanjiten.zip",
    "JPDB_v2.2_Frequency_Kana_2024-10-13.zip",
    "[Pitch] NHK 2016 Corrected.zip",
];

/// How many lookups to time per workload
const LOOKUPS: usize = 5000;

/// English queries for the "by meaning" workload
const ENGLISH: &[&str] = &[
    "dog",
    "cat",
    "water",
    "fire",
    "to eat",
    "to drink",
    "to go",
    "to see",
    "mountain",
    "river",
    "school",
    "teacher",
    "student",
    "book",
    "car",
    "train",
    "station",
    "house",
    "family",
    "friend",
    "love",
    "time",
    "day",
    "night",
    "morning",
    "year",
    "money",
    "work",
    "company",
    "country",
    "language",
    "word",
    "name",
    "person",
    "child",
    "woman",
    "man",
    "hand",
    "eye",
    "heart",
    "music",
    "song",
    "rain",
    "snow",
    "wind",
    "sea",
    "sky",
    "flower",
    "tree",
    "bird",
    "fish",
    "rice",
    "tea",
    "meat",
    "red",
    "blue",
    "white",
    "black",
    "big",
    "small",
    "new",
    "old",
    "good",
    "bad",
    "hot",
    "cold",
    "fast",
    "slow",
    "to read",
    "to write",
    "to speak",
    "to hear",
    "to buy",
    "to sell",
    "to run",
    "to walk",
    "to sleep",
    "to think",
    "to know",
    "to understand",
    "beautiful",
    "difficult",
    "easy",
    "important",
    "dangerous",
    "happy",
    "sad",
    "library",
    "hospital",
    "airport",
    "telephone",
    "computer",
    "newspaper",
    "weather",
    "summer",
    "winter",
    "spring",
    "autumn",
    "king",
    "sword",
];

/// Inflected words for the deinflection workload
const INFLECTED: &[&str] = &[
    "食べました",
    "食べられない",
    "高くなかった",
    "行って",
    "書いている",
    "読まされた",
    "来なかった",
    "勉強しました",
    "見せてください",
    "飲みたくない",
    "走れば",
    "思われる",
    "買ってしまった",
    "待たせられた",
    "遊ぼう",
    "話しません",
    "寒ければ",
    "作らせる",
    "泳いだ",
    "忘れちゃった",
];

/// Ordinary prose for the scanning workload. Written for this benchmark.
const PROSE: &str = "朝起きると、窓の外は雨が降っていた。昨日の夜は遅くまで本を読んでいたので、まだ少し眠かった。\
台所でお湯を沸かして、温かいお茶を飲みながら今日の予定を考えた。午前中は図書館に行って、借りていた本を返さなければならない。\
それから駅の近くの店で友達と昼ご飯を食べる約束をしている。彼女は最近仕事が忙しくて、なかなか会えなかった。\
傘を持って家を出ると、道には小さな水たまりがいくつもできていた。子供たちが長靴をはいて、楽しそうに歩いている。\
図書館は思ったより混んでいなかった。新しい小説を二冊借りて、静かな席に座って少し読んでみた。\
昼になって店に着くと、友達はもう来ていて、手を振ってくれた。私たちは魚の定食を注文して、久しぶりにゆっくり話した。\
旅行に行きたいけれど、休みが取れないと彼女は言った。夏になったら一緒に海を見に行こうと約束して、店を出た。\
帰り道、雨はもう止んでいて、雲の間から明るい光が見えた。";

/// How many times the prose is scanned to find the best time
const SCAN_RUNS: usize = 20;

/// Hand-split sentences for measuring how well a scan splits
const SEGMENTATION: &str = include_str!("segmentation.txt");

/// The two ways of splitting, for the tables that compare them
const SCAN_METHODS: [(&str, ScanMethod); 2] = [
    ("longest match", ScanMethod::LongestMatch),
    ("lowest cost", ScanMethod::LowestCost),
];

/// Where the pieces of a sentence meet, as character positions
fn boundaries(pieces: &[&str]) -> Vec<usize> {
    let mut position = 0;
    let mut found = Vec::new();
    for piece in &pieces[..pieces.len().saturating_sub(1)] {
        position += piece.chars().count();
        found.push(position);
    }
    found
}

/// How many copies of the prose make up the long text for the parallel comparison
const LONG_TEXT_REPEATS: usize = 500;

/// How many times each thread goes through the sample of terms in the concurrent workload
const CONCURRENT_PASSES: usize = 4;

/// The numbers of threads the parallel workloads are run with: 1, 2, 4, 8 and every CPU
fn thread_counts() -> Vec<usize> {
    let all = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut counts: Vec<usize> = [1, 2, 4, 8].into_iter().filter(|n| *n < all).collect();
    counts.push(all);
    counts
}

fn main() {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let paths: Vec<PathBuf> = if args.is_empty() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/dictionaries");
        STANDARD_SET.iter().map(|name| dir.join(name)).collect()
    } else {
        args
    };

    let dir = std::env::temp_dir().join(format!("djp-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut dict = Dictionary::new(&dir).expect("failed to create the temporary dictionary");

    // ---------------------------------------------------------------- import
    println!("## Import\n");
    println!("| dictionary | source entries | import (s) | entries/s |");
    println!("|---|---:|---:|---:|");
    let (mut all_entries, mut all_time) = (0usize, Duration::ZERO);
    for path in &paths {
        if !path.exists() {
            eprintln!("skipping {} (not found)", path.display());
            continue;
        }
        let entries = count_source_entries(path);

        // Opening the zip only reads its index. The entries are read and parsed in batches
        // while they are inserted, so there is one time for the whole import.
        let start = Instant::now();
        let yomitan = YomitanDict::from_zip(path).expect("failed to open dictionary");
        dict.add_yomitan(yomitan)
            .expect("failed to import dictionary");
        let time = start.elapsed();

        print_import_row(&file_name(path), entries, time);
        all_entries += entries;
        all_time += time;
    }
    print_import_row("**total**", all_entries, all_time);

    // Close the connection so everything is flushed to the main database file
    drop(dict);

    // Set DJP_BENCH_IMPORT_ONLY to stop here, so that `/usr/bin/time -l` reports the peak
    // memory of the import alone
    if std::env::var_os("DJP_BENCH_IMPORT_ONLY").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    // ---------------------------------------------------------------- size and row counts
    let db_path = dir.join("dictionary.sqlite");
    let size: u64 = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("dictionary.sqlite")
        })
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum();
    println!("\n## Database\n");
    println!("Size on disk: {:.1} MiB\n", size as f64 / (1024.0 * 1024.0));

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    println!("| table | rows |");
    println!("|---|---:|");
    let mut total_rows = 0u64;
    for table in table_names(&conn) {
        let rows: u64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |r| {
                r.get(0)
            })
            .unwrap();
        println!("| {table} | {rows} |");
        total_rows += rows;
    }
    println!("| **total** | {total_rows} |");

    // ---------------------------------------------------------------- queries
    let terms = sample(&conn, "SELECT term FROM Terms ORDER BY term", LOOKUPS);
    let readings = sample(
        &conn,
        "SELECT DISTINCT reading FROM TermReadings ORDER BY reading",
        LOOKUPS,
    );
    drop(conn);
    let english: Vec<String> = ENGLISH
        .iter()
        .cycle()
        .take(LOOKUPS)
        .map(|s| s.to_string())
        .collect();
    // A third each of exact terms, readings and English words
    let mixed: Vec<String> = (0..LOOKUPS)
        .map(|i| match i % 3 {
            0 => terms[i % terms.len().max(1)].clone(),
            1 => readings[i % readings.len().max(1)].clone(),
            _ => english[i].clone(),
        })
        .collect();

    let mut dict = Dictionary::load(&dir).expect("failed to reopen the dictionary");

    println!("\n## Lookups\n");
    println!("{LOOKUPS} lookups per row, single thread, after one untimed warm-up pass.\n");
    println!("| lookup | p50 (µs) | p95 (µs) | p99 (µs) | max (µs) | mean (µs) | results/lookup |");
    println!("|---|---:|---:|---:|---:|---:|---:|");
    time_lookups("exact term", &terms, |q| {
        dict.lookup_term(q).is_some() as usize
    });
    time_lookups("by reading", &readings, |q| {
        dict.lookup_term_by_reading(q).len()
    });
    time_lookups("by meaning", &english, |q| {
        dict.lookup_term_by_meaning(q).len()
    });
    time_lookups("lookup_all (mixed)", &mixed, |q| dict.lookup_all(q).len());

    // ---------------------------------------------------------------- deinflection and scanning
    println!("\n## Deinflection\n");
    println!(
        "{LOOKUPS} lookups, cycling through {} inflected words.\n",
        INFLECTED.len()
    );
    println!("| lookup | p50 (µs) | p95 (µs) | p99 (µs) | max (µs) | mean (µs) | results/lookup |");
    println!("|---|---:|---:|---:|---:|---:|---:|");
    let inflected: Vec<String> = INFLECTED
        .iter()
        .cycle()
        .take(LOOKUPS)
        .map(|s| s.to_string())
        .collect();
    time_lookups("inflected word", &inflected, |q| {
        dict.lookup_deinflected(q).len()
    });

    println!("\n## Scanning\n");
    let characters = PROSE.chars().count();
    let segments = dict.scan(PROSE);
    let words = segments.iter().filter(|s| s.term.is_some()).count();
    let inflected_words = segments.iter().filter(|s| s.inflection.is_some()).count();
    println!(
        "{characters} characters of prose: {} pieces, {words} of them words, {inflected_words} of those inflected. Times are the best of {SCAN_RUNS} runs over the whole text.\n",
        segments.len()
    );
    println!(
        "| method | time (ms) | characters per second | database queries | queries per character |"
    );
    println!("|---|---:|---:|---:|---:|");
    for (name, method) in SCAN_METHODS {
        let (_, queries) = dict.try_scan_with(PROSE, method).expect("failed to scan");
        let best = (0..SCAN_RUNS)
            .map(|_| {
                let start = Instant::now();
                dict.try_scan_with(PROSE, method).expect("failed to scan");
                start.elapsed()
            })
            .min()
            .unwrap();
        println!(
            "| {name} | {:.2} | {:.0} | {queries} | {:.2} |",
            best.as_secs_f64() * 1e3,
            characters as f64 / best.as_secs_f64(),
            queries as f64 / characters as f64
        );
    }

    // How often each method splits a sentence the way a reader would
    let cases: Vec<Vec<&str>> = SEGMENTATION
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| line.split('|').collect())
        .collect();
    println!(
        "\n{} sentences split by hand (`examples/segmentation.txt`). A boundary is a place where one piece ends and the next begins; precision is the share of the boundaries a method made that are right, recall the share of the right ones it made.\n",
        cases.len()
    );
    println!("| method | sentences split exactly right | boundary precision | boundary recall |");
    println!("|---|---:|---:|---:|");
    let mut wrong: Vec<(String, String)> = Vec::new();
    for (name, method) in SCAN_METHODS {
        let (mut exact, mut made, mut expected_total, mut right) = (0, 0, 0, 0);
        for expected in &cases {
            let (segments, _) = dict
                .try_scan_with(&expected.concat(), method)
                .expect("failed to scan");
            let found: Vec<&str> = segments.iter().map(|s| s.text.as_str()).collect();
            let (found_at, expected_at) = (boundaries(&found), boundaries(expected));
            made += found_at.len();
            expected_total += expected_at.len();
            right += found_at.iter().filter(|b| expected_at.contains(b)).count();
            if found == *expected {
                exact += 1;
            } else if method == ScanMethod::LowestCost {
                wrong.push((expected.join(" | "), found.join(" | ")));
            }
        }
        println!(
            "| {name} | {exact} of {} | {:.1}% | {:.1}% |",
            cases.len(),
            100.0 * right as f64 / made as f64,
            100.0 * right as f64 / expected_total as f64
        );
    }
    println!("\nThe sentences the lowest-cost split gets wrong, as expected and as split:\n");
    println!("```");
    for (expected, found) in &wrong {
        println!("expected  {expected}\nsplit as  {found}\n");
    }
    println!("```");

    // The same text many times over, split into sentences and scanned on one thread, then on
    // several, each with its own read-only connection
    let long: String = PROSE.repeat(LONG_TEXT_REPEATS);
    let sentences: Vec<&str> = long.split_inclusive('。').collect();
    let long_characters = long.chars().count();
    println!(
        "\n{long_characters} characters ({} sentences), scanned a sentence at a time. Each thread opens its own read-only connection, which is included in the time.\n",
        sentences.len()
    );
    println!("| threads | time (ms) | characters per second | speed-up |");
    println!("|---:|---:|---:|---:|");
    let mut one_thread = None;
    for threads in thread_counts() {
        let start = Instant::now();
        let pieces: usize = std::thread::scope(|scope| {
            let chunk = sentences.len().div_ceil(threads);
            let workers: Vec<_> = sentences
                .chunks(chunk)
                .map(|sentences| {
                    let dir = &dir;
                    scope.spawn(move || {
                        let reader =
                            Dictionary::open_read_only(dir).expect("failed to open a reader");
                        sentences
                            .iter()
                            .map(|s| reader.scan(s).len())
                            .sum::<usize>()
                    })
                })
                .collect();
            workers.into_iter().map(|w| w.join().unwrap()).sum()
        });
        let time = start.elapsed();
        let (first_time, first_pieces) = *one_thread.get_or_insert((time, pieces));
        assert_eq!(pieces, first_pieces, "every run finds the same pieces");
        println!(
            "| {threads} | {:.0} | {:.0} | {:.2}x |",
            time.as_secs_f64() * 1e3,
            long_characters as f64 / time.as_secs_f64(),
            first_time.as_secs_f64() / time.as_secs_f64()
        );
    }

    // ---------------------------------------------------------------- concurrent readers
    println!("\n## Concurrent readers\n");
    println!(
        "Exact term lookups, {} per thread, each thread on its own read-only connection (as djpserver's readers are).\n",
        terms.len() * CONCURRENT_PASSES
    );
    println!("| threads | time (ms) | lookups per second | speed-up |");
    println!("|---:|---:|---:|---:|");
    let mut one_thread = None;
    for threads in thread_counts() {
        // The connections are opened and warmed up before the clock starts
        let ready = std::sync::Barrier::new(threads + 1);
        let time = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    let (dir, terms, ready) = (&dir, &terms, &ready);
                    scope.spawn(move || {
                        let reader =
                            Dictionary::open_read_only(dir).expect("failed to open a reader");
                        for term in terms {
                            reader.lookup_term(term);
                        }
                        ready.wait();
                        for _ in 0..CONCURRENT_PASSES {
                            for term in terms {
                                reader.lookup_term(term);
                            }
                        }
                    })
                })
                .collect();
            ready.wait();
            let start = Instant::now();
            for worker in workers {
                worker.join().unwrap();
            }
            start.elapsed()
        });
        let rate = (threads * terms.len() * CONCURRENT_PASSES) as f64 / time.as_secs_f64();
        let first_rate = *one_thread.get_or_insert(rate);
        println!(
            "| {threads} | {:.0} | {rate:.0} | {:.2}x |",
            time.as_secs_f64() * 1e3,
            rate / first_rate
        );
    }

    // ---------------------------------------------------------------- removal
    println!("\n## Removal\n");
    let first = dict
        .get_metadata()
        .dictionaries
        .first()
        .map(|d| (d.id, d.title.clone()));
    if std::env::var_os("DJP_BENCH_KEEP").is_some() {
        println!("Skipped, the database is being kept.");
    } else if let Some((id, title)) = first {
        let start = Instant::now();
        match dict.remove_dict(id) {
            Ok(()) => println!(
                "Removed '{title}' in {:.2} s",
                start.elapsed().as_secs_f64()
            ),
            Err(e) => println!("Removing '{title}' FAILED: {e}"),
        }
    }

    drop(dict);
    // Set DJP_BENCH_KEEP to look at the database afterwards
    if std::env::var_os("DJP_BENCH_KEEP").is_some() {
        println!("\nKept {}", dir.display());
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

fn print_import_row(name: &str, entries: usize, time: Duration) {
    println!(
        "| {name} | {entries} | {:.2} | {:.0} |",
        time.as_secs_f64(),
        entries as f64 / time.as_secs_f64(),
    );
}

/// Count the entries in the bank files of a Yomitan zip, independently of libdjp
fn count_source_entries(path: &Path) -> usize {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut entries = 0;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().to_string();
        if !name.ends_with(".json") || !name.contains("_bank_") {
            continue;
        }
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).unwrap();
        let rows: Vec<serde::de::IgnoredAny> = serde_json::from_slice(&contents).unwrap();
        entries += rows.len();
    }
    entries
}

/// The tables of the database. The internal tables of a full-text index (`<index>_data`,
/// `<index>_content` and so on) are left out: the index itself is listed, with its row count.
fn table_names(conn: &rusqlite::Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap();
    let tables: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .flatten()
        .collect();
    let indexes: Vec<String> = tables
        .iter()
        .filter(|(_, sql)| sql.starts_with("CREATE VIRTUAL TABLE"))
        .map(|(name, _)| format!("{name}_"))
        .collect();

    tables
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| !indexes.iter().any(|prefix| name.starts_with(prefix)))
        .collect()
}

/// Take `n` evenly spaced values from the result of a single-column query
fn sample(conn: &rusqlite::Connection, sql: &str, n: usize) -> Vec<String> {
    let mut stmt = conn.prepare(sql).unwrap();
    let all: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    if all.is_empty() {
        return vec![String::new()];
    }
    (0..n).map(|i| all[i * all.len() / n].clone()).collect()
}

fn time_lookups(name: &str, queries: &[String], mut lookup: impl FnMut(&str) -> usize) {
    for q in queries {
        lookup(q);
    }
    let mut results = 0;
    let mut times: Vec<Duration> = Vec::with_capacity(queries.len());
    for q in queries {
        let start = Instant::now();
        results += lookup(q);
        times.push(start.elapsed());
    }
    times.sort();
    let micros = |d: Duration| d.as_secs_f64() * 1e6;
    let percentile = |p: f64| micros(times[((times.len() - 1) as f64 * p) as usize]);
    let mean = micros(times.iter().sum::<Duration>()) / times.len() as f64;
    println!(
        "| {name} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.2} |",
        percentile(0.50),
        percentile(0.95),
        percentile(0.99),
        micros(*times.last().unwrap()),
        mean,
        results as f64 / queries.len() as f64,
    );
}
