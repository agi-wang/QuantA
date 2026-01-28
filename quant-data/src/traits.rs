//! 统一多市场数据抽象层
//! 
//! 基于 CCXT 风格的数据格式，支持 A股、期货、CEX、DEX 等多市场

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use anyhow::Result;

/// 市场类型枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MarketType {
    /// A股 (沪深)
    AShare,
    /// 港股 (HK)
    HKStock,
    /// 美股 (US)
    USStock,
    /// 期货 (商品/股指)
    Futures,
    /// 中心化加密货币交易所 (Binance, OKX, Bybit)
    CryptoCEX,
    /// 去中心化交易所 (Uniswap, dYdX, GMX)
    CryptoDEX,
}

impl MarketType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MarketType::AShare => "a_share",
            MarketType::HKStock => "hk_stock",
            MarketType::USStock => "us_stock",
            MarketType::Futures => "futures",
            MarketType::CryptoCEX => "crypto_cex",
            MarketType::CryptoDEX => "crypto_dex",
        }
    }
    
    /// 是否为股票市场
    pub fn is_stock(&self) -> bool {
        matches!(self, MarketType::AShare | MarketType::HKStock | MarketType::USStock)
    }
}

/// 统一 K 线数据结构 (CCXT 风格)
/// 
/// 所有市场的行情数据统一转换为此格式
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedBar {
    /// Unix 毫秒时间戳 (UTC)
    pub timestamp: i64,
    /// 交易对/代码 (如 "BTC/USDT", "000001.SZ", "AU2412")
    pub symbol: String,
    /// 市场类型
    pub market: MarketType,
    /// 开盘价
    pub open: f64,
    /// 最高价
    pub high: f64,
    /// 最低价
    pub low: f64,
    /// 收盘价
    pub close: f64,
    /// 成交量 (股/手/币)
    pub volume: f64,
    /// 成交额 (可选，部分市场提供)
    pub quote_volume: Option<f64>,
    /// 成交笔数 (可选)
    pub trades: Option<u64>,
    /// 涨跌幅 (可选，百分比)
    pub change_pct: Option<f64>,
}

impl UnifiedBar {
    /// 创建新的 K 线数据
    pub fn new(
        timestamp: i64,
        symbol: impl Into<String>,
        market: MarketType,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
        volume: f64,
    ) -> Self {
        Self {
            timestamp,
            symbol: symbol.into(),
            market,
            open,
            high,
            low,
            close,
            volume,
            quote_volume: None,
            trades: None,
            change_pct: None,
        }
    }

    /// 获取 OHLCV 元组
    pub fn ohlcv(&self) -> (f64, f64, f64, f64, f64) {
        (self.open, self.high, self.low, self.close, self.volume)
    }

    /// 计算涨跌幅 (相对于给定的前收盘价)
    pub fn calc_change_pct(&self, prev_close: f64) -> f64 {
        if prev_close == 0.0 {
            0.0
        } else {
            (self.close - prev_close) / prev_close * 100.0
        }
    }
}

/// 数据提供者信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    /// 提供者名称 (如 "akshare", "binance", "okx")
    pub name: String,
    /// 支持的市场类型
    pub market_type: MarketType,
    /// 描述
    pub description: String,
    /// 是否需要 API Key
    pub requires_auth: bool,
    /// 支持的时间粒度 (秒)
    pub supported_intervals: Vec<u64>,
}

/// 数据提供者 Trait
/// 
/// 所有数据源 (AkShare, Binance, OKX 等) 需实现此 Trait
#[async_trait]
pub trait DataProvider: Send + Sync {
    /// 获取提供者信息
    fn info(&self) -> ProviderInfo;

    /// 获取可用的交易对/代码列表
    async fn list_symbols(&self) -> Result<Vec<String>>;

    /// 获取 K 线数据
    /// 
    /// # 参数
    /// - `symbol`: 交易对/代码
    /// - `interval`: 时间粒度 (秒，如 60=1分钟, 86400=日线)
    /// - `limit`: 返回数量限制
    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>>;

    /// 获取最新价格
    async fn fetch_ticker(&self, symbol: &str) -> Result<Option<f64>> {
        // 默认实现：取最新 K 线的收盘价
        let bars = self.fetch_ohlcv(symbol, 86400, 1).await?;
        Ok(bars.last().map(|b| b.close))
    }
}

/// 提供者注册表
/// 
/// 管理多个数据提供者，支持按市场类型或名称查询
pub struct ProviderRegistry {
    providers: Vec<Box<dyn DataProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self { providers: vec![] }
    }

    /// 注册一个数据提供者
    pub fn register(&mut self, provider: Box<dyn DataProvider>) {
        self.providers.push(provider);
    }

    /// 获取所有提供者信息
    pub fn list_providers(&self) -> Vec<ProviderInfo> {
        self.providers.iter().map(|p| p.info()).collect()
    }

    /// 按市场类型查找提供者
    pub fn find_by_market(&self, market: MarketType) -> Option<&dyn DataProvider> {
        self.providers
            .iter()
            .find(|p| p.info().market_type == market)
            .map(|p| p.as_ref())
    }

    /// 按名称查找提供者
    pub fn find_by_name(&self, name: &str) -> Option<&dyn DataProvider> {
        self.providers
            .iter()
            .find(|p| p.info().name == name)
            .map(|p| p.as_ref())
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unified_bar_creation() {
        let bar = UnifiedBar::new(
            1704067200000, // 2024-01-01 00:00:00 UTC
            "000001.SZ",
            MarketType::AShare,
            10.0, 10.5, 9.8, 10.2, 1000000.0,
        );
        
        assert_eq!(bar.symbol, "000001.SZ");
        assert_eq!(bar.market, MarketType::AShare);
        assert_eq!(bar.ohlcv(), (10.0, 10.5, 9.8, 10.2, 1000000.0));
    }

    #[test]
    fn test_change_pct_calculation() {
        let bar = UnifiedBar::new(
            1704067200000,
            "BTC/USDT",
            MarketType::CryptoCEX,
            42000.0, 43000.0, 41500.0, 42500.0, 100.0,
        );
        
        let change = bar.calc_change_pct(42000.0);
        assert!((change - 1.19).abs() < 0.01); // ~1.19%
    }

    #[test]
    fn test_market_type_as_str() {
        assert_eq!(MarketType::AShare.as_str(), "a_share");
        assert_eq!(MarketType::CryptoCEX.as_str(), "crypto_cex");
    }
}
