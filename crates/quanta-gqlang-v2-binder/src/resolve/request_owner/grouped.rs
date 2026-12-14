//! Bounded binding of one canonical Files group, aggregate projection, sort and limit.

use super::super::{BinderKindV1, PartitionCandidateV1};
use super::{
    Binder, BinderDeclarationRequestErrorV3 as Error, BindingV1,
    FrontendRequestMaterializationRootV3, HirNodeIdV1, ModuleGraphViewV1, QueryHirV1,
    RelationExprKindV1, ResolutionV1, ResolvedTargetV1, SourceIdV2, SpanV1, ValueExprHirV1,
    ValueExprKindV1,
};
use quanta_gqlang_v2_hir::{AliasV1, CallArgHirV1, ProjectionItemV1};
use std::mem::size_of;

pub(super) struct GroupedFilesBindingInputV3<'a> {
    source_node: HirNodeIdV1,
    group_node: HirNodeIdV1,
    project_node: HirNodeIdV1,
    sort_node: HirNodeIdV1,
    limit_node: HirNodeIdV1,
    source_alias: &'a AliasV1,
    group_base: &'a ValueExprHirV1,
    group_name: &'a str,
    group_span: SpanV1,
    projections: &'a [ProjectionItemV1],
    sort_key: &'a ValueExprHirV1,
    sort_index: usize,
}

impl<'a> GroupedFilesBindingInputV3<'a> {
    pub(super) fn read_v3(query: &'a QueryHirV1) -> Option<Self> {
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
        let [key] = group.keys() else {
            return None;
        };
        let (group_base, group_name, group_span) = source_path(key, &source_alias.name)?;
        if group_name != "path" {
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
                    && matches!(&item.value.kind, ValueExprKindV1::Symbol(symbol) if symbol.name == group_name)
            })
        })?;
        Some(Self {
            source_node: group.input.id,
            group_node: project.input.id,
            project_node: order.input.id,
            sort_node: limit.input.id,
            limit_node: query.body.id,
            source_alias,
            group_base,
            group_name,
            group_span,
            projections,
            sort_key: &sort.value,
            sort_index,
        })
    }

    fn projection_item(&self, item: &'a ProjectionItemV1) -> Result<ProjectionUse<'a>, Error> {
        match &item.value.kind {
            ValueExprKindV1::Symbol(symbol) if symbol.name == self.group_name => {
                Ok(ProjectionUse::GroupKey(&item.value))
            }
            ValueExprKindV1::Call(call) => {
                // The Type owner must still resolve the exact builtin and its
                // argument type before a pending partition access can succeed.
                let [CallArgHirV1::Expr(argument)] = call.args().as_slice() else {
                    return Err(Error::UnsupportedShape);
                };
                if matches!(&argument.kind, ValueExprKindV1::Literal(_)) {
                    return Ok(ProjectionUse::LiteralArgument);
                }
                let (base, field, _) = source_path(argument, &self.source_alias.name)
                    .ok_or(Error::UnsupportedShape)?;
                if field != self.group_name {
                    return Err(Error::UnsupportedShape);
                }
                Ok(ProjectionUse::PartitionArgument {
                    base,
                    call: item.value.id,
                })
            }
            _ => Err(Error::UnsupportedShape),
        }
    }

    fn demand(&self) -> Result<(usize, usize, usize), Error> {
        let mut references = 2_usize; // Group key and Sort key.
        let mut candidates = 0_usize;
        let mut bytes = 2 * size_of::<ResolutionV1>()
            + size_of::<BindingV1>() // Scan frame; partition input has a separate inline slot.
            + size_of::<BindingV1>() // Group frame.
            + 5 * size_of::<(HirNodeIdV1, Vec<BindingV1>)>();
        let source_names = name_bytes(&self.source_alias.name, 4)?;
        let group_names = name_bytes(self.group_name, 2)?;
        bytes = bytes
            .checked_add(source_names)
            .and_then(|sum| sum.checked_add(group_names))
            .ok_or(Error::DemandOverflow)?;
        for item in self.projections {
            let alias = item.alias.as_ref().ok_or(Error::UnsupportedShape)?;
            bytes = bytes
                .checked_add(
                    size_of::<BindingV1>()
                        .checked_add(alias.name.len())
                        .and_then(|bytes| bytes.checked_mul(3))
                        .and_then(|sum| sum.checked_add(size_of::<&str>()))
                        .ok_or(Error::DemandOverflow)?,
                )
                .ok_or(Error::DemandOverflow)?;
            match self.projection_item(item)? {
                ProjectionUse::GroupKey(_) => {
                    references = references.checked_add(1).ok_or(Error::DemandOverflow)?;
                    bytes = bytes
                        .checked_add(size_of::<ResolutionV1>())
                        .and_then(|sum| sum.checked_add(group_names))
                        .ok_or(Error::DemandOverflow)?;
                }
                ProjectionUse::PartitionArgument { .. } => {
                    references = references.checked_add(1).ok_or(Error::DemandOverflow)?;
                    candidates = candidates.checked_add(1).ok_or(Error::DemandOverflow)?;
                    let names = name_bytes(&self.source_alias.name, 3)?;
                    bytes = bytes
                        .checked_add(
                            size_of::<ResolutionV1>()
                                + size_of::<PartitionCandidateV1>()
                                + size_of::<HirNodeIdV1>(),
                        )
                        .and_then(|sum| sum.checked_add(names))
                        .ok_or(Error::DemandOverflow)?;
                }
                ProjectionUse::LiteralArgument => {}
            }
        }
        let sort_alias = self
            .projections
            .get(self.sort_index)
            .and_then(|item| item.alias.as_ref())
            .ok_or(Error::Phase)?;
        bytes = bytes
            .checked_add(name_bytes(&sort_alias.name, 2)?)
            .ok_or(Error::DemandOverflow)?;
        Ok((references, candidates, bytes))
    }
}

enum ProjectionUse<'a> {
    GroupKey(&'a ValueExprHirV1),
    PartitionArgument {
        base: &'a ValueExprHirV1,
        call: HirNodeIdV1,
    },
    LiteralArgument,
}

fn source_path<'a>(
    value: &'a ValueExprHirV1,
    alias: &str,
) -> Option<(&'a ValueExprHirV1, &'a str, SpanV1)> {
    let ValueExprKindV1::Path(path) = &value.kind else {
        return None;
    };
    let [field] = path.segments.as_slice() else {
        return None;
    };
    let ValueExprKindV1::Symbol(base) = &path.base.kind else {
        return None;
    };
    (base.name == alias).then_some((&path.base, field.name.as_str(), field.span))
}

fn name_bytes(name: &str, copies: usize) -> Result<usize, Error> {
    name.len().checked_mul(copies).ok_or(Error::DemandOverflow)
}

fn slots<T>(count: usize) -> Result<Vec<T>, Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| Error::FallibleAllocation)?;
    if values.capacity() > count {
        return Err(Error::FallibleAllocation);
    }
    Ok(values)
}

fn name_copy(name: &str) -> Result<String, Error> {
    let mut value = String::new();
    value
        .try_reserve_exact(name.len())
        .map_err(|_| Error::FallibleAllocation)?;
    if value.capacity() > name.len() {
        return Err(Error::FallibleAllocation);
    }
    value.push_str(name);
    Ok(value)
}

fn binding(
    name: &str,
    span: SpanV1,
    node: HirNodeIdV1,
    ordinal: usize,
) -> Result<BindingV1, Error> {
    Ok(BindingV1::new_indexed(
        name_copy(name)?,
        BinderKindV1::Alias,
        span,
        node,
        ordinal,
    ))
}

fn copy_binding(value: &BindingV1) -> Result<BindingV1, Error> {
    let (node, ordinal) = value.identity();
    binding(&value.name, value.span, node, ordinal)
}

fn record_local(
    resolutions: &mut Vec<ResolutionV1>,
    reference: &ValueExprHirV1,
    binding: &BindingV1,
) -> Result<(), Error> {
    resolutions.push(ResolutionV1 {
        reference: reference.id,
        span: reference.span,
        name: name_copy(&binding.name)?,
        target: ResolvedTargetV1::Local(copy_binding(binding)?),
    });
    Ok(())
}

fn copy_frame(input: &[BindingV1]) -> Result<Vec<BindingV1>, Error> {
    let mut frame = slots(input.len())?;
    for value in input {
        frame.push(copy_binding(value)?);
    }
    Ok(frame)
}

impl<G: ModuleGraphViewV1> Binder<G> {
    pub(super) fn resolve_grouped_files_with_request_owner_v3(
        &mut self,
        input: GroupedFilesBindingInputV3<'_>,
        root: &FrontendRequestMaterializationRootV3<'_>,
        source_id: SourceIdV2,
        source: &str,
    ) -> Result<(), Error> {
        if !self.declarations.is_empty()
            || self.graph.has_imported_name_v3(&input.source_alias.name) != Some(false)
        {
            return Err(Error::UnsupportedShape);
        }
        let (references, candidates, bytes) = input.demand()?;
        let permit = root
            .reserve_v3(source_id, source, bytes)
            .map_err(Error::Storage)?;
        let mut resolutions = slots(references)?;
        let mut partition_candidates = slots(candidates)?;
        let f = binding(
            &input.source_alias.name,
            input.source_alias.span,
            input.source_node,
            0,
        )?;
        let key = binding(input.group_name, input.group_span, input.group_node, 0)?;
        record_local(&mut resolutions, input.group_base, &f)?;
        let mut names = slots(input.projections.len())?;
        for item in input.projections {
            names.push(item.alias.as_ref().ok_or(Error::Phase)?.name.as_str());
        }
        names.sort_unstable();
        if names
            .windows(2)
            .any(|pair| matches!(pair, [left, right] if left == right))
        {
            return Err(Error::UnsupportedShape);
        }
        drop(names);
        let mut project = slots(input.projections.len())?;
        for (index, item) in input.projections.iter().enumerate() {
            let alias = item.alias.as_ref().ok_or(Error::Phase)?;
            project.push(binding(&alias.name, alias.span, input.project_node, index)?);
            match input.projection_item(item)? {
                ProjectionUse::GroupKey(value) => record_local(&mut resolutions, value, &key)?,
                ProjectionUse::PartitionArgument { base, call } => {
                    record_local(&mut resolutions, base, &f)?;
                    let mut call_stack = slots(1)?;
                    call_stack.push(call);
                    partition_candidates.push(PartitionCandidateV1 {
                        reference: base.id,
                        group: input.group_node,
                        binding: copy_binding(&f)?,
                        call_stack,
                        span: base.span,
                    });
                }
                ProjectionUse::LiteralArgument => {}
            }
        }
        let sort_binding = project.get(input.sort_index).ok_or(Error::Phase)?;
        record_local(&mut resolutions, input.sort_key, sort_binding)?;
        let scan_frame = copy_frame(std::slice::from_ref(&f))?;
        let group_frame = copy_frame(std::slice::from_ref(&key))?;
        let sort_frame = copy_frame(&project)?;
        let limit_frame = copy_frame(&project)?;
        let mut frames = slots(5)?;
        frames.extend([
            (input.source_node, scan_frame),
            (input.group_node, group_frame),
            (input.project_node, project),
            (input.sort_node, sort_frame),
            (input.limit_node, limit_frame),
        ]);
        partition_candidates.sort_unstable_by_key(PartitionCandidateV1::reference);
        self.result.resolutions = resolutions;
        self.result.request_partition_candidates = partition_candidates;
        self.result.request_partition_input = Some((input.group_node, [f]));
        self.result.request_relation_outputs = frames;
        self.request_resolution_storage = Some(permit);
        self.request_resolution_complete = true;
        Ok(())
    }
}
