//! Binance 数据提供者
//!
//! 使用 Binance 公开 API 获取加密货币 K 线数据
//! 无需 API Key，仅访问公开市场数据

use async_trait::async_trait;
use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use reqwest::Client;

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};

/// Binance K 线间隔
#[derive(Debug, Clone, Copy)]
pub enum BinanceInterval {
    Min1,
    Min5,
    Min15,
    Hour1,
    Hour4,
    Day1,
    Week1,
}

impl BinanceInterval {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Min1 => "1m",
            Self::Min5 => "5m",
            Self::Min15 => "15m",
            Self::Hour1 => "1h",
            Self::Hour4 => "4h",
            Self::Day1 => "1d",
            Self::Week1 => "1w",
        }
    }

    pub fn from_seconds(secs: u64) -> Self {
        match secs {
            0..=60 => Self::Min1,
            61..=300 => Self::Min5,
            301..=900 => Self::Min15,
            901..=3600 => Self::Hour1,
            3601..=14400 => Self::Hour4,
            14401..=86400 => Self::Day1,
            _ => Self::Week1,
        }
    }
}

/// Binance 数据提供者
pub struct BinanceProvider {
    client: Client,
    base_url: String,
}

impl BinanceProvider {
    pub fn new() -> Self {
        Self {
            // 避免在部分 macOS / 沙箱环境下读取系统代理配置导致崩溃
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            base_url: "https://api.binance.com".to_string(),
        }
    }

    /// 使用自定义 base URL (用于测试或代理)
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            base_url: base_url.into(),
        }
    }

    /// 获取 K 线数据
    async fn fetch_klines(
        &self,
        symbol: &str,
        interval: BinanceInterval,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        // Binance 使用无斜杠的交易对格式: BTCUSDT
        let symbol_clean = symbol.replace("/", "").to_uppercase();
        
        let url = format!(
            "{}/api/v3/klines?symbol={}&interval={}&limit={}",
            self.base_url,
            symbol_clean,
            interval.as_str(),
            limit.min(1000) // Binance 最大 1000
        );

        let resp = self.client.get(&url).send().await?;
        
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Binance API error {}: {}", status, body));
        }

        let data: Vec<Vec<serde_json::Value>> = resp.json().await?;
        
        let mut bars = Vec::with_capacity(data.len());
        for kline in data {
            // Binance kline 格式:
            // [open_time, open, high, low, close, volume, close_time, 
            //  quote_volume, trades, taker_buy_base, taker_buy_quote, ignore]
            if kline.len() < 12 {
                continue;
            }

            let timestamp = kline[0].as_i64().unwrap_or(0);
            let open = kline[1].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let high = kline[2].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let low = kline[3].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let close = kline[4].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let volume = kline[5].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let quote_volume = kline[7].as_str().and_then(|s| s.parse().ok());
            let trades = kline[8].as_u64();

            let mut bar = UnifiedBar::new(
                timestamp,
                symbol,
                MarketType::CryptoCEX,
                open, high, low, close, volume,
            );
            bar.quote_volume = quote_volume;
            bar.trades = trades;

            bars.push(bar);
        }

        Ok(bars)
    }

    /// 获取交易对列表
    async fn fetch_symbols(&self) -> Result<Vec<String>> {
        let url = format!("{}/api/v3/exchangeInfo", self.base_url);
        
        let resp = self.client.get(&url).send().await?;
        let data: serde_json::Value = resp.json().await?;

        let mut symbols = Vec::new();
        if let Some(arr) = data.get("symbols").and_then(|v| v.as_array()) {
            for item in arr {
                if let (Some(base), Some(quote), Some(status)) = (
                    item.get("baseAsset").and_then(|v| v.as_str()),
                    item.get("quoteAsset").and_then(|v| v.as_str()),
                    item.get("status").and_then(|v| v.as_str()),
                ) {
                    if status == "TRADING" {
                        symbols.push(format!("{}/{}", base, quote));
                    }
                }
            }
        }

        Ok(symbols)
    }
}

impl Default for BinanceProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DataProvider for BinanceProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "binance".to_string(),
            market_type: MarketType::CryptoCEX,
            description: "Binance 加密货币交易所".to_string(),
            requires_auth: false,
            supported_intervals: vec![60, 300, 900, 3600, 14400, 86400, 604800],
        }
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        self.fetch_symbols().await
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let interval = BinanceInterval::from_seconds(interval);
        self.fetch_klines(symbol, interval, limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interval_conversion() {
        assert_eq!(BinanceInterval::from_seconds(60).as_str(), "1m");
        assert_eq!(BinanceInterval::from_seconds(300).as_str(), "5m");
        assert_eq!(BinanceInterval::from_seconds(3600).as_str(), "1h");
        assert_eq!(BinanceInterval::from_seconds(86400).as_str(), "1d");
    }

    #[test]
    fn test_provider_info() {
        let provider = BinanceProvider::new();
        let info = provider.info();
        
        assert_eq!(info.name, "binance");
        assert_eq!(info.market_type, MarketType::CryptoCEX);
        assert!(!info.requires_auth);
    }
}
