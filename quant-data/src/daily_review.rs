//! 每日复盘服务
//!
//! 生成每日市场复盘报告

use anyhow::Result;
use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::data_lake::DataLake;
use crate::market_analyzer::{MarketAnalyzer, MarketOverview};
use crate::turnover_screener::TurnoverStock;

/// 每日复盘报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyReview {
    pub date: String,
    pub market_sentiment: String,      // 偏多/中性/偏空
    pub key_points: Vec<String>,       // 核心要点
    pub indices: Vec<IndexBrief>,      // 指数摘要
    pub hot_stocks: Vec<HotStock>,     // 热门股
    pub risk_alerts: Vec<String>,      // 风险提示
    pub tomorrow_outlook: String,      // 明日展望
    pub disclaimer: String,            // 免责声明
}

/// 指数摘要
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexBrief {
    pub name: String,
    pub close: f64,
    pub change_pct: f64,
    pub volume_change_pct: f64,
}

/// 热门股
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotStock {
    pub code: String,
    pub name: String,
    pub reason: String,        // 入选原因
    pub amount_change: f64,    // 成交额变化
    pub signal: String,        // 信号
}

/// 每日复盘生成器
pub struct DailyReviewGenerator;

impl DailyReviewGenerator {
    pub fn new() -> Self {
        Self
    }
    
    /// 从 DataLake 生成每日复盘
    pub fn generate(&self, lake: &DataLake) -> Result<DailyReview> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        
        // 1. 市场分析
        let market = MarketAnalyzer::new(lake);
        let overview = market.get_overview("2025-12-01", &today)?;
        
        // 2. 生成报告
        let sentiment = self.calculate_sentiment(&overview);
        let key_points = self.generate_key_points(&overview);
        
        Ok(DailyReview {
            date: today,
            market_sentiment: sentiment,
            key_points,
            indices: self.create_index_briefs(&overview),
            hot_stocks: Vec::new(), // 需要调用 API 时传入
            risk_alerts: self.generate_risk_alerts(&overview),
            tomorrow_outlook: self.generate_outlook(&overview),
            disclaimer: "⚠️ 本报告仅供参考，不构成投资建议。股市有风险，入市需谨慎。".to_string(),
        })
    }
    
    /// 带热门股生成
    pub fn generate_with_hot_stocks(&self, lake: &DataLake, hot_stocks: Vec<HotStock>) -> Result<DailyReview> {
        let mut review = self.generate(lake)?;
        review.hot_stocks = hot_stocks;
        Ok(review)
    }
    
    fn calculate_sentiment(&self, overview: &MarketOverview) -> String {
        let up_count = overview.indices.iter()
            .filter(|i| i.change_pct > 0.0)
            .count();
        
        let avg_change: f64 = if !overview.indices.is_empty() {
            overview.indices.iter().map(|i| i.change_pct).sum::<f64>() 
                / overview.indices.len() as f64
        } else {
            0.0
        };
        
        if avg_change > 1.0 && up_count >= 4 {
            "偏多 📈".to_string()
        } else if avg_change < -1.0 || up_count <= 2 {
            "偏空 📉".to_string()
        } else {
            "中性 ➡️".to_string()
        }
    }
    
    fn generate_key_points(&self, overview: &MarketOverview) -> Vec<String> {
        let mut points = Vec::new();
        
        // 最佳指数
        points.push(format!("{}领涨{:+.1}%", 
            overview.summary.best_performer, 
            overview.summary.best_return));
        
        // 成交量变化
        if overview.summary.highest_volume_change_pct > 30.0 {
            points.push(format!("{}成交量增{:.0}%", 
                overview.summary.highest_volume_change,
                overview.summary.highest_volume_change_pct));
        }
        
        // 异常
        if !overview.anomaly_days.is_empty() {
            points.push(format!("{}日检测到{}次成交异常", 
                overview.anomaly_days.len(),
                overview.anomaly_days.first().map(|a| &a.index_name).unwrap_or(&String::new())));
        }
        
        points
    }
    
    fn create_index_briefs(&self, overview: &MarketOverview) -> Vec<IndexBrief> {
        overview.indices.iter().map(|i| IndexBrief {
            name: i.name.clone(),
            close: i.end_close,
            change_pct: i.change_pct,
            volume_change_pct: i.volume_change_pct,
        }).collect()
    }
    
    fn convert_hot_stocks(&self, stocks: &[TurnoverStock]) -> Vec<HotStock> {
        stocks.iter().take(5).map(|s| HotStock {
            code: s.symbol.clone(),
            name: if s.name.is_empty() { format!("股票{}", s.symbol) } else { s.name.clone() },
            reason: format!("成交额增{:.0}%", s.amount_change_pct),
            amount_change: s.amount_change_pct,
            signal: if s.amount_change_pct > 200.0 { "🔥 热门" } 
                   else if s.amount_change_pct > 100.0 { "📈 活跃" }
                   else { "➡️ 关注" }.to_string(),
        }).collect()
    }
    
    fn generate_risk_alerts(&self, overview: &MarketOverview) -> Vec<String> {
        let mut alerts = Vec::new();
        
        // 检查异常
        for anomaly in overview.anomaly_days.iter().take(3) {
            alerts.push(format!("⚠️ {} 成交异常 (量比{:.1}倍)", 
                anomaly.index_name, anomaly.volume_ratio));
        }
        
        // 检查指数跌幅
        for idx in &overview.indices {
            if idx.change_pct < -2.0 {
                alerts.push(format!("⚠️ {}大跌{:.1}%", idx.name, idx.change_pct));
            }
        }
        
        if alerts.is_empty() {
            alerts.push("✅ 暂无重大风险提示".to_string());
        }
        
        alerts
    }
    
    fn generate_outlook(&self, overview: &MarketOverview) -> String {
        let avg_change: f64 = if !overview.indices.is_empty() {
            overview.indices.iter().map(|i| i.change_pct).sum::<f64>() 
                / overview.indices.len() as f64
        } else {
            0.0
        };
        
        if avg_change > 1.0 {
            "市场情绪偏暖，短线可适当参与".to_string()
        } else if avg_change < -1.0 {
            "市场回调压力较大，建议观望为主".to_string()
        } else {
            "市场震荡整理，关注结构性机会".to_string()
        }
    }
}

impl Default for DailyReviewGenerator {
    fn default() -> Self {
        Self::new()
    }
}

