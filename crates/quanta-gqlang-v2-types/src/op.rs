use crate::{
    AggregationClassV1, CostClassV1, DeterminismV1, ExpressionEffectsV2, MonotonicityV1, PurityV1,
    TypeDiagnosticV2, ValueTypeV1,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Cached lookup in the canonical closed registry used by type checking.
pub fn operator_descriptor_v2(
    raw_id: u32,
) -> Result<Option<OperatorDescriptorV2>, TypeDiagnosticV2> {
    static REGISTRY: OnceLock<Result<OperatorRegistryV2, TypeDiagnosticV2>> = OnceLock::new();
    match REGISTRY.get_or_init(OperatorRegistryV2::try_closed) {
        Ok(registry) => Ok(registry.descriptor(raw_id)),
        Err(error) => Err(error.clone()),
    }
}

/// Semantic operation stored with each canonical overload, independently of its spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorSemanticKindV2 {
    UnaryNegate,
    UnaryPositive,
    Not,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    And,
    Or,
    Xor,
    Concat,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
}

impl OperatorSemanticKindV2 {
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::UnaryNegate | Self::Subtract => "-",
            Self::UnaryPositive | Self::Add => "+",
            Self::Not => "not",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::And => "and",
            Self::Or => "or",
            Self::Xor => "xor",
            Self::Concat => "++",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::Equal => "=",
            Self::NotEqual => "!=",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorDescriptorV2 {
    kind: OperatorSemanticKindV2,
    operands: Box<[ValueTypeV1]>,
    result: ValueTypeV1,
}

impl OperatorDescriptorV2 {
    #[must_use]
    pub const fn kind(&self) -> OperatorSemanticKindV2 {
        self.kind
    }
    #[must_use]
    pub fn operand_types(&self) -> &[ValueTypeV1] {
        &self.operands
    }
    #[must_use]
    pub const fn result_type(&self) -> &ValueTypeV1 {
        &self.result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperatorIdV2(u32);
impl OperatorIdV2 {
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Stable semantic spelling of every ID admitted by the closed registry.
    #[must_use]
    pub const fn symbol(self) -> Option<&'static str> {
        match self.0 {
            1..=3 | 102 | 107 | 111 => Some("-"),
            4..=6 | 101 | 106 | 110 => Some("+"),
            7 => Some("not"),
            103 | 108 | 112 | 113 => Some("*"),
            104 | 109 | 114 => Some("/"),
            105 => Some("%"),
            115 => Some("and"),
            116 => Some("or"),
            117 => Some("xor"),
            118 => Some("++"),
            200..=203 => Some("<"),
            210..=213 => Some("<="),
            220..=223 => Some(">"),
            230..=233 => Some(">="),
            300..=312 => Some("="),
            320..=332 => Some("!="),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnaryOverloadV1 {
    pub id: OperatorIdV2,
    pub kind: OperatorSemanticKindV2,
    pub operand: ValueTypeV1,
    pub result: ValueTypeV1,
    pub effects: ExpressionEffectsV2,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BinaryOverloadV1 {
    pub id: OperatorIdV2,
    pub kind: OperatorSemanticKindV2,
    pub lhs: ValueTypeV1,
    pub rhs: ValueTypeV1,
    pub result: ValueTypeV1,
    pub effects: ExpressionEffectsV2,
}

#[derive(Clone, Debug)]
pub struct OperatorRegistryV2 {
    unary: BTreeMap<String, Vec<UnaryOverloadV1>>,
    binary: BTreeMap<String, Vec<BinaryOverloadV1>>,
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::items_after_test_module,
    reason = "owner assertions colocated with private registry constructor"
)]
mod tests {
    use super::*;
    #[test]
    fn admitted_comparison_reuses_closed_registry_ids_and_effects() {
        let registry = OperatorRegistryV2::try_closed().expect("closed registry");
        for (symbol, value, expected) in [
            (">", ValueTypeV1::int(), 220),
            ("=", ValueTypeV1::string(), 303),
            ("<", ValueTypeV1::string(), 202),
            ("=", ValueTypeV1::bool(), 300),
            ("<>", ValueTypeV1::bool(), 320),
        ] {
            let admitted = scalar_comparison_overload_v3(symbol, &value, &value)
                .expect("known scalar comparison");
            assert_eq!(admitted.id.raw(), expected);
            let ordinary = registry
                .binary_overloads(symbol)
                .iter()
                .find(|entry| entry.id == admitted.id)
                .expect("same closed entry");
            assert_eq!(&admitted, ordinary);
        }
        assert!(
            scalar_comparison_overload_v3("<", &ValueTypeV1::bool(), &ValueTypeV1::bool())
                .is_none()
        );
        assert!(
            scalar_comparison_overload_v3("=", &ValueTypeV1::int(), &ValueTypeV1::string())
                .is_none()
        );
    }
    #[test]
    fn closed_registry_preserves_complete_operator_surface_and_explicit_ids() {
        let registry = OperatorRegistryV2::try_closed().expect("valid static registry");
        for symbol in [
            "+", "-", "*", "/", "%", "<", "<=", ">", ">=", "=", "!=", "and", "or", "xor", "++",
        ] {
            assert!(
                !registry.binary_overloads(symbol).is_empty(),
                "missing {symbol}"
            );
        }
        assert_eq!(
            registry.binary_overloads("<>"),
            registry.binary_overloads("!="),
            "surface not-equal aliases share the same stable overload identities"
        );
        for symbol in ["+", "-", "not"] {
            assert!(
                !registry.unary_overloads(symbol).is_empty(),
                "missing {symbol}"
            );
        }
        let ids = registry
            .binary
            .values()
            .flatten()
            .map(|entry| entry.id)
            .chain(registry.unary.values().flatten().map(|entry| entry.id))
            .collect::<BTreeSet<_>>();
        let count = registry.binary.values().map(Vec::len).sum::<usize>()
            + registry.unary.values().map(Vec::len).sum::<usize>();
        assert_eq!(count, 67, "the closed operator surface must be pinned");
        assert_eq!(ids.len(), count);
        for (symbol, overloads) in &registry.binary {
            assert!(overloads
                .iter()
                .all(|entry| entry.id.symbol() == Some(symbol.as_str())));
        }
        for (symbol, overloads) in &registry.unary {
            assert!(overloads
                .iter()
                .all(|entry| entry.id.symbol() == Some(symbol.as_str())));
        }
    }
    #[test]
    fn duplicate_id_and_semantic_domain_reject() {
        let one = u(
            1,
            OperatorSemanticKindV2::UnaryNegate,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        );
        let duplicate_id = u(
            1,
            OperatorSemanticKindV2::UnaryPositive,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        );
        assert_eq!(
            OperatorRegistryV2::try_from_entries(vec![one.clone(), duplicate_id], vec![])
                .unwrap_err(),
            TypeDiagnosticV2::RegistryDuplicateId {
                registry: "operator",
                id: 1
            }
        );
        let duplicate_domain = u(
            2,
            OperatorSemanticKindV2::UnaryNegate,
            ValueTypeV1::int(),
            ValueTypeV1::float(),
        );
        assert_eq!(
            OperatorRegistryV2::try_from_entries(vec![one, duplicate_domain], vec![]).unwrap_err(),
            TypeDiagnosticV2::RegistryDuplicateId {
                registry: "operator_signature",
                id: 2
            }
        );
    }

    #[test]
    fn every_operator_id_has_the_pinned_complete_effect_tuple() {
        let registry = OperatorRegistryV2::try_closed().expect("valid static registry");
        assert!(
            !registry.unary.is_empty(),
            "the unary effect matrix must not be vacuous"
        );
        assert!(
            !registry.binary.is_empty(),
            "the binary effect matrix must not be vacuous"
        );
        assert_eq!(
            registry.all_unary_overloads().count() + registry.all_binary_overloads().count(),
            67,
            "every admitted operator overload must be enumerated"
        );
        let scalar = |monotonicity| ExpressionEffectsV2 {
            purity: PurityV1::Pure,
            determinism: DeterminismV1::Deterministic,
            monotonicity,
            aggregation: AggregationClassV1::Scalar,
            cost: CostClassV1::Constant,
        };
        for (symbol, overloads) in &registry.unary {
            let expected = if symbol == "+" {
                scalar(MonotonicityV1::Monotone)
            } else {
                scalar(MonotonicityV1::Antitone)
            };
            assert!(
                overloads
                    .iter()
                    .all(|overload| overload.effects == expected),
                "bad unary effects for {symbol}"
            );
        }
        for (symbol, overloads) in &registry.binary {
            let expected = if matches!(symbol.as_str(), "+" | "and" | "or") {
                scalar(MonotonicityV1::Monotone)
            } else {
                scalar(MonotonicityV1::NonMonotone)
            };
            assert!(
                overloads
                    .iter()
                    .all(|overload| overload.effects == expected),
                "bad binary effects for {symbol}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive operator registry fixture"
    )]
    fn closed_registry_pins_every_operator_operand_and_result_semantics() {
        use crate::ScalarTyV1;
        let registry = OperatorRegistryV2::try_closed().expect("valid static registry");
        let duration = || ValueTypeV1::scalar(ScalarTyV1::Duration);
        let mut unary = registry
            .unary
            .iter()
            .flat_map(|(symbol, overloads)| {
                overloads.iter().map(move |overload| {
                    (
                        overload.id.raw(),
                        symbol.as_str(),
                        overload.operand.clone(),
                        overload.result.clone(),
                    )
                })
            })
            .collect::<Vec<_>>();
        unary.sort_by_key(|entry| entry.0);
        assert_eq!(
            unary,
            vec![
                (1, "-", ValueTypeV1::int(), ValueTypeV1::int()),
                (2, "-", ValueTypeV1::float(), ValueTypeV1::float()),
                (3, "-", duration(), duration()),
                (4, "+", ValueTypeV1::int(), ValueTypeV1::int()),
                (5, "+", ValueTypeV1::float(), ValueTypeV1::float()),
                (6, "+", duration(), duration()),
                (7, "not", ValueTypeV1::bool(), ValueTypeV1::bool()),
            ],
            "every unary operand and result must be pinned by exact id"
        );
        let mut binary = registry
            .binary
            .iter()
            .flat_map(|(symbol, overloads)| {
                overloads.iter().map(move |overload| {
                    (
                        overload.id.raw(),
                        symbol.as_str(),
                        overload.lhs.clone(),
                        overload.rhs.clone(),
                        overload.result.clone(),
                    )
                })
            })
            .collect::<Vec<_>>();
        binary.sort_by_key(|entry| entry.0);
        assert_eq!(
            binary,
            vec![
                (
                    101,
                    "+",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::int()
                ),
                (
                    102,
                    "-",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::int()
                ),
                (
                    103,
                    "*",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::int()
                ),
                (
                    104,
                    "/",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::int()
                ),
                (
                    105,
                    "%",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::int()
                ),
                (
                    106,
                    "+",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::float()
                ),
                (
                    107,
                    "-",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::float()
                ),
                (
                    108,
                    "*",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::float()
                ),
                (
                    109,
                    "/",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::float()
                ),
                (110, "+", duration(), duration(), duration()),
                (111, "-", duration(), duration(), duration()),
                (112, "*", duration(), duration(), duration()),
                (113, "*", duration(), ValueTypeV1::int(), duration()),
                (114, "/", duration(), ValueTypeV1::int(), duration()),
                (
                    115,
                    "and",
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool()
                ),
                (
                    116,
                    "or",
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool()
                ),
                (
                    117,
                    "xor",
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool()
                ),
                (
                    118,
                    "++",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::string()
                ),
                (
                    200,
                    "<",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::bool()
                ),
                (
                    201,
                    "<",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::bool()
                ),
                (
                    202,
                    "<",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::bool()
                ),
                (203, "<", duration(), duration(), ValueTypeV1::bool()),
                (
                    210,
                    "<=",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::bool()
                ),
                (
                    211,
                    "<=",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::bool()
                ),
                (
                    212,
                    "<=",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::bool()
                ),
                (213, "<=", duration(), duration(), ValueTypeV1::bool()),
                (
                    220,
                    ">",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::bool()
                ),
                (
                    221,
                    ">",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::bool()
                ),
                (
                    222,
                    ">",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::bool()
                ),
                (223, ">", duration(), duration(), ValueTypeV1::bool()),
                (
                    230,
                    ">=",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::bool()
                ),
                (
                    231,
                    ">=",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::bool()
                ),
                (
                    232,
                    ">=",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::bool()
                ),
                (233, ">=", duration(), duration(), ValueTypeV1::bool()),
                (
                    300,
                    "=",
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool()
                ),
                (
                    301,
                    "=",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::bool()
                ),
                (
                    302,
                    "=",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::bool()
                ),
                (
                    303,
                    "=",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::bool()
                ),
                (304, "=", duration(), duration(), ValueTypeV1::bool()),
                (
                    305,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::Location),
                    ValueTypeV1::scalar(ScalarTyV1::Location),
                    ValueTypeV1::bool()
                ),
                (
                    306,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::Path),
                    ValueTypeV1::scalar(ScalarTyV1::Path),
                    ValueTypeV1::bool()
                ),
                (
                    307,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::RepoPath),
                    ValueTypeV1::scalar(ScalarTyV1::RepoPath),
                    ValueTypeV1::bool()
                ),
                (
                    308,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::EntityRef),
                    ValueTypeV1::scalar(ScalarTyV1::EntityRef),
                    ValueTypeV1::bool()
                ),
                (
                    309,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::SymbolRef),
                    ValueTypeV1::scalar(ScalarTyV1::SymbolRef),
                    ValueTypeV1::bool()
                ),
                (
                    310,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::RuleRef),
                    ValueTypeV1::scalar(ScalarTyV1::RuleRef),
                    ValueTypeV1::bool()
                ),
                (
                    311,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::SourceScope),
                    ValueTypeV1::scalar(ScalarTyV1::SourceScope),
                    ValueTypeV1::bool()
                ),
                (
                    312,
                    "=",
                    ValueTypeV1::scalar(ScalarTyV1::ProofTree),
                    ValueTypeV1::scalar(ScalarTyV1::ProofTree),
                    ValueTypeV1::bool()
                ),
                (
                    320,
                    "!=",
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool(),
                    ValueTypeV1::bool()
                ),
                (
                    321,
                    "!=",
                    ValueTypeV1::int(),
                    ValueTypeV1::int(),
                    ValueTypeV1::bool()
                ),
                (
                    322,
                    "!=",
                    ValueTypeV1::float(),
                    ValueTypeV1::float(),
                    ValueTypeV1::bool()
                ),
                (
                    323,
                    "!=",
                    ValueTypeV1::string(),
                    ValueTypeV1::string(),
                    ValueTypeV1::bool()
                ),
                (324, "!=", duration(), duration(), ValueTypeV1::bool()),
                (
                    325,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::Location),
                    ValueTypeV1::scalar(ScalarTyV1::Location),
                    ValueTypeV1::bool()
                ),
                (
                    326,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::Path),
                    ValueTypeV1::scalar(ScalarTyV1::Path),
                    ValueTypeV1::bool()
                ),
                (
                    327,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::RepoPath),
                    ValueTypeV1::scalar(ScalarTyV1::RepoPath),
                    ValueTypeV1::bool()
                ),
                (
                    328,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::EntityRef),
                    ValueTypeV1::scalar(ScalarTyV1::EntityRef),
                    ValueTypeV1::bool()
                ),
                (
                    329,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::SymbolRef),
                    ValueTypeV1::scalar(ScalarTyV1::SymbolRef),
                    ValueTypeV1::bool()
                ),
                (
                    330,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::RuleRef),
                    ValueTypeV1::scalar(ScalarTyV1::RuleRef),
                    ValueTypeV1::bool()
                ),
                (
                    331,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::SourceScope),
                    ValueTypeV1::scalar(ScalarTyV1::SourceScope),
                    ValueTypeV1::bool()
                ),
                (
                    332,
                    "!=",
                    ValueTypeV1::scalar(ScalarTyV1::ProofTree),
                    ValueTypeV1::scalar(ScalarTyV1::ProofTree),
                    ValueTypeV1::bool()
                ),
            ],
            "every binary lhs, rhs, and result must be pinned by exact id"
        );
    }
}

impl OperatorRegistryV2 {
    /// Resolve a canonical ID through the same entries used by type checking.
    #[must_use]
    pub fn descriptor(&self, raw_id: u32) -> Option<OperatorDescriptorV2> {
        if let Some(entry) = self
            .all_unary_overloads()
            .find(|entry| entry.id.raw() == raw_id)
        {
            return Some(OperatorDescriptorV2 {
                kind: entry.kind,
                operands: Box::new([entry.operand.clone()]),
                result: entry.result.clone(),
            });
        }
        self.all_binary_overloads()
            .find(|entry| entry.id.raw() == raw_id)
            .map(|entry| OperatorDescriptorV2 {
                kind: entry.kind,
                operands: Box::new([entry.lhs.clone(), entry.rhs.clone()]),
                result: entry.result.clone(),
            })
    }

    pub(crate) fn all_unary_overloads(&self) -> impl Iterator<Item = &UnaryOverloadV1> {
        self.unary.values().flatten()
    }

    pub(crate) fn all_binary_overloads(&self) -> impl Iterator<Item = &BinaryOverloadV1> {
        self.binary.values().flatten()
    }
    fn try_from_entries(
        unary: Vec<(String, UnaryOverloadV1)>,
        binary: Vec<(String, BinaryOverloadV1)>,
    ) -> Result<Self, TypeDiagnosticV2> {
        let mut ids = BTreeSet::new();
        let mut unary_semantics: Vec<(String, ValueTypeV1)> = Vec::new();
        let mut binary_semantics: Vec<(String, ValueTypeV1, ValueTypeV1)> = Vec::new();
        let mut unary_map: BTreeMap<String, Vec<UnaryOverloadV1>> = BTreeMap::new();
        let mut binary_map: BTreeMap<String, Vec<BinaryOverloadV1>> = BTreeMap::new();
        for (symbol, overload) in unary {
            if !ids.insert(overload.id) {
                return Err(TypeDiagnosticV2::RegistryDuplicateId {
                    registry: "operator",
                    id: overload.id.raw(),
                });
            }
            let semantic = (symbol.clone(), overload.operand.clone());
            if unary_semantics.contains(&semantic) {
                return Err(TypeDiagnosticV2::RegistryDuplicateId {
                    registry: "operator_signature",
                    id: overload.id.raw(),
                });
            }
            unary_semantics.push(semantic);
            unary_map.entry(symbol).or_default().push(overload);
        }
        for (symbol, overload) in binary {
            if !ids.insert(overload.id) {
                return Err(TypeDiagnosticV2::RegistryDuplicateId {
                    registry: "operator",
                    id: overload.id.raw(),
                });
            }
            let semantic = (symbol.clone(), overload.lhs.clone(), overload.rhs.clone());
            if binary_semantics.contains(&semantic) {
                return Err(TypeDiagnosticV2::RegistryDuplicateId {
                    registry: "operator_signature",
                    id: overload.id.raw(),
                });
            }
            binary_semantics.push(semantic);
            binary_map.entry(symbol).or_default().push(overload);
        }
        Ok(Self {
            unary: unary_map,
            binary: binary_map,
        })
    }

    pub fn try_closed() -> Result<Self, TypeDiagnosticV2> {
        let unary = closed_unary_entries();
        let mut binary = closed_scalar_binary_entries();
        append_comparison_entries(&mut binary);
        append_equality_entries(&mut binary);
        Self::try_from_entries(unary, binary)
    }
    #[must_use]
    pub(crate) fn unary_overloads(&self, symbol: &str) -> &[UnaryOverloadV1] {
        self.unary.get(symbol).map_or(&[], Vec::as_slice)
    }
    #[must_use]
    pub(crate) fn binary_overloads(&self, symbol: &str) -> &[BinaryOverloadV1] {
        // The surface grammar admits SQL's `<>` alongside `!=`. Both spellings
        // denote the same closed operator IDs; aliasing at lookup avoids a
        // duplicate overload table or a second semantic identity.
        let canonical = if symbol == "<>" { "!=" } else { symbol };
        self.binary.get(canonical).map_or(&[], Vec::as_slice)
    }
}

fn closed_unary_entries() -> Vec<(String, UnaryOverloadV1)> {
    use crate::ScalarTyV1;
    let duration = || ValueTypeV1::scalar(ScalarTyV1::Duration);
    let unary = vec![
        u(
            1,
            OperatorSemanticKindV2::UnaryNegate,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        u(
            2,
            OperatorSemanticKindV2::UnaryNegate,
            ValueTypeV1::float(),
            ValueTypeV1::float(),
        ),
        u(
            3,
            OperatorSemanticKindV2::UnaryNegate,
            duration(),
            duration(),
        ),
        u(
            4,
            OperatorSemanticKindV2::UnaryPositive,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        u(
            5,
            OperatorSemanticKindV2::UnaryPositive,
            ValueTypeV1::float(),
            ValueTypeV1::float(),
        ),
        u(
            6,
            OperatorSemanticKindV2::UnaryPositive,
            duration(),
            duration(),
        ),
        u(
            7,
            OperatorSemanticKindV2::Not,
            ValueTypeV1::bool(),
            ValueTypeV1::bool(),
        ),
    ];
    unary
}

fn closed_scalar_binary_entries() -> Vec<(String, BinaryOverloadV1)> {
    use crate::ScalarTyV1;
    let duration = || ValueTypeV1::scalar(ScalarTyV1::Duration);
    let binary = vec![
        b(
            101,
            OperatorSemanticKindV2::Add,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        b(
            102,
            OperatorSemanticKindV2::Subtract,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        b(
            103,
            OperatorSemanticKindV2::Multiply,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        b(
            104,
            OperatorSemanticKindV2::Divide,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        b(
            105,
            OperatorSemanticKindV2::Remainder,
            ValueTypeV1::int(),
            ValueTypeV1::int(),
            ValueTypeV1::int(),
        ),
        b(
            106,
            OperatorSemanticKindV2::Add,
            ValueTypeV1::float(),
            ValueTypeV1::float(),
            ValueTypeV1::float(),
        ),
        b(
            107,
            OperatorSemanticKindV2::Subtract,
            ValueTypeV1::float(),
            ValueTypeV1::float(),
            ValueTypeV1::float(),
        ),
        b(
            108,
            OperatorSemanticKindV2::Multiply,
            ValueTypeV1::float(),
            ValueTypeV1::float(),
            ValueTypeV1::float(),
        ),
        b(
            109,
            OperatorSemanticKindV2::Divide,
            ValueTypeV1::float(),
            ValueTypeV1::float(),
            ValueTypeV1::float(),
        ),
        b(
            110,
            OperatorSemanticKindV2::Add,
            duration(),
            duration(),
            duration(),
        ),
        b(
            111,
            OperatorSemanticKindV2::Subtract,
            duration(),
            duration(),
            duration(),
        ),
        b(
            112,
            OperatorSemanticKindV2::Multiply,
            duration(),
            duration(),
            duration(),
        ),
        b(
            113,
            OperatorSemanticKindV2::Multiply,
            duration(),
            ValueTypeV1::int(),
            duration(),
        ),
        b(
            114,
            OperatorSemanticKindV2::Divide,
            duration(),
            ValueTypeV1::int(),
            duration(),
        ),
        ("and".to_owned(), bool_and_overload_v3()),
        b(
            116,
            OperatorSemanticKindV2::Or,
            ValueTypeV1::bool(),
            ValueTypeV1::bool(),
            ValueTypeV1::bool(),
        ),
        b(
            117,
            OperatorSemanticKindV2::Xor,
            ValueTypeV1::bool(),
            ValueTypeV1::bool(),
            ValueTypeV1::bool(),
        ),
        b(
            118,
            OperatorSemanticKindV2::Concat,
            ValueTypeV1::string(),
            ValueTypeV1::string(),
            ValueTypeV1::string(),
        ),
    ];
    binary
}

const ORDERED_COMPARISONS: [(OperatorSemanticKindV2, u32); 4] = [
    (OperatorSemanticKindV2::Less, 200),
    (OperatorSemanticKindV2::LessEqual, 210),
    (OperatorSemanticKindV2::Greater, 220),
    (OperatorSemanticKindV2::GreaterEqual, 230),
];
const EQUALITY_COMPARISONS: [(OperatorSemanticKindV2, u32); 2] = [
    (OperatorSemanticKindV2::Equal, 300),
    (OperatorSemanticKindV2::NotEqual, 320),
];
const ORDERED_SCALARS: [crate::ScalarTyV1; 4] = [
    crate::ScalarTyV1::Int,
    crate::ScalarTyV1::Float,
    crate::ScalarTyV1::String,
    crate::ScalarTyV1::Duration,
];
const EQUALITY_SCALARS: [crate::ScalarTyV1; 13] = [
    crate::ScalarTyV1::Bool,
    crate::ScalarTyV1::Int,
    crate::ScalarTyV1::Float,
    crate::ScalarTyV1::String,
    crate::ScalarTyV1::Duration,
    crate::ScalarTyV1::Location,
    crate::ScalarTyV1::Path,
    crate::ScalarTyV1::RepoPath,
    crate::ScalarTyV1::EntityRef,
    crate::ScalarTyV1::SymbolRef,
    crate::ScalarTyV1::RuleRef,
    crate::ScalarTyV1::SourceScope,
    crate::ScalarTyV1::ProofTree,
];

fn boolean_result_entry(
    kind: OperatorSemanticKindV2,
    raw_id: u32,
    operand: ValueTypeV1,
) -> BinaryOverloadV1 {
    BinaryOverloadV1 {
        id: OperatorIdV2(raw_id),
        kind,
        lhs: operand.clone(),
        rhs: operand,
        result: ValueTypeV1::bool(),
        effects: operator_effects(kind),
    }
}

pub(crate) fn bool_and_overload_v3() -> BinaryOverloadV1 {
    boolean_result_entry(OperatorSemanticKindV2::And, 115, ValueTypeV1::bool())
}

fn append_comparison_entries(binary: &mut Vec<(String, BinaryOverloadV1)>) {
    for (kind, base) in ORDERED_COMPARISONS {
        for (scalar, ordinal) in ORDERED_SCALARS.iter().cloned().zip(0_u32..) {
            binary.push((
                kind.symbol().to_owned(),
                boolean_result_entry(kind, base + ordinal, ValueTypeV1::scalar(scalar)),
            ));
        }
    }
}

fn append_equality_entries(binary: &mut Vec<(String, BinaryOverloadV1)>) {
    for (scalar, ordinal) in EQUALITY_SCALARS.iter().cloned().zip(0_u32..) {
        for (kind, base) in EQUALITY_COMPARISONS {
            binary.push((
                kind.symbol().to_owned(),
                boolean_result_entry(kind, base + ordinal, ValueTypeV1::scalar(scalar.clone())),
            ));
        }
    }
}

/// Reuse the closed registry's exact comparison entries without allocating a
/// second registry for an admitted scalar predicate.
pub(crate) fn scalar_comparison_overload_v3(
    symbol: &str,
    lhs: &ValueTypeV1,
    rhs: &ValueTypeV1,
) -> Option<BinaryOverloadV1> {
    let scalar = lhs.as_type().as_scalar()?;
    if rhs.as_type().as_scalar()? != scalar {
        return None;
    }
    for (kind, base) in ORDERED_COMPARISONS {
        if symbol == kind.symbol() {
            let (_, ordinal) = ORDERED_SCALARS
                .iter()
                .zip(0_u32..)
                .find(|(candidate, _)| *candidate == scalar)?;
            return Some(boolean_result_entry(kind, base + ordinal, lhs.clone()));
        }
    }
    for (kind, base) in EQUALITY_COMPARISONS {
        if symbol == kind.symbol() || (symbol == "<>" && kind == OperatorSemanticKindV2::NotEqual) {
            let (_, ordinal) = EQUALITY_SCALARS
                .iter()
                .zip(0_u32..)
                .find(|(candidate, _)| *candidate == scalar)?;
            return Some(boolean_result_entry(kind, base + ordinal, lhs.clone()));
        }
    }
    None
}

fn u(
    id: u32,
    kind: OperatorSemanticKindV2,
    operand: ValueTypeV1,
    result: ValueTypeV1,
) -> (String, UnaryOverloadV1) {
    (
        kind.symbol().to_owned(),
        UnaryOverloadV1 {
            id: OperatorIdV2(id),
            kind,
            operand,
            result,
            effects: operator_effects(kind),
        },
    )
}
fn b(
    id: u32,
    kind: OperatorSemanticKindV2,
    lhs: ValueTypeV1,
    rhs: ValueTypeV1,
    result: ValueTypeV1,
) -> (String, BinaryOverloadV1) {
    (
        kind.symbol().to_owned(),
        BinaryOverloadV1 {
            id: OperatorIdV2(id),
            kind,
            lhs,
            rhs,
            result,
            effects: operator_effects(kind),
        },
    )
}

fn operator_effects(kind: OperatorSemanticKindV2) -> ExpressionEffectsV2 {
    let monotonicity = match kind {
        OperatorSemanticKindV2::UnaryNegate | OperatorSemanticKindV2::Not => {
            MonotonicityV1::Antitone
        }
        OperatorSemanticKindV2::UnaryPositive
        | OperatorSemanticKindV2::Add
        | OperatorSemanticKindV2::And
        | OperatorSemanticKindV2::Or => MonotonicityV1::Monotone,
        OperatorSemanticKindV2::Subtract
        | OperatorSemanticKindV2::Multiply
        | OperatorSemanticKindV2::Divide
        | OperatorSemanticKindV2::Remainder
        | OperatorSemanticKindV2::Xor
        | OperatorSemanticKindV2::Concat
        | OperatorSemanticKindV2::Less
        | OperatorSemanticKindV2::LessEqual
        | OperatorSemanticKindV2::Greater
        | OperatorSemanticKindV2::GreaterEqual
        | OperatorSemanticKindV2::Equal
        | OperatorSemanticKindV2::NotEqual => MonotonicityV1::NonMonotone,
    };
    ExpressionEffectsV2 {
        purity: PurityV1::Pure,
        determinism: DeterminismV1::Deterministic,
        monotonicity,
        aggregation: AggregationClassV1::Scalar,
        cost: CostClassV1::Constant,
    }
}
