use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use directories::ProjectDirs;
use libdjp::{
    anki::{AnkiCardInfo, AnkiFieldMapping, ankiconnect::AnkiConnectClient},
    dicts::{Dictionary, Info},
};
use serde::{Deserialize, Serialize};
use tower_http::cors::CorsLayer;

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

struct AppState {
    // rusqlite::Connection is !Sync (internal RefCell), so we wrap in Mutex rather than RwLock.
    // All dictionary operations are synchronous so the lock is never held across an await.
    dictionary: Mutex<Dictionary>,
    anki: AnkiConnectClient,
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
    let results: Vec<Info> = state.dictionary.lock().unwrap().lookup_all(&params.q);
    Ok(Json(results))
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

    let dict_path = ProjectDirs::from("com", "djp", "djp")
        .expect("could not determine application data directory")
        .data_local_dir()
        .join("dictionary");

    let dictionary = Dictionary::load_or_create(&dict_path)
        .unwrap_or_else(|e| panic!("failed to load dictionary at {}: {e}", dict_path.display()));

    let state = Arc::new(AppState {
        dictionary: Mutex::new(dictionary),
        anki: AnkiConnectClient::default(),
    });

    let app = Router::new()
        .route("/lookup", get(lookup))
        .route("/anki/decks", get(anki_decks))
        .route("/anki/models", get(anki_models))
        .route("/anki/models/{model}/fields", get(anki_model_fields))
        .route("/anki/cards", post(anki_add_card))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let port = std::env::var("PORT").unwrap_or_else(|_| "6979".to_string());
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind to {addr}: {e}"));

    tracing::info!("djpserver listening on {addr}");
    axum::serve(listener, app)
        .await
        .unwrap_or_else(|e| eprintln!("server error: {e}"));
}
