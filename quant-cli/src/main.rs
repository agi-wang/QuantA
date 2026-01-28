//! QuantA CLI 工具
//!
//! 策略开发辅助命令:
//! - new-strategy: 生成策略模板

use clap::{Parser, Subcommand};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::collections::HashMap;

use quant_data::{DataLake, DailyQuote};
use quant_core::{ExecutionPrice, PortfolioBacktestConfig, PortfolioBacktestEngine};

#[derive(Parser)]
#[command(name = "qcli")]
#[command(author = "QuantA Team")]
#[command(version = "0.1.0")]
#[command(about = "QuantA 量化交易平台命令行工具")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 生成新的交易策略模板
    NewStrategy {
        /// 策略名称 (snake_case 格式)
        name: String,
        
        /// 策略描述
        #[arg(short, long, default_value = "自定义交易策略")]
        description: String,
    },
    
    /// 列出所有可用策略
    ListStrategies,

    /// 主题组合回测（默认：航天题材）
    ThemeBacktest {
        /// 数据湖路径
        #[arg(long, default_value = "./data/quant_lake.db")]
        lake: String,

        /// 市场（默认 A 股）
        #[arg(long, default_value = "a_share")]
        market: String,

        /// 标的名称匹配正则（默认：航天/航空/卫星/火箭/航发）
        #[arg(long, default_value = r"(航天|卫星|火箭|航发)")]
        name_regex: String,

        /// 标的名称排除正则（默认排除民航公司与明显非题材）
        #[arg(long, default_value = r"(南方航空|春秋航空|吉祥航空|华夏航空|卫星化学)")]
        exclude_regex: String,

        /// 回测区间开始（YYYY-MM-DD）
        #[arg(long, default_value = "2025-01-01")]
        start: String,

        /// 回测区间结束（YYYY-MM-DD；为空则使用数据湖 latest_date）
        #[arg(long, default_value = "")]
        end: String,

        /// 初始资金
        #[arg(long, default_value_t = 1_000_000.0)]
        capital: f64,

        /// TopN（动量）
        #[arg(long, default_value_t = 10)]
        top_n: usize,

        /// 动量回看天数
        #[arg(long, default_value_t = 20)]
        lookback_days: usize,

        /// 再平衡周期（天）
        #[arg(long, default_value_t = 5)]
        rebalance_days: usize,

        /// 最大总仓位（0-1）
        #[arg(long, default_value_t = 0.8)]
        max_total: f64,

        /// 最大单票仓位（0-1）
        #[arg(long, default_value_t = 0.1)]
        max_single: f64,

        /// 成交价模型: next_open|next_close|close
        #[arg(long, default_value = "next_open")]
        exec: String,

        /// 滑点(bps)
        #[arg(long, default_value_t = 0.0)]
        slippage_bps: f64,

        /// 回撤熔断阈值（0-1）
        #[arg(long, default_value_t = 0.12)]
        dd_cb: f64,

        /// 熔断后暂停开仓天数
        #[arg(long, default_value_t = 5)]
        dd_halt_days: usize,

        /// 输出 JSON 文件
        #[arg(long, default_value = "./data/theme_backtest.json")]
        out: String,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    
    match cli.command {
        Commands::NewStrategy { name, description } => {
            create_strategy(&name, &description)?;
        }
        Commands::ListStrategies => {
            list_strategies()?;
        }
        Commands::ThemeBacktest {
            lake,
            market,
            name_regex,
            exclude_regex,
            start,
            end,
            capital,
            top_n,
            lookback_days,
            rebalance_days,
            max_total,
            max_single,
            exec,
            slippage_bps,
            dd_cb,
            dd_halt_days,
            out,
        } => {
            run_theme_backtest(
                &lake,
                &market,
                &name_regex,
                &exclude_regex,
                &start,
                &end,
                capital,
                top_n,
                lookback_days,
                rebalance_days,
                max_total,
                max_single,
                &exec,
                slippage_bps,
                dd_cb,
                dd_halt_days,
                &out,
            )?;
        }
    }
    
    Ok(())
}

/// 生成策略模板文件
fn create_strategy(name: &str, description: &str) -> anyhow::Result<()> {
    // 验证名称格式
    if !name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
        anyhow::bail!("策略名称必须为 snake_case 格式 (小写字母和下划线)");
    }
    
    // 生成 PascalCase 结构体名
    let struct_name: String = name
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect();
    
    // 策略模板
    let template = format!(r#"//! {description}
//!
//! 自动生成的策略模板

use crate::{{Strategy, StrategyMeta, Signal, SignalType}};
use quant_data::DailyQuote;

/// {struct_name} 策略
/// 
/// {description}
pub struct {struct_name};

impl Strategy for {struct_name} {{
    fn meta(&self) -> StrategyMeta {{
        StrategyMeta {{
            id: "{name}".to_string(),
            name: "{struct_name}".to_string(),
            description: "{description}".to_string(),
            category: "custom".to_string(),
        }}
    }}
    
    fn generate_signals(&self, quotes: &[DailyQuote]) -> Vec<Signal> {{
        let mut signals = Vec::new();
        
        if quotes.len() < 60 {{
            return signals;
        }}
        
        // TODO: 实现您的策略逻辑
        // 
        // 示例: 简单MA交叉策略
        // 
        // for i in 20..quotes.len() {{
        //     let ma5 = quotes[i-4..=i].iter().map(|q| q.close).sum::<f64>() / 5.0;
        //     let ma20 = quotes[i-19..=i].iter().map(|q| q.close).sum::<f64>() / 20.0;
        //     
        //     let prev_ma5 = quotes[i-5..i].iter().map(|q| q.close).sum::<f64>() / 5.0;
        //     let prev_ma20 = quotes[i-20..i-1].iter().map(|q| q.close).sum::<f64>() / 20.0;
        //     
        //     // 金叉买入
        //     if prev_ma5 <= prev_ma20 && ma5 > ma20 {{
        //         signals.push(Signal {{
        //             date: quotes[i].date.to_string(),
        //             signal_type: SignalType::Buy,
        //             price: quotes[i].close,
        //             reason: "MA5 上穿 MA20".to_string(),
        //         }});
        //     }}
        //     
        //     // 死叉卖出
        //     if prev_ma5 >= prev_ma20 && ma5 < ma20 {{
        //         signals.push(Signal {{
        //             date: quotes[i].date.to_string(),
        //             signal_type: SignalType::Sell,
        //             price: quotes[i].close,
        //             reason: "MA5 下穿 MA20".to_string(),
        //         }});
        //     }}
        // }}
        
        signals
    }}
}}

#[cfg(test)]
mod tests {{
    use super::*;
    
    #[test]
    fn test_{name}_meta() {{
        let strategy = {struct_name};
        let meta = strategy.meta();
        assert_eq!(meta.id, "{name}");
        assert_eq!(meta.category, "custom");
    }}
}}
"#, 
        description = description,
        struct_name = struct_name,
        name = name,
    );
    
    // 写入文件
    let strategies_dir = Path::new("quant-core/src/strategies");
    let file_path = strategies_dir.join(format!("{}.rs", name));
    
    // 检查目录是否存在
    if !strategies_dir.exists() {
        fs::create_dir_all(strategies_dir)?;
    }
    
    // 检查文件是否已存在
    if file_path.exists() {
        anyhow::bail!("策略文件已存在: {:?}", file_path);
    }
    
    fs::write(&file_path, template)?;
    
    println!("✅ 策略模板已创建: {:?}", file_path);
    println!();
    println!("📝 下一步操作:");
    println!("   1. 编辑 {} 实现您的策略逻辑", file_path.display());
    println!("   2. 在 quant-core/src/strategies/mod.rs 中添加:");
    println!("      mod {};", name);
    println!("      pub use {}::{};", name, struct_name);
    println!("   3. 运行 cargo check -p quant-core 验证编译");
    
    Ok(())
}

/// 列出所有可用策略
fn list_strategies() -> anyhow::Result<()> {
    let strategies_dir = Path::new("quant-core/src/strategies");
    
    if !strategies_dir.exists() {
        println!("策略目录不存在");
        return Ok(());
    }
    
    println!("📋 可用策略列表:");
    println!();
    
    for entry in fs::read_dir(strategies_dir)? {
        let entry = entry?;
        let path = entry.path();
        
        if path.extension().map_or(false, |ext| ext == "rs") {
            if let Some(stem) = path.file_stem() {
                let name = stem.to_string_lossy();
                if name != "mod" {
                    println!("   - {}", name);
                }
            }
        }
    }
    
    Ok(())
}

fn run_theme_backtest(
    lake_path: &str,
    market: &str,
    name_regex: &str,
    exclude_regex: &str,
    start: &str,
    end: &str,
    capital: f64,
    top_n: usize,
    lookback_days: usize,
    rebalance_days: usize,
    max_total: f64,
    max_single: f64,
    exec: &str,
    slippage_bps: f64,
    dd_cb: f64,
    dd_halt_days: usize,
    out_path: &str,
) -> anyhow::Result<()> {
    let rx = Regex::new(name_regex)?;
    let ex = Regex::new(exclude_regex)?;
    let lake = DataLake::open_readonly(lake_path)?;
    let mut universe: Vec<String> = lake
        .list_symbols(market)?
        .into_iter()
        .filter(|s| s.symbol.len() == 6 && s.symbol.chars().all(|c| c.is_ascii_digit()))
        .filter(|s| {
            s.name
                .as_deref()
                .map(|n| rx.is_match(n) && !ex.is_match(n))
                .unwrap_or(false)
        })
        .map(|s| s.symbol)
        .collect();
    universe.sort();

    if universe.len() < 2 {
        anyhow::bail!("主题 universe 太小（{}）", universe.len());
    }

    let end_date = if end.trim().is_empty() {
        lake.get_stats()?
            .latest_date
            .ok_or_else(|| anyhow::anyhow!("数据湖 latest_date 为空"))?
    } else {
        end.trim().to_string()
    };

    let mut quotes_by_symbol: HashMap<String, Vec<DailyQuote>> = HashMap::new();
    for sym in universe.iter() {
        let q = lake.get_quotes_range_market(market, sym, start, &end_date)?;
        if !q.is_empty() {
            quotes_by_symbol.insert(sym.clone(), q);
        }
    }

    if quotes_by_symbol.len() < 2 {
        anyhow::bail!("有效标的数量不足（{}）", quotes_by_symbol.len());
    }

    let exec_price = match exec {
        "close" => ExecutionPrice::Close,
        "next_close" => ExecutionPrice::NextClose,
        _ => ExecutionPrice::NextOpen,
    };

    let mut cfg = PortfolioBacktestConfig::default();
    cfg.execution_price = exec_price;
    cfg.slippage_bps = slippage_bps;
    cfg.top_n = top_n.max(1);
    cfg.lookback_days = lookback_days.max(2);
    cfg.rebalance_days = rebalance_days.max(1);
    cfg.max_total_investment_pct = max_total;
    cfg.max_single_position_pct = max_single;
    cfg.drawdown_circuit_breaker_pct = dd_cb;
    cfg.drawdown_halt_days = dd_halt_days;

    let result = PortfolioBacktestEngine::run(capital, &quotes_by_symbol, cfg)?;
    let payload = serde_json::json!({
        "theme": { "market": market, "name_regex": name_regex },
        "range": { "start": start, "end": end_date },
        "symbols": quotes_by_symbol.keys().cloned().collect::<Vec<_>>(),
        "result": result,
    });

    std::fs::write(out_path, serde_json::to_string_pretty(&payload)?)?;

    let r = payload.get("result").unwrap();
    println!("theme market: {}", market);
    println!("universe: {} symbols", quotes_by_symbol.len());
    println!("range: {} ~ {}", start, end_date);
    println!("total_return: {}", r.get("total_return").unwrap_or(&serde_json::Value::Null));
    println!("annual_return: {}", r.get("annual_return").unwrap_or(&serde_json::Value::Null));
    println!("max_drawdown: {}", r.get("max_drawdown").unwrap_or(&serde_json::Value::Null));
    println!("sharpe_ratio: {}", r.get("sharpe_ratio").unwrap_or(&serde_json::Value::Null));
    println!("trade_count: {}", r.get("trade_count").unwrap_or(&serde_json::Value::Null));
    println!("out: {}", out_path);
    Ok(())
}
