//! Request-owned typing of a grouped Files relation.

use super::super::{
    builtin_signature_accepts, type_literal_at_v2, AggregationClassV1, ResolvedCallTargetV2,
};
use super::{
    key, known, reserve, AdmittedScalarProjectionFactsV3, BTreeMap, CheckedHirDocumentV2,
    ExpressionEffectsV2, ExpressionTypeKernelV2, ExpressionTypeStateV2,
    ExtendedSourceRegistryViewV2, FrontendRequestMaterializationRootV3,
    FrontendRetainedStoragePermitV3, LocatedSpanV2, ProgramItemHirV1, RecordFieldTypeV1,
    RecordFieldV1, RecordTypeV1, ScalarProjectionCheckRequestErrorV3 as Error,
    ScalarProjectionRequestErrorV3 as InnerError, ScalarRecordErrorV3, SourceIdV2,
    SourceQualifiedNodeIdV2, TypeDiagnosticV2, TypedExpressionFactV2, TypedExpressionFactsV2,
    ValueExprKindV1, ValueTypeV1,
};
use quanta_gqlang_v2_hir::{GroupedFilesProjectionV3, GroupedFilesQueryV3, LiteralV1, SpanV1};
use std::mem::{align_of, size_of};

#[must_use]
pub fn grouped_files_type_storage_upper_v3(input: &GroupedFilesQueryV3<'_>) -> Option<usize> {
    let row_bytes = |count: usize, names: usize| -> Option<usize> {
        let slots = count.checked_next_power_of_two()?;
        slots
            .checked_mul(
                size_of::<RecordFieldTypeV1>()
                    + size_of::<RecordFieldV1>()
                    + size_of::<(usize, &RecordFieldTypeV1)>(),
            )?
            .checked_add(count.checked_mul(size_of::<RecordFieldV1>())?)?
            .checked_add(size_of::<[usize; 2]>() + align_of::<RecordFieldV1>())?
            .checked_add(names.checked_mul(2)?)
    };
    let mut names = 0_usize;
    let mut literals = 0_usize;
    for item in input.projections {
        names = names.checked_add(item.alias.as_ref()?.name.len())?;
        if let GroupedFilesProjectionV3::Call { argument, .. } = input.projection_v3(item)? {
            if let ValueExprKindV1::Literal(
                LiteralV1::Int(value) | LiteralV1::Float(value) | LiteralV1::Str(value),
            ) = &argument.kind
            {
                literals = literals.checked_add(value.len())?;
            }
        }
    }
    let facts = input.projections.len().checked_mul(3)?.checked_add(3)?;
    facts
        .checked_next_power_of_two()?
        .checked_mul(size_of::<(SourceQualifiedNodeIdV2, TypedExpressionFactV2)>())?
        .checked_add(8 * size_of::<(SourceQualifiedNodeIdV2, RecordTypeV1)>())?
        .checked_add(row_bytes(1, input.group_field.name.len())?)?
        .checked_add(row_bytes(input.projections.len(), names)?)?
        .checked_add(literals)?
        .checked_add(size_of::<TypeDiagnosticV2>())
}

/// The caller authenticates the source and callable namespace with the Sema
/// owner. Resolve the existing builtin overloads and debit all Type storage
/// before materializing the row and expression facts.
pub fn check_grouped_files_with_request_owner_v3(
    checked: &CheckedHirDocumentV2<'_>,
    extended: &ExtendedSourceRegistryViewV2,
    source_row: &RecordTypeV1,
    builtins: crate::AdmittedBuiltinRegistryV3,
    storage: FrontendRetainedStoragePermitV3,
    root: &FrontendRequestMaterializationRootV3<'_>,
    source_id: SourceIdV2,
    source: &str,
) -> Result<AdmittedScalarProjectionFactsV3, Error> {
    builtins
        .validate_owner_v3(root, source_id, source)
        .map_err(Error::Storage)?;
    let syntax = checked.document();
    if syntax.source_id != source_id || syntax.source_len != source.len() {
        return Err(Error::UnsupportedShape);
    }
    let [ProgramItemHirV1::Query(query)] = syntax.items.as_slice() else {
        return Err(Error::UnsupportedShape);
    };
    let input = GroupedFilesQueryV3::read_v3(query).ok_or(Error::UnsupportedShape)?;
    let required = grouped_files_type_storage_upper_v3(&input).ok_or(Error::DemandOverflow)?;
    storage
        .validate_minimum_reservation_v3(root, source_id, source, required)
        .map_err(Error::Storage)?;
    let kernel = ExpressionTypeKernelV2::for_admitted_scalar_projection_v3(&builtins);
    let mut diagnostics = Vec::new();
    diagnostics
        .try_reserve_exact(1)
        .map_err(|_allocation| Error::FallibleAllocation)?;
    if diagnostics.capacity() > 1 {
        return Err(Error::FallibleAllocation);
    }
    let facts = match kernel.check_grouped_files_v3(&input, extended, source_row, source_id) {
        Ok(facts) => facts,
        Err(InnerError::UnsupportedShape) => return Err(Error::UnsupportedShape),
        Err(InnerError::Storage) => return Err(Error::FallibleAllocation),
        Err(InnerError::Diagnostic(diagnostic)) => {
            diagnostics.push(diagnostic);
            return Err(Error::Diagnostic {
                diagnostics,
                _storage: storage,
            });
        }
    };
    Ok(AdmittedScalarProjectionFactsV3 {
        facts,
        builtins,
        storage,
    })
}

impl ExpressionTypeKernelV2 {
    fn check_grouped_files_v3(
        &self,
        input: &GroupedFilesQueryV3<'_>,
        extended: &ExtendedSourceRegistryViewV2,
        source_row: &RecordTypeV1,
        source_id: SourceIdV2,
    ) -> Result<TypedExpressionFactsV2, InnerError> {
        let pure = ExpressionEffectsV2::pure_scalar();
        let path = source_row
            .field(&input.group_field.name)
            .ok_or(InnerError::UnsupportedShape)?;
        let path_type = path.value_type();
        if path_type.as_type().as_scalar() != Some(&crate::ScalarTyV1::RepoPath) {
            return Err(InnerError::UnsupportedShape);
        }
        let base_type =
            ValueTypeV1::try_record(source_row.clone()).map_err(InnerError::Diagnostic)?;
        let mut facts = Vec::new();
        reserve(&mut facts, 3 * input.projections.len() + 3)?;
        facts.extend([
            (
                key(source_id, input.group_base.id),
                known(base_type.clone(), pure),
            ),
            (
                key(source_id, input.group_key.id),
                known(path_type.clone(), pure),
            ),
            (
                key(source_id, input.sort.value.id),
                known(path_type.clone(), pure),
            ),
        ]);
        let mut group_fields = Vec::new();
        reserve(&mut group_fields, 1)?;
        group_fields.push(record_field(
            extended,
            source_id,
            &input.group_field.name,
            input.group_field.span,
            path_type,
        )?);
        let grouped_row = row(group_fields)?;
        let mut output_fields = Vec::new();
        reserve(&mut output_fields, input.projections.len())?;
        for item in input.projections {
            let alias = item.alias.as_ref().ok_or(InnerError::UnsupportedShape)?;
            let fact = match input
                .projection_v3(item)
                .ok_or(InnerError::UnsupportedShape)?
            {
                GroupedFilesProjectionV3::Key => known(path_type.clone(), pure),
                GroupedFilesProjectionV3::Call {
                    call,
                    argument,
                    partition_base,
                } => {
                    let argument_fact = if let Some(base) = partition_base {
                        facts.push((key(source_id, base.id), known(base_type.clone(), pure)));
                        known(path_type.clone(), pure)
                    } else {
                        let ValueExprKindV1::Literal(literal) = &argument.kind else {
                            return Err(InnerError::UnsupportedShape);
                        };
                        let (value_type, literal) = type_literal_at_v2(
                            argument.id,
                            LocatedSpanV2 {
                                source_id,
                                span: argument.span,
                            },
                            literal,
                            false,
                        )
                        .map_err(InnerError::Diagnostic)?;
                        let mut fact = known(value_type, pure);
                        fact.literal = Some(literal);
                        fact
                    };
                    let family = self
                        .builtins
                        .family_id(&call.callee.name)
                        .ok_or(InnerError::UnsupportedShape)?;
                    let mut matches = self.builtins.lookup_family(family).filter(|entry| {
                        builtin_signature_accepts(
                            &entry.signature,
                            false,
                            std::slice::from_ref(&argument_fact.state),
                        )
                    });
                    let entry = matches.next().ok_or(InnerError::UnsupportedShape)?;
                    if matches.next().is_some()
                        || entry.effects.aggregation != AggregationClassV1::Aggregate
                    {
                        return Err(InnerError::UnsupportedShape);
                    }
                    facts.push((key(source_id, argument.id), argument_fact));
                    let mut fact = known(entry.signature.result().clone(), entry.effects);
                    fact.resolved_call = Some(ResolvedCallTargetV2::Builtin(entry.id));
                    fact.intrinsic_call_aggregation = Some(AggregationClassV1::Aggregate);
                    fact
                }
            };
            let ExpressionTypeStateV2::Known(value_type) = &fact.state else {
                return Err(InnerError::UnsupportedShape);
            };
            output_fields.push(record_field(
                extended,
                source_id,
                &alias.name,
                alias.span,
                value_type,
            )?);
            facts.push((key(source_id, item.value.id), fact));
        }
        let project_row = row(output_fields)?;
        facts.sort_unstable_by_key(|entry| entry.0);
        let mut rows = Vec::new();
        reserve(&mut rows, 5)?;
        rows.extend([
            (key(source_id, input.scan.id), source_row.clone()),
            (key(source_id, input.grouped.id), grouped_row),
            (key(source_id, input.projected.id), project_row.clone()),
            (key(source_id, input.ordered.id), project_row.clone()),
            (key(source_id, input.limited.id), project_row),
        ]);
        rows.sort_unstable_by_key(|entry| entry.0);
        Ok(TypedExpressionFactsV2 {
            facts: BTreeMap::new(),
            relation_rows: BTreeMap::new(),
            request_facts: Some(facts),
            request_rows: Some(rows),
        })
    }
}

pub(super) fn record_field(
    extended: &ExtendedSourceRegistryViewV2,
    source_id: SourceIdV2,
    name: &str,
    span: SpanV1,
    value_type: &ValueTypeV1,
) -> Result<RecordFieldTypeV1, InnerError> {
    let location = extended
        .combined()
        .try_check_location(LocatedSpanV2 { source_id, span })
        .map_err(|_location| InnerError::UnsupportedShape)?;
    RecordFieldTypeV1::try_new(name, value_type.clone(), location).map_err(InnerError::Diagnostic)
}

pub(super) fn row(fields: Vec<RecordFieldTypeV1>) -> Result<RecordTypeV1, InnerError> {
    RecordTypeV1::try_new_scalar_request_v3(fields).map_err(|error| match error {
        ScalarRecordErrorV3::Storage => InnerError::Storage,
        ScalarRecordErrorV3::Diagnostic(diagnostic) => InnerError::Diagnostic(diagnostic),
    })
}
