//! Bounded Binder for the ordered Host selector request.

use super::grouped::{binding, copy_frame, name_bytes, record_local, slots};
use super::{
    Binder, BinderDeclarationRequestErrorV3 as Error, BindingV1,
    FrontendRequestMaterializationRootV3, HirNodeIdV1, ModuleGraphViewV1, ResolutionV1, SourceIdV2,
};
use quanta_gqlang_v2_hir::OrderedHostFilterQueryV3;
use std::mem::size_of;

fn demand(input: &OrderedHostFilterQueryV3<'_>) -> Result<(usize, usize), Error> {
    let references = input
        .projections
        .len()
        .checked_add(3)
        .ok_or(Error::DemandOverflow)?;
    let mut bytes = references
        .checked_mul(size_of::<ResolutionV1>())
        .and_then(|bytes| bytes.checked_add(5 * size_of::<(HirNodeIdV1, Vec<BindingV1>)>()))
        .and_then(|bytes| bytes.checked_add(2 * size_of::<BindingV1>()))
        .ok_or(Error::DemandOverflow)?;
    // Local scan binding, two scan/filter frame copies, and two name
    // payloads per resolve for each comparison and projection base.
    let alias_copies = references
        .checked_mul(2)
        .and_then(|copies| copies.checked_add(1))
        .ok_or(Error::DemandOverflow)?;
    bytes = bytes
        .checked_add(name_bytes(&input.alias.name, alias_copies)?)
        .ok_or(Error::DemandOverflow)?;
    for item in input.projections {
        let (_, _, name) = input.projection_v3(item).ok_or(Error::UnsupportedShape)?;
        let names = name_bytes(name, 3)?;
        bytes = bytes
            .checked_add(names)
            .and_then(|bytes| bytes.checked_add(3 * size_of::<BindingV1>() + size_of::<&str>()))
            .ok_or(Error::DemandOverflow)?;
    }
    let sort = input
        .projections
        .get(input.sort_index)
        .ok_or(Error::Phase)?;
    let (_, _, name) = input.projection_v3(sort).ok_or(Error::Phase)?;
    bytes = bytes
        .checked_add(name_bytes(name, 2)?)
        .ok_or(Error::DemandOverflow)?;
    Ok((references, bytes))
}

impl<G: ModuleGraphViewV1> Binder<G> {
    pub(super) fn resolve_ordered_host_filter_v3(
        &mut self,
        input: OrderedHostFilterQueryV3<'_>,
        root: &FrontendRequestMaterializationRootV3<'_>,
        source_id: SourceIdV2,
        source: &str,
    ) -> Result<(), Error> {
        if !self.declarations.is_empty() {
            return Err(Error::UnsupportedShape);
        }
        let (references, bytes) = demand(&input)?;
        let permit = root
            .reserve_v3(source_id, source, bytes)
            .map_err(Error::Storage)?;
        let mut names = slots(input.projections.len())?;
        for item in input.projections {
            names.push(input.projection_v3(item).ok_or(Error::Phase)?.2);
        }
        names.sort_unstable();
        if names
            .windows(2)
            .any(|pair| matches!(pair, [left, right] if left == right))
        {
            return Err(Error::UnsupportedShape);
        }
        drop(names);
        let mut resolved = slots(references)?;
        let alias = binding(&input.alias.name, input.alias.span, input.scan.id, 0)?;
        for comparison in &input.comparisons {
            record_local(&mut resolved, comparison.base, &alias)?;
        }
        let mut project = slots(input.projections.len())?;
        for (index, item) in input.projections.iter().enumerate() {
            let (base, field, name) = input.projection_v3(item).ok_or(Error::Phase)?;
            record_local(&mut resolved, base, &alias)?;
            let span = item.alias.as_ref().map_or(field.span, |alias| alias.span);
            project.push(binding(name, span, input.projected.id, index)?);
        }
        let sort_binding = project.get(input.sort_index).ok_or(Error::Phase)?;
        record_local(&mut resolved, &input.sort.value, sort_binding)?;
        let scan = copy_frame(std::slice::from_ref(&alias))?;
        let filtered = copy_frame(std::slice::from_ref(&alias))?;
        let ordered = copy_frame(&project)?;
        let limited = copy_frame(&project)?;
        let mut frames = slots(5)?;
        frames.extend([
            (input.scan.id, scan),
            (input.filtered.id, filtered),
            (input.projected.id, project),
            (input.ordered.id, ordered),
            (input.limited.id, limited),
        ]);
        self.result.resolutions = resolved;
        self.result.request_relation_outputs = frames;
        self.request_resolution_storage = Some(permit);
        self.request_resolution_complete = true;
        Ok(())
    }
}
