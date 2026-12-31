//! Domain models, configuration schemas, metadata structures, options, errors, and traits.
//!
//! Centralizes the core data types shared across [`crate::util`],
//! execution engines, and integration tests without coupling them to I/O
//! or runtime orchestration.

pub mod config;
pub mod error;
pub mod metadata;
pub mod options;
pub mod report;
pub mod sandbox;

pub use config::{
    Config, CoreConfig, CustomLanguageConfig, ExcludeConfig, PresetFlags, ProjectConfig,
    ResolvedTaskParam, SandboxConfig, TaskArgTable, TaskArgsConfig, TaskConfig, TaskTable,
    TemplateConfig, TemplateFileEntry, TemplateTable,
};
pub use error::RunError;
pub use metadata::{
    BuiltinLanguageMetadata, CacheMetadata, DefaultProjectMetadata, DefaultRunnersMetadata,
    ExcludesMetadata, ExtensionsMetadata, FlagsMetadata, ImageHeuristicMetadata, LimitsMetadata,
    PackageMetadata, SandboxMetadata, SecurityMetadata,
};
pub use options::{BenchStats, CommandExecutor, ExecOutcome, ExecSpec, RunnerOptions, UiMode};
pub use report::{
    CompileReport, JsonReport, JsonlEvent, RunReport, StressReport, TaskStageReport,
    TestCaseReport, TestSuiteReport,
};
pub use sandbox::{ExecOutput, HostOs, SandboxEnv};
