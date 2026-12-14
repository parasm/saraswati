//! The "recommended for this machine" catalog and the fit calculation behind the badges.
//!
//! Entries come from `docs/MODEL_PLAN.md` and `docs/research/models.md` (sizes as listed by the
//! Ollama library or Hugging Face on 2026-12-13). KV-cache figures are calculated from each
//! model's configuration, in GB per 32k tokens of context.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CatalogEntry {
    /// Ollama tag, or the name Saraswati gives a llama-server model.
    pub name: String,
    pub title: String,
    /// `ollama` or `llamacpp`.
    pub provider: String,
    /// `fast`, `daily`, `strong`, `strong-moe`, `alternative` or `example`.
    pub role: String,
    pub quant: String,
    /// Download size in decimal GB.
    pub file_gb: f64,
    /// KV-cache size in GB at 32,768 tokens of context.
    pub kv_gb_per_32k: f64,
    pub default_ctx: u32,
    pub license: String,
    pub vision: bool,
    pub tools: bool,
    /// Mixture-of-experts model whose experts can sit in system RAM (llama-server only).
    pub moe: bool,
    pub notes: String,
    /// For llama-server models: Hugging Face repository and file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_file: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Fits entirely on the GPU with headroom.
    Gpu,
    /// Runs with part of the model in system RAM (slower).
    RamOffload,
    WontFit,
}

impl Fit {
    pub fn label(self) -> &'static str {
        match self {
            Fit::Gpu => "fits on GPU",
            Fit::RamOffload => "needs RAM offload",
            Fit::WontFit => "won't fit",
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FitReport {
    pub fit: Fit,
    pub label: String,
    /// Weights + KV cache at `ctx` + overhead, in GB.
    pub need_gb: f64,
    /// VRAM budget after headroom, in GB.
    pub usable_vram_gb: f64,
    pub ctx: u32,
    pub explanation: String,
}

/// Runtime overhead on top of weights and KV cache (compute buffers, CUDA context), in GB.
pub const OVERHEAD_GB: f64 = 1.5;
/// Share of the VRAM budget that may be planned for; the rest is headroom.
pub const HEADROOM: f64 = 0.85;

/// The brief's sizing rule: weights + KV cache at the context + overhead must fit in the VRAM
/// that is free for models, with headroom. What does not fit may go to system RAM if there is room.
pub fn fit(
    file_gb: f64,
    kv_gb_per_32k: f64,
    ctx: u32,
    moe: bool,
    vram_budget_gb: f64,
    ram_available_gb: f64,
) -> FitReport {
    let kv = kv_gb_per_32k * ctx as f64 / 32_768.0;
    let need = file_gb + kv + OVERHEAD_GB;
    let usable = vram_budget_gb * HEADROOM;
    let (fit, explanation) = if need <= usable {
        (Fit::Gpu, format!("{need:.1} GB needed at {ctx} tokens of context, {usable:.1} GB usable"))
    } else {
        let spill = need - usable;
        // Leave a few GB of RAM for the desktop. Dense models crawl when half of them is in RAM,
        // so only a modest spill counts as workable; MoE models tolerate a large one.
        let ram_room = (ram_available_gb - 4.0).max(0.0);
        let tolerable = if moe { ram_room } else { (file_gb * 0.25).min(ram_room) };
        if spill <= tolerable {
            let how = if moe {
                "experts in system RAM (llama-server)"
            } else {
                "some layers in system RAM, noticeably slower"
            };
            (
                Fit::RamOffload,
                format!(
                    "{need:.1} GB needed, {usable:.1} GB usable on the GPU: about {spill:.1} GB goes to RAM, {how}"
                ),
            )
        } else {
            (
                Fit::WontFit,
                format!(
                    "{need:.1} GB needed, {usable:.1} GB usable on the GPU and not enough RAM to make up the rest"
                ),
            )
        }
    };
    FitReport {
        fit,
        label: fit.label().to_string(),
        need_gb: (need * 10.0).round() / 10.0,
        usable_vram_gb: (usable * 10.0).round() / 10.0,
        ctx,
        explanation,
    }
}

impl CatalogEntry {
    pub fn fit(&self, vram_budget_gb: f64, ram_available_gb: f64) -> FitReport {
        fit(self.file_gb, self.kv_gb_per_32k, self.default_ctx, self.moe, vram_budget_gb, ram_available_gb)
    }
}

/// A model that is installed but not in the catalog: sized from its file, with a generic KV estimate.
pub fn fit_unknown(size_bytes: u64, ctx: u32, vram_budget_gb: f64, ram_available_gb: f64) -> FitReport {
    fit(size_bytes as f64 / 1e9, 1.2, ctx, false, vram_budget_gb, ram_available_gb)
}

#[allow(clippy::too_many_arguments)]
fn entry(
    name: &str,
    title: &str,
    provider: &str,
    role: &str,
    quant: &str,
    file_gb: f64,
    kv: f64,
    ctx: u32,
    vision: bool,
    moe: bool,
    notes: &str,
) -> CatalogEntry {
    CatalogEntry {
        name: name.into(),
        title: title.into(),
        provider: provider.into(),
        role: role.into(),
        quant: quant.into(),
        file_gb,
        kv_gb_per_32k: kv,
        default_ctx: ctx,
        license: "Apache-2.0".into(),
        vision,
        tools: true,
        moe,
        notes: notes.into(),
        hf_repo: None,
        hf_file: None,
    }
}

/// The plan's five models first, then alternatives and two honest "too big" examples.
pub fn recommended() -> Vec<CatalogEntry> {
    let mut list = vec![
        entry(
            "qwen3.5:4b-q4_K_M",
            "Qwen3.5 4B",
            "ollama",
            "fast",
            "Q4_K_M",
            3.3,
            1.07,
            32_768,
            true,
            false,
            "Small and fast: quick tasks and tests. Also the base for fine-tuning.",
        ),
        entry(
            "qwen3.5:9b-q4_K_M",
            "Qwen3.5 9B",
            "ollama",
            "daily",
            "Q4_K_M",
            6.6,
            1.07,
            65_536,
            true,
            false,
            "Daily driver candidate with a 64k context.",
        ),
        entry(
            "gemma4:12b-it-qat",
            "Gemma 4 12B (QAT)",
            "ollama",
            "daily",
            "QAT 4-bit",
            7.2,
            0.88,
            32_768,
            true,
            false,
            "Daily driver candidate; quantization-aware-trained 4-bit build.",
        ),
        entry(
            "bonsai-2:27b",
            "Bonsai 2 27B (ternary Qwen3.8-27B)",
            "ollama",
            "strong",
            "Q2_0 ternary",
            8.3,
            2.15,
            32_768,
            true,
            false,
            "Strongest model that fits entirely on the GPU.",
        ),
    ];
    let mut moe = entry(
        "qwen3.6-35b-a3b",
        "Qwen3.6 35B-A3B (MoE)",
        "llamacpp",
        "strong-moe",
        "UD-Q4_K_M",
        22.13,
        0.67,
        32_768,
        false,
        true,
        "Strongest overall. Runs under llama-server with part of its experts in system RAM.",
    );
    moe.hf_repo = Some("unsloth/Qwen3.6-35B-A3B-GGUF".into());
    moe.hf_file = Some("Qwen3.6-35B-A3B-UD-Q4_K_M.gguf".into());
    list.push(moe);
    list.extend([
        entry("granite4.1:3b", "Granite 4.1 3B", "ollama", "alternative", "Q4_K_M", 2.1, 2.68, 32_768, false, false,
            "Text-only small model from IBM; an alternative for quick tool tasks."),
        entry("qwen3.5:9b-q8_0", "Qwen3.5 9B (8-bit)", "ollama", "alternative", "Q8_0", 10.0, 1.07, 32_768, true, false,
            "Higher-precision build of the 9B. Research found little quality gain above 5-6 bits."),
        entry("gemma4:12b-it-q4_K_M", "Gemma 4 12B", "ollama", "alternative", "Q4_K_M", 8.0, 0.88, 32_768, true, false,
            "The standard 4-bit build, for comparison with the QAT one."),
        entry("gpt-oss:20b", "gpt-oss 20B", "ollama", "example", "Q4 (MXFP4)", 14.0, 0.81, 16_384, false, false,
            "Does not fit on the GPU even at 16k context; it spills into RAM. Thinking cannot be switched off."),
        entry("qwen3.8:27b", "Qwen3.8 27B", "ollama", "example", "Q4_K_M", 18.0, 2.15, 32_768, true, false,
            "A dense 27B at 4-bit does not fit in 16 GB. Use Bonsai 2 27B instead."),
    ]);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This machine: 15.9 GB of VRAM free for models, about 20 GB of RAM available.
    const VRAM: f64 = 15.9;
    const RAM: f64 = 20.0;

    #[test]
    fn the_plan_fits_the_way_the_plan_says() {
        let by_name = |name: &str| recommended().into_iter().find(|e| e.name == name).unwrap().fit(VRAM, RAM);
        assert_eq!(by_name("qwen3.5:4b-q4_K_M").fit, Fit::Gpu);
        assert_eq!(by_name("qwen3.5:9b-q4_K_M").fit, Fit::Gpu);
        assert_eq!(by_name("gemma4:12b-it-qat").fit, Fit::Gpu);
        let bonsai = by_name("bonsai-2:27b");
        assert_eq!(bonsai.fit, Fit::Gpu);
        assert!((bonsai.need_gb - 12.0).abs() < 0.11, "{}", bonsai.need_gb);
        assert_eq!(by_name("qwen3.6-35b-a3b").fit, Fit::RamOffload);
        assert_eq!(by_name("gpt-oss:20b").fit, Fit::RamOffload, "it only runs by spilling into RAM");
        assert_eq!(by_name("qwen3.8:27b").fit, Fit::WontFit);
    }

    #[test]
    fn all_three_badges_exist_and_names_are_unique() {
        let list = recommended();
        let fits: Vec<Fit> = list.iter().map(|e| e.fit(VRAM, RAM).fit).collect();
        for wanted in [Fit::Gpu, Fit::RamOffload, Fit::WontFit] {
            assert!(fits.contains(&wanted), "{wanted:?}");
        }
        let mut names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), list.len());
    }

    #[test]
    fn less_memory_means_a_worse_badge() {
        let nine = recommended().into_iter().find(|e| e.name == "qwen3.5:9b-q4_K_M").unwrap();
        assert_eq!(nine.fit(15.9, 20.0).fit, Fit::Gpu);
        assert_eq!(nine.fit(11.0, 20.0).fit, Fit::RamOffload, "a busy GPU pushes it into RAM");
        assert_eq!(nine.fit(4.0, 6.0).fit, Fit::WontFit);
        assert_eq!(fit_unknown(3_000_000_000, 16_384, 15.9, 20.0).fit, Fit::Gpu);
        assert_eq!(fit_unknown(40_000_000_000, 16_384, 15.9, 20.0).fit, Fit::WontFit);
    }
}
