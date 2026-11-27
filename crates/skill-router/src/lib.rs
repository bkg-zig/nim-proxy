//! # skill-router
//!
//! Eigenständige Rust-Bibliothek die alle 7 Vendor-Apps als kohärente
//! Pipeline vereint — kein externer Service, kein LLM im Hot-Path.
//!
//! ## Architektur
//!
//! ```text
//! Eingehender Prompt
//!       │
//!       ▼
//! ┌─────────────────────────────────────────────────────────┐
//! │  Pipeline::route(prompt)                                │
//! │                                                         │
//! │  [1] CCR-Cache (ccr.rs)       headroom CCR              │
//! │  [2] GuardHook (guard.rs)     anywhere-agents AA-06     │
//! │  [3] ContentDetector          headroom content_detector │
//! │  [4] KeywordDetector          headroom keyword_detector │
//! │  [5] TaskSignalAnalyse        WSR task_signal_analyzer  │
//! │  [6] SkillIndex::lookup       skilldb 180K Skills FTS5  │
//! │  [7] PromptEnhancer           prompt-enhancer-cli       │
//! │  [8] Ergebnis + Cache         AIForge pipeline          │
//! └─────────────────────────────────────────────────────────┘
//!       │
//!       ▼
//! PipelineErgebnis { skill_hints, content_typ, task_profil, enhanced_prompt }
//! ```
//!
//! ## Vendor-Quellen
//!
//! | Modul | Quelle |
//! |---|---|
//! | `ccr` | `vendor/headroom/crates/headroom-core/src/ccr/` |
//! | `keyword` | `vendor/headroom/crates/headroom-core/src/signals/keyword_detector.rs` |
//! | `content_detector` | `vendor/headroom/crates/headroom-core/src/transforms/content_detector.rs` |
//! | `task_signal` | `vendor/Workflow-skill-router/.../routing/task_signal_analyzer.py` |
//! | `guard` | `vendor/anywhere-agents/docs/guard-hook.md` |
//! | `skill_index` | `vendor/skilldb/` + `vendor/AIForge/server/src/aiforge/` |
//! | `prompt_enhancer` | `vendor/prompt-enhancer-cli/src/lib/` |
//! | `pipeline` | `vendor/AIForge/.../recommender/pipeline.py` + AgentRepoRouter |
//!
//! ## Schnellstart
//!
//! ```rust,ignore
//! use std::sync::Arc;
//! use skill_router::{Pipeline, SkillIndex, EnhancementEngine, KeinProvider, InMemoryCcrStore};
//!
//! let index    = Arc::new(SkillIndex::in_memory().unwrap());
//! let enhancer = Arc::new(EnhancementEngine::neu(Arc::new(KeinProvider)));
//! let ccr      = Arc::new(InMemoryCcrStore::neu());
//! let pipeline = Pipeline::neu(index, enhancer, ccr);
//!
//! // In einem tokio-Runtime:
//! // let ergebnis = pipeline.route("implement a login feature").await.unwrap();
//! // println!("Profil: {}", ergebnis.task_profil.als_label());
//! ```

// Alle Submodule.
pub mod ccr;
pub mod content_detector;
pub mod guard;
pub mod keyword;
pub mod pipeline;
pub mod prompt_enhancer;
pub mod skill_index;
pub mod task_signal;

// Re-Exports für einfache Verwendung.
pub use ccr::{ccr_marker, ccr_schluessel, CcrStore, InMemoryCcrStore};
pub use content_detector::{erkennen as content_erkennen, ContentTyp, DetectionErgebnis};
pub use guard::{guard_pruefen, GuardErgebnis, GuardHook};
pub use keyword::{
    ImportanceKategorie, ImportanceKontext, ImportanceSignal, KeywordDetector, KeywordRegistry,
};
pub use pipeline::{Pipeline, PipelineErgebnis, PipelineFehler};
pub use prompt_enhancer::{
    EnhancementEngine, EnhancementFehler, EnhancementOptionen, EnhancementProvider, KeinProvider,
    OpenAiKompatibelProvider,
};
pub use skill_index::{MatchGrund, SkillEintrag, SkillIndex, SkillTreffer};
pub use task_signal::{
    analysieren as task_analysieren, ActionFamily, AufgabenProfil, SignalAnalyse,
};
