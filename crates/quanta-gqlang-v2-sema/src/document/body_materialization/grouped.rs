//! Materialize the bounded Files pipeline with the ordinary relation owner.

use super::{
    reserve_scalar_body_vec_v3, AdmittedSourceBodyMaterializationDiagnosticV3,
    AdmittedSourceBodyTypesV3, AdmittedSourceInlineViewBodyV3, AdmittedSourceViewTopologyV3,
    ExpressionEffectsV2, FrontendRequestMaterializationRootV3, ProgramItemHirV1,
    SemanticStepCounterV2, SourceBodyMaterializationRequestErrorV3 as Error, TypedExprV2,
    TypedRelationExprV2, TypedRelationV2,
};
use crate::document::{
    document_failure, location, materialize_relation, ViewMaterializationInputsV2,
};
use quanta_gqlang_v2_hir::GroupedFilesQueryV3;
use std::{collections::BTreeMap, mem::size_of};

pub(super) fn materialize_grouped_files_v3<'authority>(
    typed: AdmittedSourceBodyTypesV3<'authority>,
    topology: &AdmittedSourceViewTopologyV3,
    root: &FrontendRequestMaterializationRootV3<'_>,
    source: &str,
) -> Result<AdmittedSourceInlineViewBodyV3<'authority>, Error> {
    let source_id = typed.source_id_v3();
    let [ProgramItemHirV1::Query(query)] = typed
        ._declared
        .checked()
        .checked()
        .document()
        .items
        .as_slice()
    else {
        return Err(Error::UnsupportedShape);
    };
    let input = GroupedFilesQueryV3::read_v3(query).ok_or(Error::UnsupportedShape)?;
    let fields = input.projections.len();
    let facts = typed.facts.len();
    // The five unary stages keep at most four child slots. Group and
    // Sort also retain one key, one input binding, and the ordered row
    // metadata. Expression materialization holds its map and sorted Vec
    // together, including the one-argument Call and one-segment Path copies.
    let field_bytes = size_of::<crate::OutputColumnContractV2>()
        + size_of::<quanta_gqlang_v2_types::RecordFieldTypeV1>()
        + size_of::<crate::SourceQualifiedNodeIdV2>()
        + size_of::<ExpressionEffectsV2>();
    let expression_bytes = size_of::<TypedExprV2>()
        + size_of::<crate::TypedPathSegmentV2>()
        + size_of::<crate::TypedCallArgumentV2>()
        + size_of::<crate::SourceQualifiedNodeIdV2>();
    let bytes = facts
        .checked_mul(expression_bytes * 16)
        .and_then(|bytes| bytes.checked_add(fields.checked_mul(field_bytes * 12)?))
        .and_then(|bytes| bytes.checked_add(source.len().checked_mul(24)?))
        .and_then(|bytes| bytes.checked_add(32 * size_of::<TypedRelationExprV2>()))
        .and_then(|bytes| bytes.checked_add(crate::diagnostic::MAX_MESSAGE_BYTES))
        .ok_or(Error::DemandOverflow)?;
    let storage = root
        .reserve_v3(source_id, source, bytes)
        .map_err(Error::Storage)?;
    let mut expressions = BTreeMap::new();
    let mut nested = BTreeMap::new();
    let relation = (|| {
        let mut steps = SemanticStepCounterV2::new(typed._authority.budget());
        steps.charge(source_id, query.span)?;
        let relation = materialize_relation(
            &query.body,
            source_id,
            typed._authority,
            typed._bound.evidence_v3(),
            &typed.facts,
            &typed._extended,
            &BTreeMap::new(),
            &ViewMaterializationInputsV2 {
                source_targets: &[],
                outputs: &BTreeMap::new(),
            },
            &mut expressions,
            &mut nested,
            &mut steps,
        )?;
        let span = typed
            ._extended
            .combined()
            .try_check_location(location(source_id, query.span))
            .map_err(|error| {
                document_failure(
                    "sema.document_validation_failed",
                    source_id,
                    query.span,
                    error.to_string(),
                )
            })?;
        let key = relation.key();
        let output = relation.output().clone();
        TypedRelationV2::try_new(
            crate::SemanticItemIdV2::new(source_id, query.id),
            span,
            key,
            relation,
            output,
        )
        .map_err(|error| {
            document_failure(
                "sema.document_validation_failed",
                source_id,
                query.span,
                error,
            )
        })
    })();
    let relation = match relation {
        Ok(value) => value,
        Err(failure) => {
            return Err(Error::Diagnostic(
                AdmittedSourceBodyMaterializationDiagnosticV3 {
                    failure,
                    _storage: storage,
                },
            ))
        }
    };
    if !nested.is_empty() || expressions.len() != facts {
        return Err(Error::UnsupportedShape);
    }
    let mut ordered = reserve_scalar_body_vec_v3(expressions.len())?;
    ordered.extend(expressions);
    Ok(AdmittedSourceInlineViewBodyV3 {
        _types: typed,
        relation,
        expressions: ordered,
        catalog_session: topology.proof.retain_session_v3(),
        _storage: storage,
    })
}
