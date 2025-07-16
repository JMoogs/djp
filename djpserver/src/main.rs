use axum::routing::get;

#[tokio::main]
async fn main() {
    let app = axum::Router::new().route("/", get(|| async { "Hello, World!" }));
    let port = "6979";
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .unwrap();
    println!("Server running on port {port}");
    axum::serve(listener, app)
        .await
        .unwrap_or_else(|e| eprintln!("Server error: {}", e));
}
