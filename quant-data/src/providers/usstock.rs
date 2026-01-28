//! 美股数据提供者 (Yahoo Finance API)

use async_trait::async_trait;
use anyhow::{Result, Context};
use crate::traits::{DataProvider, ProviderInfo, MarketType, UnifiedBar};

/// 美股数据提供者
pub struct USStockProvider {
    client: reqwest::Client,
}

impl USStockProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
        }
    }
}

impl Default for USStockProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DataProvider for USStockProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "yahoo_finance".to_string(),
            market_type: MarketType::USStock,
            description: "Yahoo Finance 美股数据".to_string(),
            requires_auth: false,
            supported_intervals: vec![86400, 3600, 60], // 日/小时/分钟
        }
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        // 常用美股列表
        Ok(vec![
            "AAPL", "MSFT", "GOOGL", "AMZN", "NVDA", "META", "TSLA", 
            "BRK-B", "JPM", "V", "UNH", "MA", "HD", "PG", "JNJ",
            "XOM", "CVX", "BAC", "ABBV", "PFE", "COST", "KO", "PEP",
            "AVGO", "MRK", "TMO", "CSCO", "ACN", "MCD", "ABT",
        ].into_iter().map(|s| s.to_string()).collect())
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let interval_str = match interval {
            60 => "1m",
            300 => "5m",
            900 => "15m",
            3600 => "1h",
            86400 => "1d",
            _ => "1d",
        };

        // Yahoo Finance v8 API
        let range = if limit <= 5 { "5d" } 
            else if limit <= 30 { "1mo" }
            else if limit <= 180 { "6mo" }
            else if limit <= 365 { "1y" }
            else if limit <= 730 { "2y" }
            else { "5y" };

        let url = format!(
            "https://query1.finance.yahoo.com/v8/finance/chart/{}?interval={}&range={}",
            symbol, interval_str, range
        );

        let resp = self.client.get(&url)
            .header("User-Agent", "Mozilla/5.0")
            .send()
            .await
            .context("Failed to fetch Yahoo Finance data")?;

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
                    timestamps[i] * 1000, // 转换为毫秒
                    symbol,
                    MarketType::USStock,
                    opens[i],
                    highs.get(i).copied().unwrap_or(opens[i]),
                    lows.get(i).copied().unwrap_or(opens[i]),
                    closes[i],
                    volumes.get(i).copied().unwrap_or(0.0),
                ));
            }
        }

        // 限制返回数量
        if limit > 0 && bars.len() > limit {
            bars = bars.into_iter().rev().take(limit).rev().collect();
        }

        Ok(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_list_symbols() {
        let provider = USStockProvider::new();
        let symbols = provider.list_symbols().await.unwrap();
        assert!(symbols.contains(&"AAPL".to_string()));
        assert!(symbols.contains(&"TSLA".to_string()));
    }
}
