//! Cabinet-system agent roles for MyAssistant.
//!
//! Phase 0 establishes the crate boundary only; Crown Prince, Consort, Cabinet,
//! Herald, and the Six Departments land in Phase 3 and Phase 5.

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-agents";

/// Exposes upstream crate identifiers to verify acyclic DAG wiring.
pub fn upstream_crates() -> [&'static str; 4] {
    [
        kernel_domain::CRATE_NAME,
        kernel_harness::CRATE_NAME,
        kernel_llm::CRATE_NAME,
        kernel_runtime::CRATE_NAME,
    ]
}

#[cfg(test)]
mod tests {
    use super::{CRATE_NAME, upstream_crates};

    #[test]
    fn links_to_upstream_crates() {
        assert_eq!(CRATE_NAME, "kernel-agents");
        assert_eq!(
            upstream_crates(),
            [
                "kernel-domain",
                "kernel-harness",
                "kernel-llm",
                "kernel-runtime"
            ]
        );
    }
}
