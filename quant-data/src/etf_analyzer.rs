//! ETF 资金流分析模块
//!
//! 基于 DataLake 数据进行 ETF 分析:
//! - 宽基 ETF 成交量趋势分析
//! - ETF 收益率对比
//! - 成交量变化检测

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::data_lake::DataLake;

/// 主要宽基 ETF (按规模排序)
pub const BROAD_BASED_ETFS: &[(&str, &str)] = &[
    ("510300", "沪深300ETF"),
    ("510050", "上证50ETF"),
    ("510500", "中证500ETF"),
    ("512100", "中证1000ETF"),
    ("159915", "创业板ETF易方达"),
    ("588000", "科创50ETF"),
    ("512050", "A500ETF基金"),
    ("159919", "沪深300ETF嘉实"),
    ("159845", "中证1000ETF富国"),
    ("588080", "科创50ETF易方达"),
];

/// ETF 分析结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ETFInfo {
    pub code: String,
    pub name: String,
    pub start_close: f64,
    pub end_close: f64,
    pub return_pct: f64,
    pub dec_avg_amount: f64,   // 12月均成交额 (亿)
    pub jan_avg_amount: f64,   // 1月均成交额 (亿)
    pub amount_change_pct: f64, // 成交额变化%
    pub max_amount: f64,        // 最大成交额
    pub max_amount_date: String,
    pub record_count: usize,
}

/// ETF 资金流报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ETFFlowReport {
    pub date: String,
    pub etfs: Vec<ETFInfo>,
    pub summary: ETFSummary,
}

/// ETF 分析摘要
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ETFSummary {
    pub best_performer: String,
    pub best_return: f64,
    pub highest_volume: String,
    pub highest_volume_amount: f64,
    pub total_avg_amount: f64,  // 所有宽基 ETF 总均成交额
}

/// ETF 分析器
pub struct ETFAnalyzer<'a> {
    lake: &'a DataLake,
}

impl<'a> ETFAnalyzer<'a> {
    /// 创建分析器
    pub fn new(lake: &'a DataLake) -> Self {
        Self { lake }
    }

    /// 分析宽基 ETF (指定日期区间)
    pub fn analyze(&self, start_date: &str, end_date: &str) -> Result<ETFFlowReport> {
        let etfs = self.analyze_broad_based_etfs(start_date, end_date)?;
        let summary = self.compute_summary(&etfs);
        
        Ok(ETFFlowReport {
            date: end_date.to_string(),
            etfs,
            summary,
        })
    }

    /// 分析宽基 ETF 走势
    pub fn analyze_broad_based_etfs(&self, start_date: &str, end_date: &str) -> Result<Vec<ETFInfo>> {
        let mut results = Vec::new();
        
        // 计算 12月和1月分界点
        let split_date = "2026-01-01";
        
        for (code, name) in BROAD_BASED_ETFS {
            let quotes = self.lake.get_quotes_range_market("etf", code, start_date, end_date)?;
            
            if quotes.len() < 5 {
                continue;
            }
            
            // 分割12月和1月数据
            let (dec_quotes, jan_quotes): (Vec<_>, Vec<_>) = quotes
                .iter()
                .partition(|q| q.date.to_string() < split_date.to_string());
            
            // 计算收益率 (从第一天到最后一天)
            let start_close = quotes.first().map(|q| q.close).unwrap_or(0.0);
            let end_close = quotes.last().map(|q| q.close).unwrap_or(0.0);
            let return_pct = if start_close > 0.0 {
                (end_close - start_close) / start_close * 100.0
            } else {
                0.0
            };
            
            // 计算成交额变化 (使用 turnover 字段，即成交额)
            let dec_avg_amount = if !dec_quotes.is_empty() {
                dec_quotes.iter()
                    .filter_map(|q| q.turnover)
                    .sum::<f64>() / dec_quotes.len() as f64 / 1e8
            } else {
                0.0
            };
            
            let jan_avg_amount = if !jan_quotes.is_empty() {
                jan_quotes.iter()
                    .filter_map(|q| q.turnover)
                    .sum::<f64>() / jan_quotes.len() as f64 / 1e8
            } else {
                0.0
            };
            
            let amount_change_pct = if dec_avg_amount > 0.0 {
                (jan_avg_amount - dec_avg_amount) / dec_avg_amount * 100.0
            } else {
                0.0
            };
            
            // 找最大成交额
            let (max_amount, max_amount_date) = quotes.iter()
                .filter_map(|q| q.turnover.map(|t| (t, q.date.to_string())))
                .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(amt, date)| (amt / 1e8, date))
                .unwrap_or((0.0, String::new()));
            
            results.push(ETFInfo {
                code: code.to_string(),
                name: name.to_string(),
                start_close,
                end_close,
                return_pct,
                dec_avg_amount,
                jan_avg_amount,
                amount_change_pct,
                max_amount,
                max_amount_date,
                record_count: quotes.len(),
            });
        }
        
        // 按收益率排序
        results.sort_by(|a, b| b.return_pct.partial_cmp(&a.return_pct).unwrap_or(std::cmp::Ordering::Equal));
        
        Ok(results)
    }

    /// 获取单个 ETF 详情
    pub fn get_etf_detail(&self, code: &str, start_date: &str, end_date: &str) -> Result<Option<ETFInfo>> {
        let name = BROAD_BASED_ETFS.iter()
            .find(|(c, _)| *c == code)
            .map(|(_, n)| *n)
            .unwrap_or("未知ETF");
        
        let quotes = self.lake.get_quotes_range_market("etf", code, start_date, end_date)?;
        
        if quotes.is_empty() {
            return Ok(None);
        }
        
        let start_close = quotes.first().map(|q| q.close).unwrap_or(0.0);
        let end_close = quotes.last().map(|q| q.close).unwrap_or(0.0);
        let return_pct = if start_close > 0.0 {
            (end_close - start_close) / start_close * 100.0
        } else {
            0.0
        };
        
        let avg_amount = quotes.iter()
            .filter_map(|q| q.turnover)
            .sum::<f64>() / quotes.len() as f64 / 1e8;
        
        let (max_amount, max_amount_date) = quotes.iter()
            .filter_map(|q| q.turnover.map(|t| (t, q.date.to_string())))
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(amt, date)| (amt / 1e8, date))
            .unwrap_or((0.0, String::new()));
        
        Ok(Some(ETFInfo {
            code: code.to_string(),
            name: name.to_string(),
            start_close,
            end_close,
            return_pct,
            dec_avg_amount: avg_amount,
            jan_avg_amount: avg_amount,
            amount_change_pct: 0.0,
            max_amount,
            max_amount_date,
            record_count: quotes.len(),
        }))
    }

    /// 计算分析摘要
    fn compute_summary(&self, etfs: &[ETFInfo]) -> ETFSummary {
        let best = etfs.iter()
            .max_by(|a, b| a.return_pct.partial_cmp(&b.return_pct).unwrap_or(std::cmp::Ordering::Equal));
        
        let highest_vol = etfs.iter()
            .max_by(|a, b| a.jan_avg_amount.partial_cmp(&b.jan_avg_amount).unwrap_or(std::cmp::Ordering::Equal));
        
        let total_avg: f64 = etfs.iter().map(|e| e.jan_avg_amount).sum();
        
        ETFSummary {
            best_performer: best.map(|e| e.name.clone()).unwrap_or_default(),
            best_return: best.map(|e| e.return_pct).unwrap_or(0.0),
            highest_volume: highest_vol.map(|e| e.name.clone()).unwrap_or_default(),
            highest_volume_amount: highest_vol.map(|e| e.jan_avg_amount).unwrap_or(0.0),
            total_avg_amount: total_avg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_broad_based_etfs() {
        assert!(BROAD_BASED_ETFS.len() >= 7);
        assert!(BROAD_BASED_ETFS.iter().any(|(c, _)| *c == "510300"));
    }
}
