//! AKShare 数据抓取器
//! 
//! 通过 subprocess 调用 Python akshare 脚本获取数据
//! 统一使用 akshare 作为数据源

use anyhow::{Result, anyhow};
use std::process::Command;
use std::path::PathBuf;
use crate::models::{DailyQuote, IntradayBar, Stock};

/// AKShare 数据抓取器
pub struct Fetcher {
    script_path: PathBuf,
    python_path: String,
}

impl Fetcher {
    pub fn new() -> Self {
        // 查找脚本路径
        let script_path = Self::find_script_path();
        let python_path = Self::find_python_path();
        
        Self {
            script_path,
            python_path,
        }
    }
    
    /// 查找 Python 脚本路径
    fn find_script_path() -> PathBuf {
        // 尝试多个可能的路径
        let candidates = [
            "./scripts/akshare_fetcher.py",
            "../scripts/akshare_fetcher.py",
            "scripts/akshare_fetcher.py",
        ];
        
        for path in &candidates {
            let p = PathBuf::from(path);
            if p.exists() {
                return p;
            }
        }
        
        // 默认返回相对路径
        PathBuf::from("./scripts/akshare_fetcher.py")
    }
    
    /// 查找 Python 解释器 (跨平台: Linux/macOS/Windows)
    pub(crate) fn find_python_path() -> String {
        // 优先使用 uv 管理的 Python
        let candidates = [
            ".venv/bin/python",
            ".venv/bin/python3",
            "python3",
            "python",
            // Windows 上的 Python 启动器 (py.exe)
            "py",
        ];

        for path in &candidates {
            // 注意: Windows 应用执行别名 (python3.exe) 在 Python 未安装时也能
            // spawn 成功, 但实际执行会返回退出码 9009, 所以必须检查退出状态,
            // 而不能只判断 spawn 是否成功
            if let Ok(output) = Command::new(path).arg("--version").output() {
                if output.status.success() {
                    return path.to_string();
                }
            }
        }

        // 兜底: Windows 上 "python3" 通常不存在, 用 py 启动器
        if cfg!(windows) {
            "py".to_string()
        } else {
            "python3".to_string()
        }
    }
    
    /// 执行 Python 脚本
    fn run_script(&self, args: &[&str]) -> Result<serde_json::Value> {
        let output = Command::new(&self.python_path)
            .arg(&self.script_path)
            .args(args)
            .output()?;
        
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("Python 脚本执行失败: {}", stderr));
        }
        
        let stdout = String::from_utf8_lossy(&output.stdout);
        let json: serde_json::Value = serde_json::from_str(&stdout)?;
        
        if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
            let error = json.get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("未知错误");
            return Err(anyhow!("AKShare 错误: {}", error));
        }
        
        Ok(json)
    }
    
    /// 获取 A 股列表
    pub async fn fetch_stock_list(&self) -> Result<Vec<Stock>> {
        let json = tokio::task::spawn_blocking({
            let python_path = self.python_path.clone();
            let script_path = self.script_path.clone();
            move || {
                let output = Command::new(&python_path)
                    .arg(&script_path)
                    .arg("stock_list")
                    .output()?;
                
                if !output.status.success() {
                    return Err(anyhow!("获取股票列表失败"));
                }
                
                let stdout = String::from_utf8_lossy(&output.stdout);
                let json: serde_json::Value = serde_json::from_str(&stdout)?;
                Ok(json)
            }
        }).await??;
        
        let mut stocks = Vec::new();
        
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                stocks.push(Stock {
                    code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    industry: item.get("industry").and_then(|v| v.as_str()).map(String::from),
                    market_cap: item.get("market_cap").and_then(|v| v.as_f64()),
                });
            }
        }
        
        Ok(stocks)
    }
    
    /// 获取日 K 线数据
    pub async fn fetch_daily_quotes(&self, code: &str, limit: usize) -> Result<Vec<DailyQuote>> {
        let code = code.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("daily")
                .arg(&code)
                .arg(limit.to_string())
                .output()?;
            
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow!("获取 K 线失败: {}", stderr));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            
            if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
                let error = json.get("error").and_then(|v| v.as_str()).unwrap_or("未知错误");
                return Err(anyhow!("{}", error));
            }
            
            Ok(json)
        }).await??;
        
        let mut quotes = Vec::new();
        
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                if let Ok(date) = item.get("date").and_then(|v| v.as_str()).unwrap_or("").parse() {
                    quotes.push(DailyQuote {
                        code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        date,
                        open: item.get("open").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        high: item.get("high").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        low: item.get("low").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        close: item.get("close").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        volume: item.get("volume").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        turnover: item.get("turnover").and_then(|v| v.as_f64()),
                        change_pct: item.get("change_pct").and_then(|v| v.as_f64()),
                    });
                }
            }
        }
        
        Ok(quotes)
    }

    /// 按日期区间获取日 K（A 股；前复权；YYYY-MM-DD）
    pub async fn fetch_daily_quotes_range(&self, code: &str, start: &str, end: &str) -> Result<Vec<DailyQuote>> {
        let code = code.to_string();
        let start = start.to_string();
        let end = end.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();

        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("daily")
                .arg(&code)
                .arg("0")
                .arg(&start)
                .arg(&end)
                .output()?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow!("获取 K 线失败: {}", stderr));
            }

            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;

            if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
                let error = json.get("error").and_then(|v| v.as_str()).unwrap_or("未知错误");
                return Err(anyhow!("{}", error));
            }

            Ok(json)
        }).await??;

        let mut quotes = Vec::new();
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                if let Ok(date) = item.get("date").and_then(|v| v.as_str()).unwrap_or("").parse() {
                    quotes.push(DailyQuote {
                        code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        date,
                        open: item.get("open").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        high: item.get("high").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        low: item.get("low").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        close: item.get("close").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        volume: item.get("volume").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        turnover: item.get("turnover").and_then(|v| v.as_f64()),
                        change_pct: item.get("change_pct").and_then(|v| v.as_f64()),
                    });
                }
            }
        }

        Ok(quotes)
    }
    
    /// 获取实时行情 (新增)
    pub async fn fetch_realtime(&self, code: &str) -> Result<serde_json::Value> {
        let code = code.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("realtime")
                .arg(&code)
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取实时行情失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            Ok(json)
        }).await??;
        
        Ok(json.get("data").cloned().unwrap_or_default())
    }
    
    /// 获取分钟数据 (新增)
    pub async fn fetch_minute(&self, code: &str, period: &str) -> Result<serde_json::Value> {
        let code = code.to_string();
        let period = period.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("minute")
                .arg(&code)
                .arg(&period)
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取分钟数据失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            Ok(json)
        }).await??;
        
        Ok(json.get("data").cloned().unwrap_or_default())
    }

    /// 获取 intraday K线（A股，minute 接口；interval_min=60 为小时级）
    pub async fn fetch_intraday_bars(&self, code: &str, interval_min: u32, limit: usize) -> Result<Vec<IntradayBar>> {
        let code = code.to_string();
        let period = interval_min.to_string();
        let limit_str = limit.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();

        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("minute")
                .arg(&code)
                .arg(&period)
                .arg(&limit_str)
                .output()?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow!("获取分钟数据失败: {}", stderr));
            }

            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;

            if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
                let error = json.get("error").and_then(|v| v.as_str()).unwrap_or("未知错误");
                return Err(anyhow!("{}", error));
            }

            Ok(json)
        }).await??;

        fn parse_dt(s: &str) -> Option<chrono::NaiveDateTime> {
            chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok()
                .or_else(|| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").ok())
        }

        let mut out = Vec::new();
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                let dt_str = item
                    .get("datetime")
                    .or_else(|| item.get("time"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let Some(dt) = parse_dt(dt_str) else { continue };
                out.push(IntradayBar {
                    code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    datetime: dt,
                    interval_min,
                    open: item.get("open").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    high: item.get("high").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    low: item.get("low").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    close: item.get("close").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    volume: item.get("volume").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    turnover: None,
                });
            }
        }
        Ok(out)
    }
    
    /// 获取板块列表 (新增)
    pub async fn fetch_sectors(&self) -> Result<serde_json::Value> {
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("sectors")
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取板块列表失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            Ok(json)
        }).await??;
        
        Ok(json.get("data").cloned().unwrap_or_default())
    }

    /// 获取板块列表 (返回结构)
    pub async fn fetch_sector_list(&self) -> Result<Vec<Sector>> {
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("sectors")
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取板块列表失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            Ok(json)
        }).await??;
        
        let mut sectors = Vec::new();
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                sectors.push(Sector {
                    name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                });
            }
        }
        
        Ok(sectors)
    }

    /// 获取板块成分股
    pub async fn fetch_sector_stocks(&self, sector_name: &str) -> Result<Vec<Stock>> {
        let sector_name = sector_name.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("sector_stocks")
                .arg(&sector_name)
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取板块成分股失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            
            if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
                let error = json.get("error").and_then(|v| v.as_str()).unwrap_or("未知错误");
                return Err(anyhow!("{}", error));
            }
            
            Ok(json)
        }).await??;
        
        let mut stocks = Vec::new();
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                stocks.push(Stock {
                    code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    industry: None,
                    market_cap: None,
                });
            }
        }
        
        Ok(stocks)
    }

    /// 获取概念板块列表
    pub async fn fetch_concept_list(&self) -> Result<Vec<Concept>> {
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("concepts")
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取概念板块失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            Ok(json)
        }).await??;
        
        let mut concepts = Vec::new();
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                concepts.push(Concept {
                    name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    change_pct: item.get("change_pct").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    leader: item.get("leader").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                });
            }
        }
        
        Ok(concepts)
    }

    /// 获取概念板块成分股
    pub async fn fetch_concept_stocks(&self, concept_name: &str) -> Result<Vec<Stock>> {
        let concept_name = concept_name.to_string();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        
        let json = tokio::task::spawn_blocking(move || {
            let output = Command::new(&python_path)
                .arg(&script_path)
                .arg("concept_stocks")
                .arg(&concept_name)
                .output()?;
            
            if !output.status.success() {
                return Err(anyhow!("获取概念成分股失败"));
            }
            
            let stdout = String::from_utf8_lossy(&output.stdout);
            let json: serde_json::Value = serde_json::from_str(&stdout)?;
            
            if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
                let error = json.get("error").and_then(|v| v.as_str()).unwrap_or("未知错误");
                return Err(anyhow!("{}", error));
            }
            
            Ok(json)
        }).await??;
        
        let mut stocks = Vec::new();
        if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
            for item in data {
                stocks.push(Stock {
                    code: item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    industry: None,
                    market_cap: None,
                });
            }
        }
        
        Ok(stocks)
    }
}

/// 板块信息
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Sector {
    pub name: String,
    pub code: String,
}

/// 概念板块信息
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Concept {
    pub name: String,
    pub code: String,
    pub change_pct: f64,
    pub leader: String,
}

impl Default for Fetcher {
    fn default() -> Self {
        Self::new()
    }
}
