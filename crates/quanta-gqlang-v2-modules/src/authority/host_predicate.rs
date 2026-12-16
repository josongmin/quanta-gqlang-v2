//! Project and validate host predicate proofs in the document catalog session.

use super::{DocumentCatalogPhaseV2, DocumentCatalogValidatorV2};
use crate::catalog::{
    DocumentCatalogReferenceInputV2, ExternalCatalogPayloadV2, ResolvedDocumentCatalogReferenceV2,
    ResolvedHostPredicateProofV2,
};
use crate::graph::NamespaceKindV2;
use crate::ModuleDiagnosticV2;
use quanta_gqlang_v2_hir::CheckedLocatedSpanV2;
use quanta_gqlang_v2_types::{HostCallableNamespaceV2, ResolvedHostPredicateKeyV2};

impl DocumentCatalogValidatorV2<'_> {
    /// Resolve an authored host Predicate through the same catalog session and
    /// project its exact external typed signature into a types-owned callable.
    /// An imported alias retains the underlying CatalogAssetId; a visible
    /// declaration without matching external signature cannot certify a call.
    pub fn resolve_host_predicate_call(
        &mut self,
        input: DocumentCatalogReferenceInputV2,
    ) -> Result<ResolvedHostPredicateProofV2, ModuleDiagnosticV2> {
        if !self.references_are_open() {
            return Err(self.reject_phase());
        }
        if input.expected_kind != NamespaceKindV2::Predicate {
            self.phase = DocumentCatalogPhaseV2::Failed;
            return Err(ModuleDiagnosticV2::new(
                "modules.catalog_reference_kind_mismatch",
                "host callable reference must request Predicate namespace",
                &input.location,
            ));
        }
        let reference = self.resolve_reference(input)?;
        let result = self.project_host_predicate(reference);
        if result.is_err() {
            self.phase = DocumentCatalogPhaseV2::Failed;
        }
        result
    }

    fn project_host_predicate(
        &mut self,
        reference: ResolvedDocumentCatalogReferenceV2,
    ) -> Result<ResolvedHostPredicateProofV2, ModuleDiagnosticV2> {
        self.session.charge_step()?;
        let Some(asset) = self.parts.external_catalog.asset(reference.id()) else {
            return Err(ModuleDiagnosticV2::new(
                "modules.missing_host_predicate_signature",
                "resolved Predicate lacks an exact external signature",
                reference.location(),
            ));
        };
        let ExternalCatalogPayloadV2::Predicate(signature) = asset.payload() else {
            return Err(ModuleDiagnosticV2::new(
                "modules.catalog_reference_kind_mismatch",
                "resolved host asset is not a Predicate signature",
                reference.location(),
            ));
        };
        if signature.callable_kind() != crate::CallableKindV2::Predicate {
            return Err(ModuleDiagnosticV2::new(
                "modules.catalog_payload_kind_mismatch",
                "host Predicate signature has another callable kind",
                reference.location(),
            ));
        }
        let module = reference.id().module_id().as_str();
        let local = reference.id().local_name();
        self.session.charge_string(module)?;
        self.session.charge_string(local)?;
        let encoded_len = ResolvedHostPredicateKeyV2::checked_canonical_len(
            module,
            HostCallableNamespaceV2::Predicate,
            local,
        )
        .map_err(|error| {
            ModuleDiagnosticV2::new(
                "modules.invalid_host_predicate_key",
                error.to_string(),
                reference.location(),
            )
        })?;
        self.session.charge_bytes(encoded_len)?;
        let key = ResolvedHostPredicateKeyV2::try_from_catalog_parts(
            module,
            HostCallableNamespaceV2::Predicate,
            local,
            encoded_len,
        )
        .map_err(|error| {
            ModuleDiagnosticV2::new(
                "modules.invalid_host_predicate_key",
                error.to_string(),
                reference.location(),
            )
        })?;
        let callable = signature.try_as_resolved_host_predicate(key, reference.location())?;
        Ok(ResolvedHostPredicateProofV2::new(
            reference,
            signature.clone(),
            callable,
        ))
    }

    /// Recheck a retained proof at semantic assembly against this exact
    /// validator session, checked call location and types-owned call target.
    pub fn validate_host_predicate_proof(
        &mut self,
        proof: &ResolvedHostPredicateProofV2,
        expected_key: &ResolvedHostPredicateKeyV2,
        expected_location: &CheckedLocatedSpanV2,
    ) -> Result<(), ModuleDiagnosticV2> {
        if !self.references_are_open() {
            return Err(self.reject_phase());
        }
        self.session.charge_step()?;
        if !proof.belongs_to(&self.session_key)
            || expected_location.registry_identity()
                != &self.extended_registry.combined().identity()
        {
            self.phase = DocumentCatalogPhaseV2::Failed;
            return Err(ModuleDiagnosticV2::new(
                "modules.source_registry_mismatch",
                "host predicate proof belongs to another document session",
                expected_location,
            ));
        }
        if proof.location() != expected_location || proof.key() != expected_key {
            self.phase = DocumentCatalogPhaseV2::Failed;
            return Err(ModuleDiagnosticV2::new(
                "modules.host_predicate_proof_mismatch",
                "host predicate call identity or location was transplanted",
                expected_location,
            ));
        }
        let exact = self
            .parts
            .external_catalog
            .asset(proof.id())
            .and_then(|asset| {
                if let ExternalCatalogPayloadV2::Predicate(signature) = asset.payload() {
                    Some(signature)
                } else {
                    None
                }
            });
        if exact != Some(proof.signature()) {
            self.phase = DocumentCatalogPhaseV2::Failed;
            return Err(ModuleDiagnosticV2::new(
                "modules.host_predicate_proof_mismatch",
                "host predicate proof no longer matches exact catalog signature",
                expected_location,
            ));
        }
        Ok(())
    }
}
