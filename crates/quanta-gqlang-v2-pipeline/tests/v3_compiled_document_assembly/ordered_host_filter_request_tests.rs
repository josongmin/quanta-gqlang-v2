use super::scalar_request_tests::new_sink;
use super::*;
use quanta_gqlang_v2_execution_contract::{
    ExecutionExpressionShapeReadV3, ExecutionLiteralReadV3, ExecutionSortDirectionV3,
    ExecutionValueTypeShapeReadV3,
};
use quanta_gqlang_v2_pipeline::compile_scalar_source_with_request_owner_v3;
use quanta_gqlang_v2_sema::{FrontendRelationCardinalityV2, FrontendRelationFieldInputV2};
use quanta_gqlang_v2_surface::FrontendRequestMaterializationRootV3;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const QUERY: &str = concat!(
    "from calls_rows r | where r.named_symbol = \"duplicate\" and r.callee_name > \"helper\" ",
    "| project r.source_id as source_id, r.callee_name as callee_name, r.line as line ",
    "| order by callee_name desc | limit 1",
);

fn calls_authority() -> ClosedFrontendAuthorityV2 {
    let location = FrontendAuthorityLocationV2 {
        source_id: HOST_SOURCE,
        start: 0,
        end: 1,
    };
    let mut builder = quanta_gqlang_v2_pipeline::ClosedFrontendAuthorityBuilderV2::try_new(
        FrontendBudgetV2::standard_v2().expect("standard budget"),
        vec![FrontendAuthoritySourceV2 {
            source_id: HOST_SOURCE,
            source_len: 64,
        }],
        "app".to_owned(),
        location,
        FrontendLanguageVersionV2 {
            major: 1,
            minor: 0,
            patch: 0,
        },
    )
    .expect("closed Host builder");
    let names = [
        ("named_symbol", FrontendScalarTypeV2::String, false, false),
        ("source_id", FrontendScalarTypeV2::String, false, false),
        ("callee_name", FrontendScalarTypeV2::String, false, false),
        ("line", FrontendScalarTypeV2::Int, false, false),
        ("note", FrontendScalarTypeV2::String, true, false),
        ("labels", FrontendScalarTypeV2::String, false, true),
    ];
    builder.add_relation(FrontendRelationInputV2 {
        authority: FrontendRelationAuthorityV2::Host,
        provenance_namespace: "semantic_relation".to_owned(),
        qualified_name: "semantic_relation::calls_rows".to_owned(),
        lookup_name: "calls_rows".to_owned(),
        fields: names
            .into_iter()
            .map(
                |(name, scalar_type, optional, sequence)| FrontendRelationFieldInputV2 {
                    name: name.to_owned(),
                    scalar_type,
                    sequence,
                    optional,
                    location,
                },
            )
            .collect(),
        cardinality: FrontendRelationCardinalityV2::Set,
        provenance: "semantic_relation::calls_rows".to_owned(),
        location,
        host_binding_identity: None,
    });
    builder.finish().expect("closed host relation authority")
}

#[test]
fn request_owned_ordered_host_filter_seals_exact_conjunction_and_sort_binding_v3() {
    let authority = calls_authority();
    let live = Arc::new(AtomicU64::new(0));
    let sink = new_sink(&live);
    let root = FrontendRequestMaterializationRootV3::from_issued_sink_v3(DOC_SOURCE, QUERY, &sink);
    let admitted =
        compile_scalar_source_with_request_owner_v3(DOC_SOURCE, QUERY, &authority, &root)
            .expect("compile request-owned ordered Host relation")
            .into_shared_with_request_owner_v3(&root, QUERY)
            .expect("retain the original request and execution seal");
    assert_eq!(admitted.validate_issued_sink_v3(&sink), Ok(()));
    assert!(admitted.matches_source_bytes_v3(QUERY.as_bytes()));
    let relation = admitted
        .relation_read_v3()
        .expect("sealed execution relation");
    let limit = relation.root();
    assert_eq!(limit.family(), AlgebraFamilyV2::Limit);
    assert_eq!(limit.limit_count(), Some(1));
    let sort = limit.children().get(0).expect("sort");
    assert_eq!(sort.family(), AlgebraFamilyV2::Sort);
    let project = sort.children().get(0).expect("project");
    assert_eq!(project.family(), AlgebraFamilyV2::Project);
    assert_eq!(
        project
            .schema()
            .fields()
            .iter()
            .map(|field| field.name())
            .collect::<Vec<_>>(),
        ["source_id", "callee_name", "line"]
    );
    let sort_key = sort.schema().order().get(0).expect("exact order");
    assert_eq!(sort_key.direction(), ExecutionSortDirectionV3::Desc);
    let expression = |id| {
        relation
            .expressions()
            .iter()
            .find(|expr| expr.id() == id)
            .expect("closed expression")
    };
    let ExecutionExpressionShapeReadV3::Binding(binding) =
        expression(sort_key.expression()).shape()
    else {
        panic!("sort key must use the projected frame");
    };
    assert_eq!(binding.owner_node(), project.stage().node_id.raw());
    assert_eq!(binding.name(), "callee_name");
    assert_eq!(binding.ordinal(), 1);

    let filter = project.children().get(0).expect("filter");
    assert_eq!(filter.family(), AlgebraFamilyV2::Filter);
    let scan = filter.children().get(0).expect("scan");
    assert_eq!(scan.family(), AlgebraFamilyV2::Scan);
    assert_eq!(
        scan.source().expect("host source").name(),
        "semantic_relation::calls_rows"
    );
    assert!(matches!(
        scan.schema()
            .fields()
            .get(4)
            .expect("note")
            .value_type()
            .shape(),
        ExecutionValueTypeShapeReadV3::Optional(_)
    ));
    assert!(matches!(
        scan.schema()
            .fields()
            .get(5)
            .expect("labels")
            .value_type()
            .shape(),
        ExecutionValueTypeShapeReadV3::Collection { .. }
    ));
    let [predicate] = filter.predicates() else {
        panic!("one checked predicate root");
    };
    let ExecutionExpressionShapeReadV3::And { lhs, rhs, .. } = expression(*predicate).shape()
    else {
        panic!("selector and row comparison must carry the authored conjunction");
    };
    for (id, symbol, field, literal) in [
        (lhs, "=", "named_symbol", "duplicate"),
        (rhs, ">", "callee_name", "helper"),
    ] {
        let ExecutionExpressionShapeReadV3::Compare { operator, lhs, rhs } =
            expression(*id).shape()
        else {
            panic!("expected typed comparison child");
        };
        assert_eq!(operator.symbol(), symbol);
        let ExecutionExpressionShapeReadV3::Path { base, segments } = expression(*lhs).shape()
        else {
            panic!("expected checked host field");
        };
        assert_eq!(segments.get(0), Some(field));
        let ExecutionExpressionShapeReadV3::Binding(binding) = expression(*base).shape() else {
            panic!("expected scan alias");
        };
        assert_eq!(binding.owner_node(), scan.stage().node_id.raw());
        assert!(
            matches!(expression(*rhs).shape(), ExecutionExpressionShapeReadV3::Literal(ExecutionLiteralReadV3::String(text)) if text == literal)
        );
    }
    drop(admitted);
    assert_eq!(live.load(Ordering::Acquire), 0);

    for invalid in [
        QUERY.replace(" and ", " or "),
        QUERY.replace("r.callee_name > \"helper\"", "r.callee_name > 12"),
        QUERY.replace("order by callee_name", "order by named_symbol"),
    ] {
        let root =
            FrontendRequestMaterializationRootV3::from_issued_sink_v3(DOC_SOURCE, &invalid, &sink);
        assert!(compile_scalar_source_with_request_owner_v3(
            DOC_SOURCE, &invalid, &authority, &root
        )
        .is_err());
        assert_eq!(live.load(Ordering::Acquire), 0);
    }
}
