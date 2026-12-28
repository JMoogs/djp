# djp

A native desktop Japanese dictionary and HTTP lookup server. Its import pipeline loads 1.5 million dictionary entries (a JMdict-based dictionary, JMnedict, a kanji dictionary, frequency and pitch accent data) into SQLite in about half a minute, and looks a word up in under a tenth of a millisecond. It traces inflected words back to their dictionary form (食べました → 食べる) and splits a sentence into words at about 180,000 characters a second. See [Benchmarks](#benchmarks) for the measurements.

## Overview

djp is two things: a Tauri desktop application for offline Japanese dictionary lookups, and a standalone HTTP server (`djpserver`) that exposes the same dictionary and Anki card creation over a REST API — usable from browser extensions, scripts, or any HTTP client. The core data layer is a SQLite database with normalised tables, an FTS5 index for searching by meaning, and versioned schema migrations.

Dictionaries are loaded from the [Yomitan](https://github.com/themoeway/yomitan) zip format, which means any of the hundreds of community-maintained Yomitan dictionaries work out of the box — JMdict, KANJIDIC, pitch accent data, frequency lists, and more. Each source is tracked independently so lookups can return results from multiple dictionaries side-by-side, sorted by a configurable source priority order.

## Features

- **Multi-source lookup** — results from every loaded dictionary are merged at query time and presented grouped by source, ordered by user-defined priority
- **Three query modes per entry type** — exact match, by reading (hiragana/katakana/romaji), and by meaning (full-text search, see [Search by meaning](#search-by-meaning))
- **Deinflection** — an inflected word is traced back to its dictionary form, and the result says how it was inflected (`食べられなかった` ← passive or potential, negative, past of `食べる`). See [Deinflection](#deinflection)
- **Sentence scanning** — a sentence is split into dictionary words by choosing the lowest-cost split of each run of text, inflected forms included (`本を読んでいたので` → 本 / を / 読んでいた → 読む / ので). In the app, the **Split** button turns the search box into words to click on; in the server it is `GET /scan`. See [Sentence scanning](#sentence-scanning)
- **Romaji → kana conversion** — a mora-by-mora parser for romaji typed the way it is spelled in kana (`toukyou`, not `tōkyō`). It accepts Hepburn and Kunrei spellings (`shi`/`si`, `tsu`/`tu`, `ja`/`zya`), turns doubled consonants into っ (`kitte` → きって, `matcha` → まっちゃ), and reads `n` as ん unless a vowel or `y` follows (`kantan` → かんたん, `kani` → かに)
- **Pitch accent** — downstep position and devoiced/nasal sound positions stored per reading, displayed inline on search results
- **Anki integration** — one-click card creation via AnkiConnect with fully configurable field mappings per note type; supports audio, image, and video attachments
- **Persistent, user-ordered source list** — dictionaries can be reordered and removed at runtime; source priority is persisted in `metadata.json` alongside the database
- **All-or-nothing import and removal** — a dictionary is written in a single transaction, and every row records the dictionary it came from, so removing a dictionary deletes exactly what it added and nothing else
- **Streamed import** — a dictionary is read from its zip a few megabytes at a time, parsed on all cores and inserted while the next batch is read, so importing a 420,000 entry dictionary peaks under 0.6 GB of memory instead of 6 GB. The desktop app does this on a background thread and shows progress; lookups use their own read-only connection and keep working while an import runs
- **Normalised SQLite schema** — terms and kanji are stored across purpose-built tables (`TermReadings`, `KanjiReadings`, `TermPitch`, `TermIpa`, etc.) rather than as one serialised blob per entry, making the data queryable with standard SQL tools. Only the body of a definition, which can be a tree of structured content, is stored as a bincode blob
- **Yomitan structured content** — the full `StructuredContent` node tree (tables, ruby, images, collapsible details) is parsed and rendered as HTML in the frontend. Dictionary files are treated as untrusted: text and attribute values are escaped, links and images may only use `http`, `https` or a path inside the dictionary, and style values that could carry anything but a plain value are dropped

## Storage

Everything lives in one SQLite file, `dictionary.sqlite`, next to a `metadata.json` that lists the imported dictionaries and their display order.

- **Schema versions** — the version is stored in `PRAGMA user_version`. On opening, any outstanding migrations run in one transaction together with the version bump, so an older database is upgraded in place and is never left between two versions. A database from a newer version of djp is refused.
- **Per-source rows** — every table that holds dictionary data has a `source_id` column. Removing a dictionary is a `DELETE ... WHERE source_id = ?` per table in one transaction, followed by deleting the terms and kanji that no remaining dictionary has anything for. The one exception is pitch and IPA data imported before schema version 2, which did not record its source: it stays until its term is removed.
- **Connection settings** — WAL journal (readers are not blocked by a writer), `synchronous = NORMAL`, a 64 MiB page cache on the writer and 256 MiB on each reader, foreign keys enforced, and every statement prepared once per connection and reused.
- **One snapshot per lookup** — a lookup is several queries. They run in one read transaction, so they all see the same state of the database even if an import commits half way through.
- **Errors** — every lookup has a `try_` form that returns a `Result` (`try_lookup_all`, `try_scan`...), which the server turns into a 500 response and the desktop app into a rejected promise. The plain forms (`lookup_all`) log the error and return nothing. Neither panics on a database error.
- **SQLite build flags** — `.cargo/config.toml` builds the bundled SQLite without its process-wide page cache lock and memory counters, which made connections on separate threads queue behind each other. See [Concurrent readers](#concurrent-readers).

### Import

A Yomitan zip holds a few hundred JSON files of up to a few megabytes each. Opening one reads only the zip directory and `index.json`. The import then runs as two threads: one reads the files in order, about 4 MiB of JSON at a time, parses each batch on all cores and hands it over a channel that holds one batch; the other inserts. The reader therefore never gets more than two batches ahead of the database, which is what bounds the memory.

All batches are inserted in one transaction. If any file fails to parse, or any insert fails, the transaction is dropped and the database is as it was before. Progress is reported by bytes of JSON read, because that is known from the zip directory before anything is parsed.

A definition that a dictionary repeats is stored once. Whether two definitions are the same is decided on their serialised bytes, which are deterministic (attribute maps are ordered), so importing the same file twice gives the same rows.

### Search by meaning

Glosses are indexed in two FTS5 tables (`TermMeaningIndex`, `KanjiMeaningIndex`), one row per gloss, tokenised with `porter unicode61` so that `eating` finds `to eat`. For structured-content dictionaries such as Jitendex only the gloss lists are indexed, not the example sentences around them. A gloss is indexed in lowercase, without bracketed notes and without the `to` of an infinitive, so `water (esp. cool or cold)` counts as `water`.

A search has to match every word typed. The 500 best matches by bm25 are then ordered by:

1. how well the gloss matches — the gloss is exactly the search, then it contains the words as typed, then it only matches after stemming;
2. how common the term is, according to the frequency dictionaries. A dictionary states whether its numbers are ranks (lower is more common) or occurrence counts (higher is more common), and the two are not mixed: ranks are used first, then counts;
3. the bm25 score.

The first 50 terms are returned. The index is written in the same transaction as the definitions on import, and rows are deleted by `source_id` on removal. Words inside brackets cannot be searched for, and Japanese glosses (monolingual dictionaries) are indexed as unsegmented runs of text, so this is a search for English meanings.

## Deinflection

Japanese verbs and adjectives are looked up in their dictionary form, but met in text in inflected forms, often several deep: 食べさせられなかった is the causative, passive, negative, past of 食べる. `libdjp/src/deinflect.rs` undoes this in two steps.

**Proposing.** A table of 411 rules, each "this ending, on a word of this class, came from that ending on a word of that class" (`ました` on anything ← `ます`-stem of an ichidan verb; `って` ← `う`, `つ` or `る` of a godan verb). The rules are applied backwards, breadth first, from the text: each step replaces a suffix and records which word class the result must have for the step to have been legal. The search is bounded (8 steps, 256 candidates) and has no knowledge of any word, so most of what it proposes is nonsense.

**Checking.** A candidate is accepted only if the dictionary has a term written or read that way, **and** the dictionary lists that term with a word class the last rule applies to. The classes come from the dictionaries themselves (the `DeinflectionRules` table: `v1`, `v5`, `vs`, `vk`, `adj-i`). This is what stops 食べった being read as the past of 食べる (った is the past of godan verbs only, and 食べる is listed as ichidan), and きた being read as a form of every word that begins with き.

Where a form belongs to more than one word (行って is the te-form of 行く and of 行う), all are returned, the one reached through the fewest inflections first and the more common one first among equals.

Forms covered: polite (ます, ました, ません, ませんでした, ましょう), past, negative (ない, なかった, ないで, なければ), te-form with the godan sound changes and the 行く exception, ている / てる, てしまう / ちゃう, てください, たい, たら, たり, ば, potential, passive, causative, causative-passive, volitional, imperative, なさい, ながら, やすい / にくい / すぎる, the irregular する and 来る, and for i-adjectives くない, かった, くて, く, ければ, かったら, さ, そう, すぎる.

Not covered: ずる verbs, the literary negatives ず / ぬ, できる as the potential of する, the short causative (食べさす), noun + する compounds (勉強しました: the dictionaries list 勉強 as a noun, not as a する verb), いい → よく, and classical forms. Word classes are stored per spelling rather than per reading, so a spelling that is two verbs of different classes accepts the forms of both.

The rules are tested on their own (`deinflect.rs`: 9 tests, including forms that must not be produced) and against small dictionaries built in the tests (`dicts/tests.rs`), which check that a form is refused when the dictionary's word class does not fit.

## Sentence scanning

`Dictionary::scan(text)` splits text into pieces that cover it exactly, each with its position in characters, and for a word the term to look up and how it is inflected.

Every piece of the text that is a word, as it stands or after deinflection, is a candidate. Each candidate gets a cost: 3 plus the natural log of its frequency rank (12.6 if it has no rank), plus 6 if it is found only in a name dictionary, plus 2 if it had to be deinflected; a character that starts no word costs 30. The split with the lowest total cost is found in one pass from left to right, keeping the cheapest way to reach each position. Candidates for a whole run are fetched in two queries, not one per piece. A piece is at most the longest term in the dictionaries plus room for an inflected ending, capped at 16 characters, so the work per character is bounded however long the text is.

Measured on the 45 hand-split sentences in `libdjp/examples/segmentation.txt`: 30 split exactly as written (22 with longest match), boundary precision 98.9%, recall 92.6%. It runs at about 65,000 characters a second against 153,000 for longest match, with 0.15 queries per character against 5.13. Longest match is still there as `ScanMethod::LongestMatch`. 朝起きると, which longest match split as 朝起き / る / と, is the kind of case the cost fixes.

It is still not a morphological analyser: there is no grammar and no cost for which word follows which, the costs were set by hand against a small sentence set, and it needs frequency data to be loaded to do better than longest match.

## Benchmarks

`libdjp/examples/bench.rs` imports dictionaries into a temporary directory, counts what was stored and times lookups:

```bash
cd libdjp
cargo run --release --example bench                 # the standard set below, if the files are present
cargo run --release --example bench -- a.zip b.zip  # any Yomitan dictionaries
```

Measured on 2026-12-28 on an Apple M4 Pro (12 cores, 24 GB RAM), macOS 26.6, rustc 1.99.0, with five dictionaries: Jitendex, JMnedict, kanjiten, JPDB frequency and NHK pitch accent. Together they hold 1,527,162 source entries, which become 1,063,268 distinct terms and 27,693 kanji.

| | Before | After |
|---|---:|---:|
| Import | 89.4 s | 31.4 s |
| Import throughput | 17,083 entries/s | 48,614 entries/s |
| Peak memory during import | 7.6 GB | 0.58 GB |
| Database size on disk | 2,196.8 MiB | 1,042.9 MiB |
| Rows stored | 6,535,501 (1,121,946 of them duplicate tag rows) | 5,423,282, plus 1,546,481 search index rows |
| Exact term lookup, p50 / p95 / p99 | 39.1 / 165.1 / 221.6 µs | 15.7 / 26.2 / 38.1 µs |
| Lookup by reading, p50 / p95 / p99 | 50.0 / 215.2 / 557.8 µs | 22.1 / 84.8 / 171.0 µs |
| Search by meaning, p50 / p95 / p99 | 7.9 / 142.6 / 233.6 µs, finding 0.47 terms per search | 2.9 / 6.0 / 14.0 ms, returning 50 ranked terms per search |
| Inflected word to dictionary form, p50 / p95 / p99 | not supported | 54.2 / 94.9 / 122.2 µs |
| Remove the largest dictionary | failed with an SQL error | 8.9 s |

Lookup times are over 5,000 lookups each on one thread with a warm cache. Each lookup returns complete entries (definitions, readings, tags, frequencies, pitch), not just keys. The table is one run of the benchmark; between runs the import took 29 to 31 s, removal 6 to 9 s, and the p99 of the search by meaning 6.5 to 14 ms.

Looking a word up by spelling or reading takes well under a millisecond. Searching by meaning does not: it takes about 3 ms, of which about 1 ms is the full-text query and most of the rest is reading and decoding the definitions of the 50 entries it returns (300 to 400 KB). The 50 entries are loaded with one query per table rather than one per entry. Before, a search only matched a definition that was exactly equal to it, which is why it was fast and found almost nothing.

Peak memory is the maximum resident set size reported by `/usr/bin/time -l` for a run that only imports (`DJP_BENCH_IMPORT_ONLY=1`). It was 6.0 GB while the whole dictionary was parsed before any of it was written; reading it in 4 MiB batches brought it to 0.58 GB with no change in import time (batches of 1, 4, 8, 16 and 48 MiB were measured: 0.40, 0.53, 0.78, 1.28 and 2.05 GB, all within 28 to 31 s).

Upgrading a database from the previous layout is a one-off that took 31 s for the 2.2 GiB database above and left it at 1,045 MiB.

### Scanning

400 characters of ordinary prose (written for the benchmark, in `bench.rs`) are split into 194 pieces, 164 of them words and 36 of those inflected:

| | |
|---|---:|
| time for the text (best of 20) | 2.21 ms |
| characters per second | 181,238 |
| database queries | 2,017 |
| queries per character | 5.0 |

The same text repeated to 200,000 characters and scanned a sentence at a time, each thread with its own read-only connection:

| threads | time (ms) | characters per second | speed-up |
|---:|---:|---:|---:|
| 1 | 1181 | 169,312 | 1.00x |
| 2 | 767 | 260,893 | 1.54x |
| 4 | 503 | 397,597 | 2.35x |
| 8 | 1058 | 189,022 | 1.12x |
| 12 | 1172 | 170,590 | 1.01x |

`scan` itself is single threaded. A page of text takes a few milliseconds, which is not worth threads, and the gain is 2.35 times at best. The server runs separate requests on separate connections.

### Concurrent readers

Exact term lookups, 20,000 per thread, each thread on its own read-only connection, as in `djpserver`:

| threads | time (ms) | lookups per second | speed-up |
|---:|---:|---:|---:|
| 1 | 253 | 78,927 | 1.00x |
| 2 | 271 | 147,765 | 1.87x |
| 4 | 314 | 255,011 | 3.23x |
| 8 | 443 | 361,487 | 4.58x |
| 12 | 716 | 335,111 | 4.25x |

Throughput rises to 8 threads (about 361,000 lookups a second, 4.6 times one thread) and falls slightly at 12. With rusqlite's default SQLite build it was far worse: 4 threads did 2.1 times the work of one and 12 threads did 0.8 times, because all connections in a process shared one page cache lock and one lock around memory counters. `.cargo/config.toml` turns both off. After that it still peaked at 4 threads: profiling showed over half the samples in `pread`, because a 64 MiB cache per connection is small against a 1 GiB database, so readers kept going back to the file. Readers now get 256 MiB each and the server caps its pool at 8.

"Before" is commit `b953cc0`, run with the same benchmark on the same files.

## djpserver

`djpserver` is a standalone binary. It loads the same SQLite dictionary as the desktop app (shared path via platform directories) and listens on `127.0.0.1:6979` by default. Lookups run on a pool of read-only connections, one per CPU, so concurrent requests do not queue behind each other.

### Endpoints

| Method | Path | Description |
|---|---|---|
| `GET` | `/lookup?q=<term>` | Dictionary lookup — returns all kanji and vocabulary matches as JSON. An inflected word returns its dictionary form with an `inflection` field saying how it was inflected |
| `GET` | `/scan?q=<text>` | Split text (up to 2,000 characters) into words — returns the pieces in order, each with `start`, `end`, `text`, and for a word `term` and `inflection` |
| `GET` | `/anki/decks` | List all deck names from a running AnkiConnect instance |
| `GET` | `/anki/models` | List all note type names |
| `GET` | `/anki/models/:model/fields` | List field names for a given note type |
| `POST` | `/anki/cards` | Add a card to Anki |

The `POST /anki/cards` body contains the deck name, a field mapping, and the card data — the server is stateless and requires no prior configuration.

### Run

```bash
cd djpserver
cargo run --release
```

| Variable | Default | |
|---|---|---|
| `PORT` | `6979` | |
| `HOST` | `127.0.0.1` | The address to listen on. The server has no authentication and can add cards to Anki, so by default it is reachable only from this computer |
| `ALLOWED_ORIGINS` | browser extensions and pages served from this computer | A comma-separated list of origins that web pages may call the server from, or `*` for any |
| `DJP_DICTIONARY` | the desktop app's dictionary | The directory holding `dictionary.sqlite` and `metadata.json` |
| `RUST_LOG` | `djpserver=info` | |

By default a web page can call the server only if it is a browser extension (`chrome-extension://`, `moz-extension://`, `safari-web-extension://`) or is served from `localhost`. Other sites get no CORS headers, so a browser will not let them read a response, and `POST /anki/cards` accepts only `application/json`, which a browser will not send across origins without asking first. This is not authentication: any program on the computer can still call the server, and the `Host` header is not checked.

A database error is logged and answered with a 500 and a general message.

---

## Tech Stack

| Layer | Technology |
|---|---|
| Desktop runtime | [Tauri 2](https://v2.tauri.app/) |
| Backend | Rust |
| Database | SQLite via [rusqlite](https://github.com/rusqlite/rusqlite) |
| Serialisation | [bincode](https://sr.ht/~stygianentity/bincode/) (entry storage), serde_json (Yomitan parsing) |
| Parallelism | [rayon](https://github.com/rayon-rs/rayon) (parsing dictionary files) |
| Frontend | React 18 + TypeScript |
| Styling | Tailwind CSS + DaisyUI |
| Build tooling | Vite |

## Getting Started

### Prerequisites

- [Rust toolchain](https://rustup.rs/) (stable)
- Node.js ≥ 18
- Platform dependencies for Tauri — see the [Tauri prerequisites guide](https://v2.tauri.app/start/prerequisites/)

### Install and run

```bash
cd djp
npm install
npm run tauri dev
```

### Build a release binary

```bash
cd djp
npm run tauri build
```

The packaged application is written to `djp/src-tauri/target/release/bundle/`.

### Tests

```bash
cd libdjp && cargo test
cd djpserver && cargo test
```

The tests build small Yomitan dictionaries in a temporary directory, so they need no dictionary files. CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, `cargo clippy -D warnings` and the tests for `libdjp` and `djpserver`, and type-checks the frontend.

### Loading dictionaries

djp does not ship with dictionary data. On first launch, open **Dictionary Setup** and add any Yomitan-format `.zip` file. The application will parse, index, and persist the data, showing its progress as it goes. [Yomitan's recommended dictionaries page](https://github.com/themoeway/yomitan?tab=readme-ov-file#dictionaries) is a good starting point.

### Anki integration

djp connects to [AnkiConnect](https://git.sr.ht/~foosoft/anki-connect) running on `localhost:8765`. In the **Anki** screen, select a target deck and note type, then map djp fields to your note's fields. Once configured, any vocabulary result can be sent to Anki in a single click from the **Lookup** screen.
