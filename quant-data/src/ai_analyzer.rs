//! AI 分析器 - OpenAI 兼容 API
//!
//! 支持:
//! 1. 本地 Ollama (默认端口 11434)
//! 2. 本地 vLLM (默认端口 8000)
//! 3. 配置的 OpenAI 兼容 API (环境变量)
//!
//! 自动探测顺序: Ollama -> vLLM -> 远程 API

use anyhow::{Result, anyhow};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// AI 分析结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIAnalysis {
    pub code: String,
    pub name: String,
    pub sentiment_score: i32,           // 0-100 情绪评分
    pub signal_type: SignalType,        // 买入/持有/卖出
    pub one_sentence: String,           // 一句话结论
    pub confidence: String,             // 低/中/高
    pub position_advice_no_position: String,    // 无仓位建议
    pub position_advice_has_position: String,   // 有仓位建议
    pub risk_alerts: Vec<String>,       // 风险警报
    pub key_points: Vec<String>,        // 关键要点
    pub raw_response: Option<String>,   // 原始响应
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SignalType {
    Buy,
    Hold,
    Sell,
    Wait,
}

impl Default for SignalType {
    fn default() -> Self {
        SignalType::Hold
    }
}

/// AI 后端类型
#[derive(Debug, Clone, PartialEq)]
pub enum AIBackend {
    Ollama { base_url: String, model: String },
    Vllm { base_url: String, model: String },
    OpenAI { base_url: String, api_key: String, model: String },
}

/// OpenAI Chat API 请求
#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
    max_tokens: u32,
}

#[derive(Serialize, Deserialize)]
struct ChatMessage {
    role: String,
    content: String,
}

/// OpenAI Chat API 响应
#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

/// AI 分析器
pub struct AIAnalyzer {
    client: Client,
    backend: AIBackend,
}

impl AIAnalyzer {
    /// 创建 AI 分析器 (自动探测后端)
    pub async fn new() -> Result<Self> {
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()?;
        
        // 1. 尝试 Ollama (默认 11434)
        let ollama_url = std::env::var("OLLAMA_URL")
            .unwrap_or_else(|_| "http://localhost:11434".to_string());
        
        if Self::check_ollama(&client, &ollama_url).await {
            let model = std::env::var("OLLAMA_MODEL")
                .unwrap_or_else(|_| "qwen2.5:7b".to_string());
            tracing::info!("✅ 使用 Ollama 后端: {} ({})", ollama_url, model);
            return Ok(Self {
                client,
                backend: AIBackend::Ollama { 
                    base_url: ollama_url, 
                    model 
                },
            });
        }
        
        // 2. 尝试 vLLM (默认 8000)
        let vllm_url = std::env::var("VLLM_URL")
            .unwrap_or_else(|_| "http://localhost:8000".to_string());
        
        if Self::check_vllm(&client, &vllm_url).await {
            let model = std::env::var("VLLM_MODEL")
                .unwrap_or_else(|_| "default".to_string());
            tracing::info!("✅ 使用 vLLM 后端: {} ({})", vllm_url, model);
            return Ok(Self {
                client,
                backend: AIBackend::Vllm { 
                    base_url: vllm_url, 
                    model 
                },
            });
        }
        
        // 3. 使用配置的 OpenAI 兼容 API
        let api_key = std::env::var("OPENAI_API_KEY")
            .or_else(|_| std::env::var("LLM_API_KEY"))
            .unwrap_or_default();
        
        let base_url = std::env::var("OPENAI_BASE_URL")
            .or_else(|_| std::env::var("LLM_BASE_URL"))
            .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
        
        let model = std::env::var("OPENAI_MODEL")
            .or_else(|_| std::env::var("LLM_MODEL"))
            .unwrap_or_else(|_| "gpt-4o-mini".to_string());
        
        if !api_key.is_empty() {
            tracing::info!("✅ 使用 OpenAI 兼容 API: {} ({})", base_url, model);
            return Ok(Self {
                client,
                backend: AIBackend::OpenAI { 
                    base_url, 
                    api_key, 
                    model 
                },
            });
        }
        
        Err(anyhow!("未找到可用的 AI 后端。请启动 Ollama/vLLM 或配置 OPENAI_API_KEY"))
    }
    
    /// 使用指定后端创建
    pub fn with_backend(backend: AIBackend) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(120))
                .build()
                .unwrap(),
            backend,
        }
    }
    
    /// 检查 Ollama 是否可用
    async fn check_ollama(client: &Client, base_url: &str) -> bool {
        let url = format!("{}/api/tags", base_url);
        client.get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }
    
    /// 检查 vLLM 是否可用
    async fn check_vllm(client: &Client, base_url: &str) -> bool {
        let url = format!("{}/v1/models", base_url);
        client.get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }
    
    /// 获取当前后端信息
    pub fn backend_info(&self) -> String {
        match &self.backend {
            AIBackend::Ollama { base_url, model } => format!("Ollama({}/{})", base_url, model),
            AIBackend::Vllm { base_url, model } => format!("vLLM({}/{})", base_url, model),
            AIBackend::OpenAI { base_url, model, .. } => format!("OpenAI({}/{})", base_url, model),
        }
    }
    
    /// 分析股票
    pub async fn analyze_stock(&self, context: &StockContext) -> Result<AIAnalysis> {
        let prompt = self.build_prompt(context);
        let response = self.call_llm(&prompt).await?;
        self.parse_response(&response, context)
    }
    
    /// 构建分析提示词
    fn build_prompt(&self, ctx: &StockContext) -> String {
        format!(r#"你是一位专业的 A 股分析师。请基于以下数据分析股票 {code} ({name})：

## 技术数据
- 当前价: {price:.2}
- MA5: {ma5:.2}, MA10: {ma10:.2}, MA20: {ma20:.2}
- 乖离率(MA5): {bias:.2}%
- 量比: {volume_ratio:.2}
- 近期最高: {high:.2}, 近期最低: {low:.2}

## 市场情绪
- 成交额变化: {amount_change:+.0}%
- 趋势状态: {trend}

请以 JSON 格式返回分析结果：
```json
{{
  "sentiment_score": 0-100的整数,
  "signal_type": "Buy/Hold/Sell/Wait",
  "one_sentence": "一句话核心结论",
  "confidence": "低/中/高",
  "position_advice_no_position": "无仓位时的操作建议",
  "position_advice_has_position": "有仓位时的操作建议",
  "risk_alerts": ["风险点1", "风险点2"],
  "key_points": ["要点1", "要点2", "要点3"]
}}
```

只返回 JSON，不要其他内容。"#,
            code = ctx.code,
            name = ctx.name,
            price = ctx.current_price,
            ma5 = ctx.ma5,
            ma10 = ctx.ma10,
            ma20 = ctx.ma20,
            bias = ctx.bias_ma5,
            volume_ratio = ctx.volume_ratio,
            high = ctx.recent_high,
            low = ctx.recent_low,
            amount_change = ctx.amount_change_pct,
            trend = if ctx.is_bullish { "多头排列" } else { "空头排列" },
        )
    }
    
    /// 调用 LLM API
    async fn call_llm(&self, prompt: &str) -> Result<String> {
        let (url, headers, body) = match &self.backend {
            AIBackend::Ollama { base_url, model } => {
                let url = format!("{}/v1/chat/completions", base_url);
                let body = ChatRequest {
                    model: model.clone(),
                    messages: vec![ChatMessage {
                        role: "user".to_string(),
                        content: prompt.to_string(),
                    }],
                    temperature: 0.7,
                    max_tokens: 1024,
                };
                (url, None, body)
            }
            AIBackend::Vllm { base_url, model } => {
                let url = format!("{}/v1/chat/completions", base_url);
                let body = ChatRequest {
                    model: model.clone(),
                    messages: vec![ChatMessage {
                        role: "user".to_string(),
                        content: prompt.to_string(),
                    }],
                    temperature: 0.7,
                    max_tokens: 1024,
                };
                (url, None, body)
            }
            AIBackend::OpenAI { base_url, api_key, model } => {
                let url = format!("{}/chat/completions", base_url);
                let body = ChatRequest {
                    model: model.clone(),
                    messages: vec![ChatMessage {
                        role: "user".to_string(),
                        content: prompt.to_string(),
                    }],
                    temperature: 0.7,
                    max_tokens: 1024,
                };
                (url, Some(api_key.clone()), body)
            }
        };
        
        let mut req = self.client.post(&url)
            .header("Content-Type", "application/json")
            .json(&body);
        
        if let Some(key) = headers {
            req = req.header("Authorization", format!("Bearer {}", key));
        }
        
        let resp = req.send().await?;
        
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("LLM API 错误 {}: {}", status, text));
        }
        
        let chat_resp: ChatResponse = resp.json().await?;
        
        chat_resp.choices
            .first()
            .map(|c| c.message.content.clone())
            .ok_or_else(|| anyhow!("LLM 返回内容为空"))
    }
    
    /// 解析 LLM 响应
    fn parse_response(&self, response: &str, ctx: &StockContext) -> Result<AIAnalysis> {
        // 提取 JSON 块
        let json_str = if let Some(start) = response.find('{') {
            if let Some(end) = response.rfind('}') {
                &response[start..=end]
            } else {
                response
            }
        } else {
            response
        };
        
        // 尝试解析
        let parsed: serde_json::Value = serde_json::from_str(json_str)
            .map_err(|e| anyhow!("JSON 解析失败: {} - 原文: {}", e, json_str))?;
        
        let signal_type = match parsed["signal_type"].as_str().unwrap_or("Hold") {
            "Buy" | "买入" => SignalType::Buy,
            "Sell" | "卖出" => SignalType::Sell,
            "Wait" | "观望" => SignalType::Wait,
            _ => SignalType::Hold,
        };
        
        Ok(AIAnalysis {
            code: ctx.code.clone(),
            name: ctx.name.clone(),
            sentiment_score: parsed["sentiment_score"].as_i64().unwrap_or(50) as i32,
            signal_type,
            one_sentence: parsed["one_sentence"].as_str().unwrap_or("分析中").to_string(),
            confidence: parsed["confidence"].as_str().unwrap_or("中").to_string(),
            position_advice_no_position: parsed["position_advice_no_position"]
                .as_str().unwrap_or("观望").to_string(),
            position_advice_has_position: parsed["position_advice_has_position"]
                .as_str().unwrap_or("持有").to_string(),
            risk_alerts: parsed["risk_alerts"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            key_points: parsed["key_points"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            raw_response: Some(response.to_string()),
        })
    }
}

/// 股票分析上下文
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockContext {
    pub code: String,
    pub name: String,
    pub current_price: f64,
    pub ma5: f64,
    pub ma10: f64,
    pub ma20: f64,
    pub bias_ma5: f64,
    pub volume_ratio: f64,
    pub recent_high: f64,
    pub recent_low: f64,
    pub amount_change_pct: f64,
    pub is_bullish: bool,
}

impl StockContext {
    /// 从技术数据创建上下文
    pub fn from_technical_data(
        code: &str,
        name: &str,
        price: f64,
        ma5: f64,
        ma10: f64,
        ma20: f64,
        volume_ratio: f64,
        recent_high: f64,
        recent_low: f64,
        amount_change_pct: f64,
    ) -> Self {
        let bias_ma5 = if ma5 > 0.0 { (price - ma5) / ma5 * 100.0 } else { 0.0 };
        let is_bullish = ma5 > ma10 && ma10 > ma20;
        
        Self {
            code: code.to_string(),
            name: name.to_string(),
            current_price: price,
            ma5,
            ma10,
            ma20,
            bias_ma5,
            volume_ratio,
            recent_high,
            recent_low,
            amount_change_pct,
            is_bullish,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stock_context() {
        let ctx = StockContext::from_technical_data(
            "600519", "贵州茅台",
            1340.0, 1364.0, 1386.0, 1397.0,
            1.23, 1462.0, 1320.0, 58.0
        );
        
        assert_eq!(ctx.code, "600519");
        assert!(!ctx.is_bullish); // MA5 < MA10 < MA20
        assert!(ctx.bias_ma5 < 0.0); // 价格低于 MA5
    }
    
    #[test]
    fn test_parse_signal_type() {
        let json = r#"{"signal_type": "Buy", "sentiment_score": 75}"#;
        let parsed: serde_json::Value = serde_json::from_str(json).unwrap();
        
        let signal = match parsed["signal_type"].as_str().unwrap_or("Hold") {
            "Buy" => SignalType::Buy,
            _ => SignalType::Hold,
        };
        
        assert_eq!(signal, SignalType::Buy);
    }
}
