//! 市场概览分析模块
//!
//! 基于 DataLake 数据进行市场分析:
//! - 宽基指数走势分析
//! - 成交量变化分析
//! - 成交量异常日期检测

use anyhow::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::data_lake::DataLake;
use crate::models::DailyQuote;

/// 主要宽基指数
pub const BROAD_BASED_INDICES: &[(&str, &str)] = &[
    ("000852", "中证1000"),
    ("000905", "中证500"),
    ("000300", "沪深300"),
    ("000016", "上证50"),
    ("399006", "创业板指"),
    ("000688", "科创50"),
];

/// 指数行情分析结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketIndex {
    pub code: String,
    pub name: String,
    pub start_close: f64,
    pub end_close: f64,
    pub change_pct: f64,
    pub dec_avg_volume: f64,   // 12月均量 (亿)
    pub jan_avg_volume: f64,   // 1月均量 (亿)
    pub volume_change_pct: f64, // 成交量变化%
    pub latest_date: String,
}

/// 成交量异常日期
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnomalyDay {
    pub date: String,
    pub index_code: String,
    pub index_name: String,
    pub volume: f64,       // 成交量 (亿)
    pub volume_ratio: f64, // vs 20日均量
}

/// 市场概览报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketOverview {
    pub date: String,
    pub indices: Vec<MarketIndex>,
    pub anomaly_days: Vec<AnomalyDay>,
    pub summary: OverviewSummary,
}

/// 概览摘要
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewSummary {
    pub best_performer: String,
    pub best_return: f64,
    pub highest_volume_change: String,
    pub highest_volume_change_pct: f64,
    pub max_anomaly_volume: f64,
    pub max_anomaly_date: String,
}

/// 市场分析器
pub struct MarketAnalyzer<'a> {
    lake: &'a DataLake,
}

impl<'a> MarketAnalyzer<'a> {
    /// 创建分析器
    pub fn new(lake: &'a DataLake) -> Self {
        Self { lake }
    }

    /// 获取市场概览 (指定日期区间)
    pub fn get_overview(&self, start_date: &str, end_date: &str) -> Result<MarketOverview> {
        let indices = self.analyze_indices(start_date, end_date)?;
        let anomaly_days = self.detect_anomaly_days(start_date, end_date)?;
        
        // 计算摘要
        let summary = self.compute_summary(&indices, &anomaly_days);
        
        Ok(MarketOverview {
            date: end_date.to_string(),
            indices,
            anomaly_days,
            summary,
        })
    }

    /// 分析宽基指数走势
    pub fn analyze_indices(&self, start_date: &str, end_date: &str) -> Result<Vec<MarketIndex>> {
        let mut results = Vec::new();
        
        // 计算 12月和1月分界点
        let split_date = "2026-01-01";
        
        for (code, name) in BROAD_BASED_INDICES {
            let quotes = self.lake.get_quotes_range_market("index", code, start_date, end_date)?;
            
            if quotes.len() < 10 {
                continue;
            }
            
            // 分割12月和1月数据
            let (dec_quotes, jan_quotes): (Vec<_>, Vec<_>) = quotes
                .iter()
                .partition(|q| q.date.to_string() < split_date.to_string());
            
            if dec_quotes.is_empty() || jan_quotes.is_empty() {
                continue;
            }
            
            // 计算收益率
            let start_close = dec_quotes.last().map(|q| q.close).unwrap_or(0.0);
            let end_close = jan_quotes.last().map(|q| q.close).unwrap_or(0.0);
            let change_pct = if start_close > 0.0 {
                (end_close - start_close) / start_close * 100.0
            } else {
                0.0
            };
            
            // 计算成交量变化 (volume 字段代表成交量)
            let dec_avg_volume = if !dec_quotes.is_empty() {
                dec_quotes.iter().map(|q| q.volume).sum::<f64>() / dec_quotes.len() as f64 / 1e8
            } else {
                0.0
            };
            
            let jan_avg_volume = if !jan_quotes.is_empty() {
                jan_quotes.iter().map(|q| q.volume).sum::<f64>() / jan_quotes.len() as f64 / 1e8
            } else {
                0.0
            };
            
            let volume_change_pct = if dec_avg_volume > 0.0 {
                (jan_avg_volume - dec_avg_volume) / dec_avg_volume * 100.0
            } else {
                0.0
            };
            
            let latest_date = jan_quotes.last()
                .map(|q| q.date.to_string())
                .unwrap_or_default();
            
            results.push(MarketIndex {
                code: code.to_string(),
                name: name.to_string(),
                start_close,
                end_close,
                change_pct,
                dec_avg_volume,
                jan_avg_volume,
                volume_change_pct,
                latest_date,
            });
        }
        
        // 按涨幅排序
        results.sort_by(|a, b| b.change_pct.partial_cmp(&a.change_pct).unwrap_or(std::cmp::Ordering::Equal));
        
        Ok(results)
    }

    /// 检测成交量异常日期 (量比 > 1.5)
    pub fn detect_anomaly_days(&self, start_date: &str, end_date: &str) -> Result<Vec<AnomalyDay>> {
        let mut anomalies = Vec::new();
        
        for (code, name) in BROAD_BASED_INDICES {
            let quotes = self.lake.get_quotes_range_market("index", code, start_date, end_date)?;
            
            if quotes.len() < 25 {
                continue;
            }
            
            // 计算滚动20日均量并检测异常
            for i in 20..quotes.len() {
                let ma20_vol: f64 = quotes[i-20..i].iter().map(|q| q.volume).sum::<f64>() / 20.0;
                let current_vol = quotes[i].volume;
                
                if ma20_vol > 0.0 {
                    let ratio = current_vol / ma20_vol;
                    
                    // 只检测1月的异常 (2026-01-01 之后)
                    let date_str = quotes[i].date.to_string();
                    if ratio > 1.5 && date_str.as_str() >= "2026-01-01" {
                        anomalies.push(AnomalyDay {
                            date: date_str,
                            index_code: code.to_string(),
                            index_name: name.to_string(),
                            volume: current_vol / 1e8,
                            volume_ratio: ratio,
                        });
                    }
                }
            }
        }
        
        // 按日期排序
        anomalies.sort_by(|a, b| b.date.cmp(&a.date));
        
        Ok(anomalies)
    }

    /// 计算概览摘要
    fn compute_summary(&self, indices: &[MarketIndex], anomalies: &[AnomalyDay]) -> OverviewSummary {
        let best = indices.iter()
            .max_by(|a, b| a.change_pct.partial_cmp(&b.change_pct).unwrap_or(std::cmp::Ordering::Equal));
        
        let highest_vol = indices.iter()
            .max_by(|a, b| a.volume_change_pct.partial_cmp(&b.volume_change_pct).unwrap_or(std::cmp::Ordering::Equal));
        
        let max_anomaly = anomalies.iter()
            .max_by(|a, b| a.volume.partial_cmp(&b.volume).unwrap_or(std::cmp::Ordering::Equal));
        
        OverviewSummary {
            best_performer: best.map(|i| i.name.clone()).unwrap_or_default(),
            best_return: best.map(|i| i.change_pct).unwrap_or(0.0),
            highest_volume_change: highest_vol.map(|i| i.name.clone()).unwrap_or_default(),
            highest_volume_change_pct: highest_vol.map(|i| i.volume_change_pct).unwrap_or(0.0),
            max_anomaly_volume: max_anomaly.map(|a| a.volume).unwrap_or(0.0),
            max_anomaly_date: max_anomaly.map(|a| a.date.clone()).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_broad_based_indices() {
        assert_eq!(BROAD_BASED_INDICES.len(), 6);
        assert!(BROAD_BASED_INDICES.iter().any(|(c, _)| *c == "000852"));
    }
}
