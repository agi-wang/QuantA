//! 风险管理模块
//!
//! 专业级风险控制:
//! - 仓位管理 (Kelly 公式)
//! - 止损止盈
//! - 回撤控制
//! - 风险评估

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// 风险等级
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskLevel {
    /// 极低风险
    VeryLow,
    /// 低风险
    Low,
    /// 中等风险
    Medium,
    /// 高风险
    High,
    /// 极高风险
    Extreme,
}

impl RiskLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            RiskLevel::VeryLow => "very_low",
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
            RiskLevel::Extreme => "extreme",
        }
    }

    pub fn max_position_pct(&self) -> f64 {
        match self {
            RiskLevel::VeryLow => 0.30,   // 30%
            RiskLevel::Low => 0.20,       // 20%
            RiskLevel::Medium => 0.10,    // 10%
            RiskLevel::High => 0.05,      // 5%
            RiskLevel::Extreme => 0.02,   // 2%
        }
    }
}

/// 风险管理配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskConfig {
    /// 单股最大仓位 (百分比)
    pub max_position_pct: f64,
    /// 总仓位上限 (百分比)
    pub max_total_position_pct: f64,
    /// 最大回撤限制 (百分比)
    pub max_drawdown_pct: f64,
    /// 默认止损比例 (百分比)
    pub default_stop_loss_pct: f64,
    /// 默认止盈比例 (百分比)
    pub default_take_profit_pct: f64,
    /// 是否启用动态止损
    pub trailing_stop_enabled: bool,
    /// 追踪止损回撤比例
    pub trailing_stop_pct: f64,
}

impl Default for RiskConfig {
    fn default() -> Self {
        Self {
            max_position_pct: 0.10,          // 单股最大 10%
            max_total_position_pct: 0.80,    // 总仓位最大 80%
            max_drawdown_pct: 0.20,          // 最大回撤 20%
            default_stop_loss_pct: 0.08,     // 止损 8%
            default_take_profit_pct: 0.20,   // 止盈 20%
            trailing_stop_enabled: true,
            trailing_stop_pct: 0.05,         // 追踪止损 5%
        }
    }
}

/// 仓位信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    /// 股票代码
    pub symbol: String,
    /// 持仓数量
    pub quantity: f64,
    /// 入场价格
    pub entry_price: f64,
    /// 当前价格
    pub current_price: f64,
    /// 止损价
    pub stop_loss: f64,
    /// 止盈价
    pub take_profit: f64,
    /// 最高价 (用于追踪止损)
    pub highest_price: f64,
    /// 入场时间
    pub entry_time: i64,
}

impl Position {
    pub fn new(symbol: String, quantity: f64, entry_price: f64, stop_loss: f64, take_profit: f64) -> Self {
        Self {
            symbol,
            quantity,
            entry_price,
            current_price: entry_price,
            stop_loss,
            take_profit,
            highest_price: entry_price,
            entry_time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        }
    }

    /// 更新当前价格
    pub fn update_price(&mut self, price: f64) {
        self.current_price = price;
        if price > self.highest_price {
            self.highest_price = price;
        }
    }

    /// 计算持仓市值
    pub fn market_value(&self) -> f64 {
        self.quantity * self.current_price
    }

    /// 计算盈亏比例
    pub fn pnl_pct(&self) -> f64 {
        if self.entry_price > 0.0 {
            (self.current_price - self.entry_price) / self.entry_price
        } else {
            0.0
        }
    }

    /// 计算盈亏金额
    pub fn pnl(&self) -> f64 {
        self.quantity * (self.current_price - self.entry_price)
    }
}

/// 风险管理器
pub struct RiskManager {
    config: RiskConfig,
}

impl RiskManager {
    pub fn new(config: RiskConfig) -> Self {
        Self { config }
    }

    /// 使用默认配置创建
    pub fn default_manager() -> Self {
        Self::new(RiskConfig::default())
    }

    /// 计算 Kelly 公式仓位
    /// 
    /// Kelly % = W - (1 - W) / R
    /// W = 胜率
    /// R = 盈亏比
    pub fn kelly_position(&self, win_rate: f64, win_loss_ratio: f64) -> f64 {
        if win_loss_ratio <= 0.0 {
            return 0.0;
        }

        let kelly = win_rate - (1.0 - win_rate) / win_loss_ratio;
        
        // Kelly 可能为负 (不建议交易)
        if kelly <= 0.0 {
            return 0.0;
        }

        // 使用半 Kelly 更保守
        let half_kelly = kelly * 0.5;
        
        // 限制最大仓位
        half_kelly.min(self.config.max_position_pct)
    }

    /// 根据评分计算建议仓位
    pub fn position_by_score(&self, score: f64, risk_level: RiskLevel) -> f64 {
        // 基础仓位 = 评分 / 100 * 风险等级最大仓位
        let base = (score / 100.0) * risk_level.max_position_pct();
        
        // 限制在配置的最大仓位内
        base.min(self.config.max_position_pct).max(0.0)
    }

    /// 计算止损价格
    pub fn calculate_stop_loss(&self, entry_price: f64, stop_loss_pct: Option<f64>) -> f64 {
        let pct = stop_loss_pct.unwrap_or(self.config.default_stop_loss_pct);
        entry_price * (1.0 - pct)
    }

    /// 计算止盈价格
    pub fn calculate_take_profit(&self, entry_price: f64, take_profit_pct: Option<f64>) -> f64 {
        let pct = take_profit_pct.unwrap_or(self.config.default_take_profit_pct);
        entry_price * (1.0 + pct)
    }

    /// 计算追踪止损价格
    pub fn calculate_trailing_stop(&self, highest_price: f64) -> f64 {
        highest_price * (1.0 - self.config.trailing_stop_pct)
    }

    /// 检查是否触发止损
    pub fn check_stop_loss(&self, position: &Position) -> bool {
        if !self.config.trailing_stop_enabled {
            // 固定止损
            position.current_price <= position.stop_loss
        } else {
            // 追踪止损
            let trailing_stop = self.calculate_trailing_stop(position.highest_price);
            position.current_price <= trailing_stop.max(position.stop_loss)
        }
    }

    /// 检查是否触发止盈
    pub fn check_take_profit(&self, position: &Position) -> bool {
        position.current_price >= position.take_profit
    }

    /// 评估仓位风险
    pub fn assess_position_risk(&self, position: &Position) -> RiskAssessment {
        let pnl_pct = position.pnl_pct();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days_held = (now - position.entry_time) / 86400;

        let risk_level = if pnl_pct < -0.15 {
            RiskLevel::Extreme
        } else if pnl_pct < -0.10 {
            RiskLevel::High
        } else if pnl_pct < -0.05 {
            RiskLevel::Medium
        } else if pnl_pct < 0.0 {
            RiskLevel::Low
        } else {
            RiskLevel::VeryLow
        };

        let stop_triggered = self.check_stop_loss(position);
        let profit_triggered = self.check_take_profit(position);

        RiskAssessment {
            risk_level,
            pnl_pct,
            days_held: days_held as u32,
            stop_triggered,
            profit_triggered,
            suggestion: if stop_triggered {
                "触发止损，建议卖出".to_string()
            } else if profit_triggered {
                "触发止盈，可考虑分批卖出".to_string()
            } else if pnl_pct < -0.10 {
                "亏损较大，关注止损位".to_string()
            } else if pnl_pct > 0.15 {
                "盈利良好，可适当上移止损".to_string()
            } else {
                "正常持有".to_string()
            },
        }
    }

    /// 计算组合回撤
    pub fn calculate_drawdown(&self, equity_curve: &[f64]) -> f64 {
        if equity_curve.is_empty() {
            return 0.0;
        }

        let mut max_value = equity_curve[0];
        let mut max_drawdown = 0.0;

        for &value in equity_curve {
            if value > max_value {
                max_value = value;
            }
            let drawdown = (max_value - value) / max_value;
            if drawdown > max_drawdown {
                max_drawdown = drawdown;
            }
        }

        max_drawdown
    }

    /// 检查是否超过最大回撤
    pub fn check_max_drawdown(&self, equity_curve: &[f64]) -> bool {
        self.calculate_drawdown(equity_curve) > self.config.max_drawdown_pct
    }
}

/// 风险评估结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskAssessment {
    pub risk_level: RiskLevel,
    pub pnl_pct: f64,
    pub days_held: u32,
    pub stop_triggered: bool,
    pub profit_triggered: bool,
    pub suggestion: String,
}

impl Default for RiskManager {
    fn default() -> Self {
        Self::default_manager()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kelly_position() {
        let manager = RiskManager::default_manager();
        
        // 60% 胜率，2:1 盈亏比
        let position = manager.kelly_position(0.60, 2.0);
        assert!(position > 0.0 && position <= 0.10);
        
        // 40% 胜率，1:1 盈亏比 -> Kelly 为负
        let position = manager.kelly_position(0.40, 1.0);
        assert_eq!(position, 0.0);
    }

    #[test]
    fn test_stop_loss() {
        let manager = RiskManager::default_manager();
        
        let stop = manager.calculate_stop_loss(100.0, None);
        assert!((stop - 92.0).abs() < 0.01); // 8% 止损
    }

    #[test]
    fn test_take_profit() {
        let manager = RiskManager::default_manager();
        
        let take = manager.calculate_take_profit(100.0, None);
        assert!((take - 120.0).abs() < 0.01); // 20% 止盈
    }

    #[test]
    fn test_drawdown() {
        let manager = RiskManager::default_manager();
        
        let curve = vec![100.0, 110.0, 105.0, 95.0, 100.0];
        let drawdown = manager.calculate_drawdown(&curve);
        
        // 最大回撤应该是 110 -> 95 = 13.6%
        assert!((drawdown - 0.136).abs() < 0.01);
    }

    #[test]
    fn test_position_by_score() {
        let manager = RiskManager::default_manager();
        
        // 高分 + 低风险 = 较大仓位
        let pos = manager.position_by_score(80.0, RiskLevel::Low);
        assert!(pos > 0.0 && pos <= 0.20);
        
        // 低分 + 高风险 = 较小仓位
        let pos = manager.position_by_score(40.0, RiskLevel::High);
        assert!(pos < 0.05);
    }
}
