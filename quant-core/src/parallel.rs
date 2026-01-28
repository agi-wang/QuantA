//! 高性能并行计算模块
//!
//! 使用 Rayon 实现多股票批量并行计算
//! 
//! 性能优化:
//! - 多核并行处理多只股票
//! - 预分配内存减少 allocation
//! - 滑动窗口 O(n) 算法
//! - 批量回测并行化

use rayon::prelude::*;
use quant_data::DailyQuote;
use crate::backtest::{BacktestEngine, BacktestResult, Strategy};
use crate::indicators::calculate_all;
use crate::scoring::{ScoringEngine, StockScore};

/// 批量回测结果
#[derive(Debug, Clone, serde::Serialize)]
pub struct BatchBacktestResult {
    pub code: String,
    pub result: BacktestResult,
}

/// 并行批量回测
/// 
/// 使用 Rayon 多线程并行处理多只股票的回测
/// 
/// # Arguments
/// * `stocks` - 股票代码和对应的K线数据
/// * `strategy` - 策略实例
/// * `initial_capital` - 初始资金
/// 
/// # Returns
/// 批量回测结果，按收益率降序排列
pub fn parallel_backtest<S: Strategy + Sync>(
    stocks: &[(String, Vec<DailyQuote>)],
    strategy: &S,
    initial_capital: f64,
) -> Vec<BatchBacktestResult> {
    let engine = BacktestEngine::new(initial_capital);
    
    let mut results: Vec<BatchBacktestResult> = stocks
        .par_iter()
        .filter(|(_, quotes)| quotes.len() >= 60)
        .map(|(code, quotes)| {
            let result = engine.run(quotes, strategy);
            BatchBacktestResult {
                code: code.clone(),
                result,
            }
        })
        .collect();
    
    // 按收益率降序排列
    results.sort_by(|a, b| {
        b.result.total_return
            .partial_cmp(&a.result.total_return)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    
    results
}

/// 并行计算多只股票的指标
pub fn parallel_calculate_indicators(
    stocks: &[(String, Vec<f64>, Vec<f64>, Vec<f64>)], // (code, highs, lows, closes)
) -> Vec<(String, Vec<quant_data::Indicators>)> {
    stocks
        .par_iter()
        .map(|(code, highs, lows, closes)| {
            let indicators = calculate_all(highs, lows, closes);
            (code.clone(), indicators)
        })
        .collect()
}

/// 并行计算多只股票的评分
pub fn parallel_scoring(
    stocks: &[(String, Vec<DailyQuote>)],
) -> Vec<StockScore> {
    let mut scores: Vec<StockScore> = stocks
        .par_iter()
        .filter_map(|(_code, quotes)| {
            if quotes.len() >= 20 {
                ScoringEngine::score(quotes)
            } else {
                None
            }
        })
        .collect();
    
    // 按总分降序
    scores.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    
    scores
}

/// 并行策略对比
/// 
/// 在同一只股票上测试多个策略
pub fn parallel_strategy_compare(
    quotes: &[DailyQuote],
    strategies: &[Box<dyn Strategy>],
    initial_capital: f64,
) -> Vec<BacktestResult> {
    let engine = BacktestEngine::new(initial_capital);
    
    strategies
        .par_iter()
        .map(|strategy| engine.run(quotes, strategy.as_ref()))
        .collect()
}

/// 性能基准测试
#[cfg(test)]
mod bench {
    use super::*;
    use std::time::Instant;
    
    /// 生成测试数据
    fn generate_test_quotes(count: usize) -> Vec<DailyQuote> {
        (0..count)
            .map(|i| DailyQuote {
                code: "TEST".to_string(),
                date: chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap() 
                    + chrono::Duration::days(i as i64),
                open: 10.0 + (i as f64 * 0.01),
                high: 10.5 + (i as f64 * 0.01),
                low: 9.5 + (i as f64 * 0.01),
                close: 10.2 + (i as f64 * 0.01),
                volume: 1000000.0,
                turnover: Some(10000000.0),
                change_pct: Some(0.5),
            })
            .collect()
    }
    
    #[test]
    fn bench_parallel_backtest() {
        // 生成100只股票的测试数据
        let stocks: Vec<(String, Vec<DailyQuote>)> = (0..100)
            .map(|i| (format!("{:06}", i), generate_test_quotes(500)))
            .collect();
        
        let strategy = crate::backtest::DualMAStrategy::default();
        
        let start = Instant::now();
        let results = parallel_backtest(&stocks, &strategy, 100000.0);
        let elapsed = start.elapsed();
        
        println!("并行回测 100 只股票 x 500 天: {:?}", elapsed);
        println!("平均每只: {:?}", elapsed / 100);
        assert_eq!(results.len(), 100);
    }
}
