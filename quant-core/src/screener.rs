//! 选股器模块
//!
//! 多条件筛选，组合排名:
//! - 评分筛选
//! - 技术指标筛选
//! - 风险等级筛选
//! - 板块筛选
//! - 组合排名

use serde::{Deserialize, Serialize};
use crate::scoring::StockScore;

/// 筛选条件
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FilterCondition {
    /// 综合评分高于阈值
    ScoreAbove(f64),
    /// 综合评分低于阈值
    ScoreBelow(f64),
    /// 技术评分高于阈值
    TechnicalAbove(f64),
    /// 趋势评分高于阈值
    TrendAbove(f64),
    /// 动量评分高于阈值
    MomentumAbove(f64),
    /// 风险等级在指定范围内
    RiskLevelIn(Vec<String>),
    /// 建议类型包含指定关键词
    RecommendationContains(String),
    /// 涨跌幅范围
    ChangePctRange(f64, f64),
    /// 评分等级
    GradeIn(Vec<String>),
}

impl FilterCondition {
    fn parse_risk_level(level: &str) -> Option<&'static str> {
        let raw = level.trim();
        let lower = raw.to_lowercase();
        match lower.as_str() {
            "very_low" => Some("very_low"),
            "low" => Some("low"),
            "medium" => Some("medium"),
            "high" => Some("high"),
            "extreme" => Some("extreme"),
            _ => match raw {
                "极低" => Some("very_low"),
                "低" => Some("low"),
                "中" => Some("medium"),
                "高" => Some("high"),
                "极高" => Some("extreme"),
                _ => None,
            },
        }
    }

    /// 检查股票是否满足条件
    pub fn matches(&self, score: &StockScore) -> bool {
        match self {
            FilterCondition::ScoreAbove(threshold) => score.total_score >= *threshold,
            FilterCondition::ScoreBelow(threshold) => score.total_score <= *threshold,
            FilterCondition::TechnicalAbove(threshold) => score.technical_score >= *threshold,
            FilterCondition::TrendAbove(threshold) => score.trend_score >= *threshold,
            FilterCondition::MomentumAbove(threshold) => score.momentum_score >= *threshold,
            FilterCondition::RiskLevelIn(levels) => {
                let score_level = Self::parse_risk_level(&score.risk_level);
                levels.iter().any(|l| {
                    let query_level = Self::parse_risk_level(l);
                    match (score_level, query_level) {
                        (Some(a), Some(b)) => a == b,
                        _ => score.risk_level.eq_ignore_ascii_case(l),
                    }
                })
            }
            FilterCondition::RecommendationContains(keyword) => {
                score.recommendation.contains(keyword)
            }
            FilterCondition::ChangePctRange(min, max) => {
                // 需要 StockScore 包含涨跌幅字段
                true // 暂时总是通过
            }
            FilterCondition::GradeIn(grades) => {
                grades.iter().any(|g| score.grade.eq_ignore_ascii_case(g))
            }
        }
    }
}

/// 排序字段
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum SortField {
    /// 综合评分
    TotalScore,
    /// 技术评分
    TechnicalScore,
    /// 趋势评分
    TrendScore,
    /// 动量评分
    MomentumScore,
    /// 风险评分
    RiskScore,
}

/// 排序方向
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum SortOrder {
    /// 升序
    Ascending,
    /// 降序
    Descending,
}

/// 选股器
#[derive(Debug, Clone)]
pub struct Screener {
    /// 筛选条件列表 (AND 逻辑)
    filters: Vec<FilterCondition>,
    /// 排序字段
    sort_by: SortField,
    /// 排序方向
    sort_order: SortOrder,
    /// 返回数量限制
    limit: usize,
}

impl Screener {
    /// 创建新的选股器
    pub fn new() -> Self {
        Self {
            filters: vec![],
            sort_by: SortField::TotalScore,
            sort_order: SortOrder::Descending,
            limit: 100,
        }
    }

    /// 添加筛选条件
    pub fn add_filter(mut self, condition: FilterCondition) -> Self {
        self.filters.push(condition);
        self
    }

    /// 设置排序字段
    pub fn sort_by(mut self, field: SortField) -> Self {
        self.sort_by = field;
        self
    }

    /// 设置排序方向
    pub fn order(mut self, order: SortOrder) -> Self {
        self.sort_order = order;
        self
    }

    /// 设置返回数量
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// 执行筛选
    pub fn run(&self, stocks: Vec<StockScore>) -> Vec<StockScore> {
        // 1. 筛选
        let mut filtered: Vec<StockScore> = stocks
            .into_iter()
            .filter(|s| self.filters.iter().all(|f| f.matches(s)))
            .collect();

        // 2. 排序
        filtered.sort_by(|a, b| {
            let (va, vb) = match self.sort_by {
                SortField::TotalScore => (a.total_score, b.total_score),
                SortField::TechnicalScore => (a.technical_score, b.technical_score),
                SortField::TrendScore => (a.trend_score, b.trend_score),
                SortField::MomentumScore => (a.momentum_score, b.momentum_score),
                SortField::RiskScore => (a.risk_score, b.risk_score),
            };

            match self.sort_order {
                SortOrder::Ascending => va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal),
                SortOrder::Descending => vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal),
            }
        });

        // 3. 限制数量
        filtered.truncate(self.limit);

        filtered
    }

    /// 获取筛选条件数量
    pub fn filter_count(&self) -> usize {
        self.filters.len()
    }
}

impl Default for Screener {
    fn default() -> Self {
        Self::new()
    }
}

/// 预置选股策略
pub struct ScreenerPresets;

impl ScreenerPresets {
    /// 高评分低风险
    pub fn high_score_low_risk() -> Screener {
        Screener::new()
            .add_filter(FilterCondition::ScoreAbove(70.0))
            .add_filter(FilterCondition::TechnicalAbove(50.0))
            .add_filter(FilterCondition::RiskLevelIn(vec![
                "low".to_string(),
                "medium".to_string(),
            ]))
            .sort_by(SortField::TotalScore)
            .limit(20)
    }

    /// 超跌反弹候选
    pub fn oversold_bounce() -> Screener {
        Screener::new()
            .add_filter(FilterCondition::TechnicalAbove(30.0))
            .add_filter(FilterCondition::MomentumAbove(40.0))
            .add_filter(FilterCondition::RecommendationContains("可考虑".to_string()))
            .sort_by(SortField::MomentumScore)
            .limit(30)
    }

    /// 强势突破
    pub fn strong_momentum() -> Screener {
        Screener::new()
            .add_filter(FilterCondition::ScoreAbove(65.0))
            .add_filter(FilterCondition::MomentumAbove(70.0))
            .add_filter(FilterCondition::TrendAbove(60.0))
            .sort_by(SortField::MomentumScore)
            .limit(20)
    }

    /// 保守投资
    pub fn conservative() -> Screener {
        Screener::new()
            .add_filter(FilterCondition::ScoreAbove(60.0))
            .add_filter(FilterCondition::TechnicalAbove(55.0))
            .add_filter(FilterCondition::RiskLevelIn(vec!["low".to_string()]))
            .add_filter(FilterCondition::RecommendationContains("买入".to_string()))
            .sort_by(SortField::TechnicalScore)
            .limit(10)
    }

    /// 所有可买入
    pub fn all_buyable() -> Screener {
        Screener::new()
            .add_filter(FilterCondition::RecommendationContains("买入".to_string()))
            .sort_by(SortField::TotalScore)
            .limit(50)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_scores() -> Vec<StockScore> {
        vec![
            StockScore {
                code: "000001".to_string(),
                date: "2026-01-07".to_string(),
                total_score: 75.0,
                technical_score: 60.0,
                trend_score: 70.0,
                momentum_score: 80.0,
                risk_score: 30.0,
                grade: "B".to_string(),
                recommendation: "建议买入".to_string(),
                risk_level: "medium".to_string(),
                risk_warnings: vec![],
                signals: vec![],
            },
            StockScore {
                code: "000002".to_string(),
                date: "2026-01-07".to_string(),
                total_score: 55.0,
                technical_score: 45.0,
                trend_score: 50.0,
                momentum_score: 60.0,
                risk_score: 50.0,
                grade: "C".to_string(),
                recommendation: "观望".to_string(),
                risk_level: "high".to_string(),
                risk_warnings: vec![],
                signals: vec![],
            },
            StockScore {
                code: "600000".to_string(),
                date: "2026-01-07".to_string(),
                total_score: 82.0,
                technical_score: 70.0,
                trend_score: 80.0,
                momentum_score: 75.0,
                risk_score: 20.0,
                grade: "A".to_string(),
                recommendation: "强烈买入".to_string(),
                risk_level: "low".to_string(),
                risk_warnings: vec![],
                signals: vec![],
            },
        ]
    }

    #[test]
    fn test_score_filter() {
        let stocks = sample_scores();
        let screener = Screener::new()
            .add_filter(FilterCondition::ScoreAbove(60.0));
        
        let result = screener.run(stocks);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_risk_level_filter() {
        let stocks = sample_scores();
        let screener = Screener::new()
            .add_filter(FilterCondition::RiskLevelIn(vec!["low".to_string()]));
        
        let result = screener.run(stocks);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].code, "600000");
    }

    #[test]
    fn test_sorting() {
        let stocks = sample_scores();
        let screener = Screener::new()
            .sort_by(SortField::TotalScore)
            .order(SortOrder::Descending);
        
        let result = screener.run(stocks);
        assert_eq!(result[0].code, "600000"); // 82 分最高
    }

    #[test]
    fn test_preset_high_score_low_risk() {
        let stocks = sample_scores();
        let screener = ScreenerPresets::high_score_low_risk();
        
        let result = screener.run(stocks);
        assert!(result.iter().all(|s| s.total_score >= 70.0));
    }

    #[test]
    fn test_limit() {
        let stocks = sample_scores();
        let screener = Screener::new().limit(1);
        
        let result = screener.run(stocks);
        assert_eq!(result.len(), 1);
    }
}
