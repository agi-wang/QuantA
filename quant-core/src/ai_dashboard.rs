//! AI 决策仪表盘
//!
//! 完整的决策仪表盘数据结构，包含:
//! - 核心结论 (一句话 + 信号类型 + 持仓建议)
//! - 数据透视 (趋势状态 + 价格位置 + 量能分析 + 筹码结构)
//! - 舆情情报 (新闻摘要 + 风险警报 + 利好催化)
//! - 作战计划 (狙击点位 + 仓位策略 + 检查清单)

use serde::{Deserialize, Serialize};
use crate::trading_rules::{SniperPoints, ActionChecklist, CheckItem, OperationAdvice, RiskLevel};

/// 信号类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalType {
    Buy,      // 🟢 买入信号
    Hold,     // 🟡 持有观望
    Sell,     // 🔴 卖出信号
    Risk,     // ⚠️ 风险警告
}

impl SignalType {
    pub fn emoji(&self) -> &'static str {
        match self {
            SignalType::Buy => "🟢",
            SignalType::Hold => "🟡",
            SignalType::Sell => "🔴",
            SignalType::Risk => "⚠️",
        }
    }
    
    pub fn text(&self) -> &'static str {
        match self {
            SignalType::Buy => "买入信号",
            SignalType::Hold => "持有观望",
            SignalType::Sell => "卖出信号",
            SignalType::Risk => "风险警告",
        }
    }
}

/// 时间敏感度
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeSensitivity {
    Immediate,   // 立即行动
    Today,       // 今日内
    ThisWeek,    // 本周内
    NoRush,      // 不急
}

impl TimeSensitivity {
    pub fn text(&self) -> &'static str {
        match self {
            TimeSensitivity::Immediate => "立即行动",
            TimeSensitivity::Today => "今日内",
            TimeSensitivity::ThisWeek => "本周内",
            TimeSensitivity::NoRush => "不急",
        }
    }
}

/// 持仓建议
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionAdvice {
    pub no_position: String,   // 空仓者建议
    pub has_position: String,  // 持仓者建议
}

/// 核心结论
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreConclusion {
    pub one_sentence: String,           // 一句话核心结论 (30字以内)
    pub signal_type: SignalType,        // 信号类型
    pub time_sensitivity: TimeSensitivity, // 时间敏感度
    pub position_advice: PositionAdvice,   // 持仓建议
    pub sentiment_score: u8,            // 综合评分 0-100
    pub confidence_level: String,       // 置信度: 高/中/低
}

/// 趋势状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendStatusData {
    pub ma_alignment: String,   // 均线排列状态
    pub is_bullish: bool,       // 是否多头
    pub trend_score: u8,        // 趋势得分 0-100
}

/// 价格位置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePosition {
    pub current_price: f64,
    pub ma5: f64,
    pub ma10: f64,
    pub ma20: f64,
    pub bias_ma5: f64,          // 乖离率 (%)
    pub bias_status: String,    // 安全/警戒/危险
    pub support_level: f64,     // 支撑位
    pub resistance_level: f64,  // 压力位
}

/// 量能分析
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeAnalysis {
    pub volume_ratio: f64,      // 量比
    pub volume_status: String,  // 放量/缩量/平量
    pub turnover_rate: f64,     // 换手率 (%)
    pub volume_meaning: String, // 量能含义解读
}

/// 筹码结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChipStructure {
    pub profit_ratio: f64,      // 获利比例 (%)
    pub avg_cost: f64,          // 平均成本
    pub concentration: f64,     // 筹码集中度 (%)
    pub chip_health: String,    // 健康/一般/警惕
}

/// 数据透视
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPerspective {
    pub trend_status: TrendStatusData,
    pub price_position: PricePosition,
    pub volume_analysis: VolumeAnalysis,
    pub chip_structure: Option<ChipStructure>,
}

/// 舆情情报
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Intelligence {
    pub latest_news: String,              // 最新消息摘要
    pub risk_alerts: Vec<String>,         // 风险警报列表
    pub positive_catalysts: Vec<String>,  // 利好催化列表
    pub earnings_outlook: String,         // 业绩预期
    pub sentiment_summary: String,        // 舆情情绪总结
}

/// 仓位策略
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionStrategy {
    pub suggested_position: String,  // 建议仓位 (如: 3成)
    pub entry_plan: String,          // 分批建仓策略
    pub risk_control: String,        // 风控策略
}

/// 作战计划
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BattlePlan {
    pub sniper_points: SniperPoints,
    pub position_strategy: PositionStrategy,
    pub action_checklist: Vec<CheckItem>,
}

/// 完整决策仪表盘
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionDashboard {
    pub code: String,
    pub name: String,
    pub update_time: String,
    
    pub core_conclusion: CoreConclusion,
    pub data_perspective: DataPerspective,
    pub intelligence: Option<Intelligence>,
    pub battle_plan: BattlePlan,
    
    // 综合分析
    pub analysis_summary: String,
    pub key_points: Vec<String>,
    pub risk_warning: String,
    pub operation_advice: OperationAdvice,
}

impl DecisionDashboard {
    /// 从技术数据生成决策仪表盘
    pub fn from_technical_data(
        code: &str,
        name: &str,
        current_price: f64,
        ma5: f64,
        ma10: f64,
        ma20: f64,
        volume_ratio: f64,
        turnover_rate: f64,
        recent_high: f64,
    ) -> Self {
        use crate::trading_rules::TradingRulesEngine;
        
        // 计算各项指标
        let bias_status = TradingRulesEngine::check_bias_risk(current_price, ma5);
        let trend_status = TradingRulesEngine::check_bullish_alignment(ma5, ma10, ma20);
        let sniper_points = TradingRulesEngine::calculate_sniper_points(
            current_price, ma5, ma10, ma20, recent_high
        );
        let checklist = TradingRulesEngine::generate_checklist(
            current_price, ma5, ma10, ma20, volume_ratio, false
        );
        
        // 计算综合得分
        let sentiment_score = checklist.overall_score;
        let operation_advice = OperationAdvice::from_score(sentiment_score);
        
        // 确定信号类型
        let signal_type = match sentiment_score {
            70..=100 => SignalType::Buy,
            40..=69 => SignalType::Hold,
            _ => SignalType::Sell,
        };
        
        // 确定时间敏感度
        let time_sensitivity = match bias_status.level {
            RiskLevel::Safe if trend_status.is_bullish => TimeSensitivity::Immediate,
            RiskLevel::Safe => TimeSensitivity::Today,
            RiskLevel::Warning => TimeSensitivity::ThisWeek,
            RiskLevel::Danger => TimeSensitivity::NoRush,
        };
        
        // 生成一句话结论
        let one_sentence = format!(
            "{}，{}，建议{}",
            trend_status.trend_strength,
            bias_status.message,
            operation_advice.text()
        );
        
        // 乖离率状态文字
        let bias_status_text = match bias_status.level {
            RiskLevel::Safe => "安全",
            RiskLevel::Warning => "警戒",
            RiskLevel::Danger => "危险",
        };
        
        // 量能状态
        let volume_status = if volume_ratio >= 1.5 {
            "放量"
        } else if volume_ratio >= 0.8 {
            "平量"
        } else {
            "缩量"
        };
        
        let volume_meaning = if volume_ratio >= 1.5 && trend_status.is_bullish {
            "放量上涨，主力资金流入"
        } else if volume_ratio < 0.8 && current_price > ma5 {
            "缩量回调，抛压减轻"
        } else {
            "量能正常，观察为主"
        };
        
        // 置信度
        let confidence_level = match checklist.pass_count() {
            4..=5 => "高",
            2..=3 => "中",
            _ => "低",
        };
        
        Self {
            code: code.to_string(),
            name: name.to_string(),
            update_time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            
            core_conclusion: CoreConclusion {
                one_sentence,
                signal_type,
                time_sensitivity,
                position_advice: PositionAdvice {
                    no_position: if signal_type == SignalType::Buy {
                        format!("可在 {:.2} 附近建仓", sniper_points.ideal_buy)
                    } else {
                        "暂不建议入场".to_string()
                    },
                    has_position: if sentiment_score >= 60 {
                        "继续持有".to_string()
                    } else {
                        format!("跌破 {:.2} 止损", sniper_points.stop_loss)
                    },
                },
                sentiment_score,
                confidence_level: confidence_level.to_string(),
            },
            
            data_perspective: DataPerspective {
                trend_status: TrendStatusData {
                    ma_alignment: trend_status.ma_alignment,
                    is_bullish: trend_status.is_bullish,
                    trend_score: trend_status.trend_score,
                },
                price_position: PricePosition {
                    current_price,
                    ma5,
                    ma10,
                    ma20,
                    bias_ma5: bias_status.bias_pct,
                    bias_status: bias_status_text.to_string(),
                    support_level: ma20,
                    resistance_level: recent_high,
                },
                volume_analysis: VolumeAnalysis {
                    volume_ratio,
                    volume_status: volume_status.to_string(),
                    turnover_rate,
                    volume_meaning: volume_meaning.to_string(),
                },
                chip_structure: None, // 需要额外数据源
            },
            
            intelligence: None, // 需要新闻搜索模块
            
            battle_plan: BattlePlan {
                sniper_points,
                position_strategy: PositionStrategy {
                    suggested_position: if sentiment_score >= 80 {
                        "5成仓".to_string()
                    } else if sentiment_score >= 60 {
                        "3成仓".to_string()
                    } else {
                        "观望".to_string()
                    },
                    entry_plan: "建议分批建仓，首次3成，突破后加仓".to_string(),
                    risk_control: format!("止损位 {:.2}，最大亏损控制在3%以内", sniper_points.stop_loss),
                },
                action_checklist: checklist.items,
            },
            
            analysis_summary: format!(
                "{}当前{}，乖离率{:.1}%{}，量比{:.2}，综合评分{}分",
                name,
                if trend_status.is_bullish { "多头排列" } else { "趋势不明" },
                bias_status.bias_pct,
                if bias_status.level == RiskLevel::Danger { "（追高风险）" } else { "" },
                volume_ratio,
                sentiment_score
            ),
            
            key_points: vec![
                format!("趋势: {}", trend_status.trend_strength),
                format!("乖离: {:.1}% ({})", bias_status.bias_pct, bias_status_text),
                format!("量能: 量比{:.2}", volume_ratio),
                format!("买点: {:.2}", sniper_points.ideal_buy),
                format!("止损: {:.2}", sniper_points.stop_loss),
            ],
            
            risk_warning: if bias_status.level == RiskLevel::Danger {
                "⚠️ 乖离率过高，严禁追高！".to_string()
            } else if !trend_status.is_bullish {
                "⚠️ 趋势不明，谨慎操作".to_string()
            } else {
                "暂无重大风险".to_string()
            },
            
            operation_advice,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dashboard_generation() {
        let dashboard = DecisionDashboard::from_technical_data(
            "600519",
            "贵州茅台",
            1800.0,  // current_price
            1750.0,  // ma5
            1720.0,  // ma10
            1700.0,  // ma20
            1.5,     // volume_ratio
            0.3,     // turnover_rate
            1850.0,  // recent_high
        );
        
        assert_eq!(dashboard.code, "600519");
        assert!(dashboard.data_perspective.trend_status.is_bullish);
        assert!(dashboard.core_conclusion.sentiment_score > 0);
    }
}
