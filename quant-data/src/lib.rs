//! quant-data: 数据存储与获取层
//!
//! SQLite 存储 + HTTP 数据抓取 + 多市场统一抽象 + 分层缓存
//! 新闻搜索 + 多渠道推送 + 换手密集筛选 + AI 分析 + 每日复盘

pub mod models;
pub mod storage;
pub mod fetcher;
pub mod downloader;
pub mod traits;
pub mod providers;
pub mod cache;
pub mod caching_provider;
pub mod data_service;
pub mod data_lake;
pub mod market_analyzer;
pub mod etf_analyzer;
pub mod news_fetcher;
pub mod notifications;
pub mod turnover_screener;
pub mod ai_analyzer;
pub mod stock_names;
pub mod daily_review;

pub use models::*;
pub use storage::Database;
pub use fetcher::{Fetcher, Sector, Concept};
pub use downloader::{BatchDownloader, DownloadResult};
pub use traits::{MarketType, UnifiedBar, DataProvider, ProviderInfo, ProviderRegistry};
pub use providers::{AShareProvider, USStockProvider, HKStockProvider, FuturesProvider, BinanceProvider, OkxProvider, LocalDataProvider};

pub use cache::LocalStorage;
pub use caching_provider::CachingProvider;
pub use data_service::DataService;
pub use data_lake::{DataLake, DataLakeStats, Symbol};
pub use market_analyzer::{MarketAnalyzer, MarketIndex, MarketOverview, AnomalyDay};
pub use etf_analyzer::{ETFAnalyzer, ETFInfo, ETFFlowReport};
pub use news_fetcher::{NewsFetcher, NewsItem, RiskAlert};
pub use notifications::{NotificationManager, AnalysisReport, NotificationChannel};
pub use turnover_screener::{TurnoverScreener, TurnoverStock, TurnoverScreenResult};
pub use ai_analyzer::{AIAnalyzer, AIAnalysis, AIBackend, StockContext, SignalType};
pub use stock_names::{StockNameService, StockInfo, STOCK_NAME_MAP};
pub use daily_review::{DailyReviewGenerator, DailyReview, HotStock};


