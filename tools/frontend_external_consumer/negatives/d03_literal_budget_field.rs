//! Negative case D03_literal_budget_field (class D: privacy probe on a curated root).
//!
//! Struct update must not let a caller bypass checked budget construction.
use quanta_gqlang_v2_frontend_contract::FrontendBudgetV2;

fn probe(base: FrontendBudgetV2) -> FrontendBudgetV2 {
    FrontendBudgetV2 {
        max_source_bytes: std::num::NonZeroU32::MIN,
        ..base
    }
}

fn main() {
    let _ = probe as fn(FrontendBudgetV2) -> FrontendBudgetV2;
}
