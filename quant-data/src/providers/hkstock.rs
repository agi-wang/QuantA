//! 港股数据提供者 (Yahoo Finance API)

use async_trait::async_trait;
use anyhow::{Result, Context};
use crate::traits::{DataProvider, ProviderInfo, MarketType, UnifiedBar};

/// 港股数据提供者
pub struct HKStockProvider {
    client: reqwest::Client,
}

impl HKStockProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
        }
    }
    
    /// 转换港股代码为 Yahoo Finance 格式 (0700 -> 0700.HK)
    fn format_symbol(symbol: &str) -> String {
        if symbol.ends_with(".HK") {
            symbol.to_string()
        } else {
            format!("{}.HK", symbol)
        }
    }
}

impl Default for HKStockProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DataProvider for HKStockProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "yahoo_finance_hk".to_string(),
            market_type: MarketType::HKStock,
            description: "Yahoo Finance 港股数据".to_string(),
            requires_auth: false,
            supported_intervals: vec![86400, 3600], // 日/小时
        }
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        // 常用港股列表
        Ok(vec![
            "0700", "9988", "3690", "1810", "2318", "0941", "0005", "1299",
            "0883", "0939", "1398", "2628", "0388", "0001", "0016", "0002",
            "0003", "0011", "0012", "0017", "0027", "0066", "0083", "0101",
            "0175", "0267", "0288", "0386", "0669", "0688", "0823", "0857",
            "0868", "0960", "0981", "1038", "1044", "1088", "1109", "1177",
        ].into_iter().map(|s| s.to_string()).collect())
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let yahoo_symbol = Self::format_symbol(symbol);
        let interval_str = match interval {
            3600 => "1h",
            86400 => "1d",
            _ => "1d",
        };

        let range = if limit <= 30 { "1mo" }
            else if limit <= 180 { "6mo" }
            else if limit <= 365 { "1y" }
            else { "5y" };

        let url = format!(
            "https://query1.finance.yahoo.com/v8/finance/chart/{}?interval={}&range={}",
            yahoo_symbol, interval_str, range
        );

        let resp = self.client.get(&url)
            .header("User-Agent", "Mozilla/5.0")
            .send()
            .await
            .context("Failed to fetch Yahoo Finance HK data")?;

        let json: serde_json::Value = resp.json().await?;
        
        let result = json.get("chart")
            .and_then(|c| c.get("result"))
            .and_then(|r| r.get(0));

        let Some(result) = result else {
            return Ok(vec![]);
        };

        let timestamps = result
            .get("timestamp")
            .and_then(|t| t.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_i64()).collect::<Vec<_>>())
            .unwrap_or_default();

        let indicators = result.get("indicators").and_then(|i| i.get("quote")).and_then(|q| q.get(0));
        let Some(indicators) = indicators else {
            return Ok(vec![]);
        };

        let opens = indicators.get("open").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>()).unwrap_or_default();
        let highs = indicators.get("high").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>()).unwrap_or_default();
        let lows = indicators.get("low").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>()).unwrap_or_default();
        let closes = indicators.get("close").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>()).unwrap_or_default();
        let volumes = indicators.get("volume").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>()).unwrap_or_default();

        let mut bars = Vec::new();
        let min_len = timestamps.len().min(opens.len()).min(closes.len());

        for i in 0..min_len {
            if opens.get(i).is_some() && closes.get(i).is_some() {
                bars.push(UnifiedBar::new(
                    timestamps[i] * 1000,
                    symbol,
                    MarketType::HKStock,
                    opens[i],
                    highs.get(i).copied().unwrap_or(opens[i]),
                    lows.get(i).copied().unwrap_or(opens[i]),
                    closes[i],
                    volumes.get(i).copied().unwrap_or(0.0),
                ));
            }
        }

        if limit > 0 && bars.len() > limit {
            bars = bars.into_iter().rev().take(limit).rev().collect();
        }

        Ok(bars)
    }
}
