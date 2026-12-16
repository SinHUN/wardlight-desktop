use crate::{analysis, model::*};
use serde_json::{json, Value};
use std::{future::Future, pin::Pin, time::Duration};
use tokio::sync::watch;
use url::Url;

// Platform shells provide secrets, so the reusable core has no OS-keyring dependency.
pub trait Credentials: Send + Sync {
    fn get(&self, config: &ProviderConfig) -> Result<Option<String>>;
    fn set(&self, config: &ProviderConfig, secret: &str) -> Result<()>;
    fn remove(&self, config: &ProviderConfig) -> Result<()>;
}

pub fn validate_config(config: &ProviderConfig) -> Result<()> {
    if config.kind == ProviderKind::CodexCli {
        if config.codex_model.len() > 120 || config.codex_model.chars().any(|c| c.is_control()) || config.codex_path.len() > 2000 || config.codex_path.chars().any(|c| c.is_control()) {
            return Err(AppError::new("provider", "Enter a valid Codex model and executable path."));
        }
        if !config.codex_path.is_empty() && !std::path::Path::new(&config.codex_path).is_absolute() {
            return Err(AppError::new("provider", "Use an absolute path to the Codex executable, or leave it blank for automatic discovery."));
        }
        return Ok(());
    }
    validate_api_config(config).map(|_| ())
}

fn validate_api_config(config: &ProviderConfig) -> Result<Url> {
    let url = Url::parse(&config.endpoint).map_err(|_| AppError::new("provider", "Enter a complete provider endpoint URL."))?;
    let loopback = match url.host() {
        Some(url::Host::Domain(host)) => host == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    if config.kind == ProviderKind::LmStudio && !loopback {
        return Err(AppError::new("provider", "LM Studio must use a loopback address on this computer, such as http://127.0.0.1:1234/v1/chat/completions."));
    }
    if !(url.scheme() == "https" || (url.scheme() == "http" && loopback))
        || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some()
        || url.query().is_some() || url.fragment().is_some() || config.endpoint.len() > 500 {
        return Err(AppError::new("provider", "Use HTTPS, or HTTP on a loopback address, without URL credentials, query parameters, or fragments."));
    }
    if config.model.trim().is_empty() || config.model.len() > 120 || config.model.chars().any(|c| c.is_control())
        || !(1000..=6000).contains(&config.max_output_tokens) {
        return Err(AppError::new("provider", "Enter a model name and an output limit between 1,000 and 6,000 tokens."));
    }
    Ok(url)
}

pub struct OpenAiCompatible;

pub struct ProviderRouter;

impl AiProvider for ProviderRouter {
    fn analyze<'a>(&'a self, config: &'a ProviderConfig, key: Option<String>, context: &'a str, focus: &'a [Focus], cancelled: watch::Receiver<bool>) -> ProviderFuture<'a> {
        match config.kind {
            ProviderKind::CodexCli => crate::codex::CodexCli.analyze(config, None, context, focus, cancelled),
            ProviderKind::OpenAiCompatible | ProviderKind::LmStudio => OpenAiCompatible.analyze(config, key, context, focus, cancelled),
        }
    }
}

pub type ProviderFuture<'a> = Pin<Box<dyn Future<Output = Result<(Analysis, Option<Usage>)>> + Send + 'a>>;

pub trait AiProvider: Send + Sync {
    fn analyze<'a>(&'a self, config: &'a ProviderConfig, key: Option<String>, context: &'a str, focus: &'a [Focus], cancelled: watch::Receiver<bool>) -> ProviderFuture<'a>;
}

impl AiProvider for OpenAiCompatible {
    fn analyze<'a>(&'a self, config: &'a ProviderConfig, key: Option<String>, context: &'a str, focus: &'a [Focus], cancelled: watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(Self::request(config, key, context, focus, cancelled))
    }
}

impl OpenAiCompatible {
    async fn request(config: &ProviderConfig, key: Option<String>, context: &str, focus: &[Focus], mut cancelled: watch::Receiver<bool>) -> Result<(Analysis, Option<Usage>)> {
        if config.kind == ProviderKind::CodexCli { return Err(AppError::new("provider", "Select LM Studio or the optional API provider before using an HTTP endpoint.")); }
        let url = validate_api_config(config)?;
        if context.len() > CONTEXT_LIMIT { return Err(AppError::new("limit", "The prepared context exceeds the analysis limit.")); }
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120));
        // Never forward a local provider request through a system proxy.
        if url.scheme() == "http" || config.kind == ProviderKind::LmStudio { builder = builder.no_proxy(); }
        let client = builder.build().map_err(|_| AppError::new("provider", "The provider connection could not be configured."))?;
        let mut body = json!({
            "model":config.model,
            "messages":[{"role":"system","content":analysis::SYSTEM_PROMPT},{"role":"user","content":context}],
            "response_format":{"type":"json_schema","json_schema":{"name":"wardlight_analysis","strict":true,"schema":analysis::schema()}}
        });
        // LM Studio documents max_tokens; retain the API provider's existing dialect.
        let token_limit = if config.kind == ProviderKind::LmStudio { "max_tokens" } else { "max_completion_tokens" };
        body[token_limit] = json!(config.max_output_tokens);
        let operation = async {
            let mut request = client.post(url).json(&body);
            if let Some(secret) = key { request = request.bearer_auth(secret); }
            let mut response = request.send().await.map_err(network_error)?;
            let status = response.status();
            if !status.is_success() {
                let message = match status.as_u16() {
                    401 | 403 => "The provider did not accept this access. Check the saved key and model permissions.",
                    429 => "The provider has reached its usage limit. Try again later or check your provider allowance.",
                    400 | 404 | 422 => "The provider did not accept this model or structured-output request. Check the endpoint and model compatibility.",
                    _ => "The provider could not complete the request. Try again later.",
                };
                return Err(AppError::new("provider", message));
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(network_error)? {
                if bytes.len() + chunk.len() > 128_000 { return Err(AppError::new("limit", "The provider response exceeded the size limit.")); }
                bytes.extend_from_slice(&chunk);
            }
            let value: Value = serde_json::from_slice(&bytes).map_err(|_| bad_response())?;
            let choice = value.get("choices").and_then(|c| c.get(0)).ok_or_else(bad_response)?;
            if choice.get("finish_reason").and_then(Value::as_str) != Some("stop") { return Err(AppError::new("invalid_response", "The provider did not finish a usable analysis. Try a larger output limit or another model.")); }
            let content = choice.pointer("/message/content").and_then(Value::as_str).ok_or_else(bad_response)?;
            let analysis: Analysis = serde_json::from_str(content).map_err(|_| bad_response())?;
            analysis::validate_response(&analysis, focus)?;
            let usage = value.get("usage").and_then(|u| Some(Usage { input_tokens: u.get("prompt_tokens")?.as_u64()?, output_tokens: u.get("completion_tokens")?.as_u64()? }));
            Ok((analysis, usage))
        };
        if *cancelled.borrow() { return Err(cancel_error()); }
        tokio::select! {
            result = operation => result,
            _ = cancelled.changed() => Err(cancel_error()),
            _ = tokio::time::sleep(Duration::from_secs(125)) => Err(AppError::new("timeout", "The provider took too long. Try again or choose a smaller change.")),
        }
    }
}

fn network_error(error: reqwest::Error) -> AppError {
    if error.is_timeout() { AppError::new("timeout", "The provider took too long. Try again.") }
    else { AppError::new("network", "The provider could not be reached. Check your connection and endpoint.") }
}
fn bad_response() -> AppError { AppError::new("invalid_response", "The provider returned an unsupported response. Use a model with strict JSON Schema support.") }
pub fn cancel_error() -> AppError { AppError::new("cancelled", "Analysis cancelled.") }
