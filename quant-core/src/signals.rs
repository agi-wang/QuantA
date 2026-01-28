//! 实盘信号生成器
//!
//! 生成可操作的交易信号:
//! - 买入/卖出信号
//! - 目标价位
//! - 止损止盈位
//! - 建议仓位
//! - 信号置信度

use serde::{Deserialize, Serialize};
use crate::scoring::StockScore;
use crate::risk::{RiskManager, RiskLevel, RiskConfig};

/// 交易动作
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// 买入
    Buy,
    /// 卖出
    Sell,
    /// 持有
    Hold,
    /// 减仓
    Reduce,
    /// 加仓
    Add,
}

impl Action {
    pub fn as_str(&self) -> &'static str {
        match self {
            Action::Buy => "BUY",
            Action::Sell => "SELL",
            Action::Hold => "HOLD",
            Action::Reduce => "REDUCE",
            Action::Add => "ADD",
        }
    }

    pub fn to_chinese(&self) -> &'static str {
        match self {
            Action::Buy => "买入",
            Action::Sell => "卖出",
            Action::Hold => "持有",
            Action::Reduce => "减仓",
            Action::Add => "加仓",
        }
    }
}

/// 实盘信号
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveSignal {
    /// 股票代码
    pub code: String,
    /// 股票名称
    pub name: String,
    /// 交易动作
    pub action: Action,
    /// 当前价格
    pub current_price: f64,
    /// 目标价格
    pub target_price: f64,
    /// 止损价
    pub stop_loss: f64,
    /// 止盈价
    pub take_profit: f64,
    /// 建议仓位 (百分比)
    pub position_pct: f64,
    /// 信号置信度 0-100
    pub confidence: f64,
    /// 信号原因
    pub reason: String,
    /// 生成时间
    pub generated_at: String,
    /// 有效期 (天)
    pub valid_days: u32,
}

/// 信号生成器
pub struct SignalGenerator {
    risk_manager: RiskManager,
}

impl SignalGenerator {
    pub fn new(config: RiskConfig) -> Self {
        Self {
            risk_manager: RiskManager::new(config),
        }
    }

    pub fn default() -> Self {
        Self::new(RiskConfig::default())
    }

    /// 根据评分生成信号
    pub fn generate(&self, score: &StockScore, current_price: f64, name: &str) -> LiveSignal {
        // 解析风险等级
        let risk_level = match score.risk_level.trim() {
            "very_low" | "极低" => RiskLevel::VeryLow,
            "low" | "低" => RiskLevel::Low,
            "high" | "高" => RiskLevel::High,
            "extreme" | "极高" => RiskLevel::Extreme,
            "medium" | "中" => RiskLevel::Medium,
            other => match other.to_lowercase().as_str() {
                "very_low" => RiskLevel::VeryLow,
                "low" => RiskLevel::Low,
                "medium" => RiskLevel::Medium,
                "high" => RiskLevel::High,
                "extreme" => RiskLevel::Extreme,
                _ => RiskLevel::Medium,
            },
        };

        // 确定交易动作
        let (action, reason, confidence) = self.determine_action(score);

        // 计算目标价格 (基于技术评分)
        let upside_pct = (score.technical_score / 100.0) * 0.15; // 最高15%上涨空间
        let target_price = current_price * (1.0 + upside_pct);

        // 计算止损止盈
        let stop_loss = self.risk_manager.calculate_stop_loss(current_price, None);
        let take_profit = self.risk_manager.calculate_take_profit(current_price, None);

        // 计算建议仓位
        let position_pct = self.risk_manager.position_by_score(score.total_score, risk_level) * 100.0;

        // 生成时间
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let generated_at = format!("{}", now);

        LiveSignal {
            code: score.code.clone(),
            name: name.to_string(),
            action,
            current_price,
            target_price,
            stop_loss,
            take_profit,
            position_pct,
            confidence,
            reason,
            generated_at,
            valid_days: 3, // 默认有效期 3 天
        }
    }

    /// 确定交易动作
    fn determine_action(&self, score: &StockScore) -> (Action, String, f64) {
        let rec = &score.recommendation;
        
        // 根据推荐生成信号
        if rec.contains("强烈买入") {
            (Action::Buy, "多维度强烈买入信号".to_string(), 85.0)
        } else if rec.contains("建议买入") {
            (Action::Buy, "技术面和趋势面支持买入".to_string(), 75.0)
        } else if rec.contains("可考虑") {
            (Action::Add, "适合轻仓介入".to_string(), 60.0)
        } else if rec.contains("谨慎") || rec.contains("风险") {
            (Action::Reduce, "风险偏高，建议减仓".to_string(), 70.0)
        } else if rec.contains("回避") || rec.contains("卖出") {
            (Action::Sell, "建议离场".to_string(), 80.0)
        } else {
            (Action::Hold, "维持当前仓位".to_string(), 50.0)
        }
    }

    /// 批量生成信号
    pub fn generate_batch(&self, scores: &[(StockScore, f64, String)]) -> Vec<LiveSignal> {
        scores
            .iter()
            .map(|(score, price, name)| self.generate(score, *price, name))
            .collect()
    }

    /// 过滤可操作信号 (排除 HOLD)
    pub fn actionable_signals(&self, signals: Vec<LiveSignal>) -> Vec<LiveSignal> {
        signals
            .into_iter()
            .filter(|s| s.action != Action::Hold)
            .collect()
    }
}

impl Default for SignalGenerator {
    fn default() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoring::StockScore;

    fn sample_score() -> StockScore {
        StockScore {
            code: "000001".to_string(),
            date: "2026-01-07".to_string(),
            total_score: 75.0,
            technical_score: 65.0,
            trend_score: 70.0,
            momentum_score: 80.0,
            risk_score: 30.0,
            grade: "B".to_string(),
            recommendation: "建议买入".to_string(),
            risk_level: "medium".to_string(),
            risk_warnings: vec![],
            signals: vec![],
        }
    }

    #[test]
    fn test_generate_signal() {
        let gen = SignalGenerator::default();
        let score = sample_score();
        let signal = gen.generate(&score, 15.50, "平安银行");

        assert_eq!(signal.code, "000001");
        assert_eq!(signal.action, Action::Buy);
        assert!(signal.confidence > 50.0);
        assert!(signal.stop_loss < signal.current_price);
        assert!(signal.take_profit > signal.current_price);
    }

    #[test]
    fn test_action_determination() {
        let gen = SignalGenerator::default();
        
        let mut score = sample_score();
        score.recommendation = "强烈买入".to_string();
        let (action, _, confidence) = gen.determine_action(&score);
        assert_eq!(action, Action::Buy);
        assert!(confidence >= 80.0);

        score.recommendation = "回避".to_string();
        let (action, _, _) = gen.determine_action(&score);
        assert_eq!(action, Action::Sell);
    }
}
