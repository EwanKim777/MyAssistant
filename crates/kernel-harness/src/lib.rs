//! Dual-speed hierarchical agent harness loop engine for MyAssistant.
//!
//! Phase 0 establishes the crate boundary only; the outer court orchestration loop,
//! 6-stage role execution harness, policy gate, checkpoints, and DAG scheduler land in Phase 2.

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-harness";

/// Exposes upstream crate identifiers to verify acyclic DAG wiring.
pub fn upstream_crates() -> [&'static str; 4] {
    [
        kernel_domain::CRATE_NAME,
        kernel_jepa::CRATE_NAME,
        kernel_llm::CRATE_NAME,
        kernel_runtime::CRATE_NAME,
    ]
}

#[cfg(test)]
mod tests {
    use super::{CRATE_NAME, upstream_crates};

    #[test]
    fn links_to_upstream_crates() {
        assert_eq!(CRATE_NAME, "kernel-harness");
        assert_eq!(
            upstream_crates(),
            [
                "kernel-domain",
                "kernel-jepa",
                "kernel-llm",
                "kernel-runtime"
            ]
        );
    }
}
