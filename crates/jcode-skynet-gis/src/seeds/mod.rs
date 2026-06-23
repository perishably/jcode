//! Directed seed generation for fuzzers.
//!
//! This module ports/enhances Python `skynet_seed_*.py` logic into native Rust.
//! Seeds are small byte payloads (or UTF-8 text) designed to guide fuzzers toward
//! interesting code paths in Chrome, Mojo, GPU, sandbox, etc.

use anyhow::Result;
use std::collections::HashMap;

pub mod chrome_vrp;
pub mod fuzz_director;

/// A single generated seed with metadata.
#[derive(Debug, Clone)]
pub struct Seed {
    pub bytes: Vec<u8>,
    pub label: String,
    pub target: String,
    pub tags: Vec<String>,
}

/// Seed generator interface.
pub trait SeedGenerator: Send + Sync {
    fn name(&self) -> &str;

    /// Generate `count` seeds for a given target.
    fn generate(&self, target: &str, count: usize) -> Result<Vec<Seed>>;
}

/// Registry of named seed generators.
pub struct SeedEngine {
    generators: HashMap<String, Box<dyn SeedGenerator>>,
}

impl Default for SeedEngine {
    fn default() -> Self {
        let mut engine = Self {
            generators: HashMap::new(),
        };
        engine.register(Box::new(chrome_vrp::ChromeVrpSeedGenerator));
        engine.register(Box::new(fuzz_director::FuzzDirectorSeedGenerator));
        engine
    }
}

impl SeedEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, generator: Box<dyn SeedGenerator>) {
        self.generators
            .insert(generator.name().to_string(), generator);
    }

    pub fn generate(
        &self,
        module: &str,
        target: &str,
        count: usize,
    ) -> Result<Vec<Seed>> {
        let generator = self
            .generators
            .get(module)
            .ok_or_else(|| anyhow::anyhow!("unknown seed generator: {}", module))?;
        generator.generate(target, count)
    }

    pub fn generate_all(&self, target: &str, count: usize) -> Result<Vec<Seed>> {
        let mut all = Vec::new();
        for generator in self.generators.values() {
            all.extend(generator.generate(target, count)?);
        }
        Ok(all)
    }

    pub fn available_modules(&self) -> Vec<String> {
        self.generators.keys().cloned().collect()
    }
}

impl Seed {
    /// Wrap raw bytes into a Seed record.
    pub fn new(bytes: Vec<u8>, label: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            bytes,
            label: label.into(),
            target: target.into(),
            tags: Vec::new(),
        }
    }

    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_has_default_generators() {
        let engine = SeedEngine::new();
        let modules = engine.available_modules();
        assert!(modules.contains(&"chrome_vrp".to_string()));
        assert!(modules.contains(&"fuzz_director".to_string()));
    }

    #[test]
    fn chrome_vrp_generates_seeds() {
        let engine = SeedEngine::new();
        let seeds = engine.generate("chrome_vrp", "mojo", 5).unwrap();
        assert_eq!(seeds.len(), 5);
        for seed in &seeds {
            assert!(!seed.bytes.is_empty());
        }
    }
}
