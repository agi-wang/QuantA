//! API 路由处理

use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;
use chrono::Local;
use std::collections::BTreeMap;
use chrono::Datelike;

use crate::AppState;
use quant_core::{calculate_all, BacktestEngine, BacktestConfig, ExecutionPrice, Strategy, ScoringEngine, generate_strategy_signals, get_strategy_by_id, get_strategy_list, Alpha101Engine, Screener, ScreenerPresets, FilterCondition, SortField, SortOrder, RiskManager, PortfolioBacktestEngine, PortfolioBacktestConfig};
// Note: RiskLevel is imported from quant_core::risk where needed
use quant_data::{DailyQuote, IntradayBar, Stock};

fn today_ymd() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn next_day_ymd(date: &str) -> Option<String> {
    let d: chrono::NaiveDate = date.parse().ok()?;
    let next = d.checked_add_signed(chrono::Duration::days(1))?;
    Some(next.to_string())
}

fn total_return_from_quotes(quotes: &[DailyQuote]) -> Option<f64> {
    let first = quotes.first()?.close;
    let last = quotes.last()?.close;
    if first <= 0.0 {
        return None;
    }
    Some((last - first) / first)
}

fn quarter_key(date: &chrono::NaiveDate) -> (i32, u32) {
    let q = (date.month0() / 3) + 1; // 1..4
    (date.year(), q)
}

fn quarterly_returns_from_equity(
    equity_curve: &[(chrono::NaiveDate, f64)],
) -> Vec<serde_json::Value> {
    let mut buckets: BTreeMap<(i32, u32), (f64, f64, String)> = BTreeMap::new(); // (first,last,label_end_date)
    for (d, e) in equity_curve {
        let key = quarter_key(d);
        buckets
            .entry(key)
            .and_modify(|v| {
                v.1 = *e;
                v.2 = d.to_string();
            })
            .or_insert((*e, *e, d.to_string()));
    }

    let mut out = Vec::new();
    for ((year, q), (first, last, end_date)) in buckets {
        let r = if first > 0.0 { (last - first) / first } else { 0.0 };
        out.push(serde_json::json!({
            "year": year,
            "quarter": q,
            "end_date": end_date,
            "return": r
        }));
    }
    out
}

fn quarterly_returns_from_quotes(quotes: &[DailyQuote]) -> Vec<serde_json::Value> {
    let mut buckets: BTreeMap<(i32, u32), (f64, f64, String)> = BTreeMap::new();
    for q in quotes {
        let d = q.date;
        let key = quarter_key(&d);
        buckets
            .entry(key)
            .and_modify(|v| {
                v.1 = q.close;
                v.2 = d.to_string();
            })
            .or_insert((q.close, q.close, d.to_string()));
    }

    let mut out = Vec::new();
    for ((year, q), (first, last, end_date)) in buckets {
        let r = if first > 0.0 { (last - first) / first } else { 0.0 };
        out.push(serde_json::json!({
            "year": year,
            "quarter": q,
            "end_date": end_date,
            "return": r
        }));
    }
    out
}

async fn load_a_share_quotes_range(
    state: &AppState,
    code: &str,
    start: &str,
    end: &str,
) -> Result<Vec<DailyQuote>, anyhow::Error> {
    // 1) 优先从数据湖读取（统一来源）
    if let Ok(quotes) = state.lake.get_quotes_range_market("a_share", code, start, end) {
        if !quotes.is_empty() {
            // 如果数据湖覆盖不到 end，则触发一次增量同步再返回
            if let Ok(Some(latest)) = state.lake.latest_date_market("a_share", code) {
                if latest.as_str() < end {
                    let from = next_day_ymd(&latest).unwrap_or_else(|| latest.clone());
                    let fetched = state.fetcher.fetch_daily_quotes_range(code, &from, end).await?;
                    if !fetched.is_empty() {
                        let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
                        let _ = state.lake_rw.upsert_bars("a_share", &fetched);
                        return Ok(state.lake.get_quotes_range_market("a_share", code, start, end)?);
                    }
                }
            } else if let Some(last) = quotes.last().map(|q| q.date.to_string()) {
                if last.as_str() < end {
                    let from = next_day_ymd(&last).unwrap_or(last);
                    let fetched = state.fetcher.fetch_daily_quotes_range(code, &from, end).await?;
                    if !fetched.is_empty() {
                        let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
                        let _ = state.lake_rw.upsert_bars("a_share", &fetched);
                        return Ok(state.lake.get_quotes_range_market("a_share", code, start, end)?);
                    }
                }
            }
            return Ok(quotes);
        }
    }

    // 2) fallback：优先按请求区间抓取（更高效），然后写回数据湖
    let fetched = state.fetcher.fetch_daily_quotes_range(code, start, end).await?;
    if !fetched.is_empty() {
        let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
        let _ = state.lake_rw.upsert_bars("a_share", &fetched);
    }

    // 3) 再次按区间读取
    let quotes = state.lake.get_quotes_range_market("a_share", code, start, end)?;
    Ok(quotes)
}

async fn load_a_share_quotes_limit(
    state: &AppState,
    code: &str,
    limit: usize,
) -> Result<Vec<DailyQuote>, anyhow::Error> {
    // 1) 数据湖优先
    if let Ok(quotes) = state.lake.get_quotes_market("a_share", code, limit.max(1)) {
        if !quotes.is_empty() {
            // 轻量新鲜度检查：若最新日期落后于今天，则尝试增量同步一次
            if let Ok(Some(latest)) = state.lake.latest_date_market("a_share", code) {
                let today = today_ymd();
                if latest < today {
                    let from = next_day_ymd(&latest).unwrap_or(latest);
                    let fetched = state.fetcher.fetch_daily_quotes_range(code, &from, &today).await?;
                    if !fetched.is_empty() {
                        let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
                        let _ = state.lake_rw.upsert_bars("a_share", &fetched);
                        return Ok(state.lake.get_quotes_market("a_share", code, limit.max(1))?);
                    }
                }
            }
            return Ok(quotes);
        }
    }

    // 2) fallback：抓取并写回（新标的场景，先全量 upsert 以保证后续增量）
    let fetched = state.fetcher.fetch_daily_quotes(code, 0).await?;
    if !fetched.is_empty() {
        let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
        let _ = state.lake_rw.upsert_bars("a_share", &fetched);
    }

    let quotes = state.lake.get_quotes_market("a_share", code, limit.max(1))?;
    Ok(quotes)
}

async fn load_a_share_intraday_limit(
    state: &AppState,
    code: &str,
    interval_min: u32,
    limit: usize,
) -> Result<Vec<IntradayBar>, anyhow::Error> {
    let limit = limit.max(1).min(20000);

    // 1) 数据湖优先
    if let Ok(bars) = state
        .lake
        .get_intraday_market("a_share", code, interval_min, limit)
    {
        if !bars.is_empty() {
            return Ok(bars);
        }
    }

    // 2) fallback：抓取并写回（默认带一点缓冲，避免边界缺口）
    let fetch_limit = limit.max(2000);
    let fetched = state
        .fetcher
        .fetch_intraday_bars(code, interval_min, fetch_limit)
        .await?;
    if !fetched.is_empty() {
        let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
        let _ = state.lake_rw.upsert_intraday_bars("a_share", &fetched);
    }

    Ok(state
        .lake
        .get_intraday_market("a_share", code, interval_min, limit)?)
}

#[derive(Deserialize)]
pub struct QuoteQuery {
    pub start: Option<String>,
    pub end: Option<String>,
}

#[derive(Deserialize)]
pub struct IntradayQuery {
    /// K线粒度（分钟），60=小时级
    pub interval: Option<u32>,
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct BacktestQuery {
    pub strategy: Option<String>,
    pub capital: Option<f64>,
    pub start: Option<String>,
    /// 成交价模型: next_open (默认) | next_close | close
    pub exec: Option<String>,
    /// 滑点 (bps)，10=0.10%
    pub slippage_bps: Option<f64>,
    /// 最大投入资金比例 (0-1)
    pub max_investment_pct: Option<f64>,
    /// 回撤熔断阈值 (0-1)，如 0.12=12%
    pub dd_cb_pct: Option<f64>,
    /// 熔断后暂停开仓天数
    pub dd_halt_days: Option<usize>,
}

#[derive(Deserialize)]
pub struct DownloadQuery {
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct BatchDownloadRequest {
    pub codes: Vec<String>,
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct SignalQuery {
    pub strategy: Option<String>,
}

/// 获取股票列表
pub async fn list_stocks(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
    let result: Result<Vec<Stock>, anyhow::Error> = state.fetcher.fetch_stock_list().await;
    match result {
        Ok(stocks) => Json(serde_json::json!({
            "total": stocks.len(),
            "data": stocks
        })),
        Err(e) => Json(serde_json::json!({
            "error": format!("{}", e)
        })),
    }
}

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub limit: Option<usize>,
}

/// 搜索股票 (代码或名称)
/// GET /api/stocks/search?q=平安&limit=10
pub async fn search_stocks(
    State(state): State<Arc<AppState>>,
    Query(params): Query<SearchQuery>,
) -> Json<serde_json::Value> {
    let query = params.q.unwrap_or_default().to_lowercase();
    let limit = params.limit.unwrap_or(20).min(100);
    
    if query.is_empty() {
        return Json(serde_json::json!({
            "total": 0,
            "data": []
        }));
    }
    
    let result: Result<Vec<Stock>, anyhow::Error> = state.fetcher.fetch_stock_list().await;
    match result {
        Ok(stocks) => {
            let filtered: Vec<_> = stocks
                .into_iter()
                .filter(|s| {
                    s.code.to_lowercase().contains(&query) || 
                    s.name.to_lowercase().contains(&query)
                })
                .take(limit)
                .collect();
            
            Json(serde_json::json!({
                "total": filtered.len(),
                "data": filtered
            }))
        }
        Err(e) => Json(serde_json::json!({
            "error": format!("{}", e)
        })),
    }
}

/// 获取单只股票详情
pub async fn get_stock(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    let result: Result<Vec<DailyQuote>, anyhow::Error> = load_a_share_quotes_limit(&state, &code, 60).await;
    match result {
        Ok(quotes) => {
            if quotes.is_empty() {
                return Json(serde_json::json!({ "error": "无数据" }));
            }
            
            let latest = &quotes[quotes.len() - 1];
            
            Json(serde_json::json!({
                "code": code,
                "latest": {
                    "date": latest.date.to_string(),
                    "close": latest.close,
                    "change_pct": latest.change_pct
                },
                "history_count": quotes.len()
            }))
        }
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}

/// 获取K线数据
pub async fn get_quotes(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<QuoteQuery>,
) -> Json<serde_json::Value> {
    let start = params.start.unwrap_or_else(|| "2024-01-01".to_string());
    let end = params.end.unwrap_or_else(today_ymd);

    match load_a_share_quotes_range(&state, &code, &start, &end).await {
        Ok(quotes) => Json(serde_json::json!({
            "code": code,
            "count": quotes.len(),
            "data": quotes
        })),
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}

/// 获取分钟/小时 K 线（intraday）
/// GET /api/stocks/:code/intraday?interval=60&limit=500
pub async fn get_intraday(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<IntradayQuery>,
) -> Json<serde_json::Value> {
    let interval = params.interval.unwrap_or(60).clamp(1, 240);
    let limit = params.limit.unwrap_or(500).min(20000);

    match load_a_share_intraday_limit(&state, &code, interval, limit).await {
        Ok(bars) => Json(serde_json::json!({
            "code": code,
            "interval_min": interval,
            "count": bars.len(),
            "data": bars
        })),
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}

/// 获取技术指标
pub async fn get_indicators(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    let quotes: Vec<DailyQuote> = match load_a_share_quotes_limit(&state, &code, 200).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    if quotes.len() < 60 {
        return Json(serde_json::json!({ "error": "数据不足" }));
    }
    
    let highs: Vec<f64> = quotes.iter().map(|q| q.high).collect();
    let lows: Vec<f64> = quotes.iter().map(|q| q.low).collect();
    let closes: Vec<f64> = quotes.iter().map(|q| q.close).collect();
    
    let indicators = calculate_all(&highs, &lows, &closes);
    let latest = &indicators[indicators.len() - 1];
    
    Json(serde_json::json!({
        "code": code,
        "date": quotes.last().map(|q| q.date.to_string()),
        "indicators": latest
    }))
}

/// 执行回测
pub async fn run_backtest(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<BacktestQuery>,
) -> Json<serde_json::Value> {
    // 获取数据 (limit=0 表示获取全部历史)
    let quotes: Vec<DailyQuote> = match load_a_share_quotes_limit(&state, &code, 10000).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    // 按日期过滤 - 仅当指定 start 参数时过滤
    let filtered_quotes: Vec<DailyQuote> = if let Some(start_str) = params.start.as_deref() {
        let start_date = chrono::NaiveDate::parse_from_str(start_str, "%Y-%m-%d")
            .unwrap_or_else(|_| chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap());
        quotes.into_iter().filter(|q| q.date >= start_date).collect()
    } else {
        quotes // 不过滤，使用完整历史
    };
    
    // 数据质量验证 - 过滤无效价格 (负数/零值)
    let valid_quotes: Vec<DailyQuote> = filtered_quotes
        .into_iter()
        .filter(|q| q.open > 0.0 && q.close > 0.0 && q.high > 0.0 && q.low > 0.0)
        .collect();
    
    if valid_quotes.len() < 60 {
        return Json(serde_json::json!({ "error": format!("有效数据不足，只有 {} 天数据，至少需要60天", valid_quotes.len()) }));
    }
    
    let capital = params.capital.unwrap_or(100000.0);
    let engine = BacktestEngine::new(capital);
    
    // 选择策略
    let strategy_name = params.strategy.as_deref().unwrap_or("dual_ma");
    let strategy = match get_strategy_by_id(strategy_name) {
        Some(s) => s,
        None => return Json(serde_json::json!({ "error": format!("未知策略: {}", strategy_name) })),
    };
    
    let exec = match params.exec.as_deref() {
        Some("close") => ExecutionPrice::Close,
        Some("next_close") => ExecutionPrice::NextClose,
        Some("next_open") => ExecutionPrice::NextOpen,
        _ => ExecutionPrice::NextOpen,
    };
    let config = BacktestConfig {
        execution_price: exec,
        slippage_bps: params.slippage_bps.unwrap_or(0.0),
        max_investment_pct: params.max_investment_pct.unwrap_or(BacktestConfig::default().max_investment_pct),
        drawdown_circuit_breaker_pct: params.dd_cb_pct.unwrap_or(BacktestConfig::default().drawdown_circuit_breaker_pct),
        drawdown_halt_days: params.dd_halt_days.unwrap_or(BacktestConfig::default().drawdown_halt_days),
        ..Default::default()
    };

    let result = engine.run_with_config(&valid_quotes, strategy.as_ref(), config);
    
    Json(serde_json::json!({
        "code": code,
        "result": result
    }))
}

/// 列出可用策略
pub async fn list_strategies() -> Json<serde_json::Value> {
    let strategies = get_strategy_list();
    Json(serde_json::json!({
        "total": strategies.len(),
        "strategies": strategies
    }))
}

#[derive(Deserialize)]
pub struct PortfolioBacktestRequest {
    pub symbols: Vec<String>,
    pub capital: Option<f64>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub top_n: Option<usize>,
    pub lookback_days: Option<usize>,
    pub rebalance_days: Option<usize>,
    pub max_total_investment_pct: Option<f64>,
    pub max_single_position_pct: Option<f64>,
    pub exec: Option<String>,
    pub slippage_bps: Option<f64>,
    pub dd_cb_pct: Option<f64>,
    pub dd_halt_days: Option<usize>,
}

/// 组合回测（MVP）：动量 TopN + 周期再平衡 + 风险预算/回撤熔断
/// POST /api/portfolio/backtest
pub async fn portfolio_backtest(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PortfolioBacktestRequest>,
) -> Json<serde_json::Value> {
    if req.symbols.is_empty() {
        return Json(serde_json::json!({ "error": "symbols 不能为空" }));
    }

    let start = req.start.unwrap_or_else(|| "2025-01-01".to_string());
    let end = req.end.unwrap_or_else(today_ymd);
    let capital = req.capital.unwrap_or(1000000.0);

    let exec = match req.exec.as_deref() {
        Some("close") => ExecutionPrice::Close,
        Some("next_close") => ExecutionPrice::NextClose,
        Some("next_open") => ExecutionPrice::NextOpen,
        _ => ExecutionPrice::NextOpen,
    };

    let mut quotes_by_symbol: std::collections::HashMap<String, Vec<DailyQuote>> = std::collections::HashMap::new();
    for sym in req.symbols.iter() {
        match load_a_share_quotes_range(&state, sym, &start, &end).await {
            Ok(quotes) if !quotes.is_empty() => {
                quotes_by_symbol.insert(sym.clone(), quotes);
            }
            Ok(_) => {}
            Err(e) => return Json(serde_json::json!({ "error": format!("{}: {}", sym, e) })),
        }
    }

    if quotes_by_symbol.len() < 2 {
        return Json(serde_json::json!({ "error": "有效标的数量不足（至少2个）" }));
    }

    let mut cfg = PortfolioBacktestConfig::default();
    cfg.execution_price = exec;
    cfg.slippage_bps = req.slippage_bps.unwrap_or(0.0);
    if let Some(v) = req.top_n { cfg.top_n = v; }
    if let Some(v) = req.lookback_days { cfg.lookback_days = v; }
    if let Some(v) = req.rebalance_days { cfg.rebalance_days = v; }
    if let Some(v) = req.max_total_investment_pct { cfg.max_total_investment_pct = v; }
    if let Some(v) = req.max_single_position_pct { cfg.max_single_position_pct = v; }
    if let Some(v) = req.dd_cb_pct { cfg.drawdown_circuit_breaker_pct = v; }
    if let Some(v) = req.dd_halt_days { cfg.drawdown_halt_days = v; }

    match PortfolioBacktestEngine::run(capital, &quotes_by_symbol, cfg) {
        Ok(result) => Json(serde_json::json!({
            "range": { "start": start, "end": end },
            "symbols": quotes_by_symbol.keys().cloned().collect::<Vec<_>>(),
            "result": result
        })),
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}

#[derive(Deserialize)]
pub struct ReportBacktestQuery {
    pub strategy: Option<String>,
    pub capital: Option<f64>,
    pub start: Option<String>,
    pub end: Option<String>,
    /// 成交价模型: next_open (默认) | next_close | close
    pub exec: Option<String>,
    /// 滑点 (bps)
    pub slippage_bps: Option<f64>,
    /// benchmark symbols in data lake market `index` (默认: 000001, 000300)
    pub benchmarks: Option<String>, // comma-separated
}

/// 内部报告：对单标的回测结果生成“年报风格”的收益/超额/季度表
/// GET /api/report/backtest/:code?strategy=...&start=...&end=...&benchmarks=000001,000300
pub async fn report_backtest(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<ReportBacktestQuery>,
) -> Json<serde_json::Value> {
    let start = params.start.unwrap_or_else(|| "2025-01-01".to_string());
    let end = params.end.unwrap_or_else(today_ymd);
    let capital = params.capital.unwrap_or(100000.0);

    let exec = match params.exec.as_deref() {
        Some("close") => ExecutionPrice::Close,
        Some("next_close") => ExecutionPrice::NextClose,
        Some("next_open") => ExecutionPrice::NextOpen,
        _ => ExecutionPrice::NextOpen,
    };

    let strategy_name = params.strategy.as_deref().unwrap_or("dual_ma");
    let strategy = match get_strategy_by_id(strategy_name) {
        Some(s) => s,
        None => return Json(serde_json::json!({ "error": format!("未知策略: {}", strategy_name) })),
    };

    let quotes = match load_a_share_quotes_range(&state, &code, &start, &end).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    if quotes.len() < 60 {
        return Json(serde_json::json!({ "error": "数据不足，至少需要60天历史数据" }));
    }

    let config = BacktestConfig {
        execution_price: exec,
        slippage_bps: params.slippage_bps.unwrap_or(0.0),
        ..Default::default()
    };

    let engine = BacktestEngine::new(capital);
    let result = engine.run_with_config(&quotes, strategy.as_ref(), config);

    let equity_points: Vec<(chrono::NaiveDate, f64)> = result
        .equity_curve
        .iter()
        .filter_map(|p| Some((p.date.parse().ok()?, p.equity)))
        .collect();

    let benchmarks_str = params.benchmarks.unwrap_or_else(|| "000001,000300".to_string());
    let benchmark_symbols: Vec<String> = benchmarks_str
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let mut benchmark_results = Vec::new();
    for sym in &benchmark_symbols {
        let bq = state
            .lake
            .get_quotes_range_market("index", sym, &start, &end)
            .unwrap_or_default();
        let tr = total_return_from_quotes(&bq);
        benchmark_results.push(serde_json::json!({
            "symbol": sym,
            "market": "index",
            "count": bq.len(),
            "total_return": tr
        }));
    }

    // 超额收益：用第一个基准做默认对比
    let bench0 = benchmark_results
        .get(0)
        .and_then(|v| v.get("total_return"))
        .and_then(|v| v.as_f64());
    let excess = bench0.map(|b| result.total_return - b);

    Json(serde_json::json!({
        "range": { "start": start, "end": end },
        "code": code,
        "strategy": { "id": strategy_name, "name": result.strategy_name },
        "summary": {
            "total_return": result.total_return,
            "annual_return": result.annual_return,
            "sharpe": result.sharpe_ratio,
            "max_drawdown": result.max_drawdown,
            "trade_count": result.trade_count,
            "win_rate": result.win_rate,
            "total_cost": result.total_cost,
            "excess_return_vs_first_benchmark": excess
        },
        "benchmarks": benchmark_results,
        "quarterly": {
            "strategy": quarterly_returns_from_equity(&equity_points),
            "benchmarks": benchmark_symbols.iter().map(|sym| {
                let bq = state.lake.get_quotes_range_market("index", sym, &start, &end).unwrap_or_default();
                serde_json::json!({
                    "symbol": sym,
                    "market": "index",
                    "quarters": quarterly_returns_from_quotes(&bq)
                })
            }).collect::<Vec<_>>()
        }
    }))
}

/// 下载单只股票数据
pub async fn download_stock(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<DownloadQuery>,
) -> Json<serde_json::Value> {
    let limit = params.limit.unwrap_or(500);
    
    match state.downloader.download_stock(&code, limit).await {
        Ok(count) => Json(serde_json::json!({
            "code": code,
            "records": count,
            "success": true
        })),
        Err(e) => Json(serde_json::json!({
            "error": format!("{}", e),
            "success": false
        })),
    }
}

/// 批量下载股票数据
pub async fn download_batch(
    State(state): State<Arc<AppState>>,
    Json(req): Json<BatchDownloadRequest>,
) -> Json<serde_json::Value> {
    let limit = req.limit.unwrap_or(500);
    let result = state.downloader.download_batch(&req.codes, limit).await;
    
    Json(serde_json::json!(result))
}

/// 数据库统计
pub async fn db_stats(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
    match state.db.get_stats() {
        Ok(stats) => Json(serde_json::json!(stats)),
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}

/// 数据湖统计
pub async fn lake_stats(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
    match state.lake.get_stats() {
        Ok(stats) => Json(serde_json::json!(stats)),
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}

#[derive(Deserialize)]
pub struct LakeSyncQuery {
    /// 限制抓取条数（0=全部）
    pub limit: Option<usize>,
}

/// 增量同步单标的到数据湖（A股）
/// POST /api/lake/sync/:code?limit=0
pub async fn lake_sync_stock(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<LakeSyncQuery>,
) -> Json<serde_json::Value> {
    let limit = params.limit.unwrap_or(0);
    // 默认：优先增量（如果数据湖已有 latest）；否则按 limit 全量抓取
    let result = if limit == 0 {
        if let Ok(Some(latest)) = state.lake.latest_date_market("a_share", &code) {
            let today = today_ymd();
            if latest < today {
                let from = next_day_ymd(&latest).unwrap_or(latest);
                state.fetcher.fetch_daily_quotes_range(&code, &from, &today).await
            } else {
                Ok(vec![])
            }
        } else {
            state.fetcher.fetch_daily_quotes(&code, 0).await
        }
    } else {
        state.fetcher.fetch_daily_quotes(&code, limit).await
    };

    match result {
        Ok(quotes) => {
            if quotes.is_empty() {
                return Json(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "inserted": 0,
                    "success": true
                }));
            }
            let _ = state.lake_rw.upsert_symbol("a_share", &code, None, None);
            match state.lake_rw.upsert_bars("a_share", &quotes) {
                Ok(inserted) => Json(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "inserted": inserted,
                    "success": true
                })),
                Err(e) => Json(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "error": format!("{}", e),
                    "success": false
                })),
            }
        }
        Err(e) => Json(serde_json::json!({
            "code": code,
            "market": "a_share",
            "error": format!("{}", e),
            "success": false
        })),
    }
}

#[derive(Deserialize)]
pub struct LakeSyncIntradayQuery {
    /// K线粒度（分钟），60=小时级
    pub interval: Option<u32>,
    /// 抓取条数（>0 则只抓最近 N 条）
    pub limit: Option<usize>,
    /// 是否全量抓取（true 则忽略 limit；可能较慢）
    pub full: Option<bool>,
}

/// 增量同步单标的 intraday 到数据湖（A股，默认小时级）
/// POST /api/lake/sync-intraday/:code?interval=60&limit=0&full=0
pub async fn lake_sync_intraday(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<LakeSyncIntradayQuery>,
) -> Json<serde_json::Value> {
    let interval = params.interval.unwrap_or(60).clamp(1, 240);
    let full = params.full.unwrap_or(false);
    let limit = params.limit.unwrap_or(0);

    let fetch_limit = if full {
        0
    } else if limit > 0 {
        limit
    } else {
        // 默认增量：抓最近一段（小时级通常足够覆盖边界）
        2000
    };

    match state.fetcher.fetch_intraday_bars(&code, interval, fetch_limit).await {
        Ok(bars) => {
            if bars.is_empty() {
                return Json(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "interval_min": interval,
                    "inserted": 0,
                    "success": true
                }));
            }
            let _ = state.lake_rw.upsert_symbol("a_share", &code, None, None);
            match state.lake_rw.upsert_intraday_bars("a_share", &bars) {
                Ok(inserted) => Json(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "interval_min": interval,
                    "fetched": bars.len(),
                    "inserted": inserted,
                    "success": true
                })),
                Err(e) => Json(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "interval_min": interval,
                    "error": format!("{}", e),
                    "success": false
                })),
            }
        }
        Err(e) => Json(serde_json::json!({
            "code": code,
            "market": "a_share",
            "interval_min": interval,
            "error": format!("{}", e),
            "success": false
        })),
    }
}

#[derive(Deserialize)]
pub struct LakeSyncIntradayBatchRequest {
    pub codes: Vec<String>,
    pub interval: Option<u32>,
    pub limit: Option<usize>,
    pub full: Option<bool>,
}

/// 增量同步多标的 intraday 到数据湖（A股）
/// POST /api/lake/sync-intraday-batch
pub async fn lake_sync_intraday_batch(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LakeSyncIntradayBatchRequest>,
) -> Json<serde_json::Value> {
    if req.codes.is_empty() {
        return Json(serde_json::json!({ "error": "codes 不能为空" }));
    }
    let interval = req.interval.unwrap_or(60).clamp(1, 240);
    let full = req.full.unwrap_or(false);
    let limit = req.limit.unwrap_or(0);
    let fetch_limit = if full { 0 } else if limit > 0 { limit } else { 2000 };

    let mut success = 0usize;
    let mut failed = 0usize;
    let mut total_inserted = 0usize;
    let mut details: Vec<serde_json::Value> = Vec::new();

    for code in req.codes.iter() {
        match state.fetcher.fetch_intraday_bars(code, interval, fetch_limit).await {
            Ok(bars) => {
                if bars.is_empty() {
                    success += 1;
                    details.push(serde_json::json!({
                        "code": code,
                        "interval_min": interval,
                        "inserted": 0,
                        "success": true
                    }));
                    continue;
                }
                let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
                match state.lake_rw.upsert_intraday_bars("a_share", &bars) {
                    Ok(inserted) => {
                        success += 1;
                        total_inserted += inserted;
                        details.push(serde_json::json!({
                            "code": code,
                            "interval_min": interval,
                            "fetched": bars.len(),
                            "inserted": inserted,
                            "success": true
                        }));
                    }
                    Err(e) => {
                        failed += 1;
                        details.push(serde_json::json!({
                            "code": code,
                            "interval_min": interval,
                            "error": format!("{}", e),
                            "success": false
                        }));
                    }
                }
            }
            Err(e) => {
                failed += 1;
                details.push(serde_json::json!({
                    "code": code,
                    "interval_min": interval,
                    "error": format!("{}", e),
                    "success": false
                }));
            }
        }
    }

    Json(serde_json::json!({
        "market": "a_share",
        "interval_min": interval,
        "success": success,
        "failed": failed,
        "total_inserted": total_inserted,
        "details": details
    }))
}

#[derive(Deserialize)]
pub struct LakeSyncBatchRequest {
    pub codes: Vec<String>,
    /// 限制抓取条数（0=全部）
    pub limit: Option<usize>,
}

/// 增量同步多标的到数据湖（A股）
/// POST /api/lake/sync-batch
pub async fn lake_sync_batch(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LakeSyncBatchRequest>,
) -> Json<serde_json::Value> {
    if req.codes.is_empty() {
        return Json(serde_json::json!({ "error": "codes 不能为空" }));
    }

    let limit = req.limit.unwrap_or(0);
    let mut success = 0usize;
    let mut failed = 0usize;
    let mut total_inserted = 0usize;
    let mut details: Vec<serde_json::Value> = Vec::new();

    for code in req.codes.iter() {
        match state.fetcher.fetch_daily_quotes(code, limit).await {
            Ok(quotes) => {
                if quotes.is_empty() {
                    details.push(serde_json::json!({
                        "code": code,
                        "market": "a_share",
                        "inserted": 0,
                        "success": true
                    }));
                    success += 1;
                    continue;
                }
                let _ = state.lake_rw.upsert_symbol("a_share", code, None, None);
                match state.lake_rw.upsert_bars("a_share", &quotes) {
                    Ok(inserted) => {
                        total_inserted += inserted;
                        success += 1;
                        details.push(serde_json::json!({
                            "code": code,
                            "market": "a_share",
                            "inserted": inserted,
                            "success": true
                        }));
                    }
                    Err(e) => {
                        failed += 1;
                        details.push(serde_json::json!({
                            "code": code,
                            "market": "a_share",
                            "error": format!("{}", e),
                            "success": false
                        }));
                    }
                }
            }
            Err(e) => {
                failed += 1;
                details.push(serde_json::json!({
                    "code": code,
                    "market": "a_share",
                    "error": format!("{}", e),
                    "success": false
                }));
            }
        }
    }

    Json(serde_json::json!({
        "market": "a_share",
        "success": success,
        "failed": failed,
        "total_inserted": total_inserted,
        "details": details
    }))
}

/// 股票实时评分
pub async fn get_score(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    let quotes: Vec<DailyQuote> = match load_a_share_quotes_limit(&state, &code, 200).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    match ScoringEngine::score(&quotes) {
        Some(score) => Json(serde_json::json!(score)),
        None => Json(serde_json::json!({ "error": "数据不足，无法评分" })),
    }
}

/// 策略买卖信号
pub async fn get_signals(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<SignalQuery>,
) -> Json<serde_json::Value> {
    let quotes: Vec<DailyQuote> = match load_a_share_quotes_limit(&state, &code, 500).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    let strategy = params.strategy.as_deref().unwrap_or("dual_ma");
    
    match generate_strategy_signals(&quotes, strategy) {
        Some(signals) => Json(serde_json::json!(signals)),
        None => Json(serde_json::json!({ "error": "数据不足，无法生成信号" })),
    }
}

// ========================================================================
// WorldQuant 101 Alphas API
// ========================================================================

/// 获取单个Alpha因子值
/// GET /api/alpha101/:code/:alpha_id
pub async fn get_alpha_single(
    State(state): State<Arc<AppState>>,
    Path((code, alpha_id)): Path<(String, u8)>,
) -> Json<serde_json::Value> {
    let quotes: Vec<DailyQuote> = match load_a_share_quotes_limit(&state, &code, 200).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    if quotes.len() < 60 {
        return Json(serde_json::json!({ "error": "数据不足，至少需要60天历史数据" }));
    }
    
    let engine = Alpha101Engine::new(&quotes);
    
    match engine.compute_alpha(alpha_id) {
        Some(values) => {
            // 只返回最近30天的值
            let start = values.len().saturating_sub(30);
            let recent: Vec<_> = values[start..]
                .iter()
                .zip(quotes[start..].iter())
                .filter_map(|(v, q)| v.map(|val| {
                    serde_json::json!({
                        "date": q.date.to_string(),
                        "value": val
                    })
                }))
                .collect();
            
            let latest = values.last().copied().flatten();
            
            Json(serde_json::json!({
                "code": code,
                "alpha_id": alpha_id,
                "latest": latest,
                "history": recent
            }))
        }
        None => Json(serde_json::json!({ 
            "error": format!("Alpha#{} 尚未实现或不支持", alpha_id) 
        })),
    }
}

/// 获取所有已实现的Alpha因子
/// GET /api/alpha101/:code
pub async fn get_alpha_all(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    let quotes: Vec<DailyQuote> = match load_a_share_quotes_limit(&state, &code, 200).await {
        Ok(q) => q,
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    if quotes.len() < 60 {
        return Json(serde_json::json!({ "error": "数据不足，至少需要60天历史数据" }));
    }
    
    let engine = Alpha101Engine::new(&quotes);
    let all_alphas = engine.compute_all();
    
    let latest_date = quotes.last().map(|q| q.date.to_string());
    
    // 提取每个alpha的最新值
    let latest_values: serde_json::Map<String, serde_json::Value> = all_alphas
        .iter()
        .filter_map(|(&id, values)| {
            values.last().copied().flatten().map(|v| {
                (format!("alpha{:03}", id), serde_json::json!(v))
            })
        })
        .collect();
    
    Json(serde_json::json!({
        "code": code,
        "date": latest_date,
        "alpha_count": all_alphas.len(),
        "implemented": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 17, 20, 21, 22, 23, 29, 33, 34],
        "values": latest_values
    }))
}

/// 列出已实现的Alpha因子
/// GET /api/alpha101
pub async fn list_alphas() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "total": 49,
        "implemented": [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 17, 20, 21, 22, 23, 29, 33, 34,
            38, 40, 41, 42, 43, 44, 45, 46, 47, 52, 53, 54,
            55, 56, 57, 58, 59, 60,
            61, 62, 64, 65, 66, 68, 73, 74, 75, 77, 78
        ],
        "categories": {
            "P0_pure_price_volume": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 17, 20, 21, 22, 23, 29, 33, 34],
            "P1_momentum": [38, 40, 41, 42, 43, 44, 45, 46, 47, 52, 53, 54],
            "P2_mean_reversion": [55, 56, 57, 58, 59, 60],
            "P3_vwap_composite": [61, 62, 64, 65, 66, 68, 73, 74, 75, 77, 78]
        },
        "source": "WorldQuant 101 Formulaic Alphas (Kakushadze, 2016)"
    }))
}

/// 获取板块列表
/// GET /api/sectors
pub async fn list_sectors(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
    match state.fetcher.fetch_sector_list().await {
        Ok(sectors) => Json(serde_json::json!({
            "total": sectors.len(),
            "data": sectors
        })),
        Err(e) => Json(serde_json::json!({
            "error": e.to_string()
        })),
    }
}

/// 获取板块成分股
/// GET /api/sectors/:name/stocks
pub async fn get_sector_stocks(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Json<serde_json::Value> {
    match state.fetcher.fetch_sector_stocks(&name).await {
        Ok(stocks) => Json(serde_json::json!({
            "sector": name,
            "total": stocks.len(),
            "data": stocks
        })),
        Err(e) => Json(serde_json::json!({
            "error": e.to_string()
        })),
    }
}

/// 板块排行榜参数
#[derive(Deserialize)]
pub struct LeaderboardQuery {
    pub limit: Option<usize>,
}

/// 获取板块评分排行榜
/// GET /api/sectors/:name/leaderboard
pub async fn get_sector_leaderboard(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(query): Query<LeaderboardQuery>,
) -> Json<serde_json::Value> {
    let limit = query.limit.unwrap_or(10);
    
    // 获取板块成分股
    let stocks = match state.fetcher.fetch_sector_stocks(&name).await {
        Ok(s) => s,
        Err(e) => return Json(serde_json::json!({"error": e.to_string()})),
    };

    let mut rankings = Vec::new();
    
    // 计算每只股票的评分 (限制数量避免请求过多)
    for stock in stocks.iter().take(limit * 2) {
        if let Ok(quotes) = state.fetcher.fetch_daily_quotes(&stock.code, 100).await {
            if let Some(score) = ScoringEngine::score(&quotes) {
                rankings.push(serde_json::json!({
                    "code": stock.code,
                    "name": stock.name,
                    "total_score": score.total_score,
                    "technical_score": score.technical_score,
                    "trend_score": score.trend_score,
                    "momentum_score": score.momentum_score,
                    "grade": score.grade,
                    "recommendation": score.recommendation,
                }));
            }
        }
    }

    // 按综合评分排序
    rankings.sort_by(|a, b| {
        let sa = a["total_score"].as_f64().unwrap_or(0.0);
        let sb = b["total_score"].as_f64().unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
    });

    // 取前 limit 个
    rankings.truncate(limit);

    Json(serde_json::json!({
        "sector": name,
        "date": Local::now().format("%Y-%m-%d").to_string(),
        "total": rankings.len(),
        "leaderboard": rankings
    }))
}

/// 获取概念板块列表
/// GET /api/concepts
pub async fn list_concepts(
    State(state): State<Arc<AppState>>,
) -> Json<serde_json::Value> {
    match state.fetcher.fetch_concept_list().await {
        Ok(concepts) => Json(serde_json::json!({
            "total": concepts.len(),
            "data": concepts
        })),
        Err(e) => Json(serde_json::json!({
            "error": e.to_string()
        })),
    }
}

/// 获取概念板块成分股
/// GET /api/concepts/:name/stocks
pub async fn get_concept_stocks(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Json<serde_json::Value> {
    match state.fetcher.fetch_concept_stocks(&name).await {
        Ok(stocks) => Json(serde_json::json!({
            "concept": name,
            "total": stocks.len(),
            "data": stocks
        })),
        Err(e) => Json(serde_json::json!({
            "error": e.to_string()
        })),
    }
}

/// 获取概念板块评分排行榜
/// GET /api/concepts/:name/leaderboard
pub async fn get_concept_leaderboard(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(query): Query<LeaderboardQuery>,
) -> Json<serde_json::Value> {
    let limit = query.limit.unwrap_or(10);
    
    let stocks = match state.fetcher.fetch_concept_stocks(&name).await {
        Ok(s) => s,
        Err(e) => return Json(serde_json::json!({"error": e.to_string()})),
    };

    let mut rankings = Vec::new();
    
    for stock in stocks.iter().take(limit * 2) {
        if let Ok(quotes) = state.fetcher.fetch_daily_quotes(&stock.code, 100).await {
            if let Some(score) = ScoringEngine::score(&quotes) {
                rankings.push(serde_json::json!({
                    "code": stock.code,
                    "name": stock.name,
                    "total_score": score.total_score,
                    "technical_score": score.technical_score,
                    "trend_score": score.trend_score,
                    "momentum_score": score.momentum_score,
                    "grade": score.grade,
                    "recommendation": score.recommendation,
                }));
            }
        }
    }

    rankings.sort_by(|a, b| {
        let sa = a["total_score"].as_f64().unwrap_or(0.0);
        let sb = b["total_score"].as_f64().unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
    });

    rankings.truncate(limit);

    Json(serde_json::json!({
        "concept": name,
        "date": Local::now().format("%Y-%m-%d").to_string(),
        "total": rankings.len(),
        "leaderboard": rankings
    }))
}

// ============ 选股器 API ============

#[derive(Deserialize)]
pub struct ScreenerQuery {
    /// 预置策略: high_score_low_risk, oversold_bounce, strong_momentum, conservative, all_buyable
    pub preset: Option<String>,
    /// 最小综合评分
    pub min_score: Option<f64>,
    /// 最小技术评分
    pub min_technical: Option<f64>,
    /// 风险等级: low, medium, high
    pub risk_level: Option<String>,
    /// 排序字段: total, technical, trend, momentum, risk
    pub sort_by: Option<String>,
    /// 返回数量
    pub limit: Option<usize>,
}

/// 选股器 API - 使用预置策略或自定义条件筛选股票
/// GET /api/screener
/// 
/// 性能优化版: 使用 DataLake 批量读取 + Rayon 并行评分
pub async fn screener(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ScreenerQuery>,
) -> Json<serde_json::Value> {
    use rayon::prelude::*;
    
    let limit = query.limit.unwrap_or(20);
    let scan_limit = 500; // 扫描标的数量
    let history_days = 200; // 每个标的的历史数据天数
    
    // 1. 从数据湖获取活跃标的列表
    let symbols = match state.lake.list_symbols("a_share") {
        Ok(s) => s,
        Err(e) => return Json(serde_json::json!({"error": format!("获取标的列表失败: {}", e)})),
    };
    
    // 2. 取前 N 个标的进行批量查询
    let symbol_codes: Vec<&str> = symbols.iter()
        .take(scan_limit)
        .map(|s| s.symbol.as_str())
        .collect();
    
    if symbol_codes.is_empty() {
        return Json(serde_json::json!({
            "date": Local::now().format("%Y-%m-%d").to_string(),
            "preset": query.preset,
            "total": 0,
            "results": []
        }));
    }
    
    // 3. 批量获取 K 线数据 (单次 SQL 查询)
    let quotes_map = match state.lake.get_quotes_batch_market("a_share", &symbol_codes, history_days) {
        Ok(m) => m,
        Err(e) => return Json(serde_json::json!({"error": format!("批量查询失败: {}", e)})),
    };
    
    // 4. Rayon 并行计算评分
    let scores: Vec<_> = quotes_map.par_iter()
        .filter_map(|(_, quotes)| {
            if quotes.len() >= 60 {
                ScoringEngine::score(quotes)
            } else {
                None
            }
        })
        .collect();

    // 5. 构建选股器
    let screener = if let Some(preset) = &query.preset {
        match preset.as_str() {
            "high_score_low_risk" => ScreenerPresets::high_score_low_risk(),
            "oversold_bounce" => ScreenerPresets::oversold_bounce(),
            "strong_momentum" => ScreenerPresets::strong_momentum(),
            "conservative" => ScreenerPresets::conservative(),
            "all_buyable" => ScreenerPresets::all_buyable(),
            _ => Screener::new().limit(limit),
        }
    } else {
        // 自定义筛选
        let mut s = Screener::new();
        
        if let Some(min) = query.min_score {
            s = s.add_filter(FilterCondition::ScoreAbove(min));
        }
        if let Some(min) = query.min_technical {
            s = s.add_filter(FilterCondition::TechnicalAbove(min));
        }
        if let Some(ref level) = query.risk_level {
            s = s.add_filter(FilterCondition::RiskLevelIn(vec![level.clone()]));
        }
        
        // 排序
        if let Some(ref sort) = query.sort_by {
            s = s.sort_by(match sort.as_str() {
                "technical" => SortField::TechnicalScore,
                "trend" => SortField::TrendScore,
                "momentum" => SortField::MomentumScore,
                "risk" => SortField::RiskScore,
                _ => SortField::TotalScore,
            });
        }
        
        s.limit(limit)
    };

    let results = screener.run(scores);

    Json(serde_json::json!({
        "date": Local::now().format("%Y-%m-%d").to_string(),
        "preset": query.preset,
        "scanned": quotes_map.len(),
        "total": results.len(),
        "results": results.iter().map(|s| serde_json::json!({
            "code": s.code,
            "total_score": s.total_score,
            "technical_score": s.technical_score,
            "trend_score": s.trend_score,
            "momentum_score": s.momentum_score,
            "risk_score": s.risk_score,
            "grade": s.grade,
            "risk_level": s.risk_level,
            "recommendation": s.recommendation,
        })).collect::<Vec<_>>()
    }))
}

/// 获取选股器预置策略列表
/// GET /api/screener/presets
pub async fn get_screener_presets() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "presets": [
            {
                "id": "high_score_low_risk",
                "name": "高评分低风险",
                "description": "综合评分>70, 技术评分>50, 风险等级低或中",
                "limit": 20
            },
            {
                "id": "oversold_bounce",
                "name": "超跌反弹候选",
                "description": "技术评分>30, 动量评分>40, 可考虑买入",
                "limit": 30
            },
            {
                "id": "strong_momentum",
                "name": "强势突破",
                "description": "综合评分>65, 动量评分>70, 趋势评分>60",
                "limit": 20
            },
            {
                "id": "conservative",
                "name": "保守投资",
                "description": "综合评分>60, 技术评分>55, 低风险, 买入建议",
                "limit": 10
            },
            {
                "id": "all_buyable",
                "name": "所有可买入",
                "description": "包含买入建议的所有股票",
                "limit": 50
            }
        ]
    }))
}

/// 风险仓位计算 API
/// POST /api/risk/position
#[derive(Deserialize)]
pub struct PositionRequest {
    /// 评分 0-100
    pub score: f64,
    /// 风险等级: very_low, low, medium, high, extreme
    pub risk_level: Option<String>,
    /// 胜率 0-1
    pub win_rate: Option<f64>,
    /// 盈亏比
    pub win_loss_ratio: Option<f64>,
}

pub async fn calculate_position(
    Json(req): Json<PositionRequest>,
) -> Json<serde_json::Value> {
    let manager = RiskManager::default();
    
    // 解析风险等级
    use quant_core::risk::RiskLevel as CoreRiskLevel;
    let risk_level = match req.risk_level.as_deref() {
        Some("极低") => CoreRiskLevel::VeryLow,
        Some("低") => CoreRiskLevel::Low,
        Some("中") => CoreRiskLevel::Medium,
        Some("高") => CoreRiskLevel::High,
        Some("极高") => CoreRiskLevel::Extreme,
        Some("very_low") => CoreRiskLevel::VeryLow,
        Some("low") => CoreRiskLevel::Low,
        Some("high") => CoreRiskLevel::High,
        Some("extreme") => CoreRiskLevel::Extreme,
        _ => CoreRiskLevel::Medium,
    };
    
    // 基于评分的仓位建议
    let score_position = manager.position_by_score(req.score, risk_level);
    
    // Kelly 仓位 (如果提供胜率)
    let kelly_position = if let (Some(wr), Some(wlr)) = (req.win_rate, req.win_loss_ratio) {
        Some(manager.kelly_position(wr, wlr))
    } else {
        None
    };
    
    // 止损止盈价格 (假设入场价 100)
    let entry_price = 100.0;
    let stop_loss = manager.calculate_stop_loss(entry_price, None);
    let take_profit = manager.calculate_take_profit(entry_price, None);
    
    Json(serde_json::json!({
        "score_based_position": format!("{:.1}%", score_position * 100.0),
        "kelly_position": kelly_position.map(|k| format!("{:.1}%", k * 100.0)),
        "max_position": format!("{:.1}%", risk_level.max_position_pct() * 100.0),
        "stop_loss_pct": "-8%",
        "take_profit_pct": "+20%",
        "example": {
            "entry_price": entry_price,
            "stop_loss": stop_loss,
            "take_profit": take_profit
        }
    }))
}

// ============ 加密货币 API ============

/// 获取热门交易对列表
/// GET /api/crypto/symbols
pub async fn list_crypto_symbols() -> Json<serde_json::Value> {
    // 返回热门交易对 (无需 API 调用)
    Json(serde_json::json!({
        "symbols": [
            { "symbol": "BTCUSDT", "name": "比特币", "base": "BTC", "quote": "USDT" },
            { "symbol": "ETHUSDT", "name": "以太坊", "base": "ETH", "quote": "USDT" },
            { "symbol": "BNBUSDT", "name": "币安币", "base": "BNB", "quote": "USDT" },
            { "symbol": "SOLUSDT", "name": "Solana", "base": "SOL", "quote": "USDT" },
            { "symbol": "XRPUSDT", "name": "瑞波币", "base": "XRP", "quote": "USDT" },
            { "symbol": "DOGEUSDT", "name": "狗狗币", "base": "DOGE", "quote": "USDT" },
            { "symbol": "ADAUSDT", "name": "艾达币", "base": "ADA", "quote": "USDT" },
            { "symbol": "AVAXUSDT", "name": "雪崩", "base": "AVAX", "quote": "USDT" },
            { "symbol": "TRXUSDT", "name": "波场", "base": "TRX", "quote": "USDT" },
            { "symbol": "DOTUSDT", "name": "波卡", "base": "DOT", "quote": "USDT" },
        ]
    }))
}

#[derive(Deserialize)]
pub struct CryptoKlineQuery {
    /// K 线周期: 1m, 5m, 15m, 1h, 4h, 1d
    pub interval: Option<String>,
    /// 返回数量
    pub limit: Option<usize>,
}

/// 获取加密货币 K 线数据
/// GET /api/crypto/:symbol/klines?interval=1h&limit=100
pub async fn get_crypto_klines(
    Path(symbol): Path<String>,
    Query(query): Query<CryptoKlineQuery>,
) -> Json<serde_json::Value> {
    use quant_data::BinanceProvider;
    use quant_data::DataProvider;
    
    let interval = query.interval.unwrap_or_else(|| "1h".to_string());
    let limit = query.limit.unwrap_or(100).min(500);
    
    // 转换 interval 到秒数
    let interval_secs = match interval.as_str() {
        "1m" => 60,
        "5m" => 300,
        "15m" => 900,
        "1h" => 3600,
        "4h" => 14400,
        "1d" => 86400,
        _ => 3600, // 默认 1h
    };
    
    let provider = BinanceProvider::new();
    
    match provider.fetch_ohlcv(&symbol, interval_secs, limit).await {
        Ok(bars) => {
            let data: Vec<_> = bars.iter().map(|b| {
                serde_json::json!({
                    "time": b.timestamp / 1000, // 转换为秒级时间戳
                    "open": b.open,
                    "high": b.high,
                    "low": b.low,
                    "close": b.close,
                    "volume": b.volume,
                })
            }).collect();
            
            Json(serde_json::json!({
                "symbol": symbol,
                "interval": interval,
                "count": data.len(),
                "data": data
            }))
        }
        Err(e) => Json(serde_json::json!({
            "error": format!("获取 K 线失败: {}", e)
        }))
    }
}

// ============ 美股 API ============

/// 获取热门美股列表
/// GET /api/us/symbols
pub async fn list_us_symbols() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "symbols": [
            { "symbol": "AAPL", "name": "苹果", "sector": "科技" },
            { "symbol": "MSFT", "name": "微软", "sector": "科技" },
            { "symbol": "GOOGL", "name": "谷歌", "sector": "科技" },
            { "symbol": "AMZN", "name": "亚马逊", "sector": "电商" },
            { "symbol": "NVDA", "name": "英伟达", "sector": "芯片" },
            { "symbol": "META", "name": "Meta", "sector": "社交" },
            { "symbol": "TSLA", "name": "特斯拉", "sector": "汽车" },
            { "symbol": "JPM", "name": "摩根大通", "sector": "金融" },
            { "symbol": "V", "name": "Visa", "sector": "金融" },
            { "symbol": "UNH", "name": "联合健康", "sector": "医疗" },
        ]
    }))
}

#[derive(Deserialize)]
pub struct USQuoteQuery {
    pub limit: Option<usize>,
}

/// 获取美股行情数据
/// GET /api/us/:symbol/quotes?limit=100
pub async fn get_us_quotes(
    State(state): State<Arc<AppState>>,
    Path(symbol): Path<String>,
    Query(query): Query<USQuoteQuery>,
) -> Json<serde_json::Value> {
    use quant_data::USStockProvider;
    use quant_data::DataProvider;
    
    let limit = query.limit.unwrap_or(100).min(500);

    // 1) 数据湖优先
    if let Ok(quotes) = state.lake.get_quotes_market("us_stock", &symbol, limit) {
        if !quotes.is_empty() {
            return Json(serde_json::json!({
                "symbol": symbol,
                "market": "us",
                "count": quotes.len(),
                "data": quotes
            }));
        }
    }

    // 2) fallback：实时抓取并写回数据湖
    let provider = USStockProvider::new();
    match provider.fetch_ohlcv(&symbol, 86400, limit).await {
        Ok(bars) => {
            let quotes: Vec<DailyQuote> = bars
                .iter()
                .filter_map(|b| {
                    let date = chrono::DateTime::from_timestamp(b.timestamp / 1000, 0)
                        .map(|d| d.format("%Y-%m-%d").to_string())?;
                    Some(DailyQuote {
                        code: symbol.clone(),
                        date: date.parse().ok()?,
                        open: b.open,
                        high: b.high,
                        low: b.low,
                        close: b.close,
                        volume: b.volume,
                        turnover: b.quote_volume,
                        change_pct: None,
                    })
                })
                .collect();

            if !quotes.is_empty() {
                let _ = state.lake_rw.upsert_symbol("us_stock", &symbol, None, None);
                let _ = state.lake_rw.upsert_bars("us_stock", &quotes);
            }

            let quotes = state.lake.get_quotes_market("us_stock", &symbol, limit).unwrap_or_default();
            Json(serde_json::json!({
                "symbol": symbol,
                "market": "us",
                "count": quotes.len(),
                "data": quotes
            }))
        }
        Err(e) => Json(serde_json::json!({
            "error": format!("获取美股数据失败: {}", e)
        }))
    }
}

// ============ 港股 API ============

/// 获取热门港股列表
/// GET /api/hk/symbols
pub async fn list_hk_symbols() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "symbols": [
            { "symbol": "0700", "name": "腾讯控股", "sector": "科技" },
            { "symbol": "9988", "name": "阿里巴巴", "sector": "电商" },
            { "symbol": "3690", "name": "美团", "sector": "生活服务" },
            { "symbol": "1810", "name": "小米集团", "sector": "科技" },
            { "symbol": "2318", "name": "中国平安", "sector": "保险" },
            { "symbol": "0941", "name": "中国移动", "sector": "电信" },
            { "symbol": "0005", "name": "汇丰控股", "sector": "银行" },
            { "symbol": "1299", "name": "友邦保险", "sector": "保险" },
            { "symbol": "0388", "name": "香港交易所", "sector": "金融" },
            { "symbol": "0939", "name": "建设银行", "sector": "银行" },
        ]
    }))
}

/// 获取港股行情数据
/// GET /api/hk/:symbol/quotes?limit=100
pub async fn get_hk_quotes(
    State(state): State<Arc<AppState>>,
    Path(symbol): Path<String>,
    Query(query): Query<USQuoteQuery>,
) -> Json<serde_json::Value> {
    use quant_data::HKStockProvider;
    use quant_data::DataProvider;
    
    let limit = query.limit.unwrap_or(100).min(500);

    // 1) 数据湖优先
    if let Ok(quotes) = state.lake.get_quotes_market("hk_stock", &symbol, limit) {
        if !quotes.is_empty() {
            return Json(serde_json::json!({
                "symbol": symbol,
                "market": "hk",
                "count": quotes.len(),
                "data": quotes
            }));
        }
    }

    // 2) fallback：实时抓取并写回数据湖
    let provider = HKStockProvider::new();
    match provider.fetch_ohlcv(&symbol, 86400, limit).await {
        Ok(bars) => {
            let quotes: Vec<DailyQuote> = bars
                .iter()
                .filter_map(|b| {
                    let date = chrono::DateTime::from_timestamp(b.timestamp / 1000, 0)
                        .map(|d| d.format("%Y-%m-%d").to_string())?;
                    Some(DailyQuote {
                        code: symbol.clone(),
                        date: date.parse().ok()?,
                        open: b.open,
                        high: b.high,
                        low: b.low,
                        close: b.close,
                        volume: b.volume,
                        turnover: b.quote_volume,
                        change_pct: None,
                    })
                })
                .collect();

            if !quotes.is_empty() {
                let _ = state.lake_rw.upsert_symbol("hk_stock", &symbol, None, None);
                let _ = state.lake_rw.upsert_bars("hk_stock", &quotes);
            }

            let quotes = state.lake.get_quotes_market("hk_stock", &symbol, limit).unwrap_or_default();
            Json(serde_json::json!({
                "symbol": symbol,
                "market": "hk",
                "count": quotes.len(),
                "data": quotes
            }))
        }
        Err(e) => Json(serde_json::json!({
            "error": format!("获取港股数据失败: {}", e)
        }))
    }
}

// ============ 市场概览 API ============

#[derive(Deserialize)]
pub struct MarketOverviewQuery {
    /// 开始日期 (YYYY-MM-DD), 默认 2025-12-01
    pub start: Option<String>,
    /// 结束日期 (YYYY-MM-DD), 默认今天
    pub end: Option<String>,
}

/// 获取市场概览 (宽基指数走势 + 成交量分析 + 异常检测)
/// GET /api/market/overview?start=2025-12-01&end=2026-01-22
pub async fn market_overview(
    State(state): State<Arc<AppState>>,
    Query(params): Query<MarketOverviewQuery>,
) -> Json<serde_json::Value> {
    use quant_data::MarketAnalyzer;
    
    let start = params.start.unwrap_or_else(|| "2025-12-01".to_string());
    let end = params.end.unwrap_or_else(today_ymd);
    
    let analyzer = MarketAnalyzer::new(&state.lake);
    
    match analyzer.get_overview(&start, &end) {
        Ok(overview) => Json(serde_json::json!(overview)),
        Err(e) => Json(serde_json::json!({
            "error": format!("获取市场概览失败: {}", e)
        }))
    }
}

/// 获取宽基指数走势分析
/// GET /api/market/indices?start=2025-12-01&end=2026-01-22
pub async fn market_indices(
    State(state): State<Arc<AppState>>,
    Query(params): Query<MarketOverviewQuery>,
) -> Json<serde_json::Value> {
    use quant_data::MarketAnalyzer;
    
    let start = params.start.unwrap_or_else(|| "2025-12-01".to_string());
    let end = params.end.unwrap_or_else(today_ymd);
    
    let analyzer = MarketAnalyzer::new(&state.lake);
    
    match analyzer.analyze_indices(&start, &end) {
        Ok(indices) => Json(serde_json::json!({
            "start": start,
            "end": end,
            "count": indices.len(),
            "indices": indices
        })),
        Err(e) => Json(serde_json::json!({
            "error": format!("获取指数分析失败: {}", e)
        }))
    }
}

// ============ ETF 分析 API ============

/// 获取宽基 ETF 资金流分析
/// GET /api/etf/analysis?start=2025-12-01&end=2026-01-22
pub async fn etf_analysis(
    State(state): State<Arc<AppState>>,
    Query(params): Query<MarketOverviewQuery>,
) -> Json<serde_json::Value> {
    use quant_data::ETFAnalyzer;
    
    let start = params.start.unwrap_or_else(|| "2025-12-01".to_string());
    let end = params.end.unwrap_or_else(today_ymd);
    
    let analyzer = ETFAnalyzer::new(&state.lake);
    
    match analyzer.analyze(&start, &end) {
        Ok(report) => Json(serde_json::json!(report)),
        Err(e) => Json(serde_json::json!({
            "error": format!("获取ETF分析失败: {}", e)
        }))
    }
}

/// 获取单个 ETF 详情
/// GET /api/etf/:code?start=2025-12-01&end=2026-01-22
pub async fn get_etf_detail(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(params): Query<MarketOverviewQuery>,
) -> Json<serde_json::Value> {
    use quant_data::ETFAnalyzer;
    
    let start = params.start.unwrap_or_else(|| "2025-12-01".to_string());
    let end = params.end.unwrap_or_else(today_ymd);
    
    let analyzer = ETFAnalyzer::new(&state.lake);
    
    match analyzer.get_etf_detail(&code, &start, &end) {
        Ok(Some(etf)) => Json(serde_json::json!(etf)),
        Ok(None) => Json(serde_json::json!({
            "error": format!("未找到 ETF: {}", code)
        })),
        Err(e) => Json(serde_json::json!({
            "error": format!("获取ETF详情失败: {}", e)
        }))
    }
}

// ============ 决策仪表盘 API ============

/// 获取决策仪表盘
/// GET /api/decision/:code
pub async fn get_decision_dashboard(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    use quant_core::DecisionDashboard;
    
    // 获取最近行情数据
    let quotes = match load_a_share_quotes_limit(&state, &code, 60).await {
        Ok(q) if q.len() >= 20 => q,
        Ok(_) => return Json(serde_json::json!({ "error": "数据不足，至少需要20天历史数据" })),
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    let len = quotes.len();
    let current_price = quotes[len - 1].close;
    
    // 计算均线
    let ma5: f64 = quotes[len-5..].iter().map(|q| q.close).sum::<f64>() / 5.0;
    let ma10: f64 = quotes[len-10..].iter().map(|q| q.close).sum::<f64>() / 10.0;
    let ma20: f64 = quotes[len-20..].iter().map(|q| q.close).sum::<f64>() / 20.0;
    
    // 计算量比 (今日成交量 / 过去5日平均)
    let today_vol = quotes[len - 1].volume;
    let avg_vol_5: f64 = quotes[len-6..len-1].iter().map(|q| q.volume).sum::<f64>() / 5.0;
    let volume_ratio = if avg_vol_5 > 0.0 { today_vol / avg_vol_5 } else { 1.0 };
    
    // 换手率
    let turnover_rate = quotes[len - 1].change_pct.unwrap_or(0.0).abs();
    
    // 近期最高价
    let recent_high = quotes.iter().map(|q| q.high).fold(0.0, f64::max);
    
    // 获取股票名称 (简化版本)
    let name = format!("股票{}", code);
    
    // 生成决策仪表盘
    let dashboard = DecisionDashboard::from_technical_data(
        &code,
        &name,
        current_price,
        ma5,
        ma10,
        ma20,
        volume_ratio,
        turnover_rate,
        recent_high,
    );
    
    Json(serde_json::json!(dashboard))
}

/// 获取交易检查清单
/// GET /api/checklist/:code
pub async fn get_trading_checklist(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    use quant_core::TradingRulesEngine;
    
    // 获取最近行情数据
    let quotes = match load_a_share_quotes_limit(&state, &code, 30).await {
        Ok(q) if q.len() >= 20 => q,
        Ok(_) => return Json(serde_json::json!({ "error": "数据不足" })),
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    let len = quotes.len();
    let current_price = quotes[len - 1].close;
    
    // 计算均线
    let ma5: f64 = quotes[len-5..].iter().map(|q| q.close).sum::<f64>() / 5.0;
    let ma10: f64 = quotes[len-10..].iter().map(|q| q.close).sum::<f64>() / 10.0;
    let ma20: f64 = quotes[len-20..].iter().map(|q| q.close).sum::<f64>() / 20.0;
    
    // 计算量比
    let today_vol = quotes[len - 1].volume;
    let avg_vol_5: f64 = quotes[len-6..len-1].iter().map(|q| q.volume).sum::<f64>() / 5.0;
    let volume_ratio = if avg_vol_5 > 0.0 { today_vol / avg_vol_5 } else { 1.0 };
    
    // 生成检查清单
    let checklist = TradingRulesEngine::generate_checklist(
        current_price, ma5, ma10, ma20, volume_ratio, false
    );
    
    // 格式化输出
    let items: Vec<String> = checklist.items.iter().map(|i| i.to_string()).collect();
    
    Json(serde_json::json!({
        "code": code,
        "price": current_price,
        "ma5": ma5,
        "ma10": ma10,
        "ma20": ma20,
        "volume_ratio": volume_ratio,
        "overall_score": checklist.overall_score,
        "recommendation": checklist.recommendation,
        "items": items,
        "pass_count": checklist.pass_count(),
        "fail_count": checklist.fail_count(),
    }))
}

/// 获取狙击点位
/// GET /api/sniper/:code
pub async fn get_sniper_points(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Json<serde_json::Value> {
    use quant_core::TradingRulesEngine;
    
    // 获取最近行情数据
    let quotes = match load_a_share_quotes_limit(&state, &code, 60).await {
        Ok(q) if q.len() >= 20 => q,
        Ok(_) => return Json(serde_json::json!({ "error": "数据不足" })),
        Err(e) => return Json(serde_json::json!({ "error": format!("{}", e) })),
    };
    
    let len = quotes.len();
    let current_price = quotes[len - 1].close;
    
    // 计算均线
    let ma5: f64 = quotes[len-5..].iter().map(|q| q.close).sum::<f64>() / 5.0;
    let ma10: f64 = quotes[len-10..].iter().map(|q| q.close).sum::<f64>() / 10.0;
    let ma20: f64 = quotes[len-20..].iter().map(|q| q.close).sum::<f64>() / 20.0;
    
    // 近期最高价
    let recent_high = quotes.iter().map(|q| q.high).fold(0.0, f64::max);
    
    // 计算狙击点位
    let points = TradingRulesEngine::calculate_sniper_points(
        current_price, ma5, ma10, ma20, recent_high
    );
    
    Json(serde_json::json!({
        "code": code,
        "current_price": current_price,
        "ideal_buy": points.ideal_buy,
        "secondary_buy": points.secondary_buy,
        "stop_loss": points.stop_loss,
        "take_profit": points.take_profit,
        "risk_reward_ratio": points.risk_reward_ratio,
    }))
}

// ============ 新闻搜索 API ============

#[derive(Deserialize)]
pub struct NewsQuery {
    pub limit: Option<usize>,
}

/// 获取股票相关新闻
/// GET /api/news/:code?limit=10
pub async fn get_stock_news(
    Path(code): Path<String>,
    Query(params): Query<NewsQuery>,
) -> Json<serde_json::Value> {
    use quant_data::NewsFetcher;
    
    let fetcher = NewsFetcher::new();
    
    if !fetcher.is_available() {
        return Json(serde_json::json!({
            "error": "新闻搜索未配置 (需设置 TAVILY_API_KEY 或 SERPAPI_KEY)"
        }));
    }
    
    let limit = params.limit.unwrap_or(10);
    
    // 简化名称 (实际应从数据库获取)
    let name = format!("股票{}", code);
    
    match fetcher.search_stock_news(&code, &name, limit).await {
        Ok(news) => Json(serde_json::json!({
            "code": code,
            "count": news.len(),
            "news": news
        })),
        Err(e) => Json(serde_json::json!({
            "error": format!("获取新闻失败: {}", e)
        }))
    }
}

// ============ 通知推送 API ============

#[derive(Deserialize)]
pub struct NotifyRequest {
    pub code: String,
    pub name: String,
    pub signal: String,
    pub score: u8,
    pub one_sentence: String,
    pub buy_price: Option<f64>,
    pub stop_loss: Option<f64>,
    pub target: Option<f64>,
}

/// 推送分析报告
/// POST /api/notify
pub async fn send_notification(
    Json(req): Json<NotifyRequest>,
) -> Json<serde_json::Value> {
    use quant_data::{NotificationManager, AnalysisReport};
    
    let manager = NotificationManager::from_env();
    
    if manager.channel_count() == 0 {
        return Json(serde_json::json!({
            "error": "未配置任何通知渠道 (需设置 WECHAT_WORK_WEBHOOK / LARK_WEBHOOK / TELEGRAM_BOT_TOKEN)"
        }));
    }
    
    let report = AnalysisReport {
        code: req.code,
        name: req.name,
        signal: req.signal,
        score: req.score,
        one_sentence: req.one_sentence,
        buy_price: req.buy_price,
        stop_loss: req.stop_loss,
        target: req.target,
        checklist: vec![],
        risk_alerts: vec![],
    };
    
    let results = manager.broadcast(&report).await;
    
    let successes: Vec<_> = results.iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(name, _)| name.clone())
        .collect();
    
    let failures: Vec<_> = results.iter()
        .filter(|(_, r)| r.is_err())
        .map(|(name, r)| format!("{}: {}", name, r.as_ref().err().unwrap()))
        .collect();
    
    Json(serde_json::json!({
        "success": successes,
        "failed": failures,
        "total_channels": manager.channel_count(),
    }))
}

// ============ 换手密集筛选 API ============

#[derive(Deserialize)]
pub struct TurnoverQuery {
    pub min_amount: Option<f64>,
    pub top_n: Option<usize>,
}

/// 换手密集股票筛选
/// GET /api/screen/turnover?min_amount=0.3&top_n=30
pub async fn screen_turnover(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<TurnoverQuery>,
) -> Json<serde_json::Value> {
    use quant_data::TurnoverScreener;
    use rusqlite::Connection;
    
    let min_amount = params.min_amount.unwrap_or(0.3);
    let top_n = params.top_n.unwrap_or(30);
    
    // 直接打开数据库连接
    let db_path = std::env::var("LAKE_PATH").unwrap_or_else(|_| "./data/quant_lake.db".to_string());
    let conn = match Connection::open(&db_path) {
        Ok(c) => c,
        Err(e) => return Json(serde_json::json!({ "error": format!("打开数据库失败: {}", e) })),
    };
    
    let screener = TurnoverScreener::new(&conn);
    
    match screener.screen("2025-12-01", "2026-01-01", min_amount, top_n) {
        Ok(result) => Json(serde_json::json!({
            "total_analyzed": result.total_analyzed,
            "amount_up_count": result.amount_up_count,
            "amount_up_50_pct": result.amount_up_50_count,
            "amount_up_100_pct": result.amount_up_100_count,
            "avg_change_pct": result.avg_change_pct,
            "median_change_pct": result.median_change_pct,
            "top_turnover": result.top_turnover,
            "top_amount": result.top_amount,
            "disclaimer": "⚠️ 本数据仅供参考，不构成投资建议。股市有风险，入市需谨慎。",
        })),
        Err(e) => Json(serde_json::json!({ "error": format!("{}", e) })),
    }
}
