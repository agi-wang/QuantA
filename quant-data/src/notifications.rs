//! 多渠道推送模块
//!
//! 支持多种通知渠道:
//! - 企业微信 (WeChat Work)
//! - 飞书 (Lark/Feishu)
//! - Telegram
//! - 邮件 (Email)

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use reqwest::Client;
use std::time::Duration;

/// 分析报告 (用于推送)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub code: String,
    pub name: String,
    pub signal: String,         // 🟢买入/🟡持有/🔴卖出
    pub score: u8,              // 0-100
    pub one_sentence: String,   // 核心结论
    pub buy_price: Option<f64>, // 建议买入价
    pub stop_loss: Option<f64>, // 止损价
    pub target: Option<f64>,    // 目标价
    pub checklist: Vec<String>, // 检查清单
    pub risk_alerts: Vec<String>, // 风险警报
}

impl AnalysisReport {
    /// 格式化为 Markdown
    pub fn to_markdown(&self) -> String {
        let mut md = String::new();
        
        md.push_str(&format!("# {} {} {}\n\n", self.signal, self.name, self.code));
        md.push_str(&format!("**评分: {}分**\n\n", self.score));
        md.push_str(&format!("## 核心结论\n{}\n\n", self.one_sentence));
        
        if let Some(buy) = self.buy_price {
            md.push_str(&format!("**买入点:** {:.2}\n", buy));
        }
        if let Some(stop) = self.stop_loss {
            md.push_str(&format!("**止损位:** {:.2}\n", stop));
        }
        if let Some(target) = self.target {
            md.push_str(&format!("**目标位:** {:.2}\n", target));
        }
        
        if !self.checklist.is_empty() {
            md.push_str("\n## 检查清单\n");
            for item in &self.checklist {
                md.push_str(&format!("- {}\n", item));
            }
        }
        
        if !self.risk_alerts.is_empty() {
            md.push_str("\n## ⚠️ 风险警报\n");
            for alert in &self.risk_alerts {
                md.push_str(&format!("- {}\n", alert));
            }
        }
        
        md
    }
    
    /// 格式化为纯文本 (用于短消息)
    pub fn to_text(&self) -> String {
        format!(
            "{} {}({}) 评分{}分\n{}\n买入:{:.2} 止损:{:.2} 目标:{:.2}",
            self.signal, self.name, self.code, self.score,
            self.one_sentence,
            self.buy_price.unwrap_or(0.0),
            self.stop_loss.unwrap_or(0.0),
            self.target.unwrap_or(0.0),
        )
    }
}

/// 通知渠道 trait
#[async_trait]
pub trait NotificationChannel: Send + Sync {
    fn name(&self) -> &'static str;
    async fn send(&self, report: &AnalysisReport) -> Result<()>;
}

/// 企业微信推送
pub struct WeChatWork {
    client: Client,
    webhook_url: String,
}

impl WeChatWork {
    pub fn new(webhook_url: &str) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            webhook_url: webhook_url.to_string(),
        }
    }
    
    pub fn from_env() -> Option<Self> {
        std::env::var("WECHAT_WORK_WEBHOOK").ok().map(|url| Self::new(&url))
    }
}

#[async_trait]
impl NotificationChannel for WeChatWork {
    fn name(&self) -> &'static str { "企业微信" }
    
    async fn send(&self, report: &AnalysisReport) -> Result<()> {
        let payload = serde_json::json!({
            "msgtype": "markdown",
            "markdown": {
                "content": report.to_markdown()
            }
        });
        
        self.client
            .post(&self.webhook_url)
            .json(&payload)
            .send()
            .await?;
        
        Ok(())
    }
}

/// 飞书推送
pub struct Lark {
    client: Client,
    webhook_url: String,
}

impl Lark {
    pub fn new(webhook_url: &str) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            webhook_url: webhook_url.to_string(),
        }
    }
    
    pub fn from_env() -> Option<Self> {
        std::env::var("LARK_WEBHOOK").ok().map(|url| Self::new(&url))
    }
}

#[async_trait]
impl NotificationChannel for Lark {
    fn name(&self) -> &'static str { "飞书" }
    
    async fn send(&self, report: &AnalysisReport) -> Result<()> {
        let payload = serde_json::json!({
            "msg_type": "interactive",
            "card": {
                "header": {
                    "title": {
                        "tag": "plain_text",
                        "content": format!("{} {}({})", report.signal, report.name, report.code)
                    },
                    "template": if report.score >= 70 { "green" } else if report.score >= 40 { "yellow" } else { "red" }
                },
                "elements": [
                    {
                        "tag": "div",
                        "text": {
                            "tag": "lark_md",
                            "content": report.to_markdown()
                        }
                    }
                ]
            }
        });
        
        self.client
            .post(&self.webhook_url)
            .json(&payload)
            .send()
            .await?;
        
        Ok(())
    }
}

/// Telegram 推送
pub struct Telegram {
    client: Client,
    bot_token: String,
    chat_id: String,
}

impl Telegram {
    pub fn new(bot_token: &str, chat_id: &str) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            bot_token: bot_token.to_string(),
            chat_id: chat_id.to_string(),
        }
    }
    
    pub fn from_env() -> Option<Self> {
        let token = std::env::var("TELEGRAM_BOT_TOKEN").ok()?;
        let chat_id = std::env::var("TELEGRAM_CHAT_ID").ok()?;
        Some(Self::new(&token, &chat_id))
    }
}

#[async_trait]
impl NotificationChannel for Telegram {
    fn name(&self) -> &'static str { "Telegram" }
    
    async fn send(&self, report: &AnalysisReport) -> Result<()> {
        let url = format!(
            "https://api.telegram.org/bot{}/sendMessage",
            self.bot_token
        );
        
        let payload = serde_json::json!({
            "chat_id": self.chat_id,
            "text": report.to_markdown(),
            "parse_mode": "Markdown"
        });
        
        self.client
            .post(&url)
            .json(&payload)
            .send()
            .await?;
        
        Ok(())
    }
}

/// 通知管理器
pub struct NotificationManager {
    channels: Vec<Box<dyn NotificationChannel>>,
}

impl NotificationManager {
    pub fn new() -> Self {
        Self { channels: Vec::new() }
    }
    
    /// 从环境变量自动配置所有可用渠道
    pub fn from_env() -> Self {
        let mut manager = Self::new();
        
        if let Some(wechat) = WeChatWork::from_env() {
            manager.add_channel(Box::new(wechat));
        }
        
        if let Some(lark) = Lark::from_env() {
            manager.add_channel(Box::new(lark));
        }
        
        if let Some(telegram) = Telegram::from_env() {
            manager.add_channel(Box::new(telegram));
        }
        
        manager
    }
    
    pub fn add_channel(&mut self, channel: Box<dyn NotificationChannel>) {
        self.channels.push(channel);
    }
    
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }
    
    /// 向所有渠道发送通知
    pub async fn broadcast(&self, report: &AnalysisReport) -> Vec<(String, Result<()>)> {
        let mut results = Vec::new();
        
        for channel in &self.channels {
            let result = channel.send(report).await;
            results.push((channel.name().to_string(), result));
        }
        
        results
    }
}

impl Default for NotificationManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_report_markdown() {
        let report = AnalysisReport {
            code: "600519".to_string(),
            name: "贵州茅台".to_string(),
            signal: "🟢".to_string(),
            score: 85,
            one_sentence: "多头排列，乖离率安全，建议买入".to_string(),
            buy_price: Some(1750.0),
            stop_loss: Some(1700.0),
            target: Some(1900.0),
            checklist: vec!["✅ 多头排列".to_string(), "✅ 乖离率<5%".to_string()],
            risk_alerts: vec![],
        };
        
        let md = report.to_markdown();
        assert!(md.contains("贵州茅台"));
        assert!(md.contains("85分"));
    }
}
