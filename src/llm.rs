//! Local LLM inference via llama.cpp (llama-cpp-2). The same GGUF model runs on macOS, Windows and Linux.

use anyhow::{anyhow, Context, Result};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::sampling::LlamaSampler;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

const CONTEXT_TOKENS: u32 = 4096;

pub struct Llm {
    backend: LlamaBackend,
    model: LlamaModel,
}

impl Llm {
    pub fn load(path: &Path) -> Result<Self> {
        let mut backend = LlamaBackend::init().context("initialising llama.cpp")?;
        backend.void_logs(); // keep llama.cpp's chatty logging out of the terminal
        let params = LlamaModelParams::default();
        let model = LlamaModel::load_from_file(&backend, path, &params)
            .map_err(|e| anyhow!("could not load model {}: {e}", path.display()))?;
        Ok(Self { backend, model })
    }

    /// Generates a reply using Qwen's ChatML template. Stops at end-of-turn or `max_tokens`.
    pub fn generate(&self, system: &str, user: &str, temperature: f32, max_tokens: usize) -> Result<String> {
        let prompt = format!(
            "<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user}<|im_end|>\n<|im_start|>assistant\n"
        );
        let vocab = self.model.vocab();
        // parse_special = true so the <|im_start|> / <|im_end|> markers become real tokens; Qwen has no BOS.
        let tokens = vocab.tokenize(prompt.as_bytes(), false, true);
        if tokens.len() + max_tokens > CONTEXT_TOKENS as usize {
            return Err(anyhow!("Selection too long for the model — select less text"));
        }

        let threads = std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4);
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(CONTEXT_TOKENS))
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let mut ctx = self.model.new_context(&self.backend, ctx_params)?;

        let mut batch = LlamaBatch::new(CONTEXT_TOKENS as usize, 1);
        let last = tokens.len() as i32 - 1;
        for (i, tok) in tokens.iter().enumerate() {
            batch.add(*tok, i as i32, &[0], i as i32 == last)?;
        }
        ctx.decode(&mut batch)?;

        let mut sampler = if temperature <= 0.0 {
            LlamaSampler::greedy()
        } else {
            LlamaSampler::chain_simple([
                LlamaSampler::top_k(40),
                LlamaSampler::top_p(0.9, 1),
                LlamaSampler::temp(temperature),
                LlamaSampler::dist(1234),
            ])
        };

        let mut out: Vec<u8> = Vec::new();
        let mut n_cur = batch.n_tokens();
        for _ in 0..max_tokens {
            let token = sampler.sample(&ctx, batch.n_tokens() - 1);
            sampler.accept(token);
            if vocab.is_eog(token) {
                break;
            }
            out.extend(vocab.token_to_piece(token, false, None));

            batch.clear();
            batch.add(token, n_cur, &[0], true)?;
            n_cur += 1;
            ctx.decode(&mut batch)?;
        }
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }
}

/// Where to look for the model: $TYPEWELL_MODEL, next to the executable, ./models, or the app-data dir.
pub fn find_model() -> Option<PathBuf> {
    const FILE: &str = "qwen2.5-1.5b-instruct-q4_k_m.gguf";
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("TYPEWELL_MODEL") {
        candidates.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(FILE));
            candidates.push(dir.join("models").join(FILE));
            // macOS app bundle: Contents/MacOS/typewell -> Contents/Resources/
            candidates.push(dir.join("../Resources").join(FILE));
        }
    }
    candidates.push(PathBuf::from("models").join(FILE));
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        candidates.push(PathBuf::from(home).join(".typewell").join(FILE));
    }
    candidates.into_iter().find(|p| p.is_file())
}
