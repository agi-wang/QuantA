//! quant-core: 核心计算引擎
//!
//! 技术指标、回测引擎、策略库、评分系统、Alpha因子、风险管理、选股器、并行计算、硬件优化、GPU加速
//! AI决策仪表盘、交易规则引擎

pub mod indicators;
pub mod backtest;
pub mod scoring;
pub mod strategies;
pub mod alpha101;
pub mod factors;
pub mod risk;
pub mod screener;
pub mod signals;
pub mod parallel;
pub mod trading_strategies;
pub mod classic_strategies;
pub mod hardware;
pub mod gpu;
pub mod portfolio_backtest;
pub mod trading_rules;
pub mod ai_dashboard;

pub use indicators::*;
pub use backtest::*;
pub use scoring::*;
pub use strategies::*;
pub use alpha101::*;
pub use factors::*;
pub use risk::*;
pub use screener::*;
pub use signals::*;
pub use parallel::*;
pub use trading_strategies::*;
pub use classic_strategies::*;
pub use hardware::*;
pub use gpu::*;
pub use portfolio_backtest::*;
pub use trading_rules::*;
pub use ai_dashboard::*;
