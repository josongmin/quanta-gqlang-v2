//! Request-owned facts for the finite ordered Host filter.

use super::super::type_literal_at_v2;
use super::grouped::{record_field, row};
use super::{
    key, known, reserve, AdmittedScalarProjectionFactsV3, BTreeMap, CheckedHirDocumentV2,
    ExpressionEffectsV2, ExtendedSourceRegistryViewV2, FrontendRequestMaterializationRootV3,
    FrontendRetainedStoragePermitV3, LocatedSpanV2, ProgramItemHirV1, RecordTypeV1,
    ScalarProjectionCheckRequestErrorV3 as Error, ScalarProjectionRequestErrorV3 as InnerError,
    SourceIdV2, SourceQualifiedNodeIdV2, TypeDiagnosticV2, TypedExpressionFactV2,
    TypedExpressionFactsV2, ValueExprKindV1, ValueTypeV1,
};
use quanta_gqlang_v2_hir::{LiteralV1, OrderedHostFilterQueryV3};
use std::mem::size_of;

const COMPARE_FACTS: usize = 4;
const FILTER_ORDER_FACTS: usize = 2 * COMPARE_FACTS + 2;

fn fact_count(input: &OrderedHostFilterQueryV3<'_>) -> Option<usize> {
    input
        .projections
        .len()
        .checked_mul(2)?
        .checked_add(FILTER_ORDER_FACTS)
}

/// Largest simultaneously materialized facts, rows, field slots and name
/// bytes for this checked finite query.
#[must_use]
pub fn ordered_host_filter_type_storage_upper_v3(
    input: &OrderedHostFilterQueryV3<'_>,
    source_row: &RecordTypeV1,
) -> Option<usize> {
    let mut names = 0_usize;
    for item in input.projections {
        names = names.checked_add(input.projection_v3(item)?.2.len())?;
    }
    let base = super::scalar_projection_type_storage_upper_v3(
        0,
        source_row.fields().len(),
        0,
        input.projections.len(),
        names,
    )?;
    let literal_bytes =
        input
            .comparisons
            .iter()
            .try_fold(0_usize, |bytes, item| match &item.syntax.rhs.kind {
                ValueExprKindV1::Literal(LiteralV1::Str(text) | LiteralV1::Int(text)) => {
                    bytes.checked_add(text.len())
                }
                ValueExprKindV1::Literal(LiteralV1::Bool(_)) => Some(bytes),
                ValueExprKindV1::Literal(_)
                | ValueExprKindV1::Symbol(_)
                | ValueExprKindV1::Path(_)
                | ValueExprKindV1::Unary(_)
                | ValueExprKindV1::Binary(_)
                | ValueExprKindV1::Call(_)
                | ValueExprKindV1::Paren(_)
                | ValueExprKindV1::Record(_)
                | ValueExprKindV1::List(_) => None,
            })?;
    base.checked_add(
        fact_count(input)?
            .checked_next_power_of_two()?
            .checked_mul(size_of::<(SourceQualifiedNodeIdV2, TypedExpressionFactV2)>())?,
    )?
    .checked_add(8 * size_of::<(SourceQualifiedNodeIdV2, RecordTypeV1)>())?
    .checked_add(literal_bytes)
}

/// Authenticate the original Types permit and resolve both comparisons using
/// the same closed operator lookup as the bounded single Filter owner.
pub fn check_ordered_host_filter_with_request_owner_v3(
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
    let input = OrderedHostFilterQueryV3::read_v3(query).ok_or(Error::UnsupportedShape)?;
    let required = ordered_host_filter_type_storage_upper_v3(&input, source_row)
        .ok_or(Error::DemandOverflow)?;
    storage
        .validate_minimum_reservation_v3(root, source_id, source, required)
        .map_err(Error::Storage)?;
    let facts = match check_facts(&input, extended, source_row, source_id) {
        Ok(facts) => facts,
        Err(InnerError::UnsupportedShape) => return Err(Error::UnsupportedShape),
        Err(InnerError::Storage) => return Err(Error::FallibleAllocation),
        Err(InnerError::Diagnostic(diagnostic)) => {
            let mut diagnostics = Vec::<TypeDiagnosticV2>::new();
            reserve(&mut diagnostics, 1).map_err(|_allocation| Error::FallibleAllocation)?;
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

fn check_facts(
    input: &OrderedHostFilterQueryV3<'_>,
    extended: &ExtendedSourceRegistryViewV2,
    source_row: &RecordTypeV1,
    source_id: SourceIdV2,
) -> Result<TypedExpressionFactsV2, InnerError> {
    let mut facts = Vec::new();
    reserve(&mut facts, fact_count(input).ok_or(InnerError::Storage)?)?;
    let scan_type = ValueTypeV1::try_record(source_row.clone()).map_err(InnerError::Diagnostic)?;
    let pure = ExpressionEffectsV2::pure_scalar();
    let and = crate::op::bool_and_overload_v3();
    let mut predicate_effects = and.effects;
    for item in &input.comparisons {
        let field = source_row
            .field(&item.field.name)
            .ok_or(InnerError::UnsupportedShape)?;
        let ValueExprKindV1::Literal(literal) = &item.syntax.rhs.kind else {
            return Err(InnerError::UnsupportedShape);
        };
        let rhs = &item.syntax.rhs;
        let (literal_type, literal) = type_literal_at_v2(
            rhs.id,
            LocatedSpanV2 {
                source_id,
                span: rhs.span,
            },
            literal,
            false,
        )
        .map_err(InnerError::Diagnostic)?;
        let overload = crate::op::scalar_comparison_overload_v3(
            &item.syntax.op.symbol,
            field.value_type(),
            &literal_type,
        )
        .ok_or(InnerError::UnsupportedShape)?;
        let mut rhs_fact = known(literal_type, pure);
        rhs_fact.literal = Some(literal);
        let mut compare = known(ValueTypeV1::bool(), overload.effects);
        compare.operator_id = Some(overload.id);
        predicate_effects = predicate_effects.join(overload.effects);
        facts.extend([
            (key(source_id, item.base.id), known(scan_type.clone(), pure)),
            (
                key(source_id, item.syntax.lhs.id),
                known(field.value_type().clone(), pure),
            ),
            (key(source_id, rhs.id), rhs_fact),
            (key(source_id, item.predicate.id), compare),
        ]);
    }
    let mut predicate = known(ValueTypeV1::bool(), predicate_effects);
    predicate.operator_id = Some(and.id);
    facts.push((key(source_id, input.predicate.id), predicate));
    let mut output = Vec::new();
    reserve(&mut output, input.projections.len())?;
    for (ordinal, item) in input.projections.iter().enumerate() {
        let (base, field, name) = input
            .projection_v3(item)
            .ok_or(InnerError::UnsupportedShape)?;
        let value = source_row
            .field(&field.name)
            .ok_or(InnerError::UnsupportedShape)?
            .value_type();
        if value.as_type().as_scalar().is_none() {
            return Err(InnerError::UnsupportedShape);
        }
        let span = item.alias.as_ref().map_or(field.span, |alias| alias.span);
        output.push(record_field(extended, source_id, name, span, value)?);
        facts.extend([
            (key(source_id, base.id), known(scan_type.clone(), pure)),
            (key(source_id, item.value.id), known(value.clone(), pure)),
        ]);
        if ordinal == input.sort_index {
            facts.push((
                key(source_id, input.sort.value.id),
                known(value.clone(), pure),
            ));
        }
    }
    facts.sort_unstable_by_key(|entry| entry.0);
    let output = row(output)?;
    let mut rows = Vec::new();
    reserve(&mut rows, 5)?;
    rows.extend([
        (key(source_id, input.scan.id), source_row.clone()),
        (key(source_id, input.filtered.id), source_row.clone()),
        (key(source_id, input.projected.id), output.clone()),
        (key(source_id, input.ordered.id), output.clone()),
        (key(source_id, input.limited.id), output),
    ]);
    rows.sort_unstable_by_key(|entry| entry.0);
    Ok(TypedExpressionFactsV2 {
        facts: BTreeMap::new(),
        relation_rows: BTreeMap::new(),
        request_facts: Some(facts),
        request_rows: Some(rows),
    })
}
