mod api;
mod auth;
mod db;
mod events;
mod importers;
mod player;
mod queue;
mod scanner;
mod tagger;
mod waveform;

use anyhow::Result;
use axum::{Router, routing::get};
use events::EventBus;
use player::Player;
use queue::QueueManager;
use std::{net::SocketAddr, path::PathBuf, sync::Arc};
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};
use tracing::info;
use tracing_subscriber::{EnvFilter, fmt};

#[derive(Clone)]
pub struct AppState {
    pub db: db::Database,
    pub events: EventBus,
    pub player: Player,
    pub queue: Arc<QueueManager>,
    pub web_dir: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    fmt().with_env_filter(EnvFilter::from_default_env().add_directive("jukebox=debug".parse()?)).init();

    let data_dir = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("jukebox");
    std::fs::create_dir_all(&data_dir)?;
    let db_path = data_dir.join("library.db");
    info!("Database: {}", db_path.display());

    let db = db::Database::connect(&db_path).await?;
    db.migrate().await?;

    let user_count = db.user_count().await.unwrap_or(0);
    if user_count == 0 {
        let hash = bcrypt::hash("admin", bcrypt::DEFAULT_COST)?;
        db.create_user("admin", &hash).await?;
        info!("Seeded default admin user (username: admin, password: admin)");
    }

    let events = EventBus::new();
    let player = Player::new(events.clone());
    let queue_mgr = Arc::new(QueueManager::new(db.clone(), events.clone(), player.clone()));

    let web_dir = {
        let exe = std::env::current_exe()?;
        let dev = exe.parent().unwrap().parent().unwrap().parent().unwrap().join("web");
        if dev.exists() { dev } else { PathBuf::from("web") }
    };
    info!("Serving frontend from: {}", web_dir.display());

    let state = AppState { db, events, player, queue: queue_mgr.clone(), web_dir: web_dir.clone() };

    let queue_task = Arc::clone(&queue_mgr);
    tokio::spawn(async move { queue_task.run_loop().await });

    let app = Router::new()
        .route("/ws", get(api::ws::ws_handler))
        .nest("/api", api::routes())
        .fallback_service(ServeDir::new(&web_dir))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(7863);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!("Jukebox running at http://localhost:{}", port);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}