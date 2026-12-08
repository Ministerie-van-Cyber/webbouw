//! Local models: hardware detection, a curated model list ranked for WebCraft, and Ollama
//! integration (installed models, one-click download).
//!
//! WebCraft needs models that call tools reliably (every edit is a tool call), write good
//! HTML/CSS, and – ideally – understand images, so they can check their work on a screenshot.

use std::io::BufRead;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Color32, RichText, Ui};
use serde_json::Value;

use super::{AiPanel, Provider};

// ---------------------------------------------------------------------------------------------
// Hardware

#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    /// Dedicated video memory, when it can be determined.
    pub vram_gb: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct SystemInfo {
    pub cpu: String,
    pub cores: usize,
    pub ram_gb: f32,
    pub gpus: Vec<Gpu>,
    /// Apple Silicon: the GPU shares (most of) the main memory.
    pub unified: bool,
}

impl SystemInfo {
    /// Memory a model can use at full GPU speed.
    pub fn fast_memory(&self) -> f32 {
        if self.unified {
            // macOS lets the GPU use roughly 2/3–3/4 of unified memory.
            return self.ram_gb * if self.ram_gb >= 48.0 { 0.75 } else { 0.66 };
        }
        self.gpus.iter().filter_map(|g| g.vram_gb).fold(0.0, f32::max) * 0.92
    }

    pub fn summary(&self) -> String {
        let mut s = format!("{:.0} GB RAM", self.ram_gb);
        if !self.cpu.is_empty() {
            s.push_str(&format!(" · {}", self.cpu));
        }
        if self.cores > 0 {
            s.push_str(&format!(" ({} threads)", self.cores));
        }
        if self.unified {
            s.push_str(" · unified memory for the GPU");
        }
        for g in &self.gpus {
            match g.vram_gb {
                Some(v) => s.push_str(&format!(" · {} {:.0} GB", g.name, v)),
                None => s.push_str(&format!(" · {}", g.name)),
            }
        }
        if self.gpus.is_empty() && !self.unified {
            s.push_str(" · no supported GPU found (models run on the CPU)");
        }
        s
    }
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new(cmd);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = c.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

const GB: f32 = 1024.0 * 1024.0 * 1024.0;

/// Detects RAM, CPU and GPUs. Spawns a few small system tools; call off the UI thread.
pub fn detect() -> SystemInfo {
    let mut info = SystemInfo { cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0), ..Default::default() };

    #[cfg(target_os = "linux")]
    {
        if let Ok(m) = std::fs::read_to_string("/proc/meminfo") {
            if let Some(kb) = m.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f32>().ok()) {
                info.ram_gb = kb / 1024.0 / 1024.0;
            }
        }
        if let Ok(c) = std::fs::read_to_string("/proc/cpuinfo") {
            info.cpu = c.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
        }
        // AMD (amdgpu) cards report their VRAM in sysfs.
        if let Ok(dir) = std::fs::read_dir("/sys/class/drm") {
            for e in dir.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.starts_with("card") || name.contains('-') {
                    continue;
                }
                let dev = e.path().join("device");
                let vendor = std::fs::read_to_string(dev.join("vendor")).unwrap_or_default();
                if vendor.trim() != "0x1002" {
                    continue;
                }
                if let Some(bytes) = std::fs::read_to_string(dev.join("mem_info_vram_total")).ok().and_then(|v| v.trim().parse::<f32>().ok()) {
                    if bytes > 1.5 * GB {
                        info.gpus.push(Gpu { name: "AMD Radeon".into(), vram_gb: Some(bytes / GB) });
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(b) = run("sysctl", &["-n", "hw.memsize"]).and_then(|v| v.parse::<f64>().ok()) {
            info.ram_gb = (b / GB as f64) as f32;
        }
        info.cpu = run("sysctl", &["-n", "machdep.cpu.brand_string"]).unwrap_or_default();
        info.unified = cfg!(target_arch = "aarch64");
    }

    #[cfg(windows)]
    {
        let ps = |q: &str| run("powershell", &["-NoProfile", "-NonInteractive", "-Command", q]);
        if let Some(b) = ps("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory").and_then(|v| v.parse::<f64>().ok()) {
            info.ram_gb = (b / GB as f64) as f32;
        }
        info.cpu = ps("(Get-CimInstance Win32_Processor | Select-Object -First 1).Name").unwrap_or_default();
        // Non-NVIDIA cards: the 64-bit VRAM size lives in the display driver's registry key.
        if let Some(list) = ps("Get-ItemProperty 'HKLM:\\SYSTEM\\ControlSet001\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0*' -ErrorAction SilentlyContinue | ForEach-Object { \"$($_.DriverDesc)|$($_.'HardwareInformation.qwMemorySize')\" }") {
            for line in list.lines() {
                let (name, mem) = line.split_once('|').unwrap_or((line, ""));
                if name.is_empty() || name.to_lowercase().contains("nvidia") || name.to_lowercase().contains("basic") {
                    continue;
                }
                let vram = mem.trim().parse::<f64>().ok().map(|b| (b / GB as f64) as f32).filter(|v| *v > 1.5);
                // Integrated GPUs share system memory; only count dedicated VRAM.
                if vram.is_some() {
                    info.gpus.push(Gpu { name: name.trim().to_string(), vram_gb: vram });
                }
            }
        }
    }

    // NVIDIA on every platform.
    if let Some(out) = run("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]) {
        for line in out.lines() {
            let mut parts = line.rsplitn(2, ',');
            let mib = parts.next().and_then(|v| v.trim().parse::<f32>().ok());
            let name = parts.next().unwrap_or("NVIDIA GPU").trim().to_string();
            info.gpus.push(Gpu { name, vram_gb: mib.map(|m| m / 1024.0) });
        }
    }
    info
}

// ---------------------------------------------------------------------------------------------
// Model catalogue

pub struct LocalModel {
    pub label: &'static str,
    /// Ollama tag.
    pub ollama: &'static str,
    /// What to search for in LM Studio / on Hugging Face (GGUF).
    pub gguf: &'static str,
    /// Download size at the default (≈4-bit) quantisation, in GB.
    pub size_gb: f32,
    pub vision: bool,
    /// Mixture of experts: only a few billion parameters are active per token, so it is fast
    /// even when (partly) running on the CPU.
    pub moe: bool,
    /// How well it does WebCraft's work (tool calls + HTML/CSS), 0–100. Our own judgement.
    pub quality: u8,
    pub note: &'static str,
}

/// All of these support tool calling. Ordered roughly from big to small.
pub const MODELS: &[LocalModel] = &[
    LocalModel { label: "gpt-oss 120B", ollama: "gpt-oss:120b", gguf: "gpt-oss-120b", size_gb: 65.0, vision: false, moe: true, quality: 92, note: "Strongest open tool user; needs a big machine. No vision." },
    LocalModel { label: "Gemma 4 31B", ollama: "gemma4:31b", gguf: "gemma-4-31b-it", size_gb: 20.0, vision: true, moe: false, quality: 90, note: "Best all-rounder: tools, vision and good HTML/CSS." },
    LocalModel { label: "Gemma 4 26B A4B", ollama: "gemma4:26b", gguf: "gemma-4-26b-a4b-it", size_gb: 18.0, vision: true, moe: true, quality: 86, note: "Nearly as good as 31B and much faster (MoE)." },
    LocalModel { label: "Qwen3-Coder 30B A3B", ollama: "qwen3-coder:30b", gguf: "qwen3-coder-30b-a3b-instruct", size_gb: 19.0, vision: false, moe: true, quality: 86, note: "Excellent code and tool use, fast. No vision." },
    LocalModel { label: "Qwen3-VL 32B", ollama: "qwen3-vl:32b", gguf: "qwen3-vl-32b-instruct", size_gb: 21.0, vision: true, moe: false, quality: 84, note: "Strong vision and tools." },
    LocalModel { label: "Qwen3-VL 30B A3B", ollama: "qwen3-vl:30b", gguf: "qwen3-vl-30b-a3b-instruct", size_gb: 20.0, vision: true, moe: true, quality: 80, note: "Vision + tools, fast (MoE)." },
    LocalModel { label: "gpt-oss 20B", ollama: "gpt-oss:20b", gguf: "gpt-oss-20b", size_gb: 14.0, vision: false, moe: true, quality: 76, note: "Reliable tool calls, fast. No vision." },
    LocalModel { label: "Mistral Small 3.2 24B", ollama: "mistral-small3.2:24b", gguf: "mistral-small-3.2-24b-instruct", size_gb: 15.0, vision: true, moe: false, quality: 72, note: "Vision + tools, solid." },
    LocalModel { label: "Qwen3-VL 8B", ollama: "qwen3-vl:8b", gguf: "qwen3-vl-8b-instruct", size_gb: 6.1, vision: true, moe: false, quality: 63, note: "Best small model with vision." },
    LocalModel { label: "Gemma 4 E4B", ollama: "gemma4:e4b", gguf: "gemma-4-e4b-it", size_gb: 9.6, vision: true, moe: false, quality: 60, note: "Efficient small model, vision + tools." },
    LocalModel { label: "Qwen3 8B", ollama: "qwen3:8b", gguf: "qwen3-8b", size_gb: 5.2, vision: false, moe: false, quality: 56, note: "Small and dependable with tools." },
    LocalModel { label: "Gemma 4 E2B", ollama: "gemma4:e2b", gguf: "gemma-4-e2b-it", size_gb: 7.2, vision: true, moe: false, quality: 46, note: "For laptops; simple edits only." },
    LocalModel { label: "Qwen3 4B", ollama: "qwen3:4b", gguf: "qwen3-4b", size_gb: 2.5, vision: false, moe: false, quality: 42, note: "Runs almost anywhere; simple edits only." },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    /// Fits in GPU / unified memory.
    Fast,
    /// Partly offloaded to the CPU, or a MoE / small model on the CPU: usable.
    Usable,
    /// Runs, but slowly.
    Slow,
    TooBig,
}

impl Fit {
    pub fn badge(self) -> (&'static str, Color32) {
        match self {
            Fit::Fast => ("fast", Color32::from_rgb(90, 180, 110)),
            Fit::Usable => ("ok", Color32::from_rgb(200, 180, 70)),
            Fit::Slow => ("slow", Color32::from_rgb(220, 140, 60)),
            Fit::TooBig => ("too big", Color32::from_rgb(200, 90, 90)),
        }
    }

    fn factor(self) -> f32 {
        match self {
            Fit::Fast => 1.0,
            Fit::Usable => 0.72,
            Fit::Slow => 0.35,
            Fit::TooBig => 0.0,
        }
    }
}

/// How a model would run on this computer, with a short explanation.
pub fn assess(sys: &SystemInfo, m: &LocalModel) -> (Fit, String) {
    // Weights + KV cache for a working context + runtime overhead.
    let need = m.size_gb * 1.05 + 2.0;
    let fast = sys.fast_memory();
    let ram = sys.ram_gb.max(1.0);
    if need <= fast {
        let place = if sys.unified { "unified memory" } else { "GPU memory" };
        return (Fit::Fast, format!("fits in {place}"));
    }
    if fast > 0.0 && !sys.unified && need <= fast + ram * 0.55 {
        let fit = if m.moe { Fit::Usable } else { Fit::Slow };
        return (fit, "partly on the CPU".to_string());
    }
    if need <= ram * 0.7 {
        if m.moe || m.size_gb <= 6.5 {
            return (Fit::Usable, "on the CPU".to_string());
        }
        return (Fit::Slow, "on the CPU".to_string());
    }
    (Fit::TooBig, format!("needs ≈{:.0} GB", need))
}

/// Score for ranking: quality, a bonus for vision (screenshots), scaled by how well it runs.
fn score(sys: &SystemInfo, m: &LocalModel) -> f32 {
    let (fit, _) = assess(sys, m);
    (m.quality as f32 + if m.vision { 8.0 } else { 0.0 }) * fit.factor()
}

/// Indices into [`MODELS`], best first.
pub fn ranked(sys: &SystemInfo) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..MODELS.len()).collect();
    idx.sort_by(|a, b| score(sys, &MODELS[*b]).total_cmp(&score(sys, &MODELS[*a])));
    idx
}

// ---------------------------------------------------------------------------------------------
// Ollama

/// `http://localhost:11434/v1` → `http://localhost:11434`.
fn ollama_root(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    b.strip_suffix("/v1").unwrap_or(b).to_string()
}

fn installed(base: &str) -> Result<Vec<String>, String> {
    let root = ollama_root(base);
    let v = super::read_reply(super::agent().get(&format!("{root}/api/tags")).call(), &root)?;
    Ok(v.get("models").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.get("name").and_then(Value::as_str)).map(str::to_string).collect())
}

pub enum PullMsg {
    Progress(String, f32),
    Done(Result<(), String>),
}

fn pull(base: &str, tag: &str, tx: &Sender<PullMsg>) -> Result<(), String> {
    let root = ollama_root(base);
    let resp = super::agent_with_timeout(None)
        .post(&format!("{root}/api/pull"))
        .send_json(serde_json::json!({"model": tag, "stream": true}))
        .map_err(|e| format!("Can't reach Ollama at {root} ({e}). Is it running?"))?;
    if !resp.status().is_success() {
        return Err(format!("Ollama answered HTTP {}", resp.status().as_u16()));
    }
    let reader = std::io::BufReader::new(resp.into_body().into_reader());
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(e) = v.get("error").and_then(Value::as_str) {
            return Err(e.to_string());
        }
        let status = v.get("status").and_then(Value::as_str).unwrap_or("").to_string();
        let total = v.get("total").and_then(Value::as_f64).unwrap_or(0.0);
        let done = v.get("completed").and_then(Value::as_f64).unwrap_or(0.0);
        let frac = if total > 0.0 { (done / total) as f32 } else { 0.0 };
        let _ = tx.send(PullMsg::Progress(status.clone(), frac));
        if status == "success" {
            return Ok(());
        }
    }
    Ok(())
}

/// State of the local-model helper in the settings window.
#[derive(Default)]
pub struct LocalState {
    sys: Option<SystemInfo>,
    sys_rx: Option<Receiver<SystemInfo>>,
    installed: Option<Result<Vec<String>, String>>,
    installed_rx: Option<Receiver<Result<Vec<String>, String>>>,
    pulling: Option<(String, Receiver<PullMsg>, String, f32)>,
    message: Option<(bool, String)>,
    show_all: bool,
}

impl AiPanel {
    fn refresh_installed(&mut self, ctx: &egui::Context) {
        let base = self.settings.config(Provider::Ollama).base_url;
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(installed(&base));
            ctx.request_repaint();
        });
        self.local.installed_rx = Some(rx);
    }

    fn poll_local(&mut self, ctx: &egui::Context) {
        let l = &mut self.local;
        if l.sys.is_none() && l.sys_rx.is_none() {
            let (tx, rx) = channel();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(detect());
                c.request_repaint();
            });
            l.sys_rx = Some(rx);
        }
        if let Some(rx) = &l.sys_rx {
            if let Ok(s) = rx.try_recv() {
                l.sys = Some(s);
                l.sys_rx = None;
            }
        }
        if let Some(rx) = &l.installed_rx {
            if let Ok(r) = rx.try_recv() {
                l.installed = Some(r);
                l.installed_rx = None;
            }
        }
        let mut finished = None;
        if let Some((tag, rx, status, frac)) = &mut l.pulling {
            while let Ok(m) = rx.try_recv() {
                match m {
                    PullMsg::Progress(s, f) => {
                        *status = s;
                        if f > 0.0 {
                            *frac = f;
                        }
                    }
                    PullMsg::Done(r) => finished = Some((tag.clone(), r)),
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if let Some((tag, r)) = finished {
            l.pulling = None;
            l.message = Some(match r {
                Ok(()) => (true, format!("{tag} is downloaded and selected.")),
                Err(e) => (false, format!("Download of {tag} failed: {e}")),
            });
            self.refresh_installed(ctx);
        }
    }

    fn use_model(&mut self, m: &LocalModel) {
        let p = self.settings.provider;
        let id = match p {
            Provider::Ollama => m.ollama.to_string(),
            _ => m.gguf.to_string(),
        };
        self.settings.config_mut(p).model = id;
        self.settings.vision = m.vision;
        self.models = None;
    }

    /// The "recommended local models" section of the AI settings.
    pub(super) fn local_models_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.poll_local(ctx);
        let p = self.settings.provider;
        if p == Provider::Ollama && self.local.installed.is_none() && self.local.installed_rx.is_none() {
            self.refresh_installed(ctx);
        }
        ui.label(RichText::new("Recommended models for this computer").strong());
        let Some(sys) = self.local.sys.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Checking your hardware…");
            });
            return;
        };
        ui.label(RichText::new(sys.summary()).small().weak());
        ui.label(
            RichText::new("All of these call tools reliably; “vision” models can also check their work on screenshots (recommended for WebCraft). Sizes are downloads at ≈4-bit; speed is for this computer.")
                .small()
                .weak(),
        );
        let installed: Vec<String> = match &self.local.installed {
            Some(Ok(v)) => v.clone(),
            _ => Vec::new(),
        };
        let is_installed = |tag: &str| installed.iter().any(|i| i == tag || i.strip_suffix(":latest") == Some(tag));
        let current = self.settings.config(p).model;
        let order = ranked(&sys);
        let best = order[0];
        let shown: Vec<usize> = if self.local.show_all { order.clone() } else { order.iter().copied().filter(|i| assess(&sys, &MODELS[*i]).0 != Fit::TooBig).take(5).collect() };
        let mut action: Option<(usize, bool)> = None; // (model, download)
        for &i in &shown {
            let m = &MODELS[i];
            let (fit, why) = assess(&sys, m);
            let (badge, color) = fit.badge();
            let id = if p == Provider::Ollama { m.ollama } else { m.gguf };
            let selected = current == id;
            let fill = if selected { ui.visuals().selection.bg_fill.gamma_multiply(0.25) } else { ui.visuals().faint_bg_color };
            egui::Frame::NONE.fill(fill).corner_radius(6.0).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if i == best {
                        ui.label(RichText::new("★ Best pick").small().strong().color(Color32::from_rgb(240, 190, 60)));
                    }
                    ui.label(RichText::new(m.label).strong());
                    if m.vision {
                        ui.label(RichText::new("vision").small().color(Color32::from_rgb(110, 160, 230))).on_hover_text("Can look at screenshots of the canvas");
                    }
                    ui.label(RichText::new(format!("{:.0} GB", m.size_gb)).small().weak());
                    ui.label(RichText::new(badge).small().color(color)).on_hover_text(format!("On this computer: {why}"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_download = p == Provider::Ollama && !is_installed(m.ollama) && self.local.installed.as_ref().is_some_and(|r| r.is_ok());
                        if can_download {
                            let busy = self.local.pulling.is_some();
                            if ui.add_enabled(!busy && fit != Fit::TooBig, egui::Button::new("Download")).on_hover_text(format!("ollama pull {}", m.ollama)).clicked() {
                                action = Some((i, true));
                            }
                        } else if ui.add_enabled(!selected, egui::Button::new(if selected { "In use" } else { "Use" })).clicked() {
                            action = Some((i, false));
                        }
                    });
                });
                let mut note = format!("{} {}", m.note, if p == Provider::Ollama { format!("({})", m.ollama) } else { format!("Search: {}", m.gguf) });
                if p == Provider::Ollama && is_installed(m.ollama) {
                    note.push_str(" · installed");
                }
                ui.label(RichText::new(note).small().weak());
            });
            ui.add_space(3.0);
        }
        let hidden = MODELS.len() - shown.len();
        if hidden > 0 || self.local.show_all {
            let label = if self.local.show_all { "Show fewer".to_string() } else { format!("Show all {} models", MODELS.len()) };
            if ui.small_button(label).clicked() {
                self.local.show_all = !self.local.show_all;
            }
        }
        if let Some((i, download)) = action {
            let m = &MODELS[i];
            self.use_model(m);
            if download {
                let (tx, rx) = channel();
                let base = self.settings.config(Provider::Ollama).base_url;
                let tag = m.ollama.to_string();
                let c = ctx.clone();
                std::thread::spawn(move || {
                    let r = pull(&base, &tag, &tx);
                    let _ = tx.send(PullMsg::Done(r));
                    c.request_repaint();
                });
                self.local.pulling = Some((m.ollama.to_string(), rx, "starting".into(), 0.0));
                self.local.message = None;
            }
        }
        if let Some((tag, _, status, frac)) = &self.local.pulling {
            ui.add(egui::ProgressBar::new(*frac).show_percentage().text(format!("{tag}: {status}")));
        }
        if let Some((ok, msg)) = &self.local.message {
            ui.colored_label(if *ok { Color32::from_rgb(90, 180, 110) } else { Color32::from_rgb(230, 100, 100) }, msg);
        }
        match p {
            Provider::Ollama => {
                if let Some(Err(e)) = &self.local.installed {
                    ui.colored_label(Color32::from_rgb(230, 160, 40), format!("Ollama not found: {e}"));
                    ui.hyperlink_to("Install Ollama", "https://ollama.com/download");
                }
                ui.label(
                    RichText::new("Tip: WebCraft sends its page and tool list with every request; give Ollama a bigger context, e.g. set OLLAMA_CONTEXT_LENGTH=32768 before starting it.")
                        .small()
                        .weak(),
                );
            }
            Provider::LmStudio => {
                ui.label(RichText::new("In LM Studio, search for the name shown under “Use” (pick a Q4_K_M or MLX 4-bit build), load it with a context of 32k or more, start the server, then press Fetch to pick its exact id.").small().weak());
            }
            Provider::LlamaCpp => {
                ui.label(RichText::new("Download a Q4_K_M GGUF of the model and start it with tool calling enabled: llama-server --jinja -c 32768 -m model.gguf").small().weak().monospace());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sys(ram: f32, vram: Option<f32>, unified: bool) -> SystemInfo {
        SystemInfo { ram_gb: ram, gpus: vram.map(|v| vec![Gpu { name: "GPU".into(), vram_gb: Some(v) }]).unwrap_or_default(), unified, ..Default::default() }
    }

    fn best(s: &SystemInfo) -> &'static str {
        MODELS[ranked(s)[0]].ollama
    }

    #[test]
    fn recommendations_follow_the_hardware() {
        // 8 GB laptop without GPU: something small.
        let b = best(&sys(8.0, None, false));
        assert!(["qwen3:4b", "qwen3-vl:8b", "qwen3:8b"].contains(&b), "{b}");
        // 16 GB laptop, no GPU: a small vision model.
        assert_eq!(best(&sys(16.0, None, false)), "qwen3-vl:8b");
        // 12 GB GPU: the small vision model is fast.
        assert_eq!(best(&sys(32.0, Some(12.0), false)), "qwen3-vl:8b");
        // 24 GB GPU: Gemma 4 26B fits.
        assert_eq!(best(&sys(64.0, Some(24.0), false)), "gemma4:26b");
        // 32 GB GPU: Gemma 4 31B.
        assert_eq!(best(&sys(64.0, Some(32.0), false)), "gemma4:31b");
        // 36 GB Apple Silicon Mac.
        let b = best(&sys(36.0, None, true));
        assert!(["gemma4:26b", "gemma4:31b"].contains(&b), "{b}");
        // 128 GB Mac: the large models fit.
        let b = best(&sys(128.0, None, true));
        assert!(["gemma4:31b", "gpt-oss:120b"].contains(&b), "{b}");
        // Every model has a sane entry.
        for m in MODELS {
            assert!(m.size_gb > 1.0 && m.quality > 0 && m.ollama.contains(':'));
        }
    }

    #[test]
    fn ollama_root_strips_v1() {
        assert_eq!(ollama_root("http://localhost:11434/v1/"), "http://localhost:11434");
        assert_eq!(ollama_root("http://box:11434"), "http://box:11434");
    }

    #[test]
    fn detect_does_not_panic() {
        let s = detect();
        assert!(s.ram_gb >= 0.0);
    }
}
