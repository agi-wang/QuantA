//! OKX 数据提供者
//!
//! 使用 OKX 公开 API 获取加密货币 K 线数据

use async_trait::async_trait;
use anyhow::{Result, anyhow};
use reqwest::Client;

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};

/// OKX 数据提供者
pub struct OkxProvider {
    client: Client,
    base_url: String,
}

impl OkxProvider {
    pub fn new() -> Self {
        Self {
            // 在部分 macOS / 沙箱环境下，reqwest 默认读取系统代理配置可能触发崩溃；
            // 这里显式关闭 proxy 自动发现，保证 provider 构造稳定。
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            base_url: "https://www.okx.com".to_string(),
        }
    }

    /// 将秒数转换为 OKX 间隔格式
    fn interval_str(secs: u64) -> &'static str {
        match secs {
            0..=60 => "1m",
            61..=300 => "5m",
            301..=900 => "15m",
            901..=3600 => "1H",
            3601..=14400 => "4H",
            14401..=86400 => "1D",
            _ => "1W",
        }
    }

    /// OKX 交易对格式: BTC-USDT
    fn format_symbol(symbol: &str) -> String {
        symbol.replace("/", "-").to_uppercase()
    }
}

impl Default for OkxProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DataProvider for OkxProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "okx".to_string(),
            market_type: MarketType::CryptoCEX,
            description: "OKX 加密货币交易所".to_string(),
            requires_auth: false,
            supported_intervals: vec![60, 300, 900, 3600, 14400, 86400, 604800],
        }
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        let url = format!("{}/api/v5/public/instruments?instType=SPOT", self.base_url);
        
        let resp = self.client.get(&url).send().await?;
        let data: serde_json::Value = resp.json().await?;

        let mut symbols = Vec::new();
        if let Some(arr) = data.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(inst_id) = item.get("instId").and_then(|v| v.as_str()) {
                    // OKX 格式: BTC-USDT -> BTC/USDT
                    let symbol = inst_id.replace("-", "/");
                    symbols.push(symbol);
                }
            }
        }

        Ok(symbols)
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let inst_id = Self::format_symbol(symbol);
        let bar = Self::interval_str(interval);
        
        let url = format!(
            "{}/api/v5/market/candles?instId={}&bar={}&limit={}",
            self.base_url,
            inst_id,
            bar,
            limit.min(300) // OKX 最大 300
        );

        let resp = self.client.get(&url).send().await?;
        let data: serde_json::Value = resp.json().await?;

        if data.get("code").and_then(|v| v.as_str()) != Some("0") {
            let msg = data.get("msg").and_then(|v| v.as_str()).unwrap_or("Unknown error");
            return Err(anyhow!("OKX API error: {}", msg));
        }

        let mut bars = Vec::new();
        if let Some(arr) = data.get("data").and_then(|v| v.as_array()) {
            for kline in arr {
                if let Some(arr) = kline.as_array() {
                    // OKX 格式: [ts, o, h, l, c, vol, volCcy, volCcyQuote, confirm]
                    if arr.len() < 6 {
                        continue;
                    }

                    let timestamp = arr[0].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let open = arr[1].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let high = arr[2].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let low = arr[3].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let close = arr[4].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let volume = arr[5].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let quote_volume = arr.get(7).and_then(|v| v.as_str()).and_then(|s| s.parse().ok());

                    let mut bar = UnifiedBar::new(
                        timestamp,
                        symbol,
                        MarketType::CryptoCEX,
                        open, high, low, close, volume,
                    );
                    bar.quote_volume = quote_volume;

                    bars.push(bar);
                }
            }
        }

        // OKX 返回数据是倒序的，需要反转
        bars.reverse();
        Ok(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_symbol_format() {
        assert_eq!(OkxProvider::format_symbol("BTC/USDT"), "BTC-USDT");
        assert_eq!(OkxProvider::format_symbol("eth/usdc"), "ETH-USDC");
    }

    #[test]
    fn test_provider_info() {
        let provider = OkxProvider::new();
        let info = provider.info();
        
        assert_eq!(info.name, "okx");
        assert_eq!(info.market_type, MarketType::CryptoCEX);
    }
}
