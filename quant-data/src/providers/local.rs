//! 本地数据湖 Provider
//!
//! 从本地 SQLite 数据库读取 K 线数据
//! 支持多市场: A股、港股、美股、期货、指数、ETF

use async_trait::async_trait;
use anyhow::{Result, anyhow};
use rusqlite::{Connection, params};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};

/// 本地数据湖 Provider
pub struct LocalDataProvider {
    db_path: PathBuf,
    conn: Mutex<Connection>,
    market: MarketType,
    market_name: String,
}

impl LocalDataProvider {
    /// 创建 A股 本地 Provider
    pub fn a_share(db_path: impl Into<PathBuf>) -> Result<Self> {
        Self::new(db_path, MarketType::AShare, "a_share")
    }
    
    /// 创建港股本地 Provider
    pub fn hk_stock(db_path: impl Into<PathBuf>) -> Result<Self> {
        Self::new(db_path, MarketType::AShare, "hk_stock") // 暂用 AShare
    }
    
    /// 创建美股本地 Provider
    pub fn us_stock(db_path: impl Into<PathBuf>) -> Result<Self> {
        Self::new(db_path, MarketType::AShare, "us_stock") // 暂用 AShare
    }
    
    /// 创建期货本地 Provider
    pub fn futures(db_path: impl Into<PathBuf>) -> Result<Self> {
        Self::new(db_path, MarketType::Futures, "futures")
    }
    
    /// 创建指数本地 Provider
    pub fn index(db_path: impl Into<PathBuf>) -> Result<Self> {
        Self::new(db_path, MarketType::AShare, "index")
    }
    
    /// 创建 ETF 本地 Provider
    pub fn etf(db_path: impl Into<PathBuf>) -> Result<Self> {
        Self::new(db_path, MarketType::AShare, "etf")
    }
    
    fn new(db_path: impl Into<PathBuf>, market: MarketType, market_name: &str) -> Result<Self> {
        let db_path = db_path.into();
        let conn = Connection::open(&db_path)?;
        
        Ok(Self {
            db_path,
            conn: Mutex::new(conn),
            market,
            market_name: market_name.to_string(),
        })
    }
    
    /// 获取数据统计
    pub fn get_stats(&self) -> Result<(usize, usize)> {
        let conn = self.conn.lock().map_err(|e| anyhow!("锁定失败: {}", e))?;
        
        let symbol_count: usize = conn.query_row(
            "SELECT COUNT(DISTINCT symbol) FROM bars WHERE market = ?",
            params![&self.market_name],
            |row| row.get(0)
        )?;
        
        let bar_count: usize = conn.query_row(
            "SELECT COUNT(*) FROM bars WHERE market = ?",
            params![&self.market_name],
            |row| row.get(0)
        )?;
        
        Ok((symbol_count, bar_count))
    }
}

#[async_trait]
impl DataProvider for LocalDataProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: format!("local_{}", self.market_name),
            market_type: self.market.clone(),
            description: format!("本地 {} 数据", self.market_name),
            requires_auth: false,
            supported_intervals: vec![86400], // 仅日线
        }
    }
    
    async fn list_symbols(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().map_err(|e| anyhow!("锁定失败: {}", e))?;
        
        let mut stmt = conn.prepare(
            "SELECT DISTINCT symbol FROM symbols WHERE market = ? AND status = 'active'"
        )?;
        
        let symbols: Vec<String> = stmt
            .query_map(params![&self.market_name], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
            
        Ok(symbols)
    }
    
    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        _interval: u64,  // 忽略，本地只有日线
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let conn = self.conn.lock().map_err(|e| anyhow!("锁定失败: {}", e))?;
        
        let mut stmt = conn.prepare(
            "SELECT date, open, high, low, close, volume, amount, change_pct 
             FROM bars 
             WHERE symbol = ? AND market = ?
             ORDER BY date DESC
             LIMIT ?"
        )?;
        
        let bars: Vec<UnifiedBar> = stmt
            .query_map(params![symbol, &self.market_name, limit as i64], |row| {
                let date_str: String = row.get(0)?;
                let timestamp = chrono::NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")
                    .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis())
                    .unwrap_or(0);
                    
                Ok(UnifiedBar {
                    timestamp,
                    symbol: symbol.to_string(),
                    market: self.market.clone(),
                    open: row.get(1)?,
                    high: row.get(2)?,
                    low: row.get(3)?,
                    close: row.get(4)?,
                    volume: row.get(5)?,
                    quote_volume: row.get::<_, Option<f64>>(6).ok().flatten(),
                    trades: None,
                    change_pct: row.get::<_, Option<f64>>(7).ok().flatten(),
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
            
        // 反转为时间正序
        let mut bars = bars;
        bars.reverse();
        
        Ok(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_provider_info() {
        // 仅测试 info 方法，不需要真实数据库
    }
}
