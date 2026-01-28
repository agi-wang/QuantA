//! A股数据提供者 (基于 AkShare)
//!
//! 实现 DataProvider trait，提供 A股行情数据

use async_trait::async_trait;
use anyhow::Result;
use chrono::{NaiveDate, Utc};

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};
use crate::fetcher::Fetcher;
use crate::models::DailyQuote;

/// A股数据提供者
pub struct AShareProvider {
    fetcher: Fetcher,
}

impl AShareProvider {
    pub fn new() -> Self {
        Self {
            fetcher: Fetcher::new(),
        }
    }

    /// 将 DailyQuote 转换为 UnifiedBar
    fn quote_to_bar(quote: &DailyQuote) -> UnifiedBar {
        let timestamp = quote
            .date
            .and_hms_opt(15, 0, 0) // A股收盘时间 15:00
            .map(|dt| dt.and_utc().timestamp_millis())
            .unwrap_or(0);

        let mut bar = UnifiedBar::new(
            timestamp,
            &quote.code,
            MarketType::AShare,
            quote.open,
            quote.high,
            quote.low,
            quote.close,
            quote.volume,
        );

        bar.quote_volume = quote.turnover;
        bar.change_pct = quote.change_pct;
        bar
    }
}

impl Default for AShareProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DataProvider for AShareProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "akshare".to_string(),
            market_type: MarketType::AShare,
            description: "A股数据 (基于 AkShare)".to_string(),
            requires_auth: false,
            supported_intervals: vec![86400], // 目前仅支持日线
        }
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        let stocks = self.fetcher.fetch_stock_list().await?;
        Ok(stocks.into_iter().map(|s| s.code).collect())
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        _interval: u64, // 目前忽略，仅支持日线
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let quotes = self.fetcher.fetch_daily_quotes(symbol, limit).await?;
        let bars: Vec<UnifiedBar> = quotes.iter().map(Self::quote_to_bar).collect();
        Ok(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn test_quote_to_bar_conversion() {
        let quote = DailyQuote {
            code: "000001.SZ".to_string(),
            date: NaiveDate::from_ymd_opt(2024, 1, 15).unwrap(),
            open: 10.0,
            high: 10.5,
            low: 9.8,
            close: 10.2,
            volume: 1000000.0,
            turnover: Some(10200000.0),
            change_pct: Some(2.0),
        };

        let bar = AShareProvider::quote_to_bar(&quote);

        assert_eq!(bar.symbol, "000001.SZ");
        assert_eq!(bar.market, MarketType::AShare);
        assert_eq!(bar.open, 10.0);
        assert_eq!(bar.close, 10.2);
        assert_eq!(bar.quote_volume, Some(10200000.0));
        assert_eq!(bar.change_pct, Some(2.0));
    }
}
