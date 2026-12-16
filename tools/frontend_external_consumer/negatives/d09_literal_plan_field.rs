//! Negative case D09_literal_plan_field (class D: privacy probe on a curated root).
//!
//! Struct update must not let a caller reassemble a plan with unchecked fields.
use quanta_gqlang_v2_frontend_contract::SemanticPlanV2;

fn probe(base: SemanticPlanV2) -> SemanticPlanV2 {
    SemanticPlanV2 {
        authority_lane: base.authority_lane(),
        ..base
    }
}

fn main() {
    let _ = probe as fn(SemanticPlanV2) -> SemanticPlanV2;
}
