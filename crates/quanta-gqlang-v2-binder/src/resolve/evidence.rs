//! Immutable Binder observations with no ownership transfer.

use super::{
    BindResultV1, BindingV1, HirNodeIdV1, PartitionCandidateV1, ResolutionV1, ResolvedTargetV1,
    SpanV1,
};

/// Borrowed Binder evidence for Type input collection. Implementations expose
/// lookup results only; they do not issue source or request authority. A Type
/// request must consume and retain the concrete admitted owner separately.
pub trait BinderEvidenceReaderV3 {
    fn resolution_of(&self, reference: HirNodeIdV1) -> Option<&ResolutionV1>;
    fn target_of(&self, reference: HirNodeIdV1) -> Option<&ResolvedTargetV1>;
    fn target_of_use(
        &self,
        reference: HirNodeIdV1,
        span: SpanV1,
        name: &str,
    ) -> Option<&ResolvedTargetV1>;
    fn relation_output(&self, relation: HirNodeIdV1) -> Option<&[BindingV1]>;
    fn partition_input(&self, group: HirNodeIdV1) -> Option<&[BindingV1]>;
    /// No result grants authority until ownership and overload are checked.
    fn partition_candidate(&self, _reference: HirNodeIdV1) -> Option<&PartitionCandidateV1> {
        None
    }
    fn composition_binding(&self, owner: HirNodeIdV1, ordinal: usize) -> Option<&BindingV1>;
    fn has_capture_set(&self, relation_exists: HirNodeIdV1) -> bool;
    fn capture_edges(&self, relation_exists: HirNodeIdV1) -> &[(HirNodeIdV1, HirNodeIdV1, usize)];
}

impl BinderEvidenceReaderV3 for BindResultV1 {
    fn resolution_of(&self, reference: HirNodeIdV1) -> Option<&ResolutionV1> {
        self.resolutions()
            .iter()
            .find(|entry| entry.reference == reference)
    }
    fn target_of(&self, reference: HirNodeIdV1) -> Option<&ResolvedTargetV1> {
        BindResultV1::target_of(self, reference)
    }

    fn target_of_use(
        &self,
        reference: HirNodeIdV1,
        span: SpanV1,
        name: &str,
    ) -> Option<&ResolvedTargetV1> {
        BindResultV1::target_of_use(self, reference, span, name)
    }

    fn relation_output(&self, relation: HirNodeIdV1) -> Option<&[BindingV1]> {
        BindResultV1::relation_output(self, relation)
    }

    fn partition_input(&self, group: HirNodeIdV1) -> Option<&[BindingV1]> {
        BindResultV1::partition_input(self, group)
    }

    fn partition_candidate(&self, reference: HirNodeIdV1) -> Option<&PartitionCandidateV1> {
        BindResultV1::partition_candidate(self, reference)
    }

    fn composition_binding(&self, owner: HirNodeIdV1, ordinal: usize) -> Option<&BindingV1> {
        BindResultV1::composition_binding(self, owner, ordinal)
    }

    fn has_capture_set(&self, relation_exists: HirNodeIdV1) -> bool {
        BindResultV1::has_capture_set(self, relation_exists)
    }

    fn capture_edges(&self, relation_exists: HirNodeIdV1) -> &[(HirNodeIdV1, HirNodeIdV1, usize)] {
        BindResultV1::capture_edges(self, relation_exists)
    }
}

impl BindResultV1 {
    /// Look up the first resolved target in traversal order for a node id.
    #[must_use]
    pub fn target_of(&self, reference: HirNodeIdV1) -> Option<&ResolvedTargetV1> {
        if !self.resolution_use_order.is_empty() {
            let start = self.resolution_use_order.partition_point(|&index| {
                self.resolutions
                    .get(index)
                    .is_some_and(|resolution| resolution.reference < reference)
            });
            let first = self
                .resolution_use_order
                .iter()
                .skip(start)
                .copied()
                .take_while(|&index| {
                    self.resolutions
                        .get(index)
                        .is_some_and(|resolution| resolution.reference == reference)
                })
                .min()?;
            return self
                .resolutions
                .get(first)
                .map(|resolution| &resolution.target);
        }
        self.resolutions
            .iter()
            .find(|r| r.reference == reference)
            .map(|r| &r.target)
    }

    /// Resolve one authored use exactly. Graph/CHECK references can share an
    /// enclosing HIR node ID, so callers of those families must not use
    /// [`Self::target_of`]. Duplicate exact keys fail closed.
    #[must_use]
    pub fn target_of_use(
        &self,
        reference: HirNodeIdV1,
        span: SpanV1,
        name: &str,
    ) -> Option<&ResolvedTargetV1> {
        if !self.is_ok() {
            return None;
        }
        let key = (reference, span.start, span.end, name);
        if !self.resolution_use_order.is_empty() {
            let position = self
                .resolution_use_order
                .binary_search_by_key(&Some(key), |&index| {
                    self.resolutions.get(index).map(ResolutionV1::use_key)
                })
                .ok()?;
            return self
                .resolution_use_order
                .get(position)
                .and_then(|&index| self.resolutions.get(index))
                .map(|resolution| &resolution.target);
        }
        let mut matches = self
            .resolutions
            .iter()
            .filter(|resolution| resolution.use_key() == key);
        let first = matches.next()?;
        matches.next().is_none().then_some(&first.target)
    }
}
