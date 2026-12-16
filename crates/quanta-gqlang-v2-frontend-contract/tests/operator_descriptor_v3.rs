#![expect(
    clippy::expect_used,
    reason = "independent canonical descriptor assertions"
)]

use quanta_gqlang_v2_frontend_contract::{
    execution_operator_descriptor_v3, ExecutionOperatorKindV3 as Kind,
    ExecutionScalarTypeV3 as Scalar, ExecutionValueTypeV3 as Value,
};

#[test]
fn canonical_operator_descriptors_expose_semantics_and_exact_domains() {
    let cases = [
        (1, Kind::UnaryNegate, "-", vec![Scalar::Int], Scalar::Int),
        (4, Kind::UnaryPositive, "+", vec![Scalar::Int], Scalar::Int),
        (7, Kind::Not, "not", vec![Scalar::Bool], Scalar::Bool),
        (101, Kind::Add, "+", vec![Scalar::Int; 2], Scalar::Int),
        (102, Kind::Subtract, "-", vec![Scalar::Int; 2], Scalar::Int),
        (103, Kind::Multiply, "*", vec![Scalar::Int; 2], Scalar::Int),
        (104, Kind::Divide, "/", vec![Scalar::Int; 2], Scalar::Int),
        (105, Kind::Remainder, "%", vec![Scalar::Int; 2], Scalar::Int),
        (
            115,
            Kind::And,
            "and",
            vec![Scalar::Bool, Scalar::Bool],
            Scalar::Bool,
        ),
        (
            116,
            Kind::Or,
            "or",
            vec![Scalar::Bool, Scalar::Bool],
            Scalar::Bool,
        ),
        (
            117,
            Kind::Xor,
            "xor",
            vec![Scalar::Bool, Scalar::Bool],
            Scalar::Bool,
        ),
        (
            118,
            Kind::Concat,
            "++",
            vec![Scalar::String; 2],
            Scalar::String,
        ),
        (
            303,
            Kind::Equal,
            "=",
            vec![Scalar::String, Scalar::String],
            Scalar::Bool,
        ),
        (
            327,
            Kind::NotEqual,
            "!=",
            vec![Scalar::RepoPath, Scalar::RepoPath],
            Scalar::Bool,
        ),
        (
            202,
            Kind::Less,
            "<",
            vec![Scalar::String, Scalar::String],
            Scalar::Bool,
        ),
        (
            212,
            Kind::LessEqual,
            "<=",
            vec![Scalar::String; 2],
            Scalar::Bool,
        ),
        (
            222,
            Kind::Greater,
            ">",
            vec![Scalar::String; 2],
            Scalar::Bool,
        ),
        (
            232,
            Kind::GreaterEqual,
            ">=",
            vec![Scalar::String, Scalar::String],
            Scalar::Bool,
        ),
    ];
    for (id, kind, symbol, operands, result) in cases {
        let descriptor = execution_operator_descriptor_v3(id)
            .expect("canonical registry")
            .expect("canonical overload");
        assert_eq!(descriptor.kind(), kind);
        assert_eq!(descriptor.kind().symbol(), symbol);
        assert_eq!(
            descriptor.operand_types(),
            operands.into_iter().map(Value::Scalar).collect::<Vec<_>>()
        );
        assert_eq!(descriptor.result_type(), &Value::Scalar(result));
        assert_eq!(
            execution_operator_descriptor_v3(id).expect("repeat lookup"),
            Some(descriptor)
        );
    }
}

#[test]
fn unissued_operator_ids_do_not_gain_descriptors() {
    for id in [0, 8, 119, 204, 313, 333, u32::MAX] {
        assert_eq!(execution_operator_descriptor_v3(id), Ok(None));
    }
}
