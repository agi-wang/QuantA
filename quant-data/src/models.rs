//! 数据模型定义

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// 股票基本信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stock {
    pub code: String,
    pub name: String,
    pub industry: Option<String>,
    pub market_cap: Option<f64>,
}

/// 日K线数据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyQuote {
    pub code: String,
    pub date: NaiveDate,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub turnover: Option<f64>,
    pub change_pct: Option<f64>,
}

/// 分钟/小时K线数据（intraday）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntradayBar {
    pub code: String,
    pub datetime: NaiveDateTime,
    pub interval_min: u32,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub turnover: Option<f64>,
}

/// 技术指标结果
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Indicators {
    pub ma5: Option<f64>,
    pub ma10: Option<f64>,
    pub ma20: Option<f64>,
    pub ma60: Option<f64>,
    pub macd_dif: Option<f64>,
    pub macd_dea: Option<f64>,
    pub macd_bar: Option<f64>,
    pub rsi: Option<f64>,
    pub kdj_k: Option<f64>,
    pub kdj_d: Option<f64>,
    pub kdj_j: Option<f64>,
    pub boll_upper: Option<f64>,
    pub boll_mid: Option<f64>,
    pub boll_lower: Option<f64>,
}
