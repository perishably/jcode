//! Pluggable Skynet GIS modules.
//!
//! Modules are small, targetable units of work that extend the hub without
//! touching core JCODE. They are configured by name in `GisHubConfig.modules`
//! and can be invoked through the hub.

use anyhow::Result;
use std::collections::HashMap;

pub mod build_target;
pub mod hunt_coordinator;

/// Output from running a module.
#[derive(Debug, Clone)]
pub struct ModuleOutput {
    pub module: String,
    pub target: String,
    pub artifacts: Vec<String>,
    pub summary: String,
}

/// A pluggable GIS module.
pub trait GisModule: Send + Sync {
    fn name(&self) -> &str;

    /// Run the module against a target, returning free-form output.
    fn run(&self, target: &str, ctx: &ModuleContext) -> Result<ModuleOutput>;
}

/// Context passed to modules.
pub struct ModuleContext<'a> {
    pub config: &'a crate::GisHubConfig,
}

/// Registry of available modules.
pub struct ModuleRegistry {
    modules: HashMap<String, Box<dyn GisModule>>,
}

impl Default for ModuleRegistry {
    fn default() -> Self {
        let mut registry = Self {
            modules: HashMap::new(),
        };
        registry.register(Box::new(hunt_coordinator::HuntCoordinatorModule));
        registry.register(Box::new(build_target::BuildTargetModule));
        registry
    }
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, module: Box<dyn GisModule>) {
        self.modules.insert(module.name().to_string(), module);
    }

    pub fn run(
        &self,
        name: &str,
        target: &str,
        ctx: &ModuleContext,
    ) -> Result<ModuleOutput> {
        let module = self
            .modules
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("unknown module: {}", name))?;
        module.run(target, ctx)
    }

    pub fn run_all(&self, target: &str, ctx: &ModuleContext) -> Vec<Result<ModuleOutput>> {
        self.modules
            .values()
            .map(|m| m.run(target, ctx))
            .collect()
    }

    pub fn available(&self) -> Vec<String> {
        self.modules.keys().cloned().collect()
    }
}

/// Return the names of all built-in modules shipped with the crate.
pub fn builtin_module_names() -> Vec<String> {
    ModuleRegistry::new().available()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EmpireConfig, GisHubConfig, ScannerConfig, crash_preservation};

    fn test_ctx() -> ModuleContext<'static> {
        let config = Box::leak(Box::new(GisHubConfig {
            source_roots: vec![],
            parallelism: 4,
            seed_generation: false,
            modules: vec![],
            scanner: ScannerConfig::default(),
            empire: EmpireConfig {
                primary_targets: vec!["mojo".into()],
                preserve_crashes: false,
                preservation: crash_preservation::PreservationConfig::default(),
            },
        }));
        ModuleContext { config }
    }

    #[test]
    fn registry_has_default_modules() {
        let registry = ModuleRegistry::new();
        let names = registry.available();
        assert!(names.contains(&"hunt_coordinator".to_string()));
        assert!(names.contains(&"build_target".to_string()));
    }

    #[test]
    fn build_target_module_runs() {
        let registry = ModuleRegistry::new();
        let ctx = test_ctx();
        let out = registry.run("build_target", "mojo", &ctx).unwrap();
        assert!(out.artifacts.iter().any(|a| a.contains("mojo")));
    }
}
