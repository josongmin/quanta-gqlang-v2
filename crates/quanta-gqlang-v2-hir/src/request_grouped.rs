//! Borrowed syntax for the bounded grouped Files request stages.

use crate::{
    AliasV1, CallArgHirV1, CallExprV1, LimitHirV1, OrderKeyHirV1, PathSegmentV1, ProjectionItemV1,
    QueryHirV1, RelationExprHirV1, RelationExprKindV1, RelationSourceV1, ValueExprHirV1,
    ValueExprKindV1,
};

/// Syntax only. The owning stages still prove source authority, scope,
/// overload selection, result type and retained storage.
pub struct GroupedFilesQueryV3<'a> {
    pub scan: &'a RelationExprHirV1,
    pub grouped: &'a RelationExprHirV1,
    pub projected: &'a RelationExprHirV1,
    pub ordered: &'a RelationExprHirV1,
    pub limited: &'a RelationExprHirV1,
    pub source: &'a RelationSourceV1,
    pub source_alias: &'a AliasV1,
    pub group_key: &'a ValueExprHirV1,
    pub group_base: &'a ValueExprHirV1,
    pub group_field: &'a PathSegmentV1,
    pub projections: &'a [ProjectionItemV1],
    pub sort: &'a OrderKeyHirV1,
    pub sort_index: usize,
    pub limit: &'a LimitHirV1,
}

pub enum GroupedFilesProjectionV3<'a> {
    Key,
    Call {
        call: &'a CallExprV1,
        argument: &'a ValueExprHirV1,
        partition_base: Option<&'a ValueExprHirV1>,
    },
}

impl<'a> GroupedFilesQueryV3<'a> {
    /// Inspect the shape without allocating or creating a second tree.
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
        let RelationExprKindV1::GroupBy(group) = &project.input.kind else {
            return None;
        };
        let RelationExprKindV1::Source(source) = &group.input.kind else {
            return None;
        };
        if source.name != "files" {
            return None;
        }
        let source_alias = source.alias.as_ref()?;
        let [group_key] = group.keys() else {
            return None;
        };
        let (group_base, group_field) = source_path(group_key, &source_alias.name)?;
        // A projection resolves a visible group key before consulting the
        // partition input. Keep these two binding identities disjoint.
        if group_field.name != "path" || group_field.name == source_alias.name {
            return None;
        }
        let [sort] = order.keys() else {
            return None;
        };
        let ValueExprKindV1::Symbol(sort_name) = &sort.value.kind else {
            return None;
        };
        let projections = project.items();
        let sort_index = projections.iter().position(|item| {
            item.alias.as_ref().is_some_and(|alias| {
                alias.name == sort_name.name
                    && matches!(&item.value.kind, ValueExprKindV1::Symbol(symbol) if symbol.name == group_field.name)
            })
        })?;
        Some(Self {
            scan: &group.input,
            grouped: &project.input,
            projected: &order.input,
            ordered: &limit.input,
            limited: &query.body,
            source,
            source_alias,
            group_key,
            group_base,
            group_field,
            projections,
            sort,
            sort_index,
            limit,
        })
    }

    /// Inspect one projection without assigning semantic aggregate authority.
    #[must_use]
    pub fn projection_v3(
        &self,
        item: &'a ProjectionItemV1,
    ) -> Option<GroupedFilesProjectionV3<'a>> {
        match &item.value.kind {
            ValueExprKindV1::Symbol(symbol) if symbol.name == self.group_field.name => {
                Some(GroupedFilesProjectionV3::Key)
            }
            ValueExprKindV1::Call(call) => {
                let [CallArgHirV1::Expr(argument)] = call.args().as_slice() else {
                    return None;
                };
                let partition_base = match &argument.kind {
                    ValueExprKindV1::Literal(_) => None,
                    ValueExprKindV1::Path(_) => {
                        let (base, field) = source_path(argument, &self.source_alias.name)?;
                        if field.name != self.group_field.name {
                            return None;
                        }
                        Some(base)
                    }
                    ValueExprKindV1::Symbol(_)
                    | ValueExprKindV1::Unary(_)
                    | ValueExprKindV1::Binary(_)
                    | ValueExprKindV1::Call(_)
                    | ValueExprKindV1::Paren(_)
                    | ValueExprKindV1::Record(_)
                    | ValueExprKindV1::List(_) => return None,
                };
                Some(GroupedFilesProjectionV3::Call {
                    call,
                    argument,
                    partition_base,
                })
            }
            ValueExprKindV1::Literal(_)
            | ValueExprKindV1::Symbol(_)
            | ValueExprKindV1::Path(_)
            | ValueExprKindV1::Unary(_)
            | ValueExprKindV1::Binary(_)
            | ValueExprKindV1::Paren(_)
            | ValueExprKindV1::Record(_)
            | ValueExprKindV1::List(_) => None,
        }
    }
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
