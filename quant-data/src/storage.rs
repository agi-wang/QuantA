//! SQLite 数据库存储层

use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::models::DailyQuote;

/// 数据库连接管理
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// 打开数据库连接
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path)?;
        
        // 启用 WAL 模式
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA cache_size=-64000;
             PRAGMA mmap_size=268435456;"
        )?;
        
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
    
    /// 初始化表结构
    pub fn init_tables(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS stocks (
                code TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                industry TEXT,
                market_cap REAL,
                updated_at TEXT DEFAULT CURRENT_TIMESTAMP
            );
            
            CREATE TABLE IF NOT EXISTS daily_quotes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                code TEXT NOT NULL,
                date TEXT NOT NULL,
                open REAL,
                high REAL,
                low REAL,
                close REAL,
                volume REAL,
                turnover REAL,
                change_pct REAL,
                UNIQUE(code, date)
            );
            
            CREATE INDEX IF NOT EXISTS idx_quotes_code ON daily_quotes(code);
            CREATE INDEX IF NOT EXISTS idx_quotes_date ON daily_quotes(date);"
        )?;
        
        Ok(())
    }
    
    /// 批量保存日K线数据
    pub fn save_quotes_batch(&self, quotes: &[DailyQuote]) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO daily_quotes 
                 (code, date, open, high, low, close, volume, turnover, change_pct)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
            )?;
            
            for q in quotes {
                stmt.execute(params![
                    q.code,
                    q.date.to_string(),
                    q.open,
                    q.high,
                    q.low,
                    q.close,
                    q.volume,
                    q.turnover,
                    q.change_pct,
                ])?;
            }
        }
        
        tx.commit()?;
        Ok(quotes.len())
    }
    
    /// 查询日K线数据
    pub fn get_quotes(&self, code: &str, start_date: &str, end_date: &str) -> Result<Vec<DailyQuote>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT code, date, open, high, low, close, volume, turnover, change_pct
             FROM daily_quotes
             WHERE code = ?1 AND date >= ?2 AND date <= ?3
             ORDER BY date"
        )?;
        
        let rows = stmt.query_map(params![code, start_date, end_date], |row| {
            Ok(DailyQuote {
                code: row.get(0)?,
                date: row.get::<_, String>(1)?.parse().unwrap_or_default(),
                open: row.get(2)?,
                high: row.get(3)?,
                low: row.get(4)?,
                close: row.get(5)?,
                volume: row.get(6)?,
                turnover: row.get(7)?,
                change_pct: row.get(8)?,
            })
        })?;
        
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
    
    /// 获取数据库统计信息
    pub fn get_stats(&self) -> Result<DbStats> {
        let conn = self.conn.lock().unwrap();
        
        let stock_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM stocks", [], |row| row.get(0)
        )?;
        
        let quote_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM daily_quotes", [], |row| row.get(0)
        )?;
        
        Ok(DbStats {
            stock_count: stock_count as usize,
            quote_count: quote_count as usize,
        })
    }
}

#[derive(Debug, serde::Serialize)]
pub struct DbStats {
    pub stock_count: usize,
    pub quote_count: usize,
}
