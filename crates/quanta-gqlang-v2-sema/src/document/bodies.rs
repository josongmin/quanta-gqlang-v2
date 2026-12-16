//! Bind authored bodies before catalog lookup, then type and materialize them.

use super::{
    collect_inline_view_plan, module_failure, BodyResolutionV2, ClosedFrontendAuthorityV2,
    DeclaredDocumentV2, DocumentCatalogValidatorV2, DocumentViewTopologyProofV2,
    FrontendTransactionErrorV2, SemanticStepCounterV2, SourceCatalogAssetsV3,
};

mod catalog;
mod inline_views;
mod prepare;
mod source_order;

pub(super) fn resolve_document_bodies(
    declared: &DeclaredDocumentV2,
    authority: &ClosedFrontendAuthorityV2,
    extended: &quanta_gqlang_v2_hir::ExtendedSourceRegistryViewV2,
    predeclared: &SourceCatalogAssetsV3,
    validator: &mut DocumentCatalogValidatorV2<'_>,
    steps: &mut SemanticStepCounterV2,
) -> Result<(BodyResolutionV2, DocumentViewTopologyProofV2), FrontendTransactionErrorV2> {
    let checked = declared.checked();
    let binding = prepare::bind_document(checked, authority)?;
    let mut inline_views = collect_inline_view_plan(
        checked.checked().document(),
        checked.source_id(),
        &binding.bound,
        authority,
        extended,
        predeclared,
        validator,
        steps,
    )?;
    // Sema supplies direct use facts. Modules seals the only View topology and
    // the exact dependency-first proof the same validator needs at final seal.
    let topology = validator
        .validate_view_topology(std::mem::take(&mut inline_views.dependency_edges))
        .map_err(module_failure)?;
    let prepared = prepare::prepare_document_body_types(
        checked,
        binding,
        authority,
        extended,
        &inline_views,
        &topology,
        validator,
    )?;
    let inline = inline_views::materialize_inline_view_bodies(
        declared,
        authority,
        extended,
        &inline_views,
        &topology,
        &prepared.bound,
        &prepared.facts,
        steps,
    )?;
    let resolved = source_order::materialize_source_order(
        declared,
        authority,
        extended,
        predeclared,
        &mut inline_views,
        validator,
        steps,
        prepared,
        inline,
    )?;
    Ok((resolved, topology))
}
