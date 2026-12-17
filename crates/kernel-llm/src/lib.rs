//! Unified LLM adapter layer (System 2) for MyAssistant.
//!
//! Phase 0 establishes the crate boundary only; provider implementations,
//! structured schema enforcement, routing, and token ledgers land in Phase 3.

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-llm";

/// Exposes the upstream domain crate name to verify acyclic DAG wiring.
pub fn upstream_domain_crate() -> &'static str {
    kernel_domain::CRATE_NAME
}

#[cfg(test)]
mod tests {
    use super::{CRATE_NAME, upstream_domain_crate};

    #[test]
    fn links_to_domain_kernel() {
        assert_eq!(CRATE_NAME, "kernel-llm");
        assert_eq!(upstream_domain_crate(), "kernel-domain");
    }
}
