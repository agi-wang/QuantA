//! 股票名称映射服务
//!
//! 从数据库或内置映射获取股票中文名称

use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};

/// 核心蓝筹股名称映射 (内置)
lazy_static::lazy_static! {
    pub static ref STOCK_NAME_MAP: HashMap<&'static str, &'static str> = {
        let mut m = HashMap::new();
        // 沪深300成分股 (部分)
        m.insert("600519", "贵州茅台");
        m.insert("000858", "五粮液");
        m.insert("600036", "招商银行");
        m.insert("601318", "中国平安");
        m.insert("000001", "平安银行");
        m.insert("600276", "恒瑞医药");
        m.insert("300750", "宁德时代");
        m.insert("002594", "比亚迪");
        m.insert("601012", "隆基绿能");
        m.insert("002475", "立讯精密");
        m.insert("300059", "东方财富");
        m.insert("002415", "海康威视");
        m.insert("600900", "长江电力");
        m.insert("601166", "兴业银行");
        m.insert("600028", "中国石化");
        m.insert("601398", "工商银行");
        m.insert("601288", "农业银行");
        m.insert("601988", "中国银行");
        m.insert("601939", "建设银行");
        m.insert("600000", "浦发银行");
        m.insert("601668", "中国建筑");
        m.insert("601857", "中国石油");
        m.insert("600030", "中信证券");
        m.insert("600887", "伊利股份");
        m.insert("000333", "美的集团");
        m.insert("000651", "格力电器");
        m.insert("600309", "万华化学");
        m.insert("002304", "洋河股份");
        m.insert("000568", "泸州老窖");
        m.insert("600809", "山西汾酒");
        m.insert("002352", "顺丰控股");
        m.insert("601888", "中国中免");
        m.insert("600690", "海尔智家");
        m.insert("000725", "京东方A");
        m.insert("002230", "科大讯飞");
        m.insert("300124", "汇川技术");
        m.insert("002049", "紫光国微");
        m.insert("688981", "中芯国际");
        m.insert("688012", "中微公司");
        m.insert("688036", "传音控股");
        m.insert("600745", "闻泰科技");
        m.insert("002371", "北方华创");
        // 科创50
        m.insert("688001", "华兴源创");
        m.insert("688009", "中国通号");
        m.insert("688111", "金山办公");
        m.insert("688599", "天合光能");
        m.insert("688169", "石头科技");
        // 创业板
        m.insert("300014", "亿纬锂能");
        m.insert("300015", "爱尔眼科");
        m.insert("300274", "阳光电源");
        m.insert("300122", "智飞生物");
        m.insert("300498", "温氏股份");
        // 热门股
        m.insert("002202", "金风科技");
        m.insert("600879", "航天电子");
        m.insert("600118", "中国卫星");
        m.insert("300136", "信维通信");
        m.insert("601698", "中国卫通");
        m.insert("300433", "蓝思科技");
        m.insert("600498", "烽火通信");
        m.insert("300450", "先导智能");
        m.insert("688270", "臻镭科技");
        m.insert("300986", "志特新材");
        m.insert("300617", "安靠智电");
        m.insert("300758", "七彩化学");
        m.insert("002112", "三变科技");
        m
    };
}

/// 股票名称服务
pub struct StockNameService<'a> {
    conn: Option<&'a Connection>,
    cache: HashMap<String, String>,
}

impl<'a> StockNameService<'a> {
    /// 创建服务 (使用数据库)
    pub fn new(conn: &'a Connection) -> Self {
        Self {
            conn: Some(conn),
            cache: HashMap::new(),
        }
    }
    
    /// 仅使用内置映射
    pub fn builtin_only() -> Self {
        Self {
            conn: None,
            cache: HashMap::new(),
        }
    }
    
    /// 获取股票名称
    pub fn get_name(&mut self, code: &str) -> String {
        // 1. 检查缓存
        if let Some(name) = self.cache.get(code) {
            return name.clone();
        }
        
        // 2. 检查内置映射
        if let Some(&name) = STOCK_NAME_MAP.get(code) {
            self.cache.insert(code.to_string(), name.to_string());
            return name.to_string();
        }
        
        // 3. 查询数据库
        if let Some(conn) = self.conn {
            if let Ok(name) = self.query_db(conn, code) {
                self.cache.insert(code.to_string(), name.clone());
                return name;
            }
        }
        
        // 4. 返回代码作为名称
        format!("股票{}", code)
    }
    
    /// 批量获取名称
    pub fn get_names(&mut self, codes: &[&str]) -> HashMap<String, String> {
        codes.iter()
            .map(|&code| (code.to_string(), self.get_name(code)))
            .collect()
    }
    
    /// 搜索股票 (支持代码和名称)
    pub fn search(&self, keyword: &str) -> Vec<StockInfo> {
        let mut results = Vec::new();
        let keyword_lower = keyword.to_lowercase();
        
        // 搜索内置映射
        for (&code, &name) in STOCK_NAME_MAP.iter() {
            if code.contains(&keyword_lower) || name.contains(keyword) {
                results.push(StockInfo {
                    code: code.to_string(),
                    name: name.to_string(),
                    market: Self::detect_market(code),
                });
            }
        }
        
        // TODO: 搜索数据库
        
        results.sort_by(|a, b| a.code.cmp(&b.code));
        results.truncate(20);
        results
    }
    
    fn query_db(&self, conn: &Connection, code: &str) -> Result<String> {
        let name: String = conn.query_row(
            "SELECT name FROM symbols WHERE symbol = ?1 LIMIT 1",
            [code],
            |row| row.get(0)
        )?;
        Ok(name)
    }
    
    fn detect_market(code: &str) -> String {
        match &code[..3] {
            "600" | "601" | "603" | "605" | "688" => "上证".to_string(),
            "000" | "001" | "002" | "003" | "300" | "301" => "深证".to_string(),
            "920" => "北交所".to_string(),
            _ => "A股".to_string(),
        }
    }
}

/// 股票信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockInfo {
    pub code: String,
    pub name: String,
    pub market: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_names() {
        let mut svc = StockNameService::builtin_only();
        assert_eq!(svc.get_name("600519"), "贵州茅台");
        assert_eq!(svc.get_name("300750"), "宁德时代");
    }
    
    #[test]
    fn test_search() {
        let svc = StockNameService::builtin_only();
        let results = svc.search("茅台");
        assert!(!results.is_empty());
        assert!(results.iter().any(|s| s.code == "600519"));
    }
}
