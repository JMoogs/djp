use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{Method, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use directories::ProjectDirs;
use libdjp::{
    anki::{AnkiCardInfo, AnkiFieldMapping, ankiconnect::AnkiConnectClient},
    dicts::{Dictionary, DictionaryError, Info, Segment},
};
use serde::{Deserialize, Serialize};
use tower_http::cors::{AllowOrigin, CorsLayer};

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

struct AppState {
    /// Read-only handles to the dictionary, each with its own SQLite connection.
    ///
    /// A connection cannot be shared between threads (rusqlite::Connection is !Sync), and one
    /// connection behind one Mutex made every lookup wait for the one before it. The database is
    /// in WAL mode, which lets any number of connections read at once, so there is a handle per
    /// CPU and a lookup takes whichever is free.
    readers: Vec<Mutex<Reader>>,
    /// Where to start looking for a free reader, so that they take turns
    next_reader: AtomicUsize,
    /// `metadata.json` of the dictionary, watched for changes made by the desktop app
    metadata_path: PathBuf,
    anki: AnkiConnectClient,
}

struct Reader {
    dictionary: Dictionary,
    /// When `metadata.json` was last modified, as of the last time this reader loaded it
    metadata_modified: Option<SystemTime>,
}

/// The most read-only connections the server opens.
///
/// Measured on a machine with 12 cores, 8 of them fast (see "Concurrent readers" in the
/// README), lookups per second rise up to 8 threads and fall a little at 12. Each reader can
/// also hold up to 256 MiB of page cache, so readers past that point cost memory for nothing.
const MAX_READERS: usize = 8;

impl AppState {
    /// Open `reader_count` read-only handles to the dictionary at `dict_path`
    fn open(
        dict_path: &std::path::Path,
        reader_count: usize,
    ) -> std::result::Result<Self, DictionaryError> {
        // Opening it read-write once creates the dictionary if it does not exist and upgrades
        // one written by an older version. The server itself only reads.
        drop(Dictionary::load_or_create(dict_path)?);

        let mut readers = Vec::with_capacity(reader_count);
        for _ in 0..reader_count {
            readers.push(Mutex::new(Reader {
                dictionary: Dictionary::open_read_only(dict_path)?,
                metadata_modified: None,
            }));
        }

        Ok(AppState {
            readers,
            next_reader: AtomicUsize::new(0),
            metadata_path: dict_path.join("metadata.json"),
            anki: AnkiConnectClient::default(),
        })
    }

    fn lookup(&self, query: &str) -> std::result::Result<Vec<Info>, DictionaryError> {
        self.with_reader(|dictionary| dictionary.try_lookup_all(query))
    }

    fn scan(&self, text: &str) -> std::result::Result<Vec<Segment>, DictionaryError> {
        self.with_reader(|dictionary| dictionary.try_scan(text))
    }

    /// Run `read` on a reader that is free
    fn with_reader<T>(
        &self,
        read: impl FnOnce(&Dictionary) -> std::result::Result<T, DictionaryError>,
    ) -> std::result::Result<T, DictionaryError> {
        let start = self.next_reader.fetch_add(1, Ordering::Relaxed);
        let count = self.readers.len();
        // Take the first reader that is free. If they are all busy, wait for one.
        let mut reader = (0..count)
            .find_map(|i| self.readers[(start + i) % count].try_lock().ok())
            .unwrap_or_else(|| {
                self.readers[start % count]
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
            });

        // The desktop app shares this dictionary and may have added or removed a source since
        // this reader last looked
        let modified = std::fs::metadata(&self.metadata_path)
            .and_then(|m| m.modified())
            .ok();
        if modified != reader.metadata_modified {
            match reader.dictionary.reload_metadata() {
                Ok(()) => reader.metadata_modified = modified,
                Err(e) => tracing::warn!("could not reload the dictionary metadata: {e}"),
            }
        }

        read(&reader.dictionary)
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        #[derive(Serialize)]
        struct Body {
            error: String,
        }
        (self.0, Json(Body { error: self.1 })).into_response()
    }
}

impl From<DictionaryError> for ApiError {
    fn from(e: DictionaryError) -> Self {
        // The details (paths, SQL) go to the log, not to whoever sent the request
        tracing::error!("dictionary lookup failed: {e}");
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "the dictionary could not be read".to_string(),
        )
    }
}

impl From<libdjp::anki::AnkiError> for ApiError {
    fn from(e: libdjp::anki::AnkiError) -> Self {
        ApiError(StatusCode::BAD_GATEWAY, e.to_string())
    }
}

type Result<T> = std::result::Result<T, ApiError>;

// ---------------------------------------------------------------------------
// Request / response types
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct LookupQuery {
    q: String,
}

#[derive(Deserialize)]
struct AddCardRequest {
    deck_name: String,
    // model_name is informational — the authoritative model is in mapping.model_name
    #[allow(dead_code)]
    model_name: String,
    mapping: AnkiFieldMapping,
    card: AnkiCardInfo,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// `GET /lookup?q=<term>`
///
/// Returns all kanji and vocabulary matches for the query term. Accepts Japanese
/// text, romaji, or English.
async fn lookup(
    State(state): State<Arc<AppState>>,
    Query(params): Query<LookupQuery>,
) -> Result<impl IntoResponse> {
    // SQLite calls block, so they run on tokio's blocking pool and not on the threads that
    // serve the other requests
    let results = tokio::task::spawn_blocking(move || state.lookup(&params.q))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(results))
}

/// The longest text `/scan` accepts, in characters: a long paragraph. The text arrives in the
/// URL, where each Japanese character takes nine bytes, and the HTTP library refuses very
/// long URLs before they get here.
const MAX_SCAN_CHARACTERS: usize = 2_000;

/// `GET /scan?q=<text>`
///
/// Splits Japanese text into dictionary words. Returns the pieces of the text in order, each
/// with its position (in characters), the term to look up, and how it is inflected if it is.
async fn scan(
    State(state): State<Arc<AppState>>,
    Query(params): Query<LookupQuery>,
) -> Result<impl IntoResponse> {
    if params.q.chars().count() > MAX_SCAN_CHARACTERS {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("the text is longer than {MAX_SCAN_CHARACTERS} characters"),
        ));
    }
    let segments = tokio::task::spawn_blocking(move || state.scan(&params.q))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(segments))
}

/// `GET /anki/decks`
///
/// Returns the names of all decks currently in Anki.
async fn anki_decks(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse> {
    let decks = state.anki.deck_names().await?;
    Ok(Json(decks))
}

/// `GET /anki/models`
///
/// Returns the names of all note types (models) currently in Anki.
async fn anki_models(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse> {
    let models = state.anki.model_names().await?;
    Ok(Json(models))
}

/// `GET /anki/models/:model/fields`
///
/// Returns the field names for a specific note type.
async fn anki_model_fields(
    State(state): State<Arc<AppState>>,
    Path(model): Path<String>,
) -> Result<impl IntoResponse> {
    let fields = state.anki.model_field_names(&model).await?;
    Ok(Json(fields))
}

/// `POST /anki/cards`
///
/// Adds a card to Anki. The caller is responsible for providing a valid field
/// mapping for the target model — the server holds no configuration of its own.
///
/// Request body (JSON):
/// ```json
/// {
///   "deck_name": "JP",
///   "model_name": "GoodNote",
///   "mapping": { /* AnkiFieldMapping */ },
///   "card": { /* AnkiCardInfo */ }
/// }
/// ```
async fn anki_add_card(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddCardRequest>,
) -> Result<impl IntoResponse> {
    libdjp::anki::add_card(&state.anki, &req.deck_name, &req.card, &req.mapping)
        .await
        .map_err(ApiError::from)?;
    Ok(StatusCode::CREATED)
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "djpserver=info".into()),
        )
        .init();

    // DJP_DICTIONARY points the server at another dictionary directory, for testing
    let dict_path = match std::env::var_os("DJP_DICTIONARY") {
        Some(path) => PathBuf::from(path),
        None => ProjectDirs::from("com", "djp", "djp")
            .expect("could not determine application data directory")
            .data_local_dir()
            .join("dictionary"),
    };

    let reader_count = std::thread::available_parallelism()
        .map_or(MAX_READERS, |n| n.get())
        .min(MAX_READERS);
    let state = AppState::open(&dict_path, reader_count)
        .unwrap_or_else(|e| panic!("failed to load dictionary at {}: {e}", dict_path.display()));
    let state = Arc::new(state);

    let allowed_origins = std::env::var("ALLOWED_ORIGINS").ok();
    let app = Router::new()
        .route("/lookup", get(lookup))
        .route("/scan", get(scan))
        .route("/anki/decks", get(anki_decks))
        .route("/anki/models", get(anki_models))
        .route("/anki/models/{model}/fields", get(anki_model_fields))
        .route("/anki/cards", post(anki_add_card))
        .layer(cors_layer(allowed_origins.as_deref()))
        .with_state(state);

    // Only this computer can connect unless HOST says otherwise (0.0.0.0 for the whole network)
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = std::env::var("PORT").unwrap_or_else(|_| "6979".to_string());
    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind to {addr}: {e}"));

    tracing::info!("djpserver listening on {addr}");
    axum::serve(listener, app)
        .await
        .unwrap_or_else(|e| eprintln!("server error: {e}"));
}

// ---------------------------------------------------------------------------
// CORS
// ---------------------------------------------------------------------------

/// Which web pages may call the server from a browser.
///
/// A browser lets any page send requests to `localhost`. Without this check a page the user
/// happens to visit could look words up or, worse, add cards to their Anki collection through
/// `POST /anki/cards`. CORS makes the browser refuse to show the page the response, and for
/// that POST (whose JSON body makes it a "non-simple" request) refuse to send it at all.
///
/// By default the callers allowed are browser extensions and pages served from this computer.
/// `ALLOWED_ORIGINS` replaces that with a comma-separated list of exact origins
/// (`https://example.com,http://localhost:5173`), or `*` for any origin.
///
/// Requests that are not from a browser (curl, scripts) carry no `Origin` and are unaffected,
/// which is why the server also listens on the loopback address only.
fn cors_layer(allowed_origins: Option<&str>) -> CorsLayer {
    let layer = CorsLayer::new()
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);
    match allowed_origins {
        Some("*") => layer.allow_origin(tower_http::cors::Any),
        Some(list) => {
            let origins: Vec<String> = list
                .split(',')
                .map(|origin| origin.trim().trim_end_matches('/').to_string())
                .filter(|origin| !origin.is_empty())
                .collect();
            layer.allow_origin(AllowOrigin::predicate(move |origin, _| {
                origin
                    .to_str()
                    .is_ok_and(|origin| origins.iter().any(|allowed| allowed == origin))
            }))
        }
        None => layer.allow_origin(AllowOrigin::predicate(|origin, _| {
            origin.to_str().is_ok_and(is_local_origin)
        })),
    }
}

/// Whether an `Origin` header names a browser extension or a page served from this computer
fn is_local_origin(origin: &str) -> bool {
    const EXTENSION_SCHEMES: [&str; 3] = [
        "chrome-extension://",
        "moz-extension://",
        "safari-web-extension://",
    ];
    if EXTENSION_SCHEMES
        .iter()
        .any(|scheme| origin.starts_with(scheme))
    {
        return true;
    }
    let Some(host_and_port) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    // The host is everything before the port. An IPv6 host is in brackets and has colons of
    // its own.
    let host = match host_and_port.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host_and_port.split(':').next().unwrap_or_default(),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_run_concurrently_on_separate_readers() {
        let dir = tempfile::TempDir::new().unwrap();
        // Fewer readers than threads, so some lookups have to wait for a reader
        let state = Arc::new(AppState::open(&dir.path().join("dictionary"), 2).unwrap());

        let threads: Vec<_> = (0..8)
            .map(|_| {
                let state = state.clone();
                std::thread::spawn(move || {
                    for query in ["犬", "inu", "dog", ""] {
                        assert!(state.lookup(query).unwrap().is_empty());
                    }
                    // Nothing in an empty dictionary is a word
                    let segments = state.scan("犬が").unwrap();
                    assert_eq!(segments.len(), 1);
                    assert_eq!(segments[0].term, None);
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }

        // Every reader noticed the metadata file on its first lookup
        for reader in &state.readers {
            assert!(reader.lock().unwrap().metadata_modified.is_some());
        }
    }

    #[test]
    fn only_extensions_and_this_computer_are_local_origins() {
        for origin in [
            "chrome-extension://abcdefghijklmnop",
            "moz-extension://1234-5678",
            "http://localhost",
            "http://localhost:5173",
            "https://localhost:8443",
            "http://127.0.0.1:6979",
            "http://[::1]:3000",
        ] {
            assert!(is_local_origin(origin), "{origin} should be allowed");
        }
        for origin in [
            "https://example.com",
            "http://localhost.example.com",
            "http://localhost.example.com:80",
            "http://example.com:127.0.0.1",
            "http://127.0.0.1.example.com",
            "http://192.168.1.20:6979",
            "file://",
            "null",
            "",
        ] {
            assert!(!is_local_origin(origin), "{origin} should be refused");
        }
    }

    /// Send a request through the CORS layer and return the origin it allows, if any
    async fn allowed_origin(layer: CorsLayer, origin: &str) -> Option<String> {
        use tower::ServiceExt;
        let app = Router::new()
            .route("/", get(|| async { "ok" }))
            .layer(layer);
        let request = axum::http::Request::builder()
            .uri("/")
            .header(header::ORIGIN, origin)
            .body(axum::body::Body::empty())
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .map(|value| value.to_str().unwrap().to_string())
    }

    #[tokio::test]
    async fn cors_allows_local_callers_by_default_and_the_configured_list_otherwise() {
        let extension = "chrome-extension://abcdefghijklmnop";
        assert_eq!(
            allowed_origin(cors_layer(None), extension).await.as_deref(),
            Some(extension)
        );
        assert_eq!(
            allowed_origin(cors_layer(None), "https://evil.example").await,
            None
        );

        let list = Some("https://a.example, https://b.example/");
        assert_eq!(
            allowed_origin(cors_layer(list), "https://b.example")
                .await
                .as_deref(),
            Some("https://b.example")
        );
        // The list replaces the defaults
        assert_eq!(allowed_origin(cors_layer(list), extension).await, None);

        assert_eq!(
            allowed_origin(cors_layer(Some("*")), "https://evil.example")
                .await
                .as_deref(),
            Some("*")
        );
    }
}
