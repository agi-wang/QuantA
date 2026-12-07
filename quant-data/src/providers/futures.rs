//! 期货数据提供者 (基于 AkShare)
//!
//! 支持商品期货、股指期货等

use async_trait::async_trait;
use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::process::Command;

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};

/// 期货合约信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FuturesContract {
    /// 合约代码 (如 "AU2412", "IF2401")
    pub symbol: String,
    /// 合约名称
    pub name: String,
    /// 交易所 (SHFE, DCE, CZCE, CFFEX, INE)
    pub exchange: String,
    /// 是否为主力合约
    pub is_main: bool,
}

/// 期货数据提供者
pub struct FuturesProvider {
    python_script: String,
    python_path: String,
}

impl FuturesProvider {
    pub fn new() -> Self {
        Self {
            python_script: "scripts/futures_fetcher.py".to_string(),
            // 复用 Fetcher 的跨平台 Python 探测 (Windows 上 "python3" 不存在)
            python_path: crate::fetcher::Fetcher::find_python_path(),
        }
    }

    /// 调用 Python 脚本获取数据
    fn call_python(&self, args: &[&str]) -> Result<serde_json::Value> {
        let output = Command::new(&self.python_path)
            .arg(&self.python_script)
            .args(args)
            .output()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("Python script failed: {}", stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let json: serde_json::Value = serde_json::from_str(&stdout)?;

        if let Some(false) = json.get("success").and_then(|v| v.as_bool()) {
            let error = json.get("error").and_then(|v| v.as_str()).unwrap_or("Unknown error");
            return Err(anyhow!("API error: {}", error));
        }

        Ok(json)
    }

    /// 解析 K 线数据
    fn parse_bars(&self, data: &serde_json::Value, symbol: &str) -> Vec<UnifiedBar> {
        let mut bars = Vec::new();

        if let Some(arr) = data.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                if let (Some(date), Some(open), Some(high), Some(low), Some(close), Some(volume)) = (
                    item.get("date").and_then(|v| v.as_str()),
                    item.get("open").and_then(|v| v.as_f64()),
                    item.get("high").and_then(|v| v.as_f64()),
                    item.get("low").and_then(|v| v.as_f64()),
                    item.get("close").and_then(|v| v.as_f64()),
                    item.get("volume").and_then(|v| v.as_f64()),
                ) {
                    // 解析日期为时间戳
                    let timestamp = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                        .ok()
                        .and_then(|d| d.and_hms_opt(15, 0, 0))
                        .map(|dt| dt.and_utc().timestamp_millis())
                        .unwrap_or(0);

                    let mut bar = UnifiedBar::new(
                        timestamp,
                        symbol,
                        MarketType::Futures,
                        open, high, low, close, volume,
                    );

                    // 可选字段
                    bar.quote_volume = item.get("amount").and_then(|v| v.as_f64());
                    bar.change_pct = item.get("change_pct").and_then(|v| v.as_f64());

                    bars.push(bar);
                }
            }
        }

        bars
    }
}

impl Default for FuturesProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DataProvider for FuturesProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "akshare_futures".to_string(),
            market_type: MarketType::Futures,
            description: "中国期货数据 (商品/股指期货)".to_string(),
            requires_auth: false,
            supported_intervals: vec![86400], // 日线
        }
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        let json = self.call_python(&["list_main"])?;
        
        let mut symbols = Vec::new();
        if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(symbol) = item.get("symbol").and_then(|v| v.as_str()) {
                    symbols.push(symbol.to_string());
                }
            }
        }
        
        Ok(symbols)
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        _interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let json = self.call_python(&["daily", symbol, &limit.to_string()])?;
        Ok(self.parse_bars(&json, symbol))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_futures_provider_info() {
        let provider = FuturesProvider::new();
        let info = provider.info();
        
        assert_eq!(info.name, "akshare_futures");
        assert_eq!(info.market_type, MarketType::Futures);
    }
}
