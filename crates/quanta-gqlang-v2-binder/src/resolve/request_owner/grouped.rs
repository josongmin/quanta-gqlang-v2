//! Bounded binding of one canonical Files group, aggregate projection, sort and limit.

use super::super::{BinderKindV1, PartitionCandidateV1};
use super::{
    Binder, BinderDeclarationRequestErrorV3 as Error, BindingV1,
    FrontendRequestMaterializationRootV3, HirNodeIdV1, ModuleGraphViewV1, ResolutionV1,
    ResolvedTargetV1, SourceIdV2, SpanV1, ValueExprHirV1,
};
use quanta_gqlang_v2_hir::{GroupedFilesProjectionV3, GroupedFilesQueryV3};
use std::mem::size_of;

fn demand(input: &GroupedFilesQueryV3<'_>) -> Result<(usize, usize, usize), Error> {
    let mut references = 2_usize; // Group key and Sort key.
    let mut candidates = 0_usize;
    let mut bytes = 2 * size_of::<ResolutionV1>()
        + size_of::<BindingV1>() // Scan frame; partition input has a separate inline slot.
        + size_of::<BindingV1>() // Group frame.
        + 5 * size_of::<(HirNodeIdV1, Vec<BindingV1>)>();
    let source_names = name_bytes(&input.source_alias.name, 4)?;
    let group_names = name_bytes(&input.group_field.name, 2)?;
    bytes = bytes
        .checked_add(source_names)
        .and_then(|sum| sum.checked_add(group_names))
        .ok_or(Error::DemandOverflow)?;
    for item in input.projections {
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
        match input.projection_v3(item).ok_or(Error::UnsupportedShape)? {
            GroupedFilesProjectionV3::Key => {
                references = references.checked_add(1).ok_or(Error::DemandOverflow)?;
                bytes = bytes
                    .checked_add(size_of::<ResolutionV1>())
                    .and_then(|sum| sum.checked_add(group_names))
                    .ok_or(Error::DemandOverflow)?;
            }
            GroupedFilesProjectionV3::Call {
                partition_base: Some(_),
                ..
            } => {
                references = references.checked_add(1).ok_or(Error::DemandOverflow)?;
                candidates = candidates.checked_add(1).ok_or(Error::DemandOverflow)?;
                let names = name_bytes(&input.source_alias.name, 3)?;
                bytes = bytes
                    .checked_add(
                        size_of::<ResolutionV1>()
                            + size_of::<PartitionCandidateV1>()
                            + size_of::<HirNodeIdV1>(),
                    )
                    .and_then(|sum| sum.checked_add(names))
                    .ok_or(Error::DemandOverflow)?;
            }
            GroupedFilesProjectionV3::Call {
                partition_base: None,
                ..
            } => {}
        }
    }
    let sort_alias = input
        .projections
        .get(input.sort_index)
        .and_then(|item| item.alias.as_ref())
        .ok_or(Error::Phase)?;
    bytes = bytes
        .checked_add(name_bytes(&sort_alias.name, 2)?)
        .ok_or(Error::DemandOverflow)?;
    Ok((references, candidates, bytes))
}

pub(super) fn name_bytes(name: &str, copies: usize) -> Result<usize, Error> {
    name.len().checked_mul(copies).ok_or(Error::DemandOverflow)
}

pub(super) fn slots<T>(count: usize) -> Result<Vec<T>, Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_allocation| Error::FallibleAllocation)?;
    if values.capacity() > count {
        return Err(Error::FallibleAllocation);
    }
    Ok(values)
}

fn name_copy(name: &str) -> Result<String, Error> {
    let mut value = String::new();
    value
        .try_reserve_exact(name.len())
        .map_err(|_allocation| Error::FallibleAllocation)?;
    if value.capacity() > name.len() {
        return Err(Error::FallibleAllocation);
    }
    value.push_str(name);
    Ok(value)
}

pub(super) fn binding(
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

pub(super) fn record_local(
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

pub(super) fn copy_frame(input: &[BindingV1]) -> Result<Vec<BindingV1>, Error> {
    let mut frame = slots(input.len())?;
    for value in input {
        frame.push(copy_binding(value)?);
    }
    Ok(frame)
}

impl<G: ModuleGraphViewV1> Binder<G> {
    pub(super) fn resolve_grouped_files_with_request_owner_v3(
        &mut self,
        input: GroupedFilesQueryV3<'_>,
        root: &FrontendRequestMaterializationRootV3<'_>,
        source_id: SourceIdV2,
        source: &str,
    ) -> Result<(), Error> {
        if !self.declarations.is_empty()
            || self.graph.has_imported_name_v3(&input.source_alias.name) != Some(false)
        {
            return Err(Error::UnsupportedShape);
        }
        let (references, candidates, bytes) = demand(&input)?;
        let permit = root
            .reserve_v3(source_id, source, bytes)
            .map_err(Error::Storage)?;
        let mut resolutions = slots(references)?;
        let mut partition_candidates = slots(candidates)?;
        let f = binding(
            &input.source_alias.name,
            input.source_alias.span,
            input.scan.id,
            0,
        )?;
        let key = binding(
            &input.group_field.name,
            input.group_field.span,
            input.grouped.id,
            0,
        )?;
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
            project.push(binding(&alias.name, alias.span, input.projected.id, index)?);
            match input.projection_v3(item).ok_or(Error::Phase)? {
                GroupedFilesProjectionV3::Key => record_local(&mut resolutions, &item.value, &key)?,
                GroupedFilesProjectionV3::Call {
                    partition_base: Some(base),
                    ..
                } => {
                    record_local(&mut resolutions, base, &f)?;
                    let mut call_stack = slots(1)?;
                    call_stack.push(item.value.id);
                    partition_candidates.push(PartitionCandidateV1 {
                        reference: base.id,
                        group: input.grouped.id,
                        binding: copy_binding(&f)?,
                        call_stack,
                        span: base.span,
                    });
                }
                GroupedFilesProjectionV3::Call {
                    partition_base: None,
                    ..
                } => {}
            }
        }
        let sort_binding = project.get(input.sort_index).ok_or(Error::Phase)?;
        record_local(&mut resolutions, &input.sort.value, sort_binding)?;
        let scan_frame = copy_frame(std::slice::from_ref(&f))?;
        let group_frame = copy_frame(std::slice::from_ref(&key))?;
        let sort_frame = copy_frame(&project)?;
        let limit_frame = copy_frame(&project)?;
        let mut frames = slots(5)?;
        frames.extend([
            (input.scan.id, scan_frame),
            (input.grouped.id, group_frame),
            (input.projected.id, project),
            (input.ordered.id, sort_frame),
            (input.limited.id, limit_frame),
        ]);
        partition_candidates.sort_unstable_by_key(PartitionCandidateV1::reference);
        self.result.resolutions = resolutions;
        self.result.request_partition_candidates = partition_candidates;
        self.result.request_partition_input = Some((input.grouped.id, [f]));
        self.result.request_relation_outputs = frames;
        self.request_resolution_storage = Some(permit);
        self.request_resolution_complete = true;
        Ok(())
    }
}
