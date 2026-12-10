//! Optional AI assistant that works side by side with you on the open page.
//!
//! Bring your own model: Claude (Anthropic API), ChatGPT (OpenAI API), any OpenAI-compatible
//! cloud service (Gemini, Mistral, OpenRouter, …) or a local model server (Ollama, LM Studio,
//! llama.cpp). The model edits the page through the same tools the MCP server offers, so every
//! change is an undoable step. Requests run on a worker thread; tool calls are executed on the
//! UI thread.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use egui::{RichText, Ui};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::WebbouwApp;

mod local;

// ---------------------------------------------------------------------------------------------
// Providers and settings

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Provider {
    Claude,
    ChatGpt,
    Gemini,
    Mistral,
    OpenRouter,
    Ollama,
    LmStudio,
    LlamaCpp,
    Custom,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Api {
    Anthropic,
    OpenAi,
}

impl Provider {
    pub const ALL: [Provider; 9] = [
        Provider::Claude,
        Provider::ChatGpt,
        Provider::Gemini,
        Provider::Mistral,
        Provider::OpenRouter,
        Provider::Ollama,
        Provider::LmStudio,
        Provider::LlamaCpp,
        Provider::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude (Anthropic)",
            Provider::ChatGpt => "ChatGPT (OpenAI)",
            Provider::Gemini => "Gemini (Google)",
            Provider::Mistral => "Mistral",
            Provider::OpenRouter => "OpenRouter",
            Provider::Ollama => "Ollama (local)",
            Provider::LmStudio => "LM Studio (local)",
            Provider::LlamaCpp => "llama.cpp server (local)",
            Provider::Custom => "Other OpenAI-compatible",
        }
    }

    pub fn api(self) -> Api {
        match self {
            Provider::Claude => Api::Anthropic,
            _ => Api::OpenAi,
        }
    }

    pub fn is_local(self) -> bool {
        matches!(self, Provider::Ollama | Provider::LmStudio | Provider::LlamaCpp)
    }

    pub fn default_base(self) -> &'static str {
        match self {
            Provider::Claude => "https://api.anthropic.com/v1",
            Provider::ChatGpt => "https://api.openai.com/v1",
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Provider::Mistral => "https://api.mistral.ai/v1",
            Provider::OpenRouter => "https://openrouter.ai/api/v1",
            Provider::Ollama => "http://localhost:11434/v1",
            Provider::LmStudio => "http://localhost:1234/v1",
            Provider::LlamaCpp => "http://localhost:8080/v1",
            Provider::Custom => "http://localhost:8000/v1",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Provider::Claude => "claude-opus-5-5",
            Provider::ChatGpt => "gpt-5",
            Provider::Gemini => "gemini-2.5-flash",
            Provider::Mistral => "mistral-large-latest",
            Provider::OpenRouter => "openrouter/auto",
            Provider::Ollama => "qwen3",
            Provider::LmStudio => "",
            Provider::LlamaCpp => "local",
            Provider::Custom => "",
        }
    }

    /// Environment variable that is used when no key was entered.
    pub fn key_env(self) -> Option<&'static str> {
        match self {
            Provider::Claude => Some("ANTHROPIC_API_KEY"),
            Provider::ChatGpt => Some("OPENAI_API_KEY"),
            Provider::Gemini => Some("GEMINI_API_KEY"),
            Provider::Mistral => Some("MISTRAL_API_KEY"),
            Provider::OpenRouter => Some("OPENROUTER_API_KEY"),
            _ => None,
        }
    }

    pub fn needs_key(self) -> bool {
        !self.is_local() && self != Provider::Custom
    }

    pub fn key_url(self) -> Option<&'static str> {
        match self {
            Provider::Claude => Some("https://console.anthropic.com/settings/keys"),
            Provider::ChatGpt => Some("https://platform.openai.com/api-keys"),
            Provider::Gemini => Some("https://aistudio.google.com/apikey"),
            Provider::Mistral => Some("https://console.mistral.ai/api-keys"),
            Provider::OpenRouter => Some("https://openrouter.ai/keys"),
            Provider::Ollama => Some("https://ollama.com/download"),
            Provider::LmStudio => Some("https://lmstudio.ai"),
            Provider::LlamaCpp => Some("https://github.com/ggml-org/llama.cpp"),
            Provider::Custom => None,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProviderConfig {
    pub base_url: String,
    pub model: String,
}

pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// Show the AI features at all (off by default).
    pub enabled: bool,
    pub provider: Provider,
    pub configs: BTreeMap<Provider, ProviderConfig>,
    /// Claude only: how much effort the model spends (low … max).
    pub effort: String,
    /// Let the model look at screenshots of the canvas.
    pub vision: bool,
    /// Save API keys in a file on this computer.
    pub remember_keys: bool,
    /// Maximum model round trips per message.
    pub max_steps: u32,
    /// Reusable prompts (menu in the AI panel and "Ask AI" on elements).
    pub prompts: Vec<SavedPrompt>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedPrompt {
    pub name: String,
    pub text: String,
}

fn default_prompts() -> Vec<SavedPrompt> {
    let p = |name: &str, text: &str| SavedPrompt { name: name.into(), text: text.into() };
    vec![
        p("Make it responsive", "Make the selected element (or the whole page if nothing is selected) look good on phones, tablets and desktops. Use the page's framework classes if it uses Bootstrap or Tailwind, otherwise media queries. Check the result at mobile width."),
        p("Improve the text", "Improve the wording of the text in the selected element: clear, friendly and concise. Keep the meaning, the language and the HTML structure."),
        p("Fix accessibility", "Check the selected element (or the page) for accessibility problems – alt texts, form labels, contrast, heading order, link texts, landmarks – and fix them."),
        p("Modernize the design", "Give the selected element a more modern, polished design (spacing, typography, colours, subtle shadows/radius) that fits the rest of the page."),
        p("Fill with example content", "Fill the selected element with realistic example content that fits the page's topic (no lorem ipsum)."),
        p("Use the framework", "Rewrite the selected element's custom CSS to use the page's framework classes (Bootstrap or Tailwind) where possible, and remove CSS rules that are no longer needed."),
    ]
}

impl Default for AiSettings {
    fn default() -> Self {
        AiSettings {
            enabled: false,
            provider: Provider::Claude,
            configs: BTreeMap::new(),
            effort: "high".into(),
            vision: true,
            remember_keys: false,
            max_steps: 25,
            prompts: default_prompts(),
        }
    }
}

impl AiSettings {
    pub fn config(&self, p: Provider) -> ProviderConfig {
        let mut c = self.configs.get(&p).cloned().unwrap_or_default();
        if c.base_url.trim().is_empty() {
            c.base_url = p.default_base().into();
        }
        if c.model.trim().is_empty() {
            c.model = p.default_model().into();
        }
        c
    }

    fn config_mut(&mut self, p: Provider) -> &mut ProviderConfig {
        self.configs.entry(p).or_insert_with(|| ProviderConfig { base_url: p.default_base().into(), model: p.default_model().into() })
    }
}

fn keys_path() -> Option<PathBuf> {
    eframe::storage_dir("webbouw").map(|d| d.join("ai-keys.json"))
}

fn load_keys() -> HashMap<Provider, String> {
    keys_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn store_keys(keys: &HashMap<Provider, String>) -> std::io::Result<()> {
    let Some(path) = keys_path() else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(keys).unwrap_or_default();
    std::fs::write(&path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn forget_keys() {
    if let Some(p) = keys_path() {
        let _ = std::fs::remove_file(p);
    }
}

// ---------------------------------------------------------------------------------------------
// Conversation

#[derive(Clone, Debug)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Clone, Debug)]
pub struct ToolOut {
    pub id: String,
    /// MCP-style content blocks: `{type: text, text}` / `{type: image, data, mimeType}`.
    pub content: Vec<Value>,
    pub is_error: bool,
}

/// One turn of the provider-neutral transcript.
#[derive(Clone, Debug)]
pub enum Turn {
    User(String),
    Assistant {
        text: String,
        calls: Vec<Call>,
        /// The exact Anthropic content blocks (sent back unchanged on the next request).
        raw: Option<Value>,
    },
    Tools(Vec<ToolOut>),
}

/// What the chat shows.
pub enum Entry {
    User(String),
    Assistant(String),
    Tool { name: String, args: String, result: Option<(bool, String)> },
    Note(String),
    Error(String),
}

enum Event {
    Text(String),
    ToolCall { name: String, args: Value, reply: Sender<Value> },
    ToolDone { ok: bool, summary: String },
    /// A consistent copy of the transcript after a completed step.
    Snapshot(Vec<Turn>),
    Note(String),
    Error(String),
    Finished,
}

struct Job {
    rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
}

#[derive(Clone)]
struct RunConfig {
    provider: Provider,
    base: String,
    model: String,
    key: String,
    effort: String,
    vision: bool,
    max_steps: u32,
    tools: Value,
}

pub struct AiPanel {
    pub settings: AiSettings,
    keys: HashMap<Provider, String>,
    pub open: bool,
    pub show_settings: bool,
    input: String,
    log: Vec<Entry>,
    transcript: Vec<Turn>,
    job: Option<Job>,
    models: Option<Result<Vec<String>, String>>,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    key_shown: bool,
    local: local::LocalState,
    /// A prompt to send as soon as possible (from menus without access to the egui context).
    pending: Option<String>,
    focus: bool,
    new_prompt_name: String,
}

impl AiPanel {
    pub fn new(settings: AiSettings) -> Self {
        let keys = if settings.remember_keys { load_keys() } else { HashMap::new() };
        AiPanel {
            open: settings.enabled,
            settings,
            keys,
            show_settings: false,
            input: String::new(),
            log: Vec::new(),
            transcript: Vec::new(),
            job: None,
            models: None,
            models_rx: None,
            key_shown: false,
            local: Default::default(),
            pending: None,
            focus: false,
            new_prompt_name: String::new(),
        }
    }

    /// Shows the panel and puts the cursor in the message box.
    pub fn focus_input(&mut self) {
        self.open = true;
        self.focus = true;
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// The key that will be used: typed in Webbouw, else the provider's environment variable.
    fn key(&self, p: Provider) -> String {
        let k = self.keys.get(&p).map(|k| k.trim().to_string()).unwrap_or_default();
        if !k.is_empty() {
            return k;
        }
        p.key_env().and_then(|v| std::env::var(v).ok()).map(|k| k.trim().to_string()).unwrap_or_default()
    }

    fn ready(&self) -> Result<(), String> {
        let p = self.settings.provider;
        let c = self.settings.config(p);
        if p.needs_key() && self.key(p).is_empty() {
            return Err(format!("Enter your {} API key in the AI settings.", p.label()));
        }
        if c.model.trim().is_empty() {
            return Err("Choose a model in the AI settings.".into());
        }
        Ok(())
    }

    fn new_chat(&mut self) {
        self.stop();
        self.log.clear();
        self.transcript.clear();
    }

    fn stop(&mut self) {
        if let Some(job) = self.job.take() {
            job.stop.store(true, Ordering::Relaxed);
            self.log.push(Entry::Note("Stopped.".into()));
        }
    }

    fn fetch_models(&mut self, ctx: &egui::Context) {
        let p = self.settings.provider;
        let c = self.settings.config(p);
        let key = self.key(p);
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(list_models(p, &c.base_url, &key));
            ctx.request_repaint();
        });
        self.models = None;
        self.models_rx = Some(rx);
    }

    fn save_keys(&mut self) -> Result<(), String> {
        if self.settings.remember_keys {
            store_keys(&self.keys).map_err(|e| format!("Could not save the key: {e}"))
        } else {
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------------------------
// HTTP

fn agent() -> ureq::Agent {
    agent_with_timeout(Some(Duration::from_secs(600)))
}

/// `None`: no overall limit (model downloads can take a long time).
fn agent_with_timeout(timeout: Option<Duration>) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    // ring keeps the build free of C/CMake tooling (aws-lc), which matters for the installers.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .timeout_global(timeout)
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

fn join(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim().trim_end_matches('/'), path)
}

fn read_reply(resp: Result<ureq::http::Response<ureq::Body>, ureq::Error>, base: &str) -> Result<Value, String> {
    let mut resp = resp.map_err(|e| match e {
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => {
            format!("Can't reach {base} ({e}). Is the server running and the address right?")
        }
        e => format!("Request failed: {e}"),
    })?;
    let status = resp.status();
    let text = resp.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string().map_err(|e| format!("Reading the reply failed: {e}"))?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::String(text.clone()));
    if !status.is_success() {
        let msg = v
            .pointer("/error/message")
            .or_else(|| v.get("message"))
            .or_else(|| v.get("error"))
            .and_then(|m| m.as_str().map(str::to_string).or_else(|| Some(m.to_string())))
            .unwrap_or_else(|| text.chars().take(400).collect());
        let hint = match status.as_u16() {
            401 | 403 => " – check the API key.",
            404 => " – check the base URL and model name.",
            429 => " – rate limited or out of credit.",
            _ => "",
        };
        return Err(format!("HTTP {}: {msg}{hint}", status.as_u16()));
    }
    Ok(v)
}

fn anthropic_headers(req: ureq::RequestBuilder<ureq::typestate::WithBody>, key: &str, model: &str) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
    let req = req.header("x-api-key", key).header("anthropic-version", "2026-10-21").header("content-type", "application/json");
    if supports_fallbacks(model) {
        req.header("anthropic-beta", "server-side-fallback-2026-07-01")
    } else {
        req
    }
}

/// Models that accept `"fallbacks": "default"` (server-side model fallbacks).
fn supports_fallbacks(model: &str) -> bool {
    model == "claude-opus-5-5" || model == "claude-opus-5" || model == "claude-sonnet-5-5" || model.starts_with("claude-fable-5")
}

fn list_models(p: Provider, base: &str, key: &str) -> Result<Vec<String>, String> {
    let agent = agent();
    let url = join(base, "models");
    let mut req = agent.get(&url);
    match p.api() {
        Api::Anthropic => req = req.header("x-api-key", key).header("anthropic-version", "2026-10-21"),
        Api::OpenAi => {
            if !key.is_empty() {
                req = req.header("Authorization", &format!("Bearer {key}"));
            }
        }
    }
    let v = read_reply(req.call(), base)?;
    let mut ids: Vec<String> = v
        .get("data")
        .or_else(|| v.get("models"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|m| m.get("id").or_else(|| m.get("name")).and_then(Value::as_str)).map(|s| s.trim_start_matches("models/").to_string()).collect())
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err("The server returned no models.".into());
    }
    Ok(ids)
}

const SYSTEM_PROMPT: &str = "You are the AI assistant built into Webbouw, a visual HTML/CSS web page editor. \
You work side by side with the user on the pages open in the editor, using tools that read and edit the document. \
Every edit you make becomes an undoable step in the editor, and the user sees it on the canvas right away.

How to work:
- Look before you change: get_status, get_outline, query, get_html and get_css show what is there. Element ids from get_outline/query stay valid until the page HTML is replaced.
- Make focused edits with the smallest suitable tool (set_text, set_attributes, set_css_rule, insert_html, replace_element, …). Only rewrite a whole page when asked.
- If the page links Bootstrap or Tailwind CSS, style with that framework's classes (set_attributes add_class/remove_class) instead of writing custom CSS. Framework stylesheets are read-only. add_framework links one when the user wants it.
- Write clean, semantic, accessible HTML (alt texts, labels, headings in order) and keep the page's existing style.
- The canvas does not run JavaScript; keep pages working without it where you can.
- Keep replies short: say what you changed, or ask when the request is ambiguous. Don't paste large code into the chat; put it in the page.";

const VISION_NOTE: &str = "\n- get_screenshot shows the canvas; use it to check visual results when that helps.";

// ---------------------------------------------------------------------------------------------
// Request building

/// Converts MCP content blocks to Anthropic tool_result content.
fn anthropic_content(content: &[Value], vision: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for c in content {
        match c.get("type").and_then(Value::as_str) {
            Some("image") if vision => out.push(json!({
                "type": "image",
                "source": {"type": "base64", "media_type": c.get("mimeType").and_then(Value::as_str).unwrap_or("image/png"), "data": c.get("data").and_then(Value::as_str).unwrap_or("")}
            })),
            Some("image") => out.push(json!({"type": "text", "text": "(screenshot omitted: vision is turned off)"})),
            _ => out.push(json!({"type": "text", "text": c.get("text").and_then(Value::as_str).unwrap_or("")})),
        }
    }
    if out.is_empty() {
        out.push(json!({"type": "text", "text": "(no output)"}));
    }
    out
}

fn anthropic_messages(transcript: &[Turn], vision: bool) -> Vec<Value> {
    let mut msgs: Vec<Value> = Vec::new();
    let mut push = |role: &str, blocks: Vec<Value>| {
        if let Some(last) = msgs.last_mut() {
            if last["role"] == role {
                if let Some(arr) = last["content"].as_array_mut() {
                    arr.extend(blocks);
                    return;
                }
            }
        }
        msgs.push(json!({"role": role, "content": blocks}));
    };
    for t in transcript {
        match t {
            Turn::User(text) => push("user", vec![json!({"type": "text", "text": text})]),
            Turn::Assistant { text, calls, raw } => {
                let blocks = match raw.as_ref().and_then(Value::as_array) {
                    Some(a) => a.clone(),
                    None => {
                        let mut b = Vec::new();
                        if !text.is_empty() {
                            b.push(json!({"type": "text", "text": text}));
                        }
                        for c in calls {
                            b.push(json!({"type": "tool_use", "id": c.id, "name": c.name, "input": c.input}));
                        }
                        b
                    }
                };
                if !blocks.is_empty() {
                    push("assistant", blocks);
                }
            }
            Turn::Tools(outs) => push(
                "user",
                outs.iter()
                    .map(|o| json!({"type": "tool_result", "tool_use_id": o.id, "content": anthropic_content(&o.content, vision), "is_error": o.is_error}))
                    .collect(),
            ),
        }
    }
    msgs
}

fn anthropic_request(cfg: &RunConfig, transcript: &[Turn], system: &str) -> Value {
    let mut tools: Vec<Value> = cfg
        .tools
        .as_array()
        .map(|a| a.iter().map(|t| json!({"name": t["name"], "description": t["description"], "input_schema": t["inputSchema"]})).collect())
        .unwrap_or_default();
    if let Some(last) = tools.last_mut() {
        last["cache_control"] = json!({"type": "ephemeral"});
    }
    let mut body = json!({
        "model": cfg.model,
        "max_tokens": 16000,
        "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
        "tools": tools,
        "messages": anthropic_messages(transcript, cfg.vision),
    });
    if cfg.model.starts_with("claude-") && !cfg.model.starts_with("claude-3") {
        body["output_config"] = json!({"effort": cfg.effort});
    }
    if supports_fallbacks(&cfg.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

fn parse_anthropic(v: &Value) -> Result<(Turn, Option<String>), String> {
    let content = v.get("content").cloned().unwrap_or_else(|| json!([]));
    let mut text = String::new();
    let mut calls = Vec::new();
    for b in content.as_array().into_iter().flatten() {
        match b.get("type").and_then(Value::as_str) {
            Some("text") => {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(b.get("text").and_then(Value::as_str).unwrap_or(""));
            }
            Some("tool_use") => calls.push(Call {
                id: b.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                name: b.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                input: b.get("input").cloned().unwrap_or_else(|| json!({})),
            }),
            _ => {}
        }
    }
    let note = match v.get("stop_reason").and_then(Value::as_str) {
        Some("max_tokens") => Some("The reply hit the output limit and was cut off.".to_string()),
        Some("refusal") => Some("The model declined this request.".to_string()),
        _ => None,
    };
    // A cut-off tool call can't be executed.
    if note.is_some() {
        calls.clear();
    }
    Ok((Turn::Assistant { text, calls: calls.clone(), raw: if note.is_some() { None } else { Some(content) } }, note))
}

/// Simplifies JSON schemas for OpenAI-compatible servers (some reject type unions).
fn simplify_schema(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = serde_json::Map::new();
            for (k, val) in m {
                if k == "type" {
                    if let Some(arr) = val.as_array() {
                        let t = arr.iter().filter_map(Value::as_str).find(|t| *t != "null").unwrap_or("string");
                        out.insert(k.clone(), json!(t));
                        continue;
                    }
                }
                out.insert(k.clone(), simplify_schema(val));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(simplify_schema).collect()),
        other => other.clone(),
    }
}

fn openai_messages(transcript: &[Turn], system: &str, vision: bool) -> Vec<Value> {
    let mut msgs = vec![json!({"role": "system", "content": system})];
    for t in transcript {
        match t {
            Turn::User(text) => msgs.push(json!({"role": "user", "content": text})),
            Turn::Assistant { text, calls, .. } => {
                let mut m = json!({"role": "assistant", "content": text});
                if !calls.is_empty() {
                    m["tool_calls"] = calls
                        .iter()
                        .map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.input.to_string()}}))
                        .collect();
                }
                msgs.push(m);
            }
            Turn::Tools(outs) => {
                let mut images = Vec::new();
                for o in outs {
                    let mut text = String::new();
                    for c in &o.content {
                        match c.get("type").and_then(Value::as_str) {
                            Some("image") => {
                                if vision {
                                    images.push(format!(
                                        "data:{};base64,{}",
                                        c.get("mimeType").and_then(Value::as_str).unwrap_or("image/png"),
                                        c.get("data").and_then(Value::as_str).unwrap_or("")
                                    ));
                                    text.push_str("(screenshot attached in the next message)");
                                } else {
                                    text.push_str("(screenshot omitted: vision is turned off)");
                                }
                            }
                            _ => text.push_str(c.get("text").and_then(Value::as_str).unwrap_or("")),
                        }
                    }
                    if o.is_error {
                        text = format!("Error: {text}");
                    }
                    msgs.push(json!({"role": "tool", "tool_call_id": o.id, "content": text}));
                }
                if !images.is_empty() {
                    let mut parts = vec![json!({"type": "text", "text": "Screenshot of the Webbouw canvas:"})];
                    parts.extend(images.into_iter().map(|u| json!({"type": "image_url", "image_url": {"url": u}})));
                    msgs.push(json!({"role": "user", "content": parts}));
                }
            }
        }
    }
    msgs
}

fn openai_request(cfg: &RunConfig, transcript: &[Turn], system: &str) -> Value {
    let tools: Vec<Value> = cfg
        .tools
        .as_array()
        .map(|a| {
            a.iter()
                .map(|t| json!({"type": "function", "function": {"name": t["name"], "description": t["description"], "parameters": simplify_schema(&t["inputSchema"])}}))
                .collect()
        })
        .unwrap_or_default();
    json!({
        "model": cfg.model,
        "messages": openai_messages(transcript, system, cfg.vision),
        "tools": tools,
    })
}

fn parse_openai(v: &Value, step: u32) -> Result<(Turn, Option<String>), String> {
    let choice = v.pointer("/choices/0").ok_or_else(|| format!("Unexpected reply: {}", v.to_string().chars().take(300).collect::<String>()))?;
    let msg = &choice["message"];
    let mut text = msg.get("content").and_then(Value::as_str).unwrap_or("").to_string();
    // Some local reasoning models put their thinking inline; keep the chat readable.
    if let (Some(a), Some(b)) = (text.find("<think>"), text.find("</think>")) {
        if a < b {
            text.replace_range(a..b + "</think>".len(), "");
            text = text.trim().to_string();
        }
    }
    let mut calls = Vec::new();
    for (i, c) in msg.get("tool_calls").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let f = &c["function"];
        let args = match &f["arguments"] {
            Value::String(s) if s.trim().is_empty() => json!({}),
            Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({"_unparsed": s})),
            Value::Object(o) => Value::Object(o.clone()),
            _ => json!({}),
        };
        let id = c.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("call_{step}_{i}"));
        calls.push(Call { id, name: f.get("name").and_then(Value::as_str).unwrap_or("").to_string(), input: args });
    }
    let note = match choice.get("finish_reason").and_then(Value::as_str) {
        Some("length") => Some("The reply hit the output limit and was cut off.".to_string()),
        Some("content_filter") => Some("The reply was blocked by the provider's content filter.".to_string()),
        _ => None,
    };
    Ok((Turn::Assistant { text, calls, raw: None }, note))
}

fn request(agent: &ureq::Agent, cfg: &RunConfig, transcript: &[Turn], system: &str, step: u32) -> Result<(Turn, Option<String>), String> {
    match cfg.provider.api() {
        Api::Anthropic => {
            let body = anthropic_request(cfg, transcript, system);
            let req = anthropic_headers(agent.post(&join(&cfg.base, "messages")), &cfg.key, &cfg.model);
            let v = read_reply(req.send_json(&body), &cfg.base)?;
            parse_anthropic(&v)
        }
        Api::OpenAi => {
            let body = openai_request(cfg, transcript, system);
            let mut req = agent.post(&join(&cfg.base, "chat/completions")).header("content-type", "application/json");
            if !cfg.key.is_empty() {
                req = req.header("Authorization", &format!("Bearer {}", cfg.key));
            }
            if cfg.provider == Provider::OpenRouter {
                req = req.header("X-Title", "Webbouw");
            }
            let v = read_reply(req.send_json(&body), &cfg.base)?;
            parse_openai(&v, step)
        }
    }
}

/// Short one-line description of a tool result for the chat log.
fn summarize(content: &Value) -> (bool, String) {
    let ok = !content.get("isError").and_then(Value::as_bool).unwrap_or(false);
    let mut s = String::new();
    for c in content.get("content").and_then(Value::as_array).into_iter().flatten() {
        match c.get("type").and_then(Value::as_str) {
            Some("image") => s.push_str("[screenshot] "),
            _ => s.push_str(c.get("text").and_then(Value::as_str).unwrap_or("")),
        }
    }
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = one.chars().take(160).collect();
    (ok, if one.chars().count() > 160 { format!("{short}…") } else { short })
}

fn run(cfg: RunConfig, mut transcript: Vec<Turn>, tx: Sender<Event>, stop: Arc<AtomicBool>, ctx: egui::Context) {
    let agent = agent();
    let system = if cfg.vision { format!("{SYSTEM_PROMPT}{VISION_NOTE}") } else { SYSTEM_PROMPT.to_string() };
    let send = |e: Event| {
        let ok = tx.send(e).is_ok();
        ctx.request_repaint();
        ok
    };
    for step in 0..cfg.max_steps.max(1) {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (turn, note) = match request(&agent, &cfg, &transcript, &system, step) {
            Ok(r) => r,
            Err(e) => {
                send(Event::Error(e));
                break;
            }
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let calls = match &turn {
            Turn::Assistant { text, calls, .. } => {
                if !text.trim().is_empty() && !send(Event::Text(text.trim().to_string())) {
                    return;
                }
                calls.clone()
            }
            _ => Vec::new(),
        };
        transcript.push(turn);
        if let Some(n) = note {
            send(Event::Note(n));
        }
        if calls.is_empty() {
            send(Event::Snapshot(transcript.clone()));
            break;
        }
        let mut outs = Vec::new();
        for call in calls {
            let res = if stop.load(Ordering::Relaxed) {
                json!({"content": [{"type": "text", "text": "Stopped by the user."}], "isError": true})
            } else if call.input.get("_unparsed").is_some() {
                json!({"content": [{"type": "text", "text": "The tool arguments were not valid JSON."}], "isError": true})
            } else {
                let (rtx, rrx) = channel();
                if !send(Event::ToolCall { name: call.name.clone(), args: call.input.clone(), reply: rtx }) {
                    return;
                }
                rrx.recv_timeout(Duration::from_secs(60))
                    .unwrap_or_else(|_| json!({"content": [{"type": "text", "text": "The editor did not answer."}], "isError": true}))
            };
            let (ok, summary) = summarize(&res);
            send(Event::ToolDone { ok, summary });
            outs.push(ToolOut {
                id: call.id,
                content: res.get("content").and_then(Value::as_array).cloned().unwrap_or_default(),
                is_error: !ok,
            });
        }
        transcript.push(Turn::Tools(outs));
        send(Event::Snapshot(transcript.clone()));
        if step + 1 == cfg.max_steps {
            send(Event::Note(format!("Paused after {} steps. Send “continue” to go on.", cfg.max_steps)));
        }
    }
    send(Event::Finished);
}

// ---------------------------------------------------------------------------------------------
// UI

const EXAMPLES: &[&str] = &[
    "Make this page look good on phones",
    "Improve the hero section",
    "Add a contact form below the main content",
    "Check the page for accessibility problems and fix them",
];

impl WebbouwApp {
    /// Describes the editor state for the model, prepended to each message.
    fn ai_context(&mut self) -> String {
        if self.pages.is_empty() {
            return "[Editor: no page is open]".into();
        }
        let n = self.pages.len();
        let i = self.active;
        let page = &self.ps_ref().page;
        let mut s = format!("[Editor: active page {} (index {i} of {n})", page.display_name());
        let fws: Vec<&str> = [webbouw_core::frameworks::Framework::Bootstrap, webbouw_core::frameworks::Framework::Tailwind]
            .into_iter()
            .filter(|f| webbouw_core::frameworks::uses(&page.doc, *f))
            .map(|f| f.name())
            .collect();
        if !fws.is_empty() {
            s.push_str(&format!("; uses {}", fws.join(" + ")));
        }
        if let Some(sel) = self.selected() {
            s.push_str(&format!("; selected element: id {} {}", sel.0, self.ps_ref().page.doc.label(sel)));
        }
        s.push_str(&format!("; canvas width {}px]", self.viewport().0));
        s
    }

    fn ai_send(&mut self, ctx: &egui::Context) {
        let text = self.ai.input.trim().to_string();
        if text.is_empty() || self.ai.busy() {
            return;
        }
        if let Err(e) = self.ai.ready() {
            self.ai.log.push(Entry::Error(e));
            self.ai.show_settings = true;
            return;
        }
        let context = self.ai_context();
        self.ai.input.clear();
        self.ai.log.push(Entry::User(text.clone()));
        self.ai.transcript.push(Turn::User(format!("{context}\n\n{text}")));
        let p = self.ai.settings.provider;
        let c = self.ai.settings.config(p);
        let mut tools = crate::mcp_tools::tools();
        if !self.ai.settings.vision {
            if let Some(a) = tools.as_array_mut() {
                a.retain(|t| t["name"] != "get_screenshot");
            }
        }
        let cfg = RunConfig {
            provider: p,
            base: c.base_url,
            model: c.model.trim().to_string(),
            key: self.ai.key(p),
            effort: self.ai.settings.effort.clone(),
            vision: self.ai.settings.vision,
            max_steps: self.ai.settings.max_steps.clamp(1, 100),
            tools,
        };
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let transcript = self.ai.transcript.clone();
        let (stop2, ctx2) = (stop.clone(), ctx.clone());
        std::thread::spawn(move || run(cfg, transcript, tx, stop2, ctx2));
        self.ai.job = Some(Job { rx, stop });
    }

    /// Entries for the element context menu.
    pub fn menu_extras(&self) -> crate::ui_tree::MenuExtras {
        crate::ui_tree::MenuExtras {
            ai_enabled: self.ai.settings.enabled,
            ai_prompts: if self.ai.settings.enabled { self.ai.settings.prompts.iter().map(|p| p.name.clone()).collect() } else { Vec::new() },
            selected: if self.pages.is_empty() { 0 } else { self.ps_ref().selection().len() },
            hidden: false,
        }
    }

    /// Sends `text` to the assistant (opening the panel); runs on the next frame.
    pub fn ai_queue_prompt(&mut self, text: &str) {
        if !self.ai.settings.enabled {
            self.set_status("Turn on the AI assistant first (Tools → AI assistant)");
            return;
        }
        self.ai.open = true;
        if self.ai.busy() {
            self.set_status("The assistant is still working – try again when it's done");
            return;
        }
        self.ai.pending = Some(text.to_string());
    }

    pub fn ai_run_saved_prompt(&mut self, i: usize) {
        if let Some(p) = self.ai.settings.prompts.get(i).cloned() {
            self.ai_queue_prompt(&p.text);
        }
    }

    /// Handles worker events; call once per frame.
    pub fn poll_ai(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.ai.pending.take() {
            if !self.ai.busy() {
                self.ai.input = p;
                self.ai_send(ctx);
            }
        }
        if let Some(rx) = &self.ai.models_rx {
            if let Ok(r) = rx.try_recv() {
                self.ai.models = Some(r);
                self.ai.models_rx = None;
            }
        }
        let mut events = Vec::new();
        let mut finished = false;
        if let Some(job) = &self.ai.job {
            loop {
                match job.rx.try_recv() {
                    Ok(e) => events.push(e),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
        }
        for e in events {
            match e {
                Event::Text(t) => self.ai.log.push(Entry::Assistant(t)),
                Event::ToolCall { name, args, reply } => {
                    let shown = args.to_string();
                    let shown = if shown.chars().count() > 200 { format!("{}…", shown.chars().take(200).collect::<String>()) } else { shown };
                    self.ai.log.push(Entry::Tool { name: name.clone(), args: shown, result: None });
                    self.run_tool_for_ai(ctx, &name, &args, reply);
                }
                Event::ToolDone { ok, summary } => {
                    if let Some(Entry::Tool { result, .. }) = self.ai.log.iter_mut().rev().find(|e| matches!(e, Entry::Tool { result: None, .. })) {
                        *result = Some((ok, summary));
                    }
                }
                Event::Snapshot(t) => self.ai.transcript = t,
                Event::Note(n) => self.ai.log.push(Entry::Note(n)),
                Event::Error(e) => self.ai.log.push(Entry::Error(e)),
                Event::Finished => finished = true,
            }
        }
        if finished {
            self.ai.job = None;
        }
        if self.ai.busy() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    pub fn ai_panel_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = self.ai.settings.provider;
        let c = self.ai.settings.config(p);
        ui.horizontal(|ui| {
            ui.label(RichText::new("AI assistant").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text("Hide the AI panel").clicked() {
                    self.ai.open = false;
                }
                if ui.button("⚙").on_hover_text("AI settings: provider, model, key").clicked() {
                    self.ai.show_settings = true;
                }
                if ui.button("New chat").clicked() {
                    self.ai.new_chat();
                }
            });
        });
        if ui
            .add(egui::Label::new(RichText::new(format!("{} · {}", p.label(), if c.model.is_empty() { "no model" } else { &c.model })).small().weak()).sense(egui::Sense::click()))
            .on_hover_text("Change in the AI settings")
            .clicked()
        {
            self.ai.show_settings = true;
        }
        ui.separator();

        let input_h = 92.0;
        let log_h = (ui.available_height() - input_h).max(80.0);
        egui::ScrollArea::vertical().id_salt("ai_log").max_height(log_h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if self.ai.log.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("Ask for changes to the open page. The assistant edits it with you; every change can be undone with Ctrl+Z.").weak());
                if let Err(e) = self.ai.ready() {
                    ui.add_space(6.0);
                    ui.colored_label(egui::Color32::from_rgb(230, 160, 40), e);
                    if ui.button("Open AI settings…").clicked() {
                        self.ai.show_settings = true;
                    }
                }
                ui.add_space(8.0);
                for ex in EXAMPLES {
                    if ui.add(egui::Button::new(RichText::new(*ex).small()).wrap()).clicked() {
                        self.ai.input = ex.to_string();
                    }
                }
            }
            for e in &self.ai.log {
                match e {
                    Entry::User(t) => {
                        egui::Frame::NONE
                            .fill(ui.visuals().selection.bg_fill.gamma_multiply(0.35))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(t);
                            });
                    }
                    Entry::Assistant(t) => message_ui(ui, t),
                    Entry::Tool { name, args, result } => {
                        let (icon, color) = match result {
                            None => ("…", ui.visuals().weak_text_color()),
                            Some((true, _)) => ("✔", egui::Color32::from_rgb(90, 180, 110)),
                            Some((false, _)) => ("✖", egui::Color32::from_rgb(220, 90, 90)),
                        };
                        let head = RichText::new(format!("{icon} {name}")).monospace().small().color(color);
                        egui::CollapsingHeader::new(head).id_salt(("ai_tool", e as *const Entry as usize)).default_open(false).show(ui, |ui| {
                            ui.label(RichText::new(args).monospace().small().weak());
                            if let Some((_, r)) = result {
                                ui.label(RichText::new(r).small());
                            }
                        });
                    }
                    Entry::Note(n) => {
                        ui.label(RichText::new(n).small().italics().weak());
                    }
                    Entry::Error(err) => {
                        ui.colored_label(egui::Color32::from_rgb(230, 100, 100), err);
                    }
                }
                ui.add_space(4.0);
            }
            if self.ai.busy() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Working…").weak());
                });
            }
        });
        ui.separator();
        let resp = ui.add(
            egui::TextEdit::multiline(&mut self.ai.input)
                .id_salt("ai_input")
                .hint_text("Describe a change… (Enter to send, Shift+Enter for a new line)")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        if self.ai.focus {
            resp.request_focus();
            self.ai.focus = false;
        }
        let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
        if enter {
            // Remove the newline the key press added.
            while self.ai.input.ends_with('\n') {
                self.ai.input.pop();
            }
        }
        ui.horizontal(|ui| {
            if self.ai.busy() {
                if ui.button("■ Stop").clicked() {
                    self.ai.stop();
                }
            } else if ui.add_enabled(!self.ai.input.trim().is_empty(), egui::Button::new("Send")).clicked() || enter {
                self.ai_send(&ctx);
            }
            let mut run = None;
            let mut save = false;
            ui.add_enabled_ui(!self.ai.busy(), |ui| {
                ui.menu_button("Prompts ▾", |ui| {
                    for (i, p) in self.ai.settings.prompts.iter().enumerate() {
                        if ui.button(&p.name).on_hover_text(&p.text).clicked() {
                            run = Some(i);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.add_enabled(!self.ai.input.trim().is_empty(), egui::Button::new("Save message as prompt…")).clicked() {
                        save = true;
                        ui.close_menu();
                    }
                    if ui.button("Edit prompts…").clicked() {
                        self.ai.show_settings = true;
                        ui.close_menu();
                    }
                });
            });
            if let Some(i) = run {
                self.ai_run_saved_prompt(i);
            }
            if save {
                let text = self.ai.input.trim().to_string();
                let name: String = text.chars().take(32).collect();
                self.ai.settings.prompts.push(SavedPrompt { name: if text.chars().count() > 32 { format!("{name}…") } else { name }, text });
                self.set_status("Prompt saved – rename it in AI settings");
            }
            if ui.small_button("Undo").on_hover_text("Undo the last change (Ctrl+Z)").clicked() && !self.pages.is_empty() {
                self.undo();
            }
        });
    }

    pub fn ai_settings_window(&mut self, ctx: &egui::Context) {
        if !self.ai.show_settings {
            return;
        }
        let mut open = true;
        egui::Window::new("AI assistant settings").open(&mut open).resizable(true).vscroll(true).default_width(540.0).show(ctx, |ui| {
            ui.checkbox(&mut self.ai.settings.enabled, "Enable the AI assistant panel");
            ui.label(RichText::new("Bring your own model: Webbouw talks to the provider you choose, with your key or your local model. Nothing is sent anywhere until you send a message.").small().weak());
            ui.separator();
            let before = self.ai.settings.provider;
            egui::Grid::new("ai_settings").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Provider");
                egui::ComboBox::from_id_salt("ai_provider").selected_text(before.label()).width(260.0).show_ui(ui, |ui| {
                    for p in Provider::ALL {
                        ui.selectable_value(&mut self.ai.settings.provider, p, p.label());
                    }
                });
                ui.end_row();
                let p = self.ai.settings.provider;
                let cfg = self.ai.settings.config_mut(p);
                ui.label("Base URL");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut cfg.base_url).desired_width(260.0));
                    if cfg.base_url != p.default_base() && ui.small_button("↺").on_hover_text("Reset to the default").clicked() {
                        cfg.base_url = p.default_base().into();
                    }
                });
                ui.end_row();
                ui.label("Model");
                let mut fetch = false;
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut cfg.model).desired_width(200.0).hint_text("model id"));
                    if let Some(Ok(models)) = &self.ai.models {
                        egui::ComboBox::from_id_salt("ai_models").selected_text("").width(24.0).show_ui(ui, |ui| {
                            for m in models {
                                if ui.selectable_label(cfg.model == *m, m).clicked() {
                                    cfg.model = m.clone();
                                }
                            }
                        });
                    }
                    if ui.button(if self.ai.models_rx.is_some() { "…" } else { "Fetch" }).on_hover_text("List the models of this provider (also tests the connection)").clicked() {
                        fetch = true;
                    }
                });
                ui.end_row();
                if fetch {
                    self.ai.fetch_models(ctx);
                }
                if p.needs_key() || p == Provider::Custom {
                    ui.label("API key");
                    ui.horizontal(|ui| {
                        let key = self.ai.keys.entry(p).or_default();
                        let r = ui.add(egui::TextEdit::singleline(key).password(!self.ai.key_shown).desired_width(220.0).hint_text(match p.key_env() {
                            Some(env) => format!("or set {env}"),
                            None => "optional".to_string(),
                        }));
                        if ui.small_button(if self.ai.key_shown { "hide" } else { "show" }).clicked() {
                            self.ai.key_shown = !self.ai.key_shown;
                        }
                        if r.lost_focus() {
                            if let Err(e) = self.ai.save_keys() {
                                self.set_status(e);
                            }
                        }
                    });
                    ui.end_row();
                }
                if p.api() == Api::Anthropic {
                    ui.label("Effort");
                    egui::ComboBox::from_id_salt("ai_effort").selected_text(self.ai.settings.effort.clone()).show_ui(ui, |ui| {
                        for e in EFFORTS {
                            ui.selectable_value(&mut self.ai.settings.effort, e.to_string(), e);
                        }
                    });
                    ui.end_row();
                }
                ui.label("Steps");
                ui.add(egui::Slider::new(&mut self.ai.settings.max_steps, 1..=60).text("max tool rounds per message"));
                ui.end_row();
            });
            if before != self.ai.settings.provider {
                self.ai.models = None;
            }
            let p = self.ai.settings.provider;
            if let Some(url) = p.key_url() {
                let text = if p.is_local() { format!("Get {}", p.label().trim_end_matches(" (local)")) } else { "Get an API key".to_string() };
                ui.hyperlink_to(text, url);
            }
            match &self.ai.models {
                Some(Ok(m)) => {
                    ui.colored_label(egui::Color32::from_rgb(90, 180, 110), format!("Connected – {} models available.", m.len()));
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(230, 100, 100), e);
                }
                None => {}
            }
            match p {
                Provider::Claude => {
                    ui.label(RichText::new("Server-side model fallbacks are on for Claude Opus 5.5 and other supported models: if the model is overloaded, Anthropic answers with a fallback model instead of failing.").small().weak());
                }
                p if p.is_local() => {
                    ui.label(RichText::new("Local models run on your computer; nothing leaves it.").small().weak());
                    ui.separator();
                    self.ai.local_models_ui(ui, ctx);
                }
                _ => {}
            }
            ui.separator();
            ui.checkbox(&mut self.ai.settings.vision, "Let the model see screenshots of the canvas (needs a vision model)");
            egui::CollapsingHeader::new(format!("Saved prompts ({})", self.ai.settings.prompts.len())).id_salt("ai_prompts").show(ui, |ui| {
                ui.label(RichText::new("Used in the AI panel's Prompts menu and in “Ask AI” on elements (right-click). They work on the selected element.").small().weak());
                let mut remove = None;
                let mut up = None;
                let n = self.ai.settings.prompts.len();
                for (i, p) in self.ai.settings.prompts.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(180.0));
                        if i > 0 && ui.small_button("↑").clicked() {
                            up = Some(i);
                        }
                        if ui.small_button("Delete").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.add(egui::TextEdit::multiline(&mut p.text).desired_rows(2).desired_width(f32::INFINITY));
                    if i + 1 < n {
                        ui.separator();
                    }
                }
                if let Some(i) = remove {
                    self.ai.settings.prompts.remove(i);
                }
                if let Some(i) = up {
                    self.ai.settings.prompts.swap(i, i - 1);
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.ai.new_prompt_name).hint_text("new prompt name").desired_width(180.0));
                    if ui.add_enabled(!self.ai.new_prompt_name.trim().is_empty(), egui::Button::new("+ Add")).clicked() {
                        let name = std::mem::take(&mut self.ai.new_prompt_name).trim().to_string();
                        self.ai.settings.prompts.push(SavedPrompt { name, text: String::new() });
                    }
                    if ui.small_button("Restore defaults").clicked() {
                        for d in default_prompts() {
                            if !self.ai.settings.prompts.iter().any(|p| p.name == d.name) {
                                self.ai.settings.prompts.push(d);
                            }
                        }
                    }
                });
            });
            let mut remember = self.ai.settings.remember_keys;
            let where_ = keys_path().map(|p| crate::welcome::tilde(&p)).unwrap_or_default();
            if ui
                .checkbox(&mut remember, "Remember API keys on this computer")
                .on_hover_text(format!("Stored unencrypted in {where_} (readable only by your user account). Otherwise keys are kept in memory until Webbouw closes."))
                .changed()
            {
                self.ai.settings.remember_keys = remember;
                if remember {
                    if let Err(e) = self.ai.save_keys() {
                        self.set_status(e);
                    }
                } else {
                    forget_keys();
                }
            }
        });
        if !open {
            if let Err(e) = self.ai.save_keys() {
                self.set_status(e);
            }
            self.ai.show_settings = false;
        }
    }
}

/// Renders a reply: plain paragraphs, with ``` fenced code shown in monospace.
fn message_ui(ui: &mut Ui, text: &str) {
    for (i, part) in text.split("```").enumerate() {
        if i % 2 == 1 {
            let code = part.split_once('\n').map(|(_, c)| c).unwrap_or(part);
            egui::Frame::NONE.fill(ui.visuals().extreme_bg_color).corner_radius(4.0).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(code.trim_end()).monospace().small());
            });
        } else if !part.trim().is_empty() {
            ui.label(part.trim().replace("**", ""));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// A one-shot HTTP server that records requests and answers with the given JSON bodies.
    fn mock(replies: Vec<Value>) -> (String, std::thread::JoinHandle<Vec<(String, Value)>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for reply in replies {
                let (s, _) = l.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut head = String::new();
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if line.to_lowercase().starts_with("content-length:") {
                        len = line[15..].trim().parse().unwrap();
                    }
                    if line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                seen.push((head, serde_json::from_slice(&body).unwrap_or(Value::Null)));
                let text = reply.to_string();
                let mut s = s;
                write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).unwrap();
            }
            seen
        });
        (url, h)
    }

    fn cfg(provider: Provider, base: String) -> RunConfig {
        RunConfig {
            provider,
            base,
            model: provider.default_model().to_string(),
            key: "test-key".into(),
            effort: "high".into(),
            vision: true,
            max_steps: 5,
            tools: crate::mcp_tools::tools(),
        }
    }

    /// Runs the agent loop against a mock, answering tool calls like the editor would.
    fn drive(c: RunConfig) -> Vec<String> {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn(move || run(c, vec![Turn::User("Make the title red".into())], tx, stop, egui::Context::default()));
        let mut log = Vec::new();
        for e in rx {
            match e {
                Event::Text(t) => log.push(format!("text:{t}")),
                Event::ToolCall { name, args, reply } => {
                    log.push(format!("call:{name}:{args}"));
                    reply.send(json!({"content": [{"type": "text", "text": "h1 { color: red }"}]})).unwrap();
                }
                Event::Error(e) => log.push(format!("error:{e}")),
                Event::Finished => log.push("finished".into()),
                _ => {}
            }
        }
        t.join().unwrap();
        log
    }

    #[test]
    fn anthropic_tool_loop() {
        let (url, h) = mock(vec![
            json!({"content": [{"type": "text", "text": "On it."}, {"type": "tool_use", "id": "toolu_1", "name": "set_css_rule", "input": {"selector": "h1", "properties": {"color": "red"}}}], "stop_reason": "tool_use"}),
            json!({"content": [{"type": "text", "text": "Done – the title is red."}], "stop_reason": "end_turn"}),
        ]);
        let log = drive(cfg(Provider::Claude, url));
        assert_eq!(log[0], "text:On it.");
        assert!(log[1].starts_with("call:set_css_rule:"), "{log:?}");
        assert_eq!(log[2], "text:Done – the title is red.");
        let seen = h.join().unwrap();
        let (head, first) = &seen[0];
        let head = head.to_lowercase();
        assert!(head.starts_with("post /v1/messages"));
        assert!(head.contains("x-api-key: test-key"));
        assert!(head.contains("anthropic-version: 2026-10-21"));
        assert!(head.contains("anthropic-beta: server-side-fallback-2026-07-01"));
        assert_eq!(first["model"], "claude-opus-5-5");
        assert_eq!(first["fallbacks"], "default");
        assert_eq!(first["output_config"]["effort"], "high");
        assert!(first.get("thinking").is_none() && first.get("temperature").is_none());
        assert!(first["tools"][0]["input_schema"].is_object());
        // The second request carries the assistant blocks unchanged plus the tool result.
        let msgs = seen[1].1["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["content"][1]["id"], "toolu_1");
        assert_eq!(msgs[2]["content"][0]["type"], "tool_result");
        assert_eq!(msgs[2]["content"][0]["tool_use_id"], "toolu_1");
    }

    #[test]
    fn openai_tool_loop() {
        let (url, h) = mock(vec![
            json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [{"id": "call_9", "type": "function", "function": {"name": "set_css_rule", "arguments": "{\"selector\":\"h1\",\"properties\":{\"color\":\"red\"}}"}}]}, "finish_reason": "tool_calls"}]}),
            json!({"choices": [{"message": {"role": "assistant", "content": "<think>ok</think>Done."}, "finish_reason": "stop"}]}),
        ]);
        let log = drive(cfg(Provider::Ollama, url));
        assert!(log[0].starts_with("call:set_css_rule:"), "{log:?}");
        assert_eq!(log[1], "text:Done.");
        let seen = h.join().unwrap();
        assert!(seen[0].0.to_lowercase().starts_with("post /v1/chat/completions"));
        let first = &seen[0].1;
        assert_eq!(first["messages"][0]["role"], "system");
        assert_eq!(first["tools"][0]["type"], "function");
        // Type unions are simplified for OpenAI-compatible servers.
        assert!(!first.to_string().contains("[\"integer\",\"string\"]"));
        let msgs = seen[1].1["messages"].as_array().unwrap();
        assert_eq!(msgs[2]["tool_calls"][0]["id"], "call_9");
        assert_eq!(msgs[3]["role"], "tool");
        assert_eq!(msgs[3]["tool_call_id"], "call_9");
    }

    #[test]
    fn http_errors_are_readable() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            // Read the whole request first, or the client may see a reset.
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut len = 0;
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if line.to_lowercase().starts_with("content-length:") {
                    len = line[15..].trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let body = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
            let _ = write!(s, "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        });
        let log = drive(cfg(Provider::Claude, url));
        assert!(log[0].contains("HTTP 401: invalid x-api-key – check the API key."), "{log:?}");
    }

    #[test]
    fn consecutive_user_turns_merge() {
        let t = vec![
            Turn::User("a".into()),
            Turn::Assistant { text: String::new(), calls: vec![Call { id: "1".into(), name: "undo".into(), input: json!({}) }], raw: None },
            Turn::Tools(vec![ToolOut { id: "1".into(), content: vec![json!({"type": "image", "data": "AAAA", "mimeType": "image/png"})], is_error: false }]),
            Turn::User("b".into()),
        ];
        let m = anthropic_messages(&t, true);
        assert_eq!(m.len(), 3);
        assert_eq!(m[2]["content"][0]["content"][0]["type"], "image");
        assert_eq!(m[2]["content"][1]["text"], "b");
        let o = openai_messages(&t, "sys", true);
        assert_eq!(o.iter().filter(|m| m["role"] == "user").count(), 3); // a, screenshot, b
    }
}
