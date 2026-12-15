//! Fallible, capacity-checked births for the finite scalar request projection.

use super::{boxed_slots_peak, ScalarProjectionFailureV3};
use crate::{
    project_cardinality, project_value_type, ExecutionBindingV3, ExecutionCallTargetV3,
    ExecutionCardinalityV3, ExecutionExpressionShapeV3, ExecutionExpressionV3, ExecutionFieldV3,
    ExecutionOrderKeyV3, ExecutionRecordFieldV3, ExecutionSchemaV3, ExecutionSourceV3,
    ExecutionValueTypeV3,
};
use quanta_gqlang_v2_sema::{
    CardinalityV1, ExpressionTypeStateV2, RelationOutputContractV2, ResolvedCallTargetV2,
    ResolvedRelationSourceKindV2, ResolvedValueBindingV2, ScalarTyV1, SourceQualifiedNodeIdV2,
    TypedCallArgumentV2, TypedExprShapeV2, TypedExprV2, TypedLiteralFactV2, TypedLiteralValueV2,
    ValueTypeV1,
};

/// The demand charges `count` slots. Reject an allocator's larger capacity
/// before writing any element into an uncharged slot.
pub(crate) fn slots<T>(count: usize) -> Result<Vec<T>, ScalarProjectionFailureV3> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_error| ScalarProjectionFailureV3::Allocation)?;
    if std::mem::size_of::<T>() != 0 && values.capacity() > count {
        return Err(ScalarProjectionFailureV3::DemandOverflow);
    }
    Ok(values)
}

pub(super) fn string(value: &str) -> Result<String, ScalarProjectionFailureV3> {
    let mut copied = String::new();
    copied
        .try_reserve_exact(value.len())
        .map_err(|_error| ScalarProjectionFailureV3::Allocation)?;
    if copied.capacity() > value.len() {
        return Err(ScalarProjectionFailureV3::DemandOverflow);
    }
    copied.push_str(value);
    Ok(copied)
}

fn scalar_value(value: &ValueTypeV1) -> Result<ExecutionValueTypeV3, ScalarProjectionFailureV3> {
    if value.as_type().as_scalar().is_none() && !value.is_null() {
        return Err(ScalarProjectionFailureV3::UnsupportedShape);
    }
    // The generic projector has no nested allocation for these two variants.
    Ok(project_value_type(value))
}

fn plain_value_bytes(value: &ValueTypeV1) -> Option<usize> {
    (value.as_type().as_scalar().is_some() || value.is_null()).then_some(0)
}

fn payload_bytes(expr: &TypedExprV2) -> Option<usize> {
    let ExpressionTypeStateV2::Known(value) = expr.type_state() else {
        return None;
    };
    match expr.shape() {
        TypedExprShapeV2::Binding(binding) => {
            let name_bytes = binding.canonical_name().len();
            let Some(record) = value.as_record() else {
                return name_bytes.checked_add(plain_value_bytes(value)?);
            };
            let slots = boxed_slots_peak::<ExecutionRecordFieldV3>(record.fields().len())?;
            record
                .fields()
                .iter()
                .try_fold(slots.checked_add(name_bytes)?, |total, field| {
                    total
                        .checked_add(field.name().len())?
                        .checked_add(super::field_type_bytes(field.value_type(), true).ok()?)
                })
        }
        TypedExprShapeV2::Path { segments, .. } => {
            let [segment] = segments.as_slice() else {
                return None;
            };
            boxed_slots_peak::<String>(1)?
                .checked_add(segment.name().len())?
                .checked_add(plain_value_bytes(value)?)
        }
        TypedExprShapeV2::Literal(fact) => {
            let bytes = match fact {
                TypedLiteralFactV2::Value(TypedLiteralValueV2::String(text)) => text.len(),
                TypedLiteralFactV2::Value(
                    TypedLiteralValueV2::Int(_)
                    | TypedLiteralValueV2::Float(_)
                    | TypedLiteralValueV2::Bool(_)
                    | TypedLiteralValueV2::Null,
                )
                | TypedLiteralFactV2::DeferredI128MinMagnitude => 0,
            };
            plain_value_bytes(value)?.checked_add(bytes)
        }
        TypedExprShapeV2::Compare { operator, .. } | TypedExprShapeV2::And { operator, .. } => {
            plain_value_bytes(value)?.checked_add(operator.symbol()?.len())
        }
        TypedExprShapeV2::Call {
            target: ResolvedCallTargetV2::Builtin(id),
            arguments,
        } => {
            let [TypedCallArgumentV2::Expression(_)] = arguments.as_slice() else {
                return None;
            };
            boxed_slots_peak::<Option<SourceQualifiedNodeIdV2>>(1)?
                .checked_add(id.name()?.len())?
                .checked_add(schema_value_bytes(value)?)
        }
        TypedExprShapeV2::Unary { .. }
        | TypedExprShapeV2::Binary { .. }
        | TypedExprShapeV2::Call { .. }
        | TypedExprShapeV2::Paren { .. }
        | TypedExprShapeV2::Record(_)
        | TypedExprShapeV2::List(_)
        | TypedExprShapeV2::BoolValue { .. }
        | TypedExprShapeV2::Or { .. }
        | TypedExprShapeV2::Not { .. }
        | TypedExprShapeV2::LogicalQuantifier { .. }
        | TypedExprShapeV2::RelationExists { .. } => None,
    }
}

pub(crate) fn expression_projection_bytes(
    expr: &TypedExprV2,
) -> Result<usize, ScalarProjectionFailureV3> {
    payload_bytes(expr).ok_or(ScalarProjectionFailureV3::UnsupportedShape)
}

/// A single admitted Box birth uses the same fallible, exact-capacity slot
/// constructor as the surrounding execution DTO. The array conversion does
/// not allocate another singleton.
fn singleton(
    value: ExecutionValueTypeV3,
) -> Result<Box<[ExecutionValueTypeV3; 1]>, ScalarProjectionFailureV3> {
    let mut values = slots::<ExecutionValueTypeV3>(1)?;
    values.push(value);
    values
        .into_boxed_slice()
        .try_into()
        .map_err(|_unexpected_width| ScalarProjectionFailureV3::UnsupportedShape)
}

fn scan_value(value: &ValueTypeV1) -> Result<ExecutionValueTypeV3, ScalarProjectionFailureV3> {
    if let Some(optional) = value.as_optional() {
        if optional.inner().as_type().as_scalar()
            != Some(&quanta_gqlang_v2_sema::ScalarTyV1::String)
        {
            return Err(ScalarProjectionFailureV3::UnsupportedShape);
        }
        return Ok(ExecutionValueTypeV3::Optional(singleton(scalar_value(
            optional.inner(),
        )?)?));
    }
    if let Some(collection) = value.as_collection() {
        if collection.cardinality() != quanta_gqlang_v2_sema::CardinalityV1::Sequence
            || collection.element().as_type().as_scalar()
                != Some(&quanta_gqlang_v2_sema::ScalarTyV1::String)
        {
            return Err(ScalarProjectionFailureV3::UnsupportedShape);
        }
        return Ok(ExecutionValueTypeV3::Collection {
            element: singleton(scalar_value(collection.element())?)?,
            cardinality: ExecutionCardinalityV3::Sequence,
        });
    }
    scalar_value(value)
}

fn record_value(value: &ValueTypeV1) -> Result<ExecutionValueTypeV3, ScalarProjectionFailureV3> {
    let record = value
        .as_record()
        .ok_or(ScalarProjectionFailureV3::UnsupportedShape)?;
    let mut fields = slots::<ExecutionRecordFieldV3>(record.fields().len())?;
    for field in record.fields() {
        fields.push(ExecutionRecordFieldV3 {
            name: string(field.name())?,
            value_type: scan_value(field.value_type())?,
        });
    }
    Ok(ExecutionValueTypeV3::Record(fields.into_boxed_slice()))
}

pub(super) fn binding(
    value: &ResolvedValueBindingV2,
) -> Result<ExecutionBindingV3, ScalarProjectionFailureV3> {
    Ok(ExecutionBindingV3 {
        source_id: value.source_id(),
        owner_node: value.target_node().raw(),
        ordinal: value.ordinal(),
        name: string(value.canonical_name())?,
    })
}

pub(crate) fn expression(
    expr: &TypedExprV2,
) -> Result<ExecutionExpressionV3, ScalarProjectionFailureV3> {
    let ExpressionTypeStateV2::Known(value) = expr.type_state() else {
        return Err(ScalarProjectionFailureV3::UnsupportedShape);
    };
    let (value_type, shape) = match expr.shape() {
        TypedExprShapeV2::Binding(value_binding) => {
            let value_type = if value.as_record().is_some() {
                record_value(value)?
            } else {
                scalar_value(value)?
            };
            (
                value_type,
                ExecutionExpressionShapeV3::Binding(binding(value_binding)?),
            )
        }
        TypedExprShapeV2::Path { base, segments } => {
            let [segment] = segments.as_slice() else {
                return Err(ScalarProjectionFailureV3::UnsupportedShape);
            };
            let mut names = slots::<String>(1)?;
            names.push(string(segment.name())?);
            (
                scalar_value(value)?,
                ExecutionExpressionShapeV3::Path {
                    base: *base,
                    segments: names.into_boxed_slice(),
                },
            )
        }
        TypedExprShapeV2::Literal(fact) => (
            scalar_value(value)?,
            ExecutionExpressionShapeV3::Literal(crate::projection::project_literal_with_writer_v3(
                fact,
                &mut string,
            )?),
        ),
        TypedExprShapeV2::Call {
            target: ResolvedCallTargetV2::Builtin(id),
            arguments,
        } => {
            let [TypedCallArgumentV2::Expression(argument)] = arguments.as_slice() else {
                return Err(ScalarProjectionFailureV3::UnsupportedShape);
            };
            let name = id
                .name()
                .ok_or(ScalarProjectionFailureV3::UnsupportedShape)?;
            let mut projected_arguments = slots::<Option<SourceQualifiedNodeIdV2>>(1)?;
            projected_arguments.push(Some(*argument));
            (
                schema_value(value)?,
                ExecutionExpressionShapeV3::Call {
                    target: ExecutionCallTargetV3::Builtin {
                        name: string(name)?,
                    },
                    arguments: projected_arguments.into_boxed_slice(),
                },
            )
        }
        TypedExprShapeV2::Compare { operator, lhs, rhs }
        | TypedExprShapeV2::And { operator, lhs, rhs } => {
            let operator = crate::ExecutionOperatorV3 {
                symbol: string(
                    operator
                        .symbol()
                        .ok_or(ScalarProjectionFailureV3::UnsupportedShape)?,
                )?,
                overload_id: operator.raw(),
            };
            let (lhs, rhs) = (*lhs, *rhs);
            let shape = if matches!(expr.shape(), TypedExprShapeV2::And { .. }) {
                ExecutionExpressionShapeV3::And { operator, lhs, rhs }
            } else {
                ExecutionExpressionShapeV3::Compare { operator, lhs, rhs }
            };
            (scalar_value(value)?, shape)
        }
        TypedExprShapeV2::Unary { .. }
        | TypedExprShapeV2::Binary { .. }
        | TypedExprShapeV2::Call { .. }
        | TypedExprShapeV2::Paren { .. }
        | TypedExprShapeV2::Record(_)
        | TypedExprShapeV2::List(_)
        | TypedExprShapeV2::BoolValue { .. }
        | TypedExprShapeV2::Or { .. }
        | TypedExprShapeV2::Not { .. }
        | TypedExprShapeV2::LogicalQuantifier { .. }
        | TypedExprShapeV2::RelationExists { .. } => {
            return Err(ScalarProjectionFailureV3::UnsupportedShape);
        }
    };
    Ok(ExecutionExpressionV3 {
        id: expr.key(),
        value_type,
        shape,
    })
}

fn schema_value_bytes(value: &ValueTypeV1) -> Option<usize> {
    if value.as_type().as_scalar().is_some() || value.is_null() {
        return Some(0);
    }
    let collection = value.as_collection()?;
    if collection.cardinality() != CardinalityV1::Sequence
        || collection.element().as_type().as_scalar() != Some(&ScalarTyV1::String)
    {
        return None;
    }
    boxed_slots_peak::<ExecutionValueTypeV3>(1)
}

fn schema_value(value: &ValueTypeV1) -> Result<ExecutionValueTypeV3, ScalarProjectionFailureV3> {
    schema_value_bytes(value).ok_or(ScalarProjectionFailureV3::UnsupportedShape)?;
    scan_value(value)
}

pub(crate) fn schema_projection_bytes(output: &RelationOutputContractV2) -> Option<usize> {
    let fields = output.row().fields();
    let slots = boxed_slots_peak::<ExecutionFieldV3>(fields.len())?
        .checked_add(boxed_slots_peak::<SourceQualifiedNodeIdV2>(
            output.partition_keys().len(),
        )?)?
        .checked_add(boxed_slots_peak::<ExecutionOrderKeyV3>(
            output.ordering().len(),
        )?)?;
    let fields_and_slots = fields.iter().try_fold(slots, |total, field| {
        total
            .checked_add(field.name().len())?
            .checked_add(schema_value_bytes(field.value_type())?)
    })?;
    output
        .ordering()
        .iter()
        .try_fold(fields_and_slots, |total, key| {
            total.checked_add(schema_value_bytes(key.value_type())?)
        })
}

pub(crate) fn schema(
    output: &RelationOutputContractV2,
) -> Result<ExecutionSchemaV3, ScalarProjectionFailureV3> {
    unordered_schema(output, scalar_value)
}

pub(crate) fn scan_schema(
    output: &RelationOutputContractV2,
) -> Result<ExecutionSchemaV3, ScalarProjectionFailureV3> {
    unordered_schema(output, scan_value)
}

fn unordered_schema(
    output: &RelationOutputContractV2,
    field_type: fn(&ValueTypeV1) -> Result<ExecutionValueTypeV3, ScalarProjectionFailureV3>,
) -> Result<ExecutionSchemaV3, ScalarProjectionFailureV3> {
    if !output.partition_keys().is_empty() || !output.ordering().is_empty() {
        return Err(ScalarProjectionFailureV3::UnsupportedShape);
    }
    project_schema(output, field_type)
}

pub(crate) fn grouped_schema(
    output: &RelationOutputContractV2,
) -> Result<ExecutionSchemaV3, ScalarProjectionFailureV3> {
    project_schema(output, schema_value)
}

fn project_schema(
    output: &RelationOutputContractV2,
    field_type: fn(&ValueTypeV1) -> Result<ExecutionValueTypeV3, ScalarProjectionFailureV3>,
) -> Result<ExecutionSchemaV3, ScalarProjectionFailureV3> {
    let mut fields = slots::<ExecutionFieldV3>(output.row().fields().len())?;
    for field in output.row().fields() {
        fields.push(ExecutionFieldV3 {
            name: string(field.name())?,
            value_type: field_type(field.value_type())?,
        });
    }
    let mut partition_keys = slots::<SourceQualifiedNodeIdV2>(output.partition_keys().len())?;
    partition_keys.extend_from_slice(output.partition_keys());
    let mut order = slots::<ExecutionOrderKeyV3>(output.ordering().len())?;
    for key in output.ordering() {
        order.push(crate::projection::project_order_key_with_value_v3(
            key,
            schema_value(key.value_type())?,
        ));
    }
    Ok(ExecutionSchemaV3 {
        fields: fields.into_boxed_slice(),
        cardinality: project_cardinality(output.cardinality()),
        partition_keys: partition_keys.into_boxed_slice(),
        order: order.into_boxed_slice(),
    })
}

pub(super) fn source(
    source: &ResolvedRelationSourceKindV2,
) -> Result<ExecutionSourceV3, ScalarProjectionFailureV3> {
    crate::projection::project_source_with_writer_v3(source, &mut string)
}

pub(crate) fn composition_binding(
    value: &ResolvedValueBindingV2,
) -> Result<ExecutionBindingV3, ScalarProjectionFailureV3> {
    crate::projection::project_binding_with_writer_v3(value, &mut string)
}
