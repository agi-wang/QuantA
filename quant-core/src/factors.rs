//! 因子系统框架
//!
//! 统一的因子计算框架，支持:
//! - 技术因子 (动量、波动率、趋势)
//! - Alpha 因子 (WorldQuant 101)
//! - 基本面因子 (待扩展)

use serde::{Deserialize, Serialize};

/// 因子类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FactorCategory {
    /// 技术面因子
    Technical,
    /// 动量因子
    Momentum,
    /// 价值因子
    Value,
    /// 质量因子
    Quality,
    /// 波动率因子
    Volatility,
    /// 情绪因子
    Sentiment,
    /// Alpha 因子
    Alpha,
}

/// 因子计算结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorResult {
    /// 因子名称
    pub name: String,
    /// 因子类别
    pub category: FactorCategory,
    /// 因子值序列
    pub values: Vec<Option<f64>>,
    /// 信息系数 (IC) - 因子值与未来收益的相关性
    pub ic: Option<f64>,
    /// 信息比率 (IR) - IC 的稳定性
    pub ir: Option<f64>,
    /// 因子换手率
    pub turnover: Option<f64>,
}

/// 因子计算 Trait
pub trait Factor: Send + Sync {
    /// 因子名称
    fn name(&self) -> &str;
    
    /// 因子类别
    fn category(&self) -> FactorCategory;
    
    /// 计算因子值
    fn calculate(&self, data: &FactorData) -> Vec<Option<f64>>;
    
    /// 计算完整结果 (含 IC/IR)
    fn compute(&self, data: &FactorData) -> FactorResult {
        let values = self.calculate(data);
        FactorResult {
            name: self.name().to_string(),
            category: self.category(),
            values,
            ic: None,
            ir: None,
            turnover: None,
        }
    }
}

/// 因子计算输入数据
#[derive(Debug, Clone)]
pub struct FactorData {
    pub open: Vec<f64>,
    pub high: Vec<f64>,
    pub low: Vec<f64>,
    pub close: Vec<f64>,
    pub volume: Vec<f64>,
    pub amount: Option<Vec<f64>>,
    /// 未来收益率 (用于 IC 计算)
    pub future_returns: Option<Vec<f64>>,
}

impl FactorData {
    pub fn new(open: Vec<f64>, high: Vec<f64>, low: Vec<f64>, close: Vec<f64>, volume: Vec<f64>) -> Self {
        Self {
            open,
            high,
            low,
            close,
            volume,
            amount: None,
            future_returns: None,
        }
    }

    pub fn len(&self) -> usize {
        self.close.len()
    }

    pub fn is_empty(&self) -> bool {
        self.close.is_empty()
    }

    /// 计算收益率序列
    pub fn returns(&self) -> Vec<Option<f64>> {
        self.close
            .windows(2)
            .map(|w| {
                if w[0] != 0.0 {
                    Some((w[1] - w[0]) / w[0])
                } else {
                    None
                }
            })
            .collect()
    }
}

// ============ 内置因子实现 ============

/// 动量因子 (N日收益率)
pub struct MomentumFactor {
    period: usize,
}

impl MomentumFactor {
    pub fn new(period: usize) -> Self {
        Self { period }
    }
}

impl Factor for MomentumFactor {
    fn name(&self) -> &str {
        "Momentum"
    }

    fn category(&self) -> FactorCategory {
        FactorCategory::Momentum
    }

    fn calculate(&self, data: &FactorData) -> Vec<Option<f64>> {
        let n = data.len();
        let mut result = vec![None; n];

        for i in self.period..n {
            let prev = data.close[i - self.period];
            if prev != 0.0 {
                result[i] = Some((data.close[i] - prev) / prev);
            }
        }

        result
    }
}

/// 波动率因子 (N日标准差)
pub struct VolatilityFactor {
    period: usize,
}

impl VolatilityFactor {
    pub fn new(period: usize) -> Self {
        Self { period }
    }
}

impl Factor for VolatilityFactor {
    fn name(&self) -> &str {
        "Volatility"
    }

    fn category(&self) -> FactorCategory {
        FactorCategory::Volatility
    }

    fn calculate(&self, data: &FactorData) -> Vec<Option<f64>> {
        let n = data.len();
        let mut result = vec![None; n];

        for i in self.period..n {
            let slice = &data.close[(i - self.period + 1)..=i];
            let mean: f64 = slice.iter().sum::<f64>() / self.period as f64;
            let variance: f64 = slice.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / self.period as f64;
            result[i] = Some(variance.sqrt());
        }

        result
    }
}

/// RSI 因子
pub struct RSIFactor {
    period: usize,
}

impl RSIFactor {
    pub fn new(period: usize) -> Self {
        Self { period }
    }
}

impl Factor for RSIFactor {
    fn name(&self) -> &str {
        "RSI"
    }

    fn category(&self) -> FactorCategory {
        FactorCategory::Technical
    }

    fn calculate(&self, data: &FactorData) -> Vec<Option<f64>> {
        let n = data.len();
        let mut result = vec![None; n];

        if n < self.period + 1 {
            return result;
        }

        let mut gains = Vec::new();
        let mut losses = Vec::new();

        for i in 1..n {
            let change = data.close[i] - data.close[i - 1];
            if change > 0.0 {
                gains.push(change);
                losses.push(0.0);
            } else {
                gains.push(0.0);
                losses.push(-change);
            }
        }

        let mut avg_gain: f64 = gains[..self.period].iter().sum::<f64>() / self.period as f64;
        let mut avg_loss: f64 = losses[..self.period].iter().sum::<f64>() / self.period as f64;

        result[self.period] = if avg_loss > 0.0 {
            Some(100.0 - 100.0 / (1.0 + avg_gain / avg_loss))
        } else {
            Some(100.0)
        };

        for i in self.period..gains.len() {
            avg_gain = (avg_gain * (self.period - 1) as f64 + gains[i]) / self.period as f64;
            avg_loss = (avg_loss * (self.period - 1) as f64 + losses[i]) / self.period as f64;

            result[i + 1] = if avg_loss > 0.0 {
                Some(100.0 - 100.0 / (1.0 + avg_gain / avg_loss))
            } else {
                Some(100.0)
            };
        }

        result
    }
}

/// 换手率因子
pub struct TurnoverFactor {
    period: usize,
}

impl TurnoverFactor {
    pub fn new(period: usize) -> Self {
        Self { period }
    }
}

impl Factor for TurnoverFactor {
    fn name(&self) -> &str {
        "Turnover"
    }

    fn category(&self) -> FactorCategory {
        FactorCategory::Technical
    }

    fn calculate(&self, data: &FactorData) -> Vec<Option<f64>> {
        let n = data.len();
        let mut result = vec![None; n];

        for i in self.period..n {
            let avg_volume: f64 = data.volume[(i - self.period + 1)..=i].iter().sum::<f64>() / self.period as f64;
            if avg_volume > 0.0 {
                result[i] = Some(data.volume[i] / avg_volume);
            }
        }

        result
    }
}

/// 真实波幅 (ATR) 因子
pub struct ATRFactor {
    period: usize,
}

impl ATRFactor {
    pub fn new(period: usize) -> Self {
        Self { period }
    }
}

impl Factor for ATRFactor {
    fn name(&self) -> &str {
        "ATR"
    }

    fn category(&self) -> FactorCategory {
        FactorCategory::Volatility
    }

    fn calculate(&self, data: &FactorData) -> Vec<Option<f64>> {
        let n = data.len();
        let mut result = vec![None; n];

        if n < 2 {
            return result;
        }

        // 计算 True Range
        let mut tr = vec![0.0; n];
        tr[0] = data.high[0] - data.low[0];

        for i in 1..n {
            let hl = data.high[i] - data.low[i];
            let hc = (data.high[i] - data.close[i - 1]).abs();
            let lc = (data.low[i] - data.close[i - 1]).abs();
            tr[i] = hl.max(hc).max(lc);
        }

        // 计算 ATR (简单移动平均)
        for i in (self.period - 1)..n {
            let avg: f64 = tr[(i - self.period + 1)..=i].iter().sum::<f64>() / self.period as f64;
            result[i] = Some(avg);
        }

        result
    }
}

/// 因子注册表
pub struct FactorRegistry {
    factors: Vec<Box<dyn Factor>>,
}

impl FactorRegistry {
    pub fn new() -> Self {
        Self { factors: vec![] }
    }

    /// 注册因子
    pub fn register(&mut self, factor: Box<dyn Factor>) {
        self.factors.push(factor);
    }

    /// 创建包含常用因子的注册表
    pub fn default_factors() -> Self {
        let mut registry = Self::new();
        registry.register(Box::new(MomentumFactor::new(5)));
        registry.register(Box::new(MomentumFactor::new(10)));
        registry.register(Box::new(MomentumFactor::new(20)));
        registry.register(Box::new(VolatilityFactor::new(20)));
        registry.register(Box::new(RSIFactor::new(14)));
        registry.register(Box::new(TurnoverFactor::new(5)));
        registry.register(Box::new(ATRFactor::new(14)));
        registry
    }

    /// 计算所有因子
    pub fn compute_all(&self, data: &FactorData) -> Vec<FactorResult> {
        self.factors.iter().map(|f| f.compute(data)).collect()
    }

    /// 获取因子数量
    pub fn len(&self) -> usize {
        self.factors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.factors.is_empty()
    }
}

impl Default for FactorRegistry {
    fn default() -> Self {
        Self::default_factors()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_data() -> FactorData {
        FactorData::new(
            vec![10.0, 10.5, 10.3, 10.8, 11.0, 10.9, 11.2, 11.5, 11.3, 11.8],
            vec![10.5, 10.8, 10.6, 11.0, 11.2, 11.1, 11.5, 11.8, 11.6, 12.0],
            vec![9.8, 10.2, 10.0, 10.5, 10.8, 10.6, 11.0, 11.3, 11.0, 11.5],
            vec![10.2, 10.3, 10.5, 10.9, 11.0, 10.8, 11.3, 11.6, 11.4, 11.9],
            vec![1000.0, 1200.0, 1100.0, 1500.0, 1300.0, 1400.0, 1600.0, 1800.0, 1700.0, 1900.0],
        )
    }

    #[test]
    fn test_momentum_factor() {
        let data = sample_data();
        let factor = MomentumFactor::new(5);
        let values = factor.calculate(&data);
        
        assert!(values[5].is_some());
        assert!(values[4].is_none());
    }

    #[test]
    fn test_volatility_factor() {
        let data = sample_data();
        let factor = VolatilityFactor::new(5);
        let values = factor.calculate(&data);
        
        assert!(values[5].is_some());
        assert!(values[5].unwrap() > 0.0);
    }

    #[test]
    fn test_rsi_factor() {
        let data = sample_data();
        let factor = RSIFactor::new(5);
        let values = factor.calculate(&data);
        
        // RSI 应该在 0-100 之间
        for v in values.iter().flatten() {
            assert!(*v >= 0.0 && *v <= 100.0);
        }
    }

    #[test]
    fn test_factor_registry() {
        let registry = FactorRegistry::default_factors();
        let data = sample_data();
        let results = registry.compute_all(&data);
        
        assert!(!results.is_empty());
        assert_eq!(results.len(), registry.len());
    }
}
