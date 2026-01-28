//! A股量化平台 - Axum HTTP 服务

use axum::{
    routing::{get, post},
    Router,
    Json,
    response::{IntoResponse, Response},
    http::{header, StatusCode, Uri},
    body::Body,
};
use std::sync::Arc;
use tower_http::cors::{CorsLayer, Any};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use rust_embed::RustEmbed;

use quant_data::{Database, Fetcher, BatchDownloader, DataLake};

mod routes;

/// 嵌入前端静态文件
#[derive(RustEmbed)]
#[folder = "../frontend/out"]
struct FrontendAssets;

/// 应用状态
pub struct AppState {
    pub db: Arc<Database>,
    pub lake: Arc<DataLake>,      // 高性能数据湖（只读）
    pub lake_rw: Arc<DataLake>,   // 数据湖（读写，用于增量写入）
    pub fetcher: Fetcher,
    pub downloader: BatchDownloader,
}

#[tokio::main]
async fn main() {
    // 加载 .env 文件 (如果存在)
    dotenvy::dotenv().ok();
    
    // 初始化日志
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string())
        ))
        .init();
    
    tracing::info!("🚀 启动 QuantA 全球股票量化平台...");
    
    // 数据库路径 (复用原有数据)
    let db_path = std::env::var("DB_PATH")
        .unwrap_or_else(|_| "./data/stock_analysis.db".to_string());
    
    // 初始化数据库
    let db = Database::open(&db_path).expect("无法打开数据库");
    db.init_tables().expect("初始化表失败");
    let db = Arc::new(db);
    
    // 初始化数据湖 (高性能批量查询)
    let lake_path = std::env::var("LAKE_PATH")
        .unwrap_or_else(|_| "./data/quant_lake.db".to_string());
    let lake = DataLake::open_readonly(&lake_path).expect("无法打开数据湖");
    tracing::info!("📊 数据湖已连接: {}", lake_path);
    let lake = Arc::new(lake);
    let lake_rw = Arc::new(DataLake::open_readwrite(&lake_path).expect("无法打开数据湖(读写)"));
    let downloader = BatchDownloader::new(db.clone(), 10).with_lake(lake_rw.clone(), "a_share"); // 10并发
    
    let state = Arc::new(AppState {
        db: db.clone(),
        lake,
        fetcher: Fetcher::new(),
        lake_rw,
        downloader,
    });
    
    // CORS
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);
    
    // 路由
    let app = Router::new()
        // 基础
        .route("/health", get(health))
        // 股票数据
        .route("/api/stocks", get(routes::list_stocks))
        .route("/api/stocks/search", get(routes::search_stocks))
        .route("/api/stocks/:code", get(routes::get_stock))
        .route("/api/stocks/:code/quotes", get(routes::get_quotes))
        .route("/api/stocks/:code/intraday", get(routes::get_intraday))
        .route("/api/stocks/:code/indicators", get(routes::get_indicators))
        .route("/api/stocks/:code/score", get(routes::get_score))
        .route("/api/stocks/:code/signals", get(routes::get_signals))
        // 回测
        .route("/api/backtest/:code", get(routes::run_backtest))
        .route("/api/strategies", get(routes::list_strategies))
        // 内部报告
        .route("/api/report/backtest/:code", get(routes::report_backtest))
        // 组合回测（MVP）
        .route("/api/portfolio/backtest", post(routes::portfolio_backtest))
        // 数据管理
        .route("/api/data/download/:code", post(routes::download_stock))
        .route("/api/data/download-batch", post(routes::download_batch))
        .route("/api/db/stats", get(routes::db_stats))
        .route("/api/lake/stats", get(routes::lake_stats))
        .route("/api/lake/sync/:code", post(routes::lake_sync_stock))
        .route("/api/lake/sync-batch", post(routes::lake_sync_batch))
        .route("/api/lake/sync-intraday/:code", post(routes::lake_sync_intraday))
        .route("/api/lake/sync-intraday-batch", post(routes::lake_sync_intraday_batch))
        // Alpha 101 因子
        .route("/api/alpha101", get(routes::list_alphas))
        .route("/api/alpha101/:code", get(routes::get_alpha_all))
        .route("/api/alpha101/:code/:alpha_id", get(routes::get_alpha_single))
        // 板块排行榜
        .route("/api/sectors", get(routes::list_sectors))
        .route("/api/sectors/:name/stocks", get(routes::get_sector_stocks))
        .route("/api/sectors/:name/leaderboard", get(routes::get_sector_leaderboard))
        // 概念板块
        .route("/api/concepts", get(routes::list_concepts))
        .route("/api/concepts/:name/stocks", get(routes::get_concept_stocks))
        .route("/api/concepts/:name/leaderboard", get(routes::get_concept_leaderboard))
        // 选股器
        .route("/api/screener", get(routes::screener))
        .route("/api/screener/presets", get(routes::get_screener_presets))
        // 加密货币
        .route("/api/crypto/symbols", get(routes::list_crypto_symbols))
        .route("/api/crypto/:symbol/klines", get(routes::get_crypto_klines))
        // 美股
        .route("/api/us/symbols", get(routes::list_us_symbols))
        .route("/api/us/:symbol/quotes", get(routes::get_us_quotes))
        // 港股
        .route("/api/hk/symbols", get(routes::list_hk_symbols))
        .route("/api/hk/:symbol/quotes", get(routes::get_hk_quotes))
        // 市场概览
        .route("/api/market/overview", get(routes::market_overview))
        .route("/api/market/indices", get(routes::market_indices))
        // ETF 分析
        .route("/api/etf/analysis", get(routes::etf_analysis))
        .route("/api/etf/:code", get(routes::get_etf_detail))
        // 决策仪表盘 (新增)
        .route("/api/decision/:code", get(routes::get_decision_dashboard))
        .route("/api/checklist/:code", get(routes::get_trading_checklist))
        .route("/api/sniper/:code", get(routes::get_sniper_points))
        // 新闻搜索 (新增)
        .route("/api/news/:code", get(routes::get_stock_news))
        // 通知推送 (新增)
        .route("/api/notify", post(routes::send_notification))
        // 换手密集筛选 (新增)
        .route("/api/screen/turnover", get(routes::screen_turnover))
        // 风险仓位
        .route("/api/risk/position", post(routes::calculate_position))
        // 静态文件 fallback (嵌入的前端)
        .fallback(serve_static)
        .layer(cors)
        .with_state(state);
    
    let addr = "0.0.0.0:8001";
    tracing::info!("✅ 服务启动: http://{}", addr);
    
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

/// 静态文件服务 - 嵌入的前端资源
async fn serve_static(uri: Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches('/');
    
    // 优先尝试直接路径
    if let Some(file) = FrontendAssets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime.as_ref())
            .body(Body::from(file.data.into_owned()))
            .unwrap();
    }
    
    // 尝试加 index.html (目录访问)
    let index_path = if path.is_empty() {
        "index.html".to_string()
    } else {
        format!("{}/index.html", path.trim_end_matches('/'))
    };
    
    if let Some(file) = FrontendAssets::get(&index_path) {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(file.data.into_owned()))
            .unwrap();
    }
    
    // Fallback 到首页 (SPA 路由)
    if let Some(file) = FrontendAssets::get("index.html") {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(file.data.into_owned()))
            .unwrap();
    }
    
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .body(Body::from("Not Found"))
        .unwrap()
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "version": "0.2.0"
    }))
}
