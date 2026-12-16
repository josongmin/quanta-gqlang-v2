//! Inline View source-use collection and topology inputs.

use super::{
    document_failure, location, module_failure, BTreeMap, BindResultV1, CatalogAssetIdV2,
    CatalogAssetRefInputV2, ClosedFrontendAuthorityV2, DocumentCatalogDependencyInputV2,
    DocumentCatalogReferenceInputV2, DocumentCatalogReferenceOriginV2, DocumentCatalogValidatorV2,
    ExtendedSourceRegistryViewV2, ExternalCatalogPayloadV2, FrontendTransactionErrorV2,
    HirDocumentV1, HirNodeIdV1, HirVisitorV1, NamespaceKindV2, PredeclaredDocumentAssetV2,
    ProgramItemHirV1, RelationTypeV1, ResolvedCatalogReferenceV2, SemanticStepCounterV2,
    SourceCatalogAssetsV3, SourceIdV2, SourceQualifiedNodeIdV2, SpanV1,
};

use quanta_gqlang_v2_hir::{CatalogPayloadV1, QueryHirV1, RelationSourceV1, ViewBodyV1};
use std::collections::btree_map::Entry;

/// Pre-topology facts for every inline document View. Modules remains the
/// topology authority; this plan only retains the exact source use and the
/// HIR body that must be materialized after its opaque proof is issued.
pub(super) struct InlineViewPlanV2<'hir> {
    source_id: SourceIdV2,
    /// Exact inline body from the checked HIR and Modules predeclaration.
    declarations: Vec<(CatalogAssetIdV2, &'hir QueryHirV1)>,
    /// Exact relation-source HIR node -> Modules-owned View asset and payload.
    pub(super) source_targets: BTreeMap<HirNodeIdV1, ViewSourceTargetV2<'hir>>,
    /// Every direct source use retained by its owning inline View declaration.
    pub(super) direct_references: BTreeMap<HirNodeIdV1, Vec<ResolvedCatalogReferenceV2>>,
    /// Modules input; only inline View -> View uses belong in this graph.
    pub(super) dependency_edges: Vec<DocumentCatalogDependencyInputV2>,
}

impl<'hir> InlineViewPlanV2<'hir> {
    pub(super) fn query_for(&self, asset: &CatalogAssetIdV2) -> Option<&'hir QueryHirV1> {
        self.declarations
            .binary_search_by(|(candidate, _)| candidate.cmp(asset))
            .ok()
            .and_then(|index| self.declarations.get(index).map(|(_, query)| *query))
    }

    pub(super) fn relation_root_for(
        &self,
        asset: &CatalogAssetIdV2,
    ) -> Option<SourceQualifiedNodeIdV2> {
        self.query_for(asset).map(|query| SourceQualifiedNodeIdV2 {
            source_id: self.source_id,
            node_id: query.body.id,
        })
    }

    pub(super) fn source_target_for(&self, node: HirNodeIdV1) -> Option<&ViewSourceTargetV2<'hir>> {
        self.source_targets.get(&node)
    }
}

/// A relation source whose spelling resolved through the Modules View namespace.
/// Local Views are materialized by the document topology. External Views carry
/// a Modules-owned typed relation contract and require no local body.
#[derive(Clone)]
pub(super) enum ViewSourceTargetV2<'authority> {
    Inline(CatalogAssetIdV2),
    External {
        asset: CatalogAssetIdV2,
        relation_type: &'authority RelationTypeV1,
    },
}

struct ViewSourceUseVisitorV2<F> {
    source_decl: Option<HirNodeIdV1>,
    resolve: F,
    error: Option<FrontendTransactionErrorV2>,
}

impl<F> HirVisitorV1 for ViewSourceUseVisitorV2<F>
where
    F: FnMut(
        Option<HirNodeIdV1>,
        HirNodeIdV1,
        &RelationSourceV1,
    ) -> Result<(), FrontendTransactionErrorV2>,
{
    fn visit_relation(&mut self, relation: &quanta_gqlang_v2_hir::RelationExprHirV1) {
        if self.error.is_some() {
            return;
        }
        if let quanta_gqlang_v2_hir::RelationExprKindV1::Source(source) = &relation.kind {
            self.error = (self.resolve)(self.source_decl, relation.id, source).err();
        } else {
            quanta_gqlang_v2_hir::walk_relation(self, relation);
        }
    }
}

fn asset_ref_from_predeclared(asset: &PredeclaredDocumentAssetV2) -> CatalogAssetRefInputV2 {
    CatalogAssetRefInputV2 {
        module_id: asset.id().module_id().clone(),
        namespace_kind: asset.kind(),
        local_name: asset.id().local_name().to_owned(),
        location: asset.location().clone(),
    }
}

fn asset_ref_from_view_reference(
    reference: &quanta_gqlang_v2_modules::ResolvedDocumentCatalogReferenceV2,
) -> CatalogAssetRefInputV2 {
    CatalogAssetRefInputV2 {
        module_id: reference.id().module_id().clone(),
        namespace_kind: reference.kind(),
        local_name: reference.id().local_name().to_owned(),
        location: reference.location().clone(),
    }
}

fn collect_view_declarations<'hir>(
    syntax: &'hir HirDocumentV1,
    source_id: SourceIdV2,
    catalog_items: &SourceCatalogAssetsV3,
    plan: &mut InlineViewPlanV2<'hir>,
) -> Result<(), FrontendTransactionErrorV2> {
    for item in &syntax.items {
        let ProgramItemHirV1::CatalogDecl(decl) = item else {
            continue;
        };
        let CatalogPayloadV1::View(ViewBodyV1::Inline(query)) = &decl.payload else {
            continue;
        };
        let asset = catalog_items.get(&decl.id).ok_or_else(|| {
            document_failure(
                "sema.document_validation_failed",
                source_id,
                decl.span,
                "inline View declaration lacks modules predeclaration",
            )
        })?;
        plan.declarations.push((asset.id().clone(), query));
    }
    Ok(())
}

pub(super) fn collect_inline_view_plan<'hir>(
    syntax: &'hir HirDocumentV1,
    source_id: SourceIdV2,
    bound: &BindResultV1,
    authority: &'hir ClosedFrontendAuthorityV2,
    extended: &ExtendedSourceRegistryViewV2,
    catalog_items: &SourceCatalogAssetsV3,
    validator: &mut DocumentCatalogValidatorV2<'_>,
    steps: &mut SemanticStepCounterV2,
) -> Result<InlineViewPlanV2<'hir>, FrontendTransactionErrorV2> {
    let inline_slots = syntax.items.iter().filter(|item| matches!(
        item,
        ProgramItemHirV1::CatalogDecl(decl) if matches!(decl.payload, CatalogPayloadV1::View(ViewBodyV1::Inline(_)))
    )).count();
    let mut plan = InlineViewPlanV2 {
        source_id,
        declarations: Vec::with_capacity(inline_slots),
        source_targets: BTreeMap::new(),
        direct_references: BTreeMap::new(),
        dependency_edges: Vec::new(),
    };
    collect_view_declarations(syntax, source_id, catalog_items, &mut plan)?;
    plan.declarations
        .sort_unstable_by(|left, right| left.0.cmp(&right.0));
    if plan
        .declarations
        .windows(2)
        .any(|pair| matches!(pair, [first, second] if first.0 == second.0))
    {
        return Err(document_failure(
            "sema.document_validation_failed",
            source_id,
            SpanV1::point(0),
            "duplicate inline View materialization identity",
        )
        .into());
    }
    let resolve = |source_decl, node, source: &RelationSourceV1| {
        let span = source.name_span;
        steps.charge(source_id, span)?;
        // Only Binder-unresolved FROM uses enter the catalog namespace. A
        // resolved LET owns this exact use even if a catalog name also exists.
        if bound.target_of_use(node, span, &source.name).is_some() {
            return Ok(());
        }
        let checked = extended
            .combined()
            .try_check_location(location(source_id, span))
            .map_err(|error| {
                document_failure(
                    "sema.document_validation_failed",
                    source_id,
                    span,
                    error.to_string(),
                )
            })?;
        let Some(target) = validator
            .resolve_reference_if_present(DocumentCatalogReferenceInputV2 {
                module_id: None,
                local_name: source.name.clone(),
                expected_kind: NamespaceKindV2::View,
                location: checked.clone(),
            })
            .map_err(module_failure)?
        else {
            return Ok(());
        };
        let unmaterialized = || {
            document_failure(
                "sema.unmaterialized_view_source",
                source_id,
                span,
                "relation source resolves to a View without a local inline or external typed body",
            )
        };
        let source_target = match target.origin() {
            DocumentCatalogReferenceOriginV2::Local if plan.query_for(target.id()).is_some() => {
                ViewSourceTargetV2::Inline(target.id().clone())
            }
            origin @ (DocumentCatalogReferenceOriginV2::External
            | DocumentCatalogReferenceOriginV2::VisibleHost) => {
                let Some(asset) = authority.modules().external_catalog().asset(target.id()) else {
                    if origin == DocumentCatalogReferenceOriginV2::VisibleHost {
                        return Err(unmaterialized().into());
                    }
                    return Err(document_failure(
                        "sema.document_validation_failed",
                        source_id,
                        span,
                        "Modules View reference lacks its external typed payload",
                    )
                    .into());
                };
                let ExternalCatalogPayloadV2::View(relation_type) = asset.payload() else {
                    return Err(document_failure(
                        "sema.document_validation_failed",
                        source_id,
                        span,
                        "Modules View reference payload differs from its namespace",
                    )
                    .into());
                };
                ViewSourceTargetV2::External {
                    asset: target.id().clone(),
                    relation_type,
                }
            }
            DocumentCatalogReferenceOriginV2::Local => return Err(unmaterialized().into()),
        };
        let Entry::Vacant(entry) = plan.source_targets.entry(node) else {
            return Err(document_failure(
                "sema.document_validation_failed",
                source_id,
                span,
                "duplicate inline View source-use identity",
            )
            .into());
        };
        entry.insert(source_target);
        if let Some(source_decl) = source_decl {
            let source = catalog_items.get(&source_decl).ok_or_else(|| {
                document_failure(
                    "sema.document_validation_failed",
                    source_id,
                    span,
                    "inline View source lacks its modules predeclaration",
                )
            })?;
            plan.dependency_edges
                .push(DocumentCatalogDependencyInputV2 {
                    source: asset_ref_from_predeclared(source),
                    target: asset_ref_from_view_reference(&target),
                    expected_target_kind: NamespaceKindV2::View,
                    location: checked,
                });
            plan.direct_references
                .entry(source_decl)
                .or_default()
                .push(ResolvedCatalogReferenceV2::from_proof(&target));
        }
        Ok(())
    };
    let mut visitor = ViewSourceUseVisitorV2 {
        source_decl: None,
        resolve,
        error: None,
    };
    for item in &syntax.items {
        if let ProgramItemHirV1::CatalogDecl(decl) = item {
            let CatalogPayloadV1::View(ViewBodyV1::Inline(query)) = &decl.payload else {
                continue;
            };
            visitor.source_decl = Some(decl.id);
            visitor.visit_query(query);
        } else {
            visitor.source_decl = None;
            visitor.visit_item(item);
        }
        if let Some(error) = visitor.error.take() {
            return Err(error);
        }
    }
    for references in plan.direct_references.values_mut() {
        references.sort_by(|left, right| {
            (
                left.id(),
                left.location().location().source_id,
                left.location().location().span.start,
                left.location().location().span.end,
            )
                .cmp(&(
                    right.id(),
                    right.location().location().source_id,
                    right.location().location().span.start,
                    right.location().location().span.end,
                ))
        });
        references.dedup_by(|left, right| left.id() == right.id());
    }
    Ok(plan)
}
