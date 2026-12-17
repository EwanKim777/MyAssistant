//! Local runtime infrastructure for MyAssistant.
//!
//! Phase 0 establishes the crate boundary only; SQLite storage, task queue,
//! workspace sandboxes, tool/skill registries, and tiered memory land in Phase 5.

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-runtime";

/// Exposes the upstream domain crate name to verify acyclic DAG wiring.
pub fn upstream_domain_crate() -> &'static str {
    kernel_domain::CRATE_NAME
}

#[cfg(test)]
mod tests {
    use super::{CRATE_NAME, upstream_domain_crate};

    #[test]
    fn links_to_domain_kernel() {
        assert_eq!(CRATE_NAME, "kernel-runtime");
        assert_eq!(upstream_domain_crate(), "kernel-domain");
    }
}
