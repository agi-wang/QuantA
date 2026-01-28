//! 交易规则引擎
//!
//! 基于 daily_stock_analysis 项目的核心交易理念:
//! 1. 严禁追高 - 乖离率 > 5% 自动标记危险
//! 2. 趋势交易 - MA5 > MA10 > MA20 多头排列
//! 3. 精确点位 - 买入价、止损价、目标价
//! 4. 检查清单 - 每项条件用 ✅⚠️❌ 标记

use serde::{Deserialize, Serialize};

/// 风险等级
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskLevel {
    Safe,      // 安全 - 可操作
    Warning,   // 警告 - 谨慎操作
    Danger,    // 危险 - 禁止操作
}

/// 乖离率状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiasStatus {
    pub bias_pct: f64,      // 乖离率 (%)
    pub level: RiskLevel,   // 风险等级
    pub message: String,    // 提示信息
}

/// 趋势状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendStatus {
    pub is_bullish: bool,          // 是否多头排列
    pub ma_alignment: String,      // 均线排列描述
    pub trend_score: u8,           // 趋势得分 0-100
    pub trend_strength: String,    // 趋势强度
}

/// 精确狙击点位
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SniperPoints {
    pub ideal_buy: f64,       // 理想买入点 (MA5 附近)
    pub secondary_buy: f64,   // 次优买入点 (MA10 附近)
    pub stop_loss: f64,       // 止损位 (跌破 MA20)
    pub take_profit: f64,     // 目标位 (前高或阻力位)
    pub risk_reward_ratio: f64, // 风险收益比
}

/// 检查项状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckStatus {
    Pass,     // ✅ 通过
    Warning,  // ⚠️ 警告
    Fail,     // ❌ 失败
}

impl CheckStatus {
    pub fn emoji(&self) -> &'static str {
        match self {
            CheckStatus::Pass => "✅",
            CheckStatus::Warning => "⚠️",
            CheckStatus::Fail => "❌",
        }
    }
}

/// 检查项
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckItem {
    pub name: String,           // 检查项名称
    pub status: CheckStatus,    // 状态
    pub detail: String,         // 详细描述
}

impl CheckItem {
    pub fn new(name: &str, status: CheckStatus, detail: &str) -> Self {
        Self {
            name: name.to_string(),
            status,
            detail: detail.to_string(),
        }
    }
    
    pub fn to_string(&self) -> String {
        format!("{} {}: {}", self.status.emoji(), self.name, self.detail)
    }
}

/// 操作检查清单
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionChecklist {
    pub items: Vec<CheckItem>,
    pub overall_score: u8,       // 总体得分 0-100
    pub recommendation: String,  // 综合建议
}

impl ActionChecklist {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            overall_score: 0,
            recommendation: String::new(),
        }
    }
    
    pub fn add(&mut self, item: CheckItem) {
        self.items.push(item);
    }
    
    pub fn calculate_score(&mut self) {
        if self.items.is_empty() {
            self.overall_score = 0;
            return;
        }
        
        let total: u32 = self.items.iter().map(|item| {
            match item.status {
                CheckStatus::Pass => 100,
                CheckStatus::Warning => 50,
                CheckStatus::Fail => 0,
            }
        }).sum();
        
        self.overall_score = (total / self.items.len() as u32) as u8;
        
        self.recommendation = match self.overall_score {
            80..=100 => "强烈买入信号，条件优秀".to_string(),
            60..=79 => "可以买入，但需注意风险".to_string(),
            40..=59 => "观望为主，等待更好时机".to_string(),
            _ => "建议回避，风险较大".to_string(),
        };
    }
    
    pub fn pass_count(&self) -> usize {
        self.items.iter().filter(|i| i.status == CheckStatus::Pass).count()
    }
    
    pub fn fail_count(&self) -> usize {
        self.items.iter().filter(|i| i.status == CheckStatus::Fail).count()
    }
}

/// 交易规则引擎
pub struct TradingRulesEngine;

impl TradingRulesEngine {
    /// 检查乖离率风险
    /// 
    /// 乖离率 = (现价 - MA5) / MA5 × 100%
    /// - < 2%: 最佳买点区间 (Safe)
    /// - 2-5%: 可小仓介入 (Warning)
    /// - > 5%: 严禁追高 (Danger)
    pub fn check_bias_risk(price: f64, ma5: f64) -> BiasStatus {
        if ma5 <= 0.0 {
            return BiasStatus {
                bias_pct: 0.0,
                level: RiskLevel::Warning,
                message: "MA5 数据无效".to_string(),
            };
        }
        
        let bias_pct = (price - ma5) / ma5 * 100.0;
        
        let (level, message) = if bias_pct < 2.0 {
            (RiskLevel::Safe, format!("乖离率 {:.2}%，最佳买点区间", bias_pct))
        } else if bias_pct < 5.0 {
            (RiskLevel::Warning, format!("乖离率 {:.2}%，可小仓介入", bias_pct))
        } else {
            (RiskLevel::Danger, format!("乖离率 {:.2}%，严禁追高！", bias_pct))
        };
        
        BiasStatus { bias_pct, level, message }
    }
    
    /// 检查多头排列
    /// 
    /// 多头排列: MA5 > MA10 > MA20
    pub fn check_bullish_alignment(ma5: f64, ma10: f64, ma20: f64) -> TrendStatus {
        let is_bullish = ma5 > ma10 && ma10 > ma20;
        let is_bearish = ma5 < ma10 && ma10 < ma20;
        
        let (ma_alignment, trend_score, trend_strength) = if is_bullish {
            // 计算均线发散程度
            let spread = ((ma5 - ma20) / ma20 * 100.0).abs();
            let strength = if spread > 10.0 {
                "强势多头"
            } else if spread > 5.0 {
                "中等多头"
            } else {
                "弱势多头"
            };
            ("MA5 > MA10 > MA20 多头排列".to_string(), 80u8, strength.to_string())
        } else if is_bearish {
            ("MA5 < MA10 < MA20 空头排列".to_string(), 20u8, "空头趋势".to_string())
        } else {
            ("均线缠绕，趋势不明".to_string(), 50u8, "震荡整理".to_string())
        };
        
        TrendStatus {
            is_bullish,
            ma_alignment,
            trend_score,
            trend_strength,
        }
    }
    
    /// 计算精确狙击点位
    /// 
    /// - 理想买入点: MA5 附近 (MA5 * 1.01)
    /// - 次优买入点: MA10 附近 (MA10 * 1.01)  
    /// - 止损位: 跌破 MA20 (MA20 * 0.98)
    /// - 目标位: 基于前高或阻力位
    pub fn calculate_sniper_points(
        current_price: f64,
        ma5: f64,
        ma10: f64,
        ma20: f64,
        recent_high: f64,
    ) -> SniperPoints {
        // 理想买入点: MA5 附近 (考虑小幅溢价)
        let ideal_buy = ma5 * 1.01;
        
        // 次优买入点: MA10 附近
        let secondary_buy = ma10 * 1.01;
        
        // 止损位: 跌破 MA20 的 2%
        let stop_loss = ma20 * 0.98;
        
        // 目标位: 前高或当前价格的 10% 上方
        let take_profit = recent_high.max(current_price * 1.10);
        
        // 风险收益比 = (目标位 - 当前价) / (当前价 - 止损位)
        let potential_profit = take_profit - current_price;
        let potential_loss = current_price - stop_loss;
        let risk_reward_ratio = if potential_loss > 0.0 {
            potential_profit / potential_loss
        } else {
            0.0
        };
        
        SniperPoints {
            ideal_buy,
            secondary_buy,
            stop_loss,
            take_profit,
            risk_reward_ratio,
        }
    }
    
    /// 生成完整检查清单
    pub fn generate_checklist(
        price: f64,
        ma5: f64,
        ma10: f64,
        ma20: f64,
        volume_ratio: f64,    // 量比
        has_bad_news: bool,   // 是否有利空消息
    ) -> ActionChecklist {
        let mut checklist = ActionChecklist::new();
        
        // 1. 多头排列检查
        let trend = Self::check_bullish_alignment(ma5, ma10, ma20);
        checklist.add(CheckItem::new(
            "多头排列",
            if trend.is_bullish { CheckStatus::Pass } else { CheckStatus::Fail },
            &trend.ma_alignment,
        ));
        
        // 2. 乖离率检查
        let bias = Self::check_bias_risk(price, ma5);
        checklist.add(CheckItem::new(
            "乖离率<5%",
            match bias.level {
                RiskLevel::Safe => CheckStatus::Pass,
                RiskLevel::Warning => CheckStatus::Warning,
                RiskLevel::Danger => CheckStatus::Fail,
            },
            &bias.message,
        ));
        
        // 3. 量能配合检查
        let volume_status = if volume_ratio >= 1.5 {
            CheckStatus::Pass
        } else if volume_ratio >= 0.8 {
            CheckStatus::Warning
        } else {
            CheckStatus::Fail
        };
        checklist.add(CheckItem::new(
            "量能配合",
            volume_status,
            &format!("量比 {:.2}，{}", volume_ratio, 
                if volume_ratio >= 1.5 { "放量上涨" } 
                else if volume_ratio >= 0.8 { "量能正常" } 
                else { "缩量观望" }),
        ));
        
        // 4. 无重大利空检查
        checklist.add(CheckItem::new(
            "无重大利空",
            if has_bad_news { CheckStatus::Fail } else { CheckStatus::Pass },
            if has_bad_news { "存在利空消息，需谨慎" } else { "暂无重大利空事件" },
        ));
        
        // 5. 价格位置检查 (是否在支撑位附近)
        let price_position = if price <= ma5 * 1.02 {
            CheckStatus::Pass
        } else if price <= ma10 * 1.02 {
            CheckStatus::Warning
        } else {
            CheckStatus::Fail
        };
        checklist.add(CheckItem::new(
            "支撑位附近",
            price_position,
            &format!("当前价 {:.2}，MA5={:.2}，MA10={:.2}", price, ma5, ma10),
        ));
        
        // 计算总分
        checklist.calculate_score();
        
        checklist
    }
}

/// 操作建议
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationAdvice {
    StrongBuy,   // 强烈买入
    Buy,         // 买入
    Hold,        // 持有
    Watch,       // 观望
    Reduce,      // 减仓
    Sell,        // 卖出
    StrongSell,  // 强烈卖出
}

impl OperationAdvice {
    pub fn emoji(&self) -> &'static str {
        match self {
            OperationAdvice::StrongBuy => "💚",
            OperationAdvice::Buy => "🟢",
            OperationAdvice::Hold => "🟡",
            OperationAdvice::Watch => "⚪",
            OperationAdvice::Reduce => "🟠",
            OperationAdvice::Sell => "🔴",
            OperationAdvice::StrongSell => "❌",
        }
    }
    
    pub fn text(&self) -> &'static str {
        match self {
            OperationAdvice::StrongBuy => "强烈买入",
            OperationAdvice::Buy => "买入",
            OperationAdvice::Hold => "持有",
            OperationAdvice::Watch => "观望",
            OperationAdvice::Reduce => "减仓",
            OperationAdvice::Sell => "卖出",
            OperationAdvice::StrongSell => "强烈卖出",
        }
    }
    
    /// 根据得分确定操作建议
    pub fn from_score(score: u8) -> Self {
        match score {
            85..=100 => OperationAdvice::StrongBuy,
            70..=84 => OperationAdvice::Buy,
            55..=69 => OperationAdvice::Hold,
            40..=54 => OperationAdvice::Watch,
            25..=39 => OperationAdvice::Reduce,
            10..=24 => OperationAdvice::Sell,
            _ => OperationAdvice::StrongSell,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bias_risk() {
        // 测试安全区间
        let status = TradingRulesEngine::check_bias_risk(100.0, 99.0);
        assert_eq!(status.level, RiskLevel::Safe);
        
        // 测试警告区间
        let status = TradingRulesEngine::check_bias_risk(104.0, 100.0);
        assert_eq!(status.level, RiskLevel::Warning);
        
        // 测试危险区间
        let status = TradingRulesEngine::check_bias_risk(106.0, 100.0);
        assert_eq!(status.level, RiskLevel::Danger);
    }

    #[test]
    fn test_bullish_alignment() {
        // 多头排列
        let status = TradingRulesEngine::check_bullish_alignment(25.0, 24.0, 23.0);
        assert!(status.is_bullish);
        
        // 空头排列
        let status = TradingRulesEngine::check_bullish_alignment(23.0, 24.0, 25.0);
        assert!(!status.is_bullish);
    }

    #[test]
    fn test_checklist() {
        let checklist = TradingRulesEngine::generate_checklist(
            100.0, 99.0, 98.0, 97.0, 1.5, false
        );
        assert!(checklist.overall_score >= 80);
    }
}
