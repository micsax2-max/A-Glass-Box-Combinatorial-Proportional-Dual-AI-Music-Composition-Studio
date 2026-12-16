//! Inbuilt `micro-ai` natural-language -> Wuerfel AIEP JSON bridge.

use std::path::{Path, PathBuf};
use std::time::Instant;

use aiep_core::{AiEngine, InspectRequest};
use micro_ai::MicroAi;

use crate::engine::WuerfelAiepEngine;
use crate::spec::WuerfelCommand;

/// Locates the trained Wuerfel `.mai` model on disk.
pub fn resolve_model_path(explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Ok(pb);
        }
        return Err(format!("Model file not found: {p}"));
    }
    if let Ok(env_p) = std::env::var("WUERFEL_MODEL") {
        let pb = PathBuf::from(&env_p);
        if pb.exists() {
            return Ok(pb);
        }
    }

    let mut candidates = vec![
        PathBuf::from("models/wuerfel_10m_q8.mai"),
        PathBuf::from("models/wuerfel_mini_q8.mai"),
        PathBuf::from("models/wuerfel_10m.mai"),
        PathBuf::from("../models/wuerfel_10m_q8.mai"),
        PathBuf::from("../../models/wuerfel_10m_q8.mai"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.insert(0, dir.join("models/wuerfel_10m_q8.mai"));
            candidates.insert(1, dir.join("../models/wuerfel_10m_q8.mai"));
            candidates.insert(2, dir.join("../../models/wuerfel_10m_q8.mai"));
        }
    }

    for c in &candidates {
        if c.exists() {
            return Ok(c.clone());
        }
    }
    Err(format!(
        "No inbuilt Wuerfel micro-ai model found. Pass --model <path.mai> or set WUERFEL_MODEL. Searched: {:?}",
        candidates
    ))
}

/// Reusable loaded `micro-ai` model handle for both the CLI and Desktop UI.
pub struct WuerfelAiCompiler {
    ai: MicroAi,
    pub model_name: String,
    pub param_count: usize,
    pub is_quantized: bool,
}

impl WuerfelAiCompiler {
    pub fn load_default() -> Result<Self, String> {
        let path = resolve_model_path(None)?;
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let ai = MicroAi::load(path)
            .map_err(|e| format!("Failed to load micro-ai model {}: {}", path.display(), e))?;
        let model_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("wuerfel.mai")
            .to_string();
        let param_count = ai.config().param_count();
        let is_quantized = ai.is_quantized();
        Ok(Self {
            ai,
            model_name,
            param_count,
            is_quantized,
        })
    }

    /// Compiles one or more `;`-separated natural-language instructions into Wuerfel AIEP commands.
    pub fn compile_prompt(&self, prompt_text: &str) -> Result<Vec<(String, WuerfelCommand, f64)>, String> {
        let prompts: Vec<&str> = prompt_text
            .split(';')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if prompts.is_empty() {
            return Err("Prompt is empty".into());
        }

        let mut results = Vec::with_capacity(prompts.len());
        for p in prompts {
            let t0 = Instant::now();
            let raw_json = self.ai.complete(p, 112, 0.0);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let cmd: WuerfelCommand = serde_json::from_str(&raw_json).map_err(|e| {
                format!(
                    "micro-ai produced invalid AIEP JSON for \"{p}\": {e}\nRaw output: {raw_json}"
                )
            })?;
            results.push((raw_json, cmd, ms));
        }
        Ok(results)
    }
}

fn flag_val<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// Entry point for `wuerfel-ai ai "<prompt[; prompt2; ...]>" [options]`.
pub fn run_ai_subcommand(args: &[String]) -> Result<(), String> {
    if args.is_empty() || has_flag(args, "--help") || has_flag(args, "-h") {
        eprintln!(
            r#"wuerfel-ai ai — Run inbuilt pure-Rust micro-AI to compile natural language into Wuerfel AIEP commands

USAGE:
  wuerfel-ai ai "<prompt>" [OPTIONS]

OPTIONS:
  --model <path.mai>    Path to .mai model (default: auto-detect models/wuerfel_10m_q8.mai)
  -o, --out <file.mid>  Export composed music to MIDI (.mid) or inspect JSON (.json)
  --json-only           Only print compiled AIEP JSON commands without composing

TIP: Chain multiple instructions with ';' e.g.:
  wuerfel-ai ai "16-bar Debussy impression in F# lydian 3/4 at 84 bpm; modulate to dominant at bar 9; add an ornamented variation" -o piece.mid
"#
        );
        return Ok(());
    }

    let prompt_text = args[0].as_str();
    let model_arg = flag_val(args, "--model");
    let out_path = flag_val(args, "-o").or_else(|| flag_val(args, "--out"));
    let json_only = has_flag(args, "--json-only");

    let model_path = resolve_model_path(model_arg)?;
    let t_load = Instant::now();
    let compiler = WuerfelAiCompiler::load_from_path(&model_path)?;
    eprintln!(
        "[wuerfel-ai] Loaded {} ({} params, {}) in {:.1} ms",
        compiler.model_name,
        compiler.param_count,
        if compiler.is_quantized { "Q8" } else { "F32" },
        t_load.elapsed().as_secs_f64() * 1000.0
    );

    let compiled = compiler.compile_prompt(prompt_text)?;
    for (raw, _, ms) in &compiled {
        eprintln!("[wuerfel-ai] -> {} ({:.2} ms)", raw, ms);
    }

    if json_only {
        let json_list: Vec<serde_json::Value> = compiled
            .iter()
            .filter_map(|(raw, _, _)| serde_json::from_str(raw).ok())
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json_list).unwrap_or_else(|_| "[]".into())
        );
        return Ok(());
    }

    let mut engine = WuerfelAiepEngine::new();
    for (_, cmd, _) in compiled {
        engine
            .exec_command(cmd)
            .map_err(|e| format!("Failed to execute AIEP command: {e}"))?;
    }

    if let Some(out) = out_path {
        engine
            .export(out)
            .map_err(|e| format!("Failed to export {out}: {e}"))?;
        eprintln!("[wuerfel-ai] Exported composition to {out}");
    }

    let env = engine
        .inspect(&InspectRequest::default())
        .map_err(|e| format!("Inspect failed: {e}"))?;
    println!(
        "{}",
        serde_json::to_string_pretty(&env).unwrap_or_else(|_| "{}".into())
    );
    Ok(())
}
