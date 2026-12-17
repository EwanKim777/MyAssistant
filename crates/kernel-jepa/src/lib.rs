//! JEPA fast decision engine (System 1) for MyAssistant.
//!
//! Phase 0 establishes the crate boundary only; latent state encoders, dynamics
//! predictors, energy planning, and shadow mode wiring land in Phase 4.

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-jepa";

/// Exposes the upstream domain crate name to verify acyclic DAG wiring.
pub fn upstream_domain_crate() -> &'static str {
    kernel_domain::CRATE_NAME
}

#[cfg(test)]
mod tests {
    use super::{CRATE_NAME, upstream_domain_crate};

    #[test]
    fn links_to_domain_kernel() {
        assert_eq!(CRATE_NAME, "kernel-jepa");
        assert_eq!(upstream_domain_crate(), "kernel-domain");
    }
}
