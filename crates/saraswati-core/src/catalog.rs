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
    /// Other files of the same repository the model needs beside it (the later parts of a
    /// model split over several files).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hf_extra_files: Vec<String>,
    /// The vision projector file in the same repository, when the model reads images.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_mmproj: Option<String>,
    /// Everything that is downloaded, in decimal GB, when that is more than `file_gb` (which
    /// is what has to be held in memory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_gb: Option<f64>,
    /// llama-server: keep the MoE experts of the first N layers in system RAM.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_cpu_moe: Option<u32>,
    /// llama-server: further flags this model is started with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    /// Shown as a warning wherever the model is: it is large or slow for this machine, and
    /// this is what to expect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caveat: Option<String>,
    /// Shown beside the model's name everywhere, for a model whose weights were changed by
    /// someone other than its publisher: `abliterated`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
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
        hf_extra_files: Vec::new(),
        hf_mmproj: None,
        download_gb: None,
        n_cpu_moe: None,
        extra_args: Vec::new(),
        caveat: None,
        label: None,
    }
}

/// What every abliterated build says about itself.
const ABLITERATED: &str = "Abliterated: its refusals were removed by a third party, not by the model's publisher. What it may do on this computer is still decided by the permission rules, not by the model.";

/// The label of a catalog model, for showing beside its name wherever it is listed. Models
/// pulled through Ollama have no stored label of their own, so this is where theirs comes from.
pub fn label_for(name: &str) -> Option<String> {
    recommended().into_iter().find(|e| e.name == name).and_then(|e| e.label)
}

/// An abliterated build from the Ollama library: it is pulled, loaded and asked exactly like
/// the build it stands in for, pictures included.
fn abliterated_ollama(
    tag: &str,
    title: &str,
    role: &str,
    quant: &str,
    file_gb: f64,
    kv: f64,
    ctx: u32,
) -> CatalogEntry {
    let mut e = entry(tag, title, "ollama", role, quant, file_gb, kv, ctx, true, false, "");
    e.notes = format!("{ABLITERATED} Made by huihui.ai.");
    e.label = Some("abliterated".into());
    e
}

/// An abliterated build that is a GGUF file from Hugging Face, run by llama-server.
#[allow(clippy::too_many_arguments)]
fn abliterated_file(
    name: &str,
    title: &str,
    role: &str,
    quant: &str,
    file_gb: f64,
    kv: f64,
    by: &str,
    repo: &str,
    file: &str,
) -> CatalogEntry {
    let mut e = entry(name, title, "llamacpp", role, quant, file_gb, kv, 32_768, false, true, "");
    e.notes = format!("{ABLITERATED} Made by {by}.");
    e.hf_repo = Some(repo.into());
    e.hf_file = Some(file.into());
    e.label = Some("abliterated".into());
    e
}

/// The abliterated builds, in the order of the models they stand in for (DECISIONS D-029).
fn abliterated_builds() -> Vec<CatalogEntry> {
    let mut qwen36 = abliterated_file(
        "qwen3.6-35b-a3b-abliterated",
        "Qwen3.6 35B-A3B (abliterated)",
        "strong-moe",
        "Q4_K_M",
        21.17,
        0.67,
        "huihui.ai, quantized by mradermacher",
        "mradermacher/Huihui-Qwen3.6-35B-A3B-abliterated-GGUF",
        "Huihui-Qwen3.6-35B-A3B-abliterated.Q4_K_M.gguf",
    );
    qwen36.n_cpu_moe = Some(24);
    // Qwen4: the same two-part layout, flags and warning as the publisher's build. Its lookup
    // table and vision file are byte for byte the publisher's own; only the model differs.
    let mut qwen4 = abliterated_file(
        "qwen4-35b-a3b-abliterated",
        "Qwen4 35B-A3B (abliterated)",
        "strongest",
        "UD-Q4_K_XL",
        24.72,
        0.64,
        "huihui.ai",
        "huihui-ai/Huihui-Qwen4-35B-A3B-abliterated-GGUF",
        "unsloth/UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf",
    );
    qwen4.vision = true;
    qwen4.hf_extra_files = vec!["unsloth/UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00002-of-00002.gguf".into()];
    qwen4.hf_mmproj = Some("unsloth/mmproj-BF16.gguf".into());
    qwen4.download_gb = Some(37.14);
    qwen4.n_cpu_moe = Some(QWEN4_N_CPU_MOE);
    qwen4.extra_args = QWEN4_ARGS.iter().map(|a| a.to_string()).collect();
    qwen4.caveat = Some(QWEN4_CAVEAT.into());
    // Measured here on 2026-12-14, three runs: 6 of 10 tool cases, where the publisher's 4B
    // passes 9 (two calls come out malformed, and it reaches for a tool when none is needed).
    let mut small = abliterated_ollama(
        "huihui_ai/qwen3.5-abliterated:4B",
        "Qwen3.5 4B (abliterated)",
        "plain chat",
        "Q4_K_M",
        3.3,
        1.07,
        32_768,
    );
    small.caveat = Some(
        "Worse at using tools than the publisher's Qwen3.5 4B on this PC: it passed 6 of 10 tool cases, the publisher's build 9. Fine for plain chat; for tools use the publisher's 4B or the abliterated Gemma 4."
            .into(),
    );
    vec![
        abliterated_ollama(
            "huihui_ai/gemma-4-abliterated:12b-qat",
            "Gemma 4 12B QAT (abliterated)",
            "daily",
            "QAT 4-bit",
            7.6,
            0.88,
            32_768,
        ),
        abliterated_ollama(
            "huihui_ai/qwen3.5-abliterated:9b",
            "Qwen3.5 9B (abliterated)",
            "alternative",
            "Q4_K_M",
            6.6,
            1.07,
            65_536,
        ),
        small,
        qwen36,
        qwen4,
    ]
}

/// The catalog entry a Hugging Face file belongs to, if it is one of ours. Downloading that
/// file then also fetches what the entry says goes with it, and registers it with its flags.
pub fn for_hf_file(repo: &str, file: &str) -> Option<CatalogEntry> {
    recommended()
        .into_iter()
        .find(|e| e.hf_repo.as_deref() == Some(repo) && e.hf_file.as_deref() == Some(file))
}

/// Qwen4-35B-A3B on this machine. Measured here on 2026-12-14 (DECISIONS D-027): with the
/// experts of the first 26 layers in system RAM the model takes about 12.8 GB of the card and
/// about 15 GB of RAM, and writes at 38 to 47 tokens a second. Its 11.5 GB lookup table is
/// memory-mapped and read from the disk row by row (`--lazy-mode on`), not loaded.
/// Not used: the built-in draft head (`--spec-type draft-mtp`), which was 15% faster but took
/// another 1.7 GB of RAM and left 0.4 GB of the card free.
const QWEN4_N_CPU_MOE: u32 = 26;
const QWEN4_ARGS: &[&str] = &["--load-mode", "mmap", "--lazy-mode", "on"];
const QWEN4_CAVEAT: &str = "Large for this machine: while loaded it holds about 15 GB of system RAM and 13 GB of the GPU, so other heavy programs will slow down. It writes at about 40 tokens a second here, and with thinking on it can think for a long time before the answer starts.";

/// The plan's five models first, then the strongest that runs at all, alternatives and two
/// honest "too big" examples.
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
    let mut strongest = entry(
        "qwen4-35b-a3b",
        "Qwen4 35B-A3B (MoE)",
        "llamacpp",
        "strongest",
        "UD-Q4_K_XL",
        // What has to be held in memory. Another 11.5 GB (a lookup table) is read from the
        // disk as needed, and the vision projector is 0.9 GB: 37.1 GB are downloaded.
        24.72,
        0.64,
        32_768,
        true,
        true,
        "The strongest model this machine can run: the newest Qwen generation (December 2026). Half of it sits in system RAM and a large lookup table stays on the disk.",
    );
    strongest.hf_repo = Some("unsloth/Qwen4-35B-A3B-GGUF".into());
    strongest.hf_file = Some("UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf".into());
    strongest.hf_extra_files = vec!["UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00002-of-00002.gguf".into()];
    strongest.hf_mmproj = Some("mmproj-BF16.gguf".into());
    strongest.download_gb = Some(37.14);
    strongest.n_cpu_moe = Some(QWEN4_N_CPU_MOE);
    strongest.extra_args = QWEN4_ARGS.iter().map(|a| a.to_string()).collect();
    strongest.caveat = Some(QWEN4_CAVEAT.into());
    list.push(strongest);
    list.extend(abliterated_builds());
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
        assert_eq!(
            by_name("qwen4-35b-a3b").fit,
            Fit::RamOffload,
            "sized by what is held in memory, not by the download"
        );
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
    fn a_large_model_says_so_and_brings_its_files_and_flags() {
        let big = for_hf_file(
            "unsloth/Qwen4-35B-A3B-GGUF",
            "UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf",
        )
        .expect("the entry is found by the file it is downloaded from");
        assert_eq!(big.name, "qwen4-35b-a3b");
        assert!(big.caveat.as_deref().is_some_and(|c| c.contains("Large for this machine")));
        assert_eq!(big.hf_extra_files.len(), 1, "the second part of the split model");
        assert!(big.hf_mmproj.is_some() && big.n_cpu_moe.is_some());
        assert!(big.download_gb.unwrap() > big.file_gb);
        assert!(big.extra_args.windows(2).any(|w| w == ["--lazy-mode", "on"]));
        assert!(
            !big.extra_args.iter().any(|a| a.contains("spec")),
            "the draft head costs memory this machine does not have"
        );
        assert!(for_hf_file("unsloth/Qwen4-35B-A3B-GGUF", "something-else.gguf").is_none());
        // Entries without a caveat do not serialize one (the page shows a warning only when there is one).
        let plain = serde_json::to_value(&recommended()[0]).unwrap();
        assert!(plain.get("caveat").is_none() && plain.get("extra_args").is_none());
    }

    #[test]
    fn abliterated_builds_say_what_they_are_and_who_made_them() {
        let builds: Vec<CatalogEntry> =
            recommended().into_iter().filter(|e| e.label.as_deref() == Some("abliterated")).collect();
        assert_eq!(builds.len(), 5);
        for build in &builds {
            assert!(
                build.name.contains("abliterated") && build.title.ends_with("(abliterated)"),
                "{}",
                build.name
            );
            assert!(
                build.notes.contains("removed by a third party") && build.notes.contains("Made by"),
                "{}",
                build.notes
            );
            assert!(
                build.notes.contains("permission rules"),
                "the safety boundary is named: {}",
                build.notes
            );
            assert_eq!(label_for(&build.name).as_deref(), Some("abliterated"));
            match build.provider.as_str() {
                // Pulled by its tag in the Ollama library.
                "ollama" => {
                    assert!(build.name.starts_with("huihui_ai/") && build.hf_repo.is_none(), "{}", build.name)
                }
                // A file from Hugging Face, registered under a plain name.
                "llamacpp" => {
                    assert!(crate::app::valid_model_name(&build.name), "{}", build.name);
                    assert!(
                        crate::hf::valid_repo(build.hf_repo.as_deref().unwrap())
                            && crate::hf::valid_file(build.hf_file.as_deref().unwrap()),
                        "{}",
                        build.name
                    );
                }
                other => panic!("unexpected provider {other}"),
            }
        }
        // Nothing else carries the label, so a publisher's own build is never mistaken for one of these.
        assert_eq!(recommended().iter().filter(|e| e.label.is_some()).count(), builds.len());
        assert_eq!(label_for("gemma4:12b-it-qat"), None);
        // The one that measured worse says so.
        let small = builds.iter().find(|b| b.name == "huihui_ai/qwen3.5-abliterated:4B").unwrap();
        assert!(small.caveat.as_deref().unwrap().contains("6 of 10"));
        let big = builds.iter().find(|b| b.name == "qwen4-35b-a3b-abliterated").unwrap();
        assert!(
            big.caveat.is_some()
                && big.hf_extra_files.len() == 1
                && big.extra_args.contains(&"--lazy-mode".to_string())
        );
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
