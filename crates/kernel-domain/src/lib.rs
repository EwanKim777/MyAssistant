//! Pure domain kernel for MyAssistant.
//!
//! Phase 0 establishes the crate boundary only; domain models, permission matrices,
//! and the decree state machine will be migrated in Phase 1.

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-domain";

#[cfg(test)]
mod tests {
    use super::CRATE_NAME;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, "kernel-domain");
    }
}
