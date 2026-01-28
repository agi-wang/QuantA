//! 高性能数据湖访问层
//!
//! 直接读取 quant_lake.db (52.5M bars) 进行批量操作
//! 绕过 subprocess Python 桥接，实现 10x 性能提升

use anyhow::{Result, Context};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::models::{DailyQuote, IntradayBar};

/// 标的元数据
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Symbol {
    pub symbol: String,
    pub market: String,
    pub name: Option<String>,
    pub sector: Option<String>,
}

/// 数据湖连接 (quant_lake.db)
pub struct DataLake {
    conn: Arc<Mutex<Connection>>,
}

impl DataLake {
    /// 打开数据湖连接（只读优化，默认）
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        Self::open_readonly(path)
    }

    /// 打开数据湖连接（只读）
    pub fn open_readonly<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path.as_ref())
            .with_context(|| format!("无法打开数据湖: {:?}", path.as_ref()))?;
        
        // 启用只读优化
        conn.execute_batch(
            "PRAGMA query_only = ON;
             PRAGMA cache_size = -128000;
             PRAGMA mmap_size = 536870912;
             PRAGMA temp_store = MEMORY;"
        )?;
        
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// 打开数据湖连接（读写，用于增量更新）
    pub fn open_readwrite<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path.as_ref())
            .with_context(|| format!("无法打开数据湖: {:?}", path.as_ref()))?;

        // 写入优化
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA cache_size=-64000;
             PRAGMA mmap_size=268435456;
             PRAGMA temp_store=MEMORY;"
        )?;

        // 兼容老库：按需创建 intraday 表（分钟/小时K）
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS intraday_bars (
                market TEXT NOT NULL,
                symbol TEXT NOT NULL,
                interval_min INTEGER NOT NULL,
                datetime TEXT NOT NULL,
                open REAL NOT NULL,
                high REAL NOT NULL,
                low REAL NOT NULL,
                close REAL NOT NULL,
                volume REAL NOT NULL,
                amount REAL,
                PRIMARY KEY (market, symbol, interval_min, datetime)
            );
            CREATE INDEX IF NOT EXISTS idx_intraday_symbol_market_interval_dt
                ON intraday_bars(symbol, market, interval_min, datetime);"
        )?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// 获取指定市场的活跃标的列表
    pub fn list_symbols(&self, market: &str) -> Result<Vec<Symbol>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT symbol, market, name, sector 
             FROM symbols 
             WHERE market = ?1 AND status = 'active'
             ORDER BY symbol"
        )?;
        
        let rows = stmt.query_map(params![market], |row| {
            Ok(Symbol {
                symbol: row.get(0)?,
                market: row.get(1)?,
                name: row.get(2)?,
                sector: row.get(3)?,
            })
        })?;
        
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// 获取所有活跃标的 (忽略市场)
    pub fn list_all_symbols(&self) -> Result<Vec<Symbol>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT symbol, market, name, sector 
             FROM symbols 
             WHERE status = 'active'
             ORDER BY market, symbol"
        )?;
        
        let rows = stmt.query_map([], |row| {
            Ok(Symbol {
                symbol: row.get(0)?,
                market: row.get(1)?,
                name: row.get(2)?,
                sector: row.get(3)?,
            })
        })?;
        
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// 获取单个标的的 K 线数据（指定市场，按日期正序）
    pub fn get_quotes_market(&self, market: &str, symbol: &str, limit: usize) -> Result<Vec<DailyQuote>> {
        let conn = self.conn.lock().unwrap();
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT symbol, date, open, high, low, close, volume, amount, change_pct
             FROM bars
             WHERE symbol = ?1 AND market = ?2
             ORDER BY date DESC
             LIMIT ?3"
        )?;

        let rows = stmt.query_map(params![symbol, market, limit_i64], |row| {
            Ok(DailyQuote {
                code: row.get(0)?,
                date: row.get::<_, String>(1)?.parse().unwrap_or_default(),
                open: row.get(2)?,
                high: row.get(3)?,
                low: row.get(4)?,
                close: row.get(5)?,
                volume: row.get(6)?,
                turnover: row.get::<_, Option<f64>>(7)?,
                change_pct: row.get::<_, Option<f64>>(8)?,
            })
        })?;

        let mut quotes: Vec<DailyQuote> = rows.filter_map(|r| r.ok()).collect();
        quotes.reverse();
        Ok(quotes)
    }

    /// 获取单个标的的 K 线数据（按日期区间，指定市场）
    pub fn get_quotes_range_market(
        &self,
        market: &str,
        symbol: &str,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<DailyQuote>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT symbol, date, open, high, low, close, volume, amount, change_pct
             FROM bars
             WHERE symbol = ?1 AND market = ?2 AND date >= ?3 AND date <= ?4
             ORDER BY date"
        )?;

        let rows = stmt.query_map(params![symbol, market, start_date, end_date], |row| {
            Ok(DailyQuote {
                code: row.get(0)?,
                date: row.get::<_, String>(1)?.parse().unwrap_or_default(),
                open: row.get(2)?,
                high: row.get(3)?,
                low: row.get(4)?,
                close: row.get(5)?,
                volume: row.get(6)?,
                turnover: row.get::<_, Option<f64>>(7)?,
                change_pct: row.get::<_, Option<f64>>(8)?,
            })
        })?;

        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// 获取单个标的在数据湖中的最新日期（YYYY-MM-DD）
    pub fn latest_date_market(&self, market: &str, symbol: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let latest: Option<String> = conn
            .query_row(
                "SELECT MAX(date) FROM bars WHERE symbol = ?1 AND market = ?2",
                params![symbol, market],
                |row| row.get(0),
            )
            .ok();
        Ok(latest)
    }

    /// 获取单个标的的 intraday K 线（按 datetime 正序）
    pub fn get_intraday_market(
        &self,
        market: &str,
        symbol: &str,
        interval_min: u32,
        limit: usize,
    ) -> Result<Vec<IntradayBar>> {
        let conn = self.conn.lock().unwrap();
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT symbol, datetime, interval_min, open, high, low, close, volume, amount
             FROM intraday_bars
             WHERE symbol = ?1 AND market = ?2 AND interval_min = ?3
             ORDER BY datetime DESC
             LIMIT ?4",
        )?;

        let rows = stmt.query_map(params![symbol, market, interval_min as i64, limit_i64], |row| {
            Ok(IntradayBar {
                code: row.get(0)?,
                datetime: row.get::<_, String>(1)?.parse().unwrap_or_else(|_| {
                    chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap()
                }),
                interval_min: row.get::<_, i64>(2)? as u32,
                open: row.get(3)?,
                high: row.get(4)?,
                low: row.get(5)?,
                close: row.get(6)?,
                volume: row.get(7)?,
                turnover: row.get::<_, Option<f64>>(8)?,
            })
        })?;

        let mut bars: Vec<IntradayBar> = rows.filter_map(|r| r.ok()).collect();
        bars.reverse();
        Ok(bars)
    }

    /// 获取 intraday 数据（按 datetime 区间，正序）
    pub fn get_intraday_range_market(
        &self,
        market: &str,
        symbol: &str,
        interval_min: u32,
        start_dt: &str,
        end_dt: &str,
    ) -> Result<Vec<IntradayBar>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT symbol, datetime, interval_min, open, high, low, close, volume, amount
             FROM intraday_bars
             WHERE symbol = ?1 AND market = ?2 AND interval_min = ?3
               AND datetime >= ?4 AND datetime <= ?5
             ORDER BY datetime",
        )?;

        let rows = stmt.query_map(
            params![symbol, market, interval_min as i64, start_dt, end_dt],
            |row| {
                Ok(IntradayBar {
                    code: row.get(0)?,
                    datetime: row.get::<_, String>(1)?.parse().unwrap_or_else(|_| {
                        chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap()
                    }),
                    interval_min: row.get::<_, i64>(2)? as u32,
                    open: row.get(3)?,
                    high: row.get(4)?,
                    low: row.get(5)?,
                    close: row.get(6)?,
                    volume: row.get(7)?,
                    turnover: row.get::<_, Option<f64>>(8)?,
                })
            },
        )?;

        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// 获取 intraday 在数据湖中的最新 datetime（YYYY-MM-DD HH:MM:SS）
    pub fn latest_datetime_market(
        &self,
        market: &str,
        symbol: &str,
        interval_min: u32,
    ) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let latest: Option<String> = conn
            .query_row(
                "SELECT MAX(datetime) FROM intraday_bars WHERE symbol = ?1 AND market = ?2 AND interval_min = ?3",
                params![symbol, market, interval_min as i64],
                |row| row.get(0),
            )
            .ok();
        Ok(latest)
    }

    /// 批量获取多个标的的 K 线数据 (核心优化方法)
    ///
    /// 使用单次 SQL 查询获取多个标的的历史数据，
    /// 避免 N 次 subprocess 调用
    pub fn get_quotes_batch(
        &self, 
        symbols: &[&str], 
        limit_per_symbol: usize
    ) -> Result<HashMap<String, Vec<DailyQuote>>> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }

        let conn = self.conn.lock().unwrap();
        
        // 构建 IN 子句的占位符
        let placeholders: Vec<String> = symbols.iter().enumerate()
            .map(|(i, _)| format!("?{}", i + 1))
            .collect();
        let in_clause = placeholders.join(",");
        
        // 使用窗口函数获取每个 symbol 的最近 N 条记录
        let sql = format!(
            "WITH ranked AS (
                SELECT 
                    symbol, date, open, high, low, close, volume, amount, change_pct,
                    ROW_NUMBER() OVER (PARTITION BY symbol ORDER BY date DESC) as rn
                FROM bars
                WHERE symbol IN ({})
            )
            SELECT symbol, date, open, high, low, close, volume, amount, change_pct
            FROM ranked
            WHERE rn <= ?{}
            ORDER BY symbol, date",
            in_clause,
            symbols.len() + 1
        );
        
        let mut stmt = conn.prepare(&sql)?;
        
        // 构建参数列表
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = symbols
            .iter()
            .map(|s| Box::new(s.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params_vec.push(Box::new(limit_per_symbol as i64));
        
        let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter()
            .map(|p| p.as_ref())
            .collect();
        
        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?,
                DailyQuote {
                    code: row.get(0)?,
                    date: row.get::<_, String>(1)?.parse().unwrap_or_default(),
                    open: row.get(2)?,
                    high: row.get(3)?,
                    low: row.get(4)?,
                    close: row.get(5)?,
                    volume: row.get(6)?,
                    turnover: row.get::<_, Option<f64>>(7)?,
                    change_pct: row.get::<_, Option<f64>>(8)?,
                }
            ))
        })?;
        
        // 按 symbol 分组
        let mut result: HashMap<String, Vec<DailyQuote>> = HashMap::new();
        for row in rows.filter_map(|r| r.ok()) {
            result.entry(row.0).or_insert_with(Vec::new).push(row.1);
        }
        
        // 确保每个 symbol 的数据按日期正序排列
        for quotes in result.values_mut() {
            quotes.sort_by(|a, b| a.date.cmp(&b.date));
        }
        
        Ok(result)
    }

    /// 批量获取多个标的的 K 线数据（指定市场）
    pub fn get_quotes_batch_market(
        &self,
        market: &str,
        symbols: &[&str],
        limit_per_symbol: usize,
    ) -> Result<HashMap<String, Vec<DailyQuote>>> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }

        let conn = self.conn.lock().unwrap();

        let placeholders: Vec<String> = symbols
            .iter()
            .enumerate()
            .map(|(i, _)| format!("?{}", i + 1))
            .collect();
        let in_clause = placeholders.join(",");

        let sql = format!(
            "WITH ranked AS (
                SELECT
                    symbol, date, open, high, low, close, volume, amount, change_pct,
                    ROW_NUMBER() OVER (PARTITION BY symbol ORDER BY date DESC) as rn
                FROM bars
                WHERE market = ?{} AND symbol IN ({})
            )
            SELECT symbol, date, open, high, low, close, volume, amount, change_pct
            FROM ranked
            WHERE rn <= ?{}
            ORDER BY symbol, date",
            symbols.len() + 1,
            in_clause,
            symbols.len() + 2
        );

        let mut stmt = conn.prepare(&sql)?;

        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = symbols
            .iter()
            .map(|s| Box::new(s.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params_vec.push(Box::new(market.to_string()));
        params_vec.push(Box::new(limit_per_symbol as i64));

        let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?,
                DailyQuote {
                    code: row.get(0)?,
                    date: row.get::<_, String>(1)?.parse().unwrap_or_default(),
                    open: row.get(2)?,
                    high: row.get(3)?,
                    low: row.get(4)?,
                    close: row.get(5)?,
                    volume: row.get(6)?,
                    turnover: row.get::<_, Option<f64>>(7)?,
                    change_pct: row.get::<_, Option<f64>>(8)?,
                },
            ))
        })?;

        let mut result: HashMap<String, Vec<DailyQuote>> = HashMap::new();
        for row in rows.filter_map(|r| r.ok()) {
            result.entry(row.0).or_insert_with(Vec::new).push(row.1);
        }

        Ok(result)
    }

    /// 获取单个标的的 K 线数据 (保留兼容性)
    pub fn get_quotes(&self, symbol: &str, limit: usize) -> Result<Vec<DailyQuote>> {
        let conn = self.conn.lock().unwrap();
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT symbol, date, open, high, low, close, volume, amount, change_pct
             FROM bars
             WHERE symbol = ?1
             ORDER BY date DESC
             LIMIT ?2"
        )?;
        
        let rows = stmt.query_map(params![symbol, limit_i64], |row| {
            Ok(DailyQuote {
                code: row.get(0)?,
                date: row.get::<_, String>(1)?.parse().unwrap_or_default(),
                open: row.get(2)?,
                high: row.get(3)?,
                low: row.get(4)?,
                close: row.get(5)?,
                volume: row.get(6)?,
                turnover: row.get::<_, Option<f64>>(7)?,
                change_pct: row.get::<_, Option<f64>>(8)?,
            })
        })?;
        
        let mut quotes: Vec<DailyQuote> = rows.filter_map(|r| r.ok()).collect();
        quotes.reverse(); // 改为正序
        Ok(quotes)
    }

    /// 增量写入：确保 symbols 表存在该标的
    pub fn upsert_symbol(
        &self,
        market: &str,
        symbol: &str,
        name: Option<&str>,
        sector: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO symbols (symbol, market, name, sector, status, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'active', CURRENT_TIMESTAMP)",
            params![symbol, market, name, sector],
        )?;
        Ok(())
    }

    /// 增量写入：批量 upsert bars（按 UNIQUE(symbol, market, date)）
    pub fn upsert_bars(&self, market: &str, quotes: &[DailyQuote]) -> Result<usize> {
        if quotes.is_empty() {
            return Ok(0);
        }

        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO bars
                 (symbol, market, date, open, high, low, close, volume, amount, change_pct)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
            )?;

            for q in quotes {
                let amount = q.turnover.unwrap_or(q.close * q.volume);
                stmt.execute(params![
                    q.code,
                    market,
                    q.date.to_string(),
                    q.open,
                    q.high,
                    q.low,
                    q.close,
                    q.volume,
                    amount,
                    q.change_pct,
                ])?;
            }
        }
        tx.commit()?;
        Ok(quotes.len())
    }

    /// 增量写入：批量 upsert intraday bars（按 UNIQUE(market, symbol, interval_min, datetime)）
    pub fn upsert_intraday_bars(&self, market: &str, bars: &[IntradayBar]) -> Result<usize> {
        if bars.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO intraday_bars
                 (market, symbol, interval_min, datetime, open, high, low, close, volume, amount)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;

            for b in bars {
                let amount = b.turnover.unwrap_or(b.close * b.volume);
                stmt.execute(params![
                    market,
                    b.code,
                    b.interval_min as i64,
                    b.datetime.to_string(),
                    b.open,
                    b.high,
                    b.low,
                    b.close,
                    b.volume,
                    amount,
                ])?;
            }
        }
        tx.commit()?;
        Ok(bars.len())
    }

    /// 获取数据湖统计信息
    pub fn get_stats(&self) -> Result<DataLakeStats> {
        let conn = self.conn.lock().unwrap();
        
        let bar_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM bars", [], |row| row.get(0)
        )?;
        
        let symbol_count: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT symbol) FROM bars", [], |row| row.get(0)
        )?;
        
        let latest_date: Option<String> = conn.query_row(
            "SELECT MAX(date) FROM bars", [], |row| row.get(0)
        ).ok();
        
        Ok(DataLakeStats {
            bar_count: bar_count as usize,
            symbol_count: symbol_count as usize,
            latest_date,
        })
    }
}

#[derive(Debug, serde::Serialize)]
pub struct DataLakeStats {
    pub bar_count: usize,
    pub symbol_count: usize,
    pub latest_date: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_lake_stats() {
        // 仅在数据湖存在时运行
        if let Ok(lake) = DataLake::open("./data/quant_lake.db") {
            let stats = lake.get_stats().unwrap();
            assert!(stats.bar_count > 0);
            assert!(stats.symbol_count > 0);
        }
    }

    #[test]
    fn test_get_quotes_single() {
        if let Ok(lake) = DataLake::open("./data/quant_lake.db") {
            // 默认按 A 股读取，避免跨市场 symbol 冲突
            let quotes = lake.get_quotes_market("a_share", "000001", 100).unwrap();
            if !quotes.is_empty() {
                assert!(quotes.len() <= 100);
                // 验证按日期正序
                for i in 1..quotes.len() {
                    assert!(quotes[i].date >= quotes[i - 1].date);
                }
            }
        }
    }

    #[test]
    fn test_get_quotes_batch() {
        if let Ok(lake) = DataLake::open("./data/quant_lake.db") {
            let symbols = vec!["000001", "000002", "600000"];
            let result = lake.get_quotes_batch(&symbols, 50).unwrap();
            
            // 至少有一个 symbol 有数据
            assert!(result.values().any(|v| !v.is_empty()));
            
            // 验证每个 symbol 的数据量不超过 limit
            for quotes in result.values() {
                assert!(quotes.len() <= 50);
            }
        }
    }
}
