//! 换手密集筛选器
//!
//! 基于成交额变化筛选换手密集的股票
//! 核心逻辑: 1月成交额增幅 >> 涨幅 = 筹码换手

use serde::{Deserialize, Serialize};
use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;

/// 换手密集股票
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnoverStock {
    pub symbol: String,
    pub name: String,
    pub dec_avg_amount: f64,    // 12月日均成交额(亿)
    pub jan_avg_amount: f64,    // 1月日均成交额(亿)
    pub jan_max_amount: f64,    // 1月峰值成交额(亿)
    pub amount_change_pct: f64, // 成交额增幅(%)
    pub price_change_pct: f64,  // 价格涨幅(%)
    pub last_close: f64,        // 最新收盘价
    pub turnover_ratio: f64,    // 换手比 = 成交额增幅/涨幅
}

/// 换手筛选结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnoverScreenResult {
    pub total_analyzed: usize,
    pub amount_up_count: usize,        // 成交额上涨数
    pub amount_up_50_count: usize,     // 增幅>50%数
    pub amount_up_100_count: usize,    // 增幅>100%数
    pub avg_change_pct: f64,           // 平均增幅
    pub median_change_pct: f64,        // 中位数增幅
    pub top_turnover: Vec<TurnoverStock>,  // 换手密集TOP
    pub top_amount: Vec<TurnoverStock>,    // 成交额TOP
}

/// 换手密集筛选器
pub struct TurnoverScreener<'a> {
    conn: &'a Connection,
}

impl<'a> TurnoverScreener<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    
    /// 筛选换手密集股票
    /// 
    /// # Arguments
    /// * `dec_start` - 12月开始日期 (如 "2025-12-01")
    /// * `jan_start` - 1月开始日期 (如 "2026-01-01")
    /// * `min_amount` - 最小日均成交额(亿)
    /// * `top_n` - 返回TOP N
    pub fn screen(
        &self,
        dec_start: &str,
        jan_start: &str,
        min_amount: f64,
        top_n: usize,
    ) -> Result<TurnoverScreenResult> {
        // 查询12月数据
        let dec_data = self.query_period_stats(dec_start, jan_start)?;
        
        // 查询1月数据
        let jan_end = chrono::Local::now().format("%Y-%m-%d").to_string();
        let jan_data = self.query_period_stats(jan_start, &jan_end)?;
        
        // 合并分析
        let mut results: Vec<TurnoverStock> = Vec::new();
        
        for (symbol, jan_stats) in &jan_data {
            if let Some(dec_stats) = dec_data.get(symbol) {
                let dec_avg = dec_stats.0 / 1e8;  // 转换为亿
                let jan_avg = jan_stats.0 / 1e8;
                let jan_max = jan_stats.1 / 1e8;
                
                if dec_avg >= min_amount {
                    let amount_change = (jan_avg - dec_avg) / dec_avg * 100.0;
                    let price_change = if dec_stats.2 > 0.0 {
                        (jan_stats.2 - dec_stats.2) / dec_stats.2 * 100.0
                    } else {
                        0.0
                    };
                    
                    let turnover_ratio = if price_change.abs() > 0.1 {
                        amount_change / price_change.abs()
                    } else {
                        amount_change
                    };
                    
                    // 查询股票名称
                    let name = crate::stock_names::STOCK_NAME_MAP
                        .get(symbol.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| self.query_stock_name(symbol).unwrap_or_default());
                    
                    results.push(TurnoverStock {
                        symbol: symbol.clone(),
                        name,
                        dec_avg_amount: dec_avg,
                        jan_avg_amount: jan_avg,
                        jan_max_amount: jan_max,
                        amount_change_pct: amount_change,
                        price_change_pct: price_change,
                        last_close: jan_stats.2,
                        turnover_ratio,
                    });
                }
            }
        }
        
        // 统计
        let total = results.len();
        let up_count = results.iter().filter(|s| s.amount_change_pct > 0.0).count();
        let up_50 = results.iter().filter(|s| s.amount_change_pct > 50.0).count();
        let up_100 = results.iter().filter(|s| s.amount_change_pct > 100.0).count();
        
        let avg_change = if total > 0 {
            results.iter().map(|s| s.amount_change_pct).sum::<f64>() / total as f64
        } else {
            0.0
        };
        
        // 计算中位数
        let mut changes: Vec<f64> = results.iter().map(|s| s.amount_change_pct).collect();
        changes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = if total > 0 {
            changes[total / 2]
        } else {
            0.0
        };
        
        // 排序获取TOP
        results.sort_by(|a, b| b.amount_change_pct.partial_cmp(&a.amount_change_pct).unwrap());
        let top_turnover: Vec<_> = results.iter().take(top_n).cloned().collect();
        
        results.sort_by(|a, b| b.jan_avg_amount.partial_cmp(&a.jan_avg_amount).unwrap());
        let top_amount: Vec<_> = results.iter().take(top_n).cloned().collect();
        
        Ok(TurnoverScreenResult {
            total_analyzed: total,
            amount_up_count: up_count,
            amount_up_50_count: up_50,
            amount_up_100_count: up_100,
            avg_change_pct: avg_change,
            median_change_pct: median,
            top_turnover,
            top_amount,
        })
    }
    
    /// 查询期间统计 (symbol -> (avg_amount, max_amount, last_close))
    fn query_period_stats(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<HashMap<String, (f64, f64, f64)>> {
        let sql = r#"
            SELECT symbol, 
                   AVG(amount) as avg_amount,
                   MAX(amount) as max_amount,
                   (SELECT close FROM bars b2 
                    WHERE b2.symbol = b1.symbol AND b2.market = 'a_share'
                    ORDER BY date DESC LIMIT 1) as last_close
            FROM bars b1
            WHERE market = 'a_share'
            AND date >= ?1 AND date < ?2
            GROUP BY symbol
            HAVING COUNT(*) >= 5
        "#;
        
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([start_date, end_date], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, f64>(3).unwrap_or(0.0),
            ))
        })?;
        
        let mut result = HashMap::new();
        for row in rows {
            let (symbol, avg, max, close) = row?;
            result.insert(symbol, (avg, max, close));
        }
        
        Ok(result)
    }
    
    /// 筛选换手比异常高的股票 (成交额增幅远超涨幅)
    pub fn screen_high_turnover_ratio(
        &self,
        min_ratio: f64,
        top_n: usize,
    ) -> Result<Vec<TurnoverStock>> {
        let result = self.screen("2025-12-01", "2026-01-01", 0.3, 1000)?;
        
        let mut filtered: Vec<_> = result.top_turnover
            .into_iter()
            .filter(|s| s.turnover_ratio >= min_ratio)
            .collect();
        
        filtered.sort_by(|a, b| b.turnover_ratio.partial_cmp(&a.turnover_ratio).unwrap());
        filtered.truncate(top_n);
        
        Ok(filtered)
    }
    
    /// 从数据库查询股票名称
    fn query_stock_name(&self, symbol: &str) -> Option<String> {
        self.conn.query_row(
            "SELECT name FROM symbols WHERE symbol = ?1 LIMIT 1",
            [symbol],
            |row| row.get(0)
        ).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_turnover_stock_serialize() {
        let stock = TurnoverStock {
            symbol: "600519".to_string(),
            name: "贵州茅台".to_string(),
            dec_avg_amount: 39.3,
            jan_avg_amount: 62.3,
            jan_max_amount: 100.2,
            amount_change_pct: 58.0,
            price_change_pct: 5.0,
            last_close: 1340.06,
            turnover_ratio: 11.6,
        };
        
        let json = serde_json::to_string(&stock).unwrap();
        assert!(json.contains("600519"));
    }
}
