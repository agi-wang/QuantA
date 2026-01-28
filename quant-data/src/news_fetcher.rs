//! 新闻搜索模块
//!
//! 支持多种搜索服务:
//! - Tavily (推荐，免费额度)
//! - SerpAPI (Google 搜索)
//! - Bocha (备选)

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use reqwest::Client;
use std::time::Duration;

/// 新闻条目
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub source: String,
    pub published_at: Option<String>,
    pub sentiment: Option<NewsSentiment>,
}

/// 新闻情感
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewsSentiment {
    Positive,
    Neutral,
    Negative,
}

/// 风险警报
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskAlert {
    pub level: RiskAlertLevel,
    pub category: String,    // 减持/业绩/监管/行业
    pub title: String,
    pub detail: String,
    pub source: String,
}

/// 风险警报等级
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskAlertLevel {
    Critical,  // 重大风险
    Warning,   // 警告
    Info,      // 提示
}

impl RiskAlertLevel {
    pub fn emoji(&self) -> &'static str {
        match self {
            RiskAlertLevel::Critical => "🚨",
            RiskAlertLevel::Warning => "⚠️",
            RiskAlertLevel::Info => "ℹ️",
        }
    }
}

/// 新闻搜索器
pub struct NewsFetcher {
    client: Client,
    tavily_key: Option<String>,
    serpapi_key: Option<String>,
}

impl NewsFetcher {
    /// 创建新闻搜索器
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            tavily_key: std::env::var("TAVILY_API_KEY").ok(),
            serpapi_key: std::env::var("SERPAPI_KEY").ok(),
        }
    }
    
    /// 从环境变量配置
    pub fn from_env() -> Self {
        Self::new()
    }
    
    /// 检查是否可用
    pub fn is_available(&self) -> bool {
        self.tavily_key.is_some() || self.serpapi_key.is_some()
    }
    
    /// 搜索股票相关新闻
    pub async fn search_stock_news(&self, code: &str, name: &str, limit: usize) -> Result<Vec<NewsItem>> {
        let query = format!("{} {} 股票 最新消息", code, name);
        
        // 优先使用 Tavily
        if let Some(ref key) = self.tavily_key {
            return self.search_tavily(&query, key, limit).await;
        }
        
        // 备选 SerpAPI
        if let Some(ref key) = self.serpapi_key {
            return self.search_serpapi(&query, key, limit).await;
        }
        
        Err(anyhow!("未配置新闻搜索 API Key"))
    }
    
    /// 使用 Tavily 搜索
    async fn search_tavily(&self, query: &str, api_key: &str, limit: usize) -> Result<Vec<NewsItem>> {
        #[derive(Serialize)]
        struct TavilyRequest<'a> {
            api_key: &'a str,
            query: &'a str,
            search_depth: &'a str,
            max_results: usize,
            include_domains: Vec<&'a str>,
        }
        
        #[derive(Deserialize)]
        struct TavilyResponse {
            results: Option<Vec<TavilyResult>>,
        }
        
        #[derive(Deserialize)]
        struct TavilyResult {
            title: String,
            url: String,
            content: String,
            #[serde(default)]
            published_date: Option<String>,
        }
        
        let request = TavilyRequest {
            api_key,
            query,
            search_depth: "basic",
            max_results: limit,
            include_domains: vec![
                "eastmoney.com",
                "sina.com.cn",
                "163.com",
                "qq.com",
                "10jqka.com.cn",
            ],
        };
        
        let response = self.client
            .post("https://api.tavily.com/search")
            .json(&request)
            .send()
            .await?
            .json::<TavilyResponse>()
            .await?;
        
        let news = response.results.unwrap_or_default()
            .into_iter()
            .map(|r| NewsItem {
                title: r.title,
                url: r.url.clone(),
                snippet: r.content.chars().take(200).collect(),
                source: extract_domain(&r.url),
                published_at: r.published_date,
                sentiment: None,
            })
            .collect();
        
        Ok(news)
    }
    
    /// 使用 SerpAPI 搜索
    async fn search_serpapi(&self, query: &str, api_key: &str, limit: usize) -> Result<Vec<NewsItem>> {
        #[derive(Deserialize)]
        struct SerpApiResponse {
            organic_results: Option<Vec<SerpApiResult>>,
        }
        
        #[derive(Deserialize)]
        struct SerpApiResult {
            title: String,
            link: String,
            snippet: Option<String>,
        }
        
        let url = format!(
            "https://serpapi.com/search?engine=google&q={}&api_key={}&num={}&hl=zh-cn",
            urlencoding::encode(query),
            api_key,
            limit
        );
        
        let response = self.client
            .get(&url)
            .send()
            .await?
            .json::<SerpApiResponse>()
            .await?;
        
        let news = response.organic_results.unwrap_or_default()
            .into_iter()
            .map(|r| NewsItem {
                title: r.title,
                url: r.link.clone(),
                snippet: r.snippet.unwrap_or_default(),
                source: extract_domain(&r.link),
                published_at: None,
                sentiment: None,
            })
            .collect();
        
        Ok(news)
    }
    
    /// 检测风险事件
    pub async fn detect_risk_events(&self, code: &str, name: &str) -> Result<Vec<RiskAlert>> {
        let mut alerts = Vec::new();
        
        // 搜索减持公告
        let reduce_news = self.search_stock_news(code, &format!("{} 减持", name), 5).await.unwrap_or_default();
        for news in reduce_news {
            if news.title.contains("减持") || news.snippet.contains("减持") {
                alerts.push(RiskAlert {
                    level: RiskAlertLevel::Warning,
                    category: "减持".to_string(),
                    title: news.title,
                    detail: news.snippet,
                    source: news.source,
                });
            }
        }
        
        // 搜索业绩预警
        let earnings_news = self.search_stock_news(code, &format!("{} 业绩预告", name), 5).await.unwrap_or_default();
        for news in earnings_news {
            if news.title.contains("预亏") || news.snippet.contains("下滑") {
                alerts.push(RiskAlert {
                    level: RiskAlertLevel::Critical,
                    category: "业绩".to_string(),
                    title: news.title,
                    detail: news.snippet,
                    source: news.source,
                });
            }
        }
        
        Ok(alerts)
    }
}

/// 从 URL 提取域名
fn extract_domain(url: &str) -> String {
    url.split('/').nth(2)
        .map(|s| s.to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

impl Default for NewsFetcher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_domain() {
        assert_eq!(extract_domain("https://finance.sina.com.cn/stock"), "finance.sina.com.cn");
    }
}
