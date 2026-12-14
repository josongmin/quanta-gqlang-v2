//! Borrowed syntax for a finite ordered Host filter.

use crate::{
    AliasV1, BoolExprHirV1, BoolExprKindV1, CompareExprV1, LiteralV1, OrderKeyHirV1, PathSegmentV1,
    ProjectionItemV1, QueryHirV1, RelationExprHirV1, RelationExprKindV1, RelationSourceV1,
    ValueExprHirV1, ValueExprKindV1,
};

/// An authored comparison with its exact outer Bool and path base identities.
pub struct HostFilterComparisonV3<'a> {
    pub predicate: &'a BoolExprHirV1,
    pub syntax: &'a CompareExprV1,
    pub base: &'a ValueExprHirV1,
    pub field: &'a PathSegmentV1,
}

/// The finite shape; the Modules, Binder and Type owners authenticate it.
pub struct OrderedHostFilterQueryV3<'a> {
    pub scan: &'a RelationExprHirV1,
    pub filtered: &'a RelationExprHirV1,
    pub projected: &'a RelationExprHirV1,
    pub ordered: &'a RelationExprHirV1,
    pub limited: &'a RelationExprHirV1,
    pub source: &'a RelationSourceV1,
    pub alias: &'a AliasV1,
    pub predicate: &'a BoolExprHirV1,
    pub comparisons: [HostFilterComparisonV3<'a>; 2],
    pub projections: &'a [ProjectionItemV1],
    pub sort: &'a OrderKeyHirV1,
    pub sort_index: usize,
}

impl<'a> OrderedHostFilterQueryV3<'a> {
    /// Accept one string equality followed by a comparison on a different field.
    #[must_use]
    pub fn read_v3(query: &'a QueryHirV1) -> Option<Self> {
        if query.result_shape.is_some() {
            return None;
        }
        let RelationExprKindV1::Limit(limit) = &query.body.kind else {
            return None;
        };
        let RelationExprKindV1::OrderBy(order) = &limit.input.kind else {
            return None;
        };
        let RelationExprKindV1::Project(project) = &order.input.kind else {
            return None;
        };
        let RelationExprKindV1::Filter(filter) = &project.input.kind else {
            return None;
        };
        let RelationExprKindV1::Source(source) = &filter.input.kind else {
            return None;
        };
        let alias = source.alias.as_ref()?;
        let BoolExprKindV1::And(and) = &filter.predicate.kind else {
            return None;
        };
        let selector = comparison(&and.lhs, &alias.name)?;
        if selector.syntax.op.symbol != "="
            || !matches!(
                &selector.syntax.rhs.kind,
                ValueExprKindV1::Literal(LiteralV1::Str(_))
            )
        {
            return None;
        }
        let row = comparison(&and.rhs, &alias.name)?;
        if row.field.name == selector.field.name {
            return None;
        }
        let projections = project.items();
        let [sort] = order.keys() else { return None };
        let ValueExprKindV1::Symbol(sort_name) = &sort.value.kind else {
            return None;
        };
        let sort_index = projections.iter().position(|item| {
            self_projection(item, &alias.name)
                .is_some_and(|(_, _, output)| output == sort_name.name)
        })?;
        Some(Self {
            scan: &filter.input,
            filtered: &project.input,
            projected: &order.input,
            ordered: &limit.input,
            limited: &query.body,
            source,
            alias,
            predicate: &filter.predicate,
            comparisons: [selector, row],
            projections,
            sort,
            sort_index,
        })
    }

    /// Borrow the scan path, its actual field, and the projected output name.
    #[must_use]
    pub fn projection_v3(
        &self,
        item: &'a ProjectionItemV1,
    ) -> Option<(&'a ValueExprHirV1, &'a PathSegmentV1, &'a str)> {
        self_projection(item, &self.alias.name)
    }
}

fn self_projection<'a>(
    item: &'a ProjectionItemV1,
    scan_alias: &str,
) -> Option<(&'a ValueExprHirV1, &'a PathSegmentV1, &'a str)> {
    let (base, field) = source_path(&item.value, scan_alias)?;
    let name = item
        .alias
        .as_ref()
        .map_or(field.name.as_str(), |alias| alias.name.as_str());
    Some((base, field, name))
}

fn comparison<'a>(predicate: &'a BoolExprHirV1, alias: &str) -> Option<HostFilterComparisonV3<'a>> {
    let BoolExprKindV1::Compare(syntax) = &predicate.kind else {
        return None;
    };
    let (base, field) = source_path(&syntax.lhs, alias)?;
    if !matches!(
        &syntax.rhs.kind,
        ValueExprKindV1::Literal(LiteralV1::Int(_) | LiteralV1::Str(_) | LiteralV1::Bool(_))
    ) {
        return None;
    }
    Some(HostFilterComparisonV3 {
        predicate,
        syntax,
        base,
        field,
    })
}

fn source_path<'a>(
    value: &'a ValueExprHirV1,
    alias: &str,
) -> Option<(&'a ValueExprHirV1, &'a PathSegmentV1)> {
    let ValueExprKindV1::Path(path) = &value.kind else {
        return None;
    };
    let [field] = path.segments.as_slice() else {
        return None;
    };
    let ValueExprKindV1::Symbol(base) = &path.base.kind else {
        return None;
    };
    (base.name == alias).then_some((&path.base, field))
}
