//! Same-root projection of finite unary relation plans.

use super::{bounded, boxed_slots_peak, ScalarProjectionFailureV3 as Error};
use crate::{
    ExecutionBindingV3, ExecutionExpressionV3, ExecutionRelationV3, ExecutionRelationalOperatorV3,
};
use quanta_gqlang_v2_algebra::{AlgebraFamilyV2, CheckedAlgebraNodeV2};
use quanta_gqlang_v2_planning::AdmittedScalarPlanV3;
use quanta_gqlang_v2_sema::{ResolvedScanSourceV2, SourceQualifiedNodeIdV2};

pub fn bounded_unary_projection_demand_v3(plan: &AdmittedScalarPlanV3<'_>) -> Result<usize, Error> {
    let (root, semantic) = plan
        .bounded_unary_read_v3()
        .ok_or(Error::UnsupportedShape)?;
    let expressions = semantic.bounded_unary_expressions_v3();
    let slots = boxed_slots_peak::<ExecutionExpressionV3>(expressions.len())
        .ok_or(Error::DemandOverflow)?;
    let bytes = expressions.iter().try_fold(slots, |total, (_, expr)| {
        total
            .checked_add(bounded::expression_projection_bytes(expr)?)
            .ok_or(Error::DemandOverflow)
    })?;
    bytes
        .checked_add(operator_demand_v3(root)?)
        .ok_or(Error::DemandOverflow)
}

fn operator_demand_v3(node: &CheckedAlgebraNodeV2) -> Result<usize, Error> {
    let schema = match node.family() {
        AlgebraFamilyV2::Scan | AlgebraFamilyV2::Filter => super::field_bytes(node.output(), true)?,
        AlgebraFamilyV2::Project
        | AlgebraFamilyV2::Group
        | AlgebraFamilyV2::Aggregate
        | AlgebraFamilyV2::Sort
        | AlgebraFamilyV2::Limit => {
            bounded::schema_projection_bytes(node.output()).ok_or(Error::UnsupportedShape)?
        }
        AlgebraFamilyV2::Join
        | AlgebraFamilyV2::SemiJoin
        | AlgebraFamilyV2::AntiJoin
        | AlgebraFamilyV2::ExistsFilter => return Err(Error::UnsupportedShape),
    };
    let source_bytes = match node.scan_source() {
        Some(ResolvedScanSourceV2::Relation(rel)) => rel
            .namespace()
            .as_str()
            .len()
            .checked_add(rel.qualified_name().len())
            .ok_or(Error::DemandOverflow)?,
        Some(_) => return Err(Error::UnsupportedShape),
        None => 0,
    };
    let children = node.unary_input_v3();
    let mut bytes = schema
        .checked_add(source_bytes)
        .and_then(|bytes| {
            bytes.checked_add(boxed_slots_peak::<ExecutionRelationalOperatorV3>(
                usize::from(children.is_some()),
            )?)
        })
        .and_then(|bytes| {
            bytes.checked_add(boxed_slots_peak::<SourceQualifiedNodeIdV2>(
                node.expressions().len(),
            )?)
        })
        .and_then(|bytes| {
            bytes.checked_add(boxed_slots_peak::<ExecutionBindingV3>(
                node.partition_input().len(),
            )?)
        })
        .and_then(|bytes| {
            bytes.checked_add(boxed_slots_peak::<SourceQualifiedNodeIdV2>(
                node.filter_conjuncts().len(),
            )?)
        })
        .ok_or(Error::DemandOverflow)?;
    for partition in node.partition_input() {
        bytes = bytes
            .checked_add(partition.binding().canonical_name().len())
            .ok_or(Error::DemandOverflow)?;
    }
    if let Some(child) = children {
        bytes = bytes
            .checked_add(operator_demand_v3(child)?)
            .ok_or(Error::DemandOverflow)?;
    }
    Ok(bytes)
}

pub(crate) fn project_bounded_unary_relation_v3(
    plan: &AdmittedScalarPlanV3<'_>,
) -> Result<ExecutionRelationV3, Error> {
    let (root, semantic) = plan
        .bounded_unary_read_v3()
        .ok_or(Error::UnsupportedShape)?;
    let table = semantic.bounded_unary_expressions_v3();
    let mut expressions = bounded::slots(table.len())?;
    for (_, expression) in table {
        expressions.push(bounded::expression(expression)?);
    }
    Ok(ExecutionRelationV3 {
        item_id: plan.item_id_v3(),
        root: project_operator_v3(root)?,
        expressions: expressions.into_boxed_slice(),
    })
}

fn project_operator_v3(
    node: &CheckedAlgebraNodeV2,
) -> Result<ExecutionRelationalOperatorV3, Error> {
    let children = node.unary_input_v3();
    let mut projected_children = bounded::slots(usize::from(children.is_some()))?;
    if let Some(child) = children {
        projected_children.push(project_operator_v3(child)?);
    }
    let mut expressions = bounded::slots(node.expressions().len())?;
    expressions.extend(
        node.expressions()
            .iter()
            .map(quanta_gqlang_v2_sema::TypedExprV2::key),
    );
    let mut partition_input = bounded::slots(node.partition_input().len())?;
    for binding in node.partition_input() {
        partition_input.push(bounded::binding(binding.binding())?);
    }
    let mut predicates = bounded::slots(node.filter_conjuncts().len())?;
    predicates.extend(
        node.filter_conjuncts()
            .iter()
            .map(|predicate| predicate.expression().key()),
    );
    let schema = match node.family() {
        AlgebraFamilyV2::Scan | AlgebraFamilyV2::Filter => bounded::scan_schema(node.output())?,
        AlgebraFamilyV2::Project
        | AlgebraFamilyV2::Group
        | AlgebraFamilyV2::Aggregate
        | AlgebraFamilyV2::Sort
        | AlgebraFamilyV2::Limit => bounded::grouped_schema(node.output())?,
        AlgebraFamilyV2::Join
        | AlgebraFamilyV2::SemiJoin
        | AlgebraFamilyV2::AntiJoin
        | AlgebraFamilyV2::ExistsFilter => return Err(Error::UnsupportedShape),
    };
    Ok(ExecutionRelationalOperatorV3 {
        family: node.family(),
        join_mode: None,
        limit: node.limit_count(),
        stage: node.stage_key(),
        source: node
            .scan_source()
            .map(|source| {
                crate::projection::project_source_with_writer_v3(source, &mut bounded::string)
            })
            .transpose()?,
        schema,
        predicates: predicates.into_boxed_slice(),
        expressions: expressions.into_boxed_slice(),
        partition_input: partition_input.into_boxed_slice(),
        correlations: Box::new([]),
        existential_terms: Box::new([]),
        children: projected_children.into_boxed_slice(),
    })
}
