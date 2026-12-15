# Remaining work

Updated 2026-12-16. QGLang local `main` and the published Semantica supplier
pin are both `cd32bdd1db85895b74feecfc7a3a4000f091639a`. QGLang
`origin/main` is `776f3c1e50803bb75142cefe2b78efcdad4b025e`. Local `main`
is 12 commits ahead and three behind. The supplier is published on
`codex/semantica-ci-pin-cd32bdd1` and tag `semantica-ci-pin-cd32bdd1db85`.
The supplier repair branch is `codex/dec16-qglang-ci-repair`, based on
`29f49fedc9a7`. Semantica
`origin/main` is `b038a01234fe34cfd52827bc5733987273cdd14b`.

## Frontend and paired acceptance

D01–D07 and QFC-01/03/06 remain closed source work. QG-DIAG is resolved.
The published supplier includes borrowed relation reads, one-LET retention and
mixed Scan schemas. The repair branch retains the checked Group key in a Files
aggregate and the full ordered Host Filter tree. Those two existing owner
tests passed in the repair trial.
[ADR-0009](../adr/0009-frontend-owner-dedup-and-execution-contract.md) ·
[Frontend execution contract](../contracts/frontend-execution-v3.md)

### Execution order

1. **QFC-04/05 · Supplier build and policy.** On clean `cd32bdd1`,
   `just qualify-local` stops at `clippy-current` with wildcard enum match
   errors in `request_grouped.rs` at lines 119 and 133. Direct `just nextest`
   stops before any body at Sema `E0599` on `typed.facts.len()`. The existing
   local repair commits are `9f2cb846eff3` (import `TypeFactsReaderV3`) and
   `29f49fedc9a7` (execution field imports and path/binding checks). On the
   latter, `cargo +1.81.0 check --workspace --all-targets --locked --offline`
   passed. `just nextest` executed 1,572 cases with 1,567 passing and five
   failing. Keep the wildcard-enum lint and enumerate the intended refusals.
   The repair trial passed all five previously failing cases. Keep them in the same supplier qualification:

   - `request_owned_ordered_host_filter_seals_exact_conjunction_and_sort_binding_v3`.
     The old borrowed DTO lost the Project child. The repaired Algebra
     read carries both `Project` and `Filter` into execution projection and
     its shared storage census. The owner test verifies the complete tree,
     predicate closure, order identity, and refund. [Algebra child read](../../crates/quanta-gqlang-v2-algebra/src/node.rs#L353) ·
     [Execution projection](../../crates/quanta-gqlang-v2-execution-contract/src/scalar_request/bounded_unary.rs#L98)
   - `request_owned_grouped_files_seals_typed_aggregate_pipeline_v3`.
     The old projection constructor rejected the scalar partition key
     beside six aggregate calls. The repair admits only a checked alias
     from the Group's own frame, with exact source, stage, ordinal, name
     and type. The existing test checks shape, order, and final refund. [Projection constructor](../../crates/quanta-gqlang-v2-algebra/src/normalize.rs#L537) ·
     [Aggregate contract](../../crates/quanta-gqlang-v2-algebra/src/node.rs#L723)
   - `request_policy_clone_refuses_tree_backing_and_non_expression_columns`.
     The fixture explicitly constructs tree backing. The generic provenance
     constructor stores a singleton inline. [Sema constructor](../../crates/quanta-gqlang-v2-sema/src/relation.rs#L113) ·
     [Sema test](../../crates/quanta-gqlang-v2-sema/src/relation/tests.rs#L75)
   - `constructed_record_and_list_from_variable_use_the_same_closed_builtin_domain`
     and `iterative_expected_prepass_rejects_one_over_depth_without_recursing`.
     Pins the aggregate-expanded candidate domain at 31 and one fixture's
     solver work at 8,984 steps. The exact and one-short checks remain. [Types solver tests](../../crates/quanta-gqlang-v2-types/tests/v3_rule_type_solver.rs#L1355)

   Integrate the repaired supplier while preserving the three remote README
   and banner commits. [Grouped HIR owner](../../crates/quanta-gqlang-v2-hir/src/request_grouped.rs#L105) ·
   [Sema materialization owner](../../crates/quanta-gqlang-v2-sema/src/document/body_materialization/bounded_unary.rs#L55)

2. **QFC-04/05 · Hosted bootstrap and dependency policy · open.** CircleCI
   `verify` on `cd32bdd1` failed at `advisory-refresh` with missing
   `.git/FETCH_HEAD`. Cold and warm probes passed the existing verifier after
   a real fetch from the official RustSec origin and fast-forward to the
   fetched HEAD. Preserve origin, age, clean tree and revision checks.
   Prefetch each locked graph for the appropriate toolchain, including the
   workspace on the pinned public-API nightly.
   The repair branch updates the root lock to `serde_json 1.0.157` and fetches
   the locked workspace graph on the public-API nightly. The new advisory
   refresh passed against both cold and warm caches. Hosted run #17 on
   `4ac4afb222c2` passed bootstrap, both Clippy checks and all 1,572 Nextest
   cases. Its architecture gate stopped because the pinned Python 3.9.6
   environment lacked its TOML parser. The branch now pins that dependency
   in the CI requirements. Close with hosted `verify` and a successful
   schema-3 `just qualify-local` receipt for the clean fix commit.
   [Hosted failure](https://circleci.com/gh/josongmin/quanta-gqlang-v2/15) ·
   [Hosted run #17](https://circleci.com/gh/josongmin/quanta-gqlang-v2/17) ·
   [Qualification procedure](../../tools/qualification/README.md) ·
   [RustSec 0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html) ·
   [0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) ·
   [0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html)

3. **QFC-02 · Semantica E13 and product receipts · open.** Semantica moved
   the CI pin to `cd32bdd1` in `142dea8f113` and integrated named-symbol
   relation and grouped Files routes. The old `3328ad8d` Binder refusal is
   historical. The current pin builds red. Reuse the existing paired repairs
   and advance the pin to the repaired supplier together with the consumer
   closure. Verify locked resolution and the actual consumer. The two owned
   DTO payloads use boxed singleton arrays. Borrowed reads and canonical bytes
   retain their shape and encoding.
   [Semantica pin](../../../semantica-codegraph-v2/tools/ci/contracts/external-rust-workspaces-v1.toml#L12) ·
   [DTO owner](../../crates/quanta-gqlang-v2-execution-contract/src/vocabulary.rs#L97)

   Run `bash tools/ci/gates/gate-gqlang-v2-semantica-closeout.sh --ticket M23-120`
   for static cutover. For the paired owner, acquire actual
   `quanta-runtime-public-ingress-surface` receipts on the same tuple for the
   composition golden vector, the issued Host Filter/Project result and final
   refund, and the mixed-schema Effect metadata/foreign-invocation witness.
   Use the execution feature for the Host witnesses.
   [Paired owner gate](../../../semantica-codegraph-v2/tools/ci/gates/gate-gqlang-v2-semantica-closeout.sh)

   The product owner already has required requests for GQL-E2E-03/04 and
   QGL-10A/B/C. All five Casectl evidence link lists are empty at the audited
   Semantica HEAD. The QGL-10A public foreign-closure refusal is in
   `2a536eff646`. The latest retained SDK Slice attempt has zero of one
   bodies after a compile failure (`consume_work_v1`, E0599). Files replay
   with supplier `29f49fedc9a7` and consumer candidate `40f3ce230899` stopped
   under host storage pressure with zero of four bodies. On Dec 16 the
   verification owner resumed the same request with that frozen supplier.
   Reuse the existing request IDs and record which supplier each run used.
   [Semantica product closeout](../../../semantica-codegraph-v2/docs/plans/dec-15-todo/tickets/gqlang-v3-product-closeout.md) ·
   [Semantica validation handoff](../../../semantica-codegraph-v2/docs/handoff/dec-15-verification.md)

### V3 behavior outside the bounded profile

- CLI `query` and diagnostics stdio perform open analysis. The facade provides
  the closed compiler. Semantica owns Host execution.
- The ordinary closed compiler handles general relational Limit. The
  request owner has explicit Limit routes for the specific grouped Files and
  ordered Host Filter forms. The simple Project/Scan path refuses `WHERE true`,
  consecutive `WHERE`, and arbitrary Limit placement.
- The frontend uses `Int(i128)`. Semantica checks `i64` when lowering
  relation literals and returns `ExpressionUnsupported` outside that range.
  Extending serving range requires a physical value and rowset contract.
- `RULE` reaches type checking, stratification and planning. V3 reserves
  its execution tag. Authored result shapes parse and format, and Sema issues
  a typed refusal at closed compile. [V3 contract](../contracts/frontend-execution-v3.md).

## Downstream owner and source boundary

[Semantica Oct-10 compiled](../../../semantica-codegraph-v2/docs/handoff/oct-10/oct-10-compiled.md)
is the single downstream execution map: E00–E18, Parent18 crosswalk (§8.3),
original25 and cross-cut/product gates (§9), eleven SCC consumers (§10.2).
Those overlapping sets are not additive implementation counts. Existing owners
retain their write/handback boundaries; old A/B/C schedules grant no new writers.

Read-only committed Semantica `7836ed9c03e98126f2dece066c7814de3027bfaf`
contains all ten recorded R356 postimages byte-for-byte, also matching live paths.
The ten-path finding was closed by exact source integration. The original check
was limited to source readback.
[ADR-0005](../adr/0005-substrate-reuse-and-consumer-projection.md#r356-source-integration-readback--2026-10-10)
retains that observation. Other current implementation gaps must be checked at
the compiled-map owner before assignment; historical WIP/error counts are not
current defect counts.

## Substrate verification

The original 18 IDs and states below are a historical downstream inventory.
Use the active Semantica owner and its current source receipts for status and
assignment. The QGLang audit did not rerun these lanes.
D4/D5-CUSTODY is scoped accepted in ADR-0005 and is not reopened. Execution
oracles and source-freeze rules are in the [proof handoff](substrate-repair-checkpoints-2026-10-07.md).

| ID | Priority / recorded state | Existing epic / remaining acceptance |
| --- | --- | --- |
| CHECKED-LANG-SUPPLIERS | P1 / PARTIAL | E02/E07/E13: Controlled language positive/refusal, source/output custody and actual feature owners; ordinary accepted migrations are not new implementation. |
| CHECKED-DEFUSE | P0 / PARTIAL | E07/E13: Genuine nonempty facts→canonical final SSA/DFG→adapter output, exact identity/order, no partial publication, retained keeper and final refund. |
| CHECKED-RETAINED-CONTROL | P0 / OPEN | E02–E12: Genuine member/provider/cohort/inventory; same-operation output, selected PTA and full public fixture; canonical binding partial custody; SDK generation/receipt and persistent packet/memo publication. |
| F7 | P1 / ACCEPTANCE_OPEN | E11/E13: Actual SDK timeout0 and literal normal Sign/Interval/Constant results, default/iteration distinction, cooperative final publication and typed errors; mapper five alone is insufficient. |
| CHECKED-CALLBACK-FIRST-CAUSE | P1 / PROOF_PENDING | E01/E02/E13: Actual Parser/common/Kernel chronology: outer Source first cause, complete consumer/losing errors retained through finisher, no later polling/work/bytes, final refund. |
| CHECKED-CURSOR | P1 / PROOF_PENDING | E01/E13: Explicitly execute all five Original-issued traversal memory/work/cancel controls; preserve no-backing-growth and first-refusal assertions. |
| D1-PROOF | P1 / INCOMPLETE | E13: Actual Shape factory/export and SDK/Cost/PTA-derived/provider-off feature matrix with exact allocation/result projection. |
| D2-PTA-PROOF | P1 / INCOMPLETE | E05–E10/E13: Current PTA/Andersen/precise Runtime SCC consumers: partition/order/IDs, domain closure, admitted work/storage and typed stop. |
| D2-TAINT-PROOF | P1 / INCOMPLETE | E13: Taint successor-only domain/public contract and explicitly selected ignored `tarjan_iterative_deep_chain_50k`; nonzero execution. |
| D2-CALLER-COVERAGE | P1 / PROOF_PENDING | E13: All eleven affected SCC consumers with independent partition/order/witness/resource oracles; compiled plan section 10.2 owns the current path map. |
| D3-PROOF | P1 / INCOMPLETE | E07/E13: Retained DFG→PortDFG/MemSSA→real taint promotion on the compatible tuple; historical pack proof is separate. |
| SUBSTRATE-POLICY | P1 / INCOMPLETE | E13: Affected mandatory Honesty/God/AST/boundary/feature/manifests/locks; no allowance growth, baseline reset or scope reduction to pass. |
| F2 | P1 / PROOF_PENDING | E11/E13: Whole Native minimum/Full registry and mutation owners, exact ID/service parity, admitted context→worker→Preview, provider-off and absent Apply-issuer refusals. |
| FCP-COMPILE | P0 / ACCEPTANCE_PENDING | E01/E13: Freeze complete compatible supplier/caller feature closure; non-Java/Java/SDK/Runtime owner compilation/tests, finished QBC publication and coupled committed-source continuity. |
| FCP-PTA | P1 / REVERIFY | E05–E10/E13: Reproduce actual current bootstrap; repair only the reached owner cause. Historical refusal/diagnostic counts are not current defects. |
| FCP-PROCESS | P1 / NOT_RUN | E13: Same-source/artifact Graph/CHECK processes: exact positive/refusal outputs, channel/exit, timeout kill/reap and no required skips/leaks. |
| FCP-INSTALL | P1 / EXTERNAL_PREREQUISITE | E13: Release-owned signed Linux CHECK profile, root-owned immutable slots, independent approval/key, active generation and actual installed positive; non-Linux refusal is separate. |
| SUBSTRATE-PRODUCT | P1 / UNVERIFIED | E13: F1/D6/D7 rollup reuses the same qualified process/artifact/source tuple; component fixtures/readiness do not close it. |

Public selected-ingress dependency: genuine CFG/facts → SAME Braun SSA →
authenticated final DFG/key → selected PTA adapter + actual Runtime grant →
public fixture/consumer → compatible owner proof/integration → process/product.
Canonical binding partial custody and direct final-generation oracles can
proceed at their own prerequisites; no second SSA/DFG pipeline is assigned.

R356 P1–P6 are existing E06/E07/E10/E13 subscopes: final DFG/key, same SSA export,
canonical binding partials, selected PTA/Runtime grant, public fixture and shared
parent function/God debt. Retain genuine recorded destination D, not an arbitrary
admission parameter. Recheck source before assigning implementation; the
unaccepted `original_final_dfg_backing_v3` wrapper is not a new default design.

## Downstream consumer execution acceptance

F2/F7 remain independent. Native Full uses the actual distribution rather than
provider-only Interactive registration. Preview backend reachability does not
supply Apply's missing terminal/replay issuer. F7 mapper conversion does not
supply actual fluent SDK deadline behavior. Required owner witnesses may not
be ignored or replaced with compiler-only success. Old F3/F8 candidates remain
excluded absent a reachable reproducer.

## Proposed code-query work

State: Proposed, all IDs below remain open. [ADR-0007](../adr/0007-typed-code-query-contract-proposal.md)
owns proposed semantics and independent oracles; [ADR-0006](../adr/0006-code-query-evaluation-boundary.md)
owns evaluation/dependency policy. V3 receipts do not implement or qualify V4.
The first milestone is an installed public Java query joining two real facts.

Dependency spine: `A00 → A01-F → A02 → A03 → (A04 + A05) → A06`.
A06-P is its deterministic physical baseline. Then A07/A08-Q, A11→A12 and
A13-C can follow their own operator gates; A09+A05 precede A10.
A14 compares only implemented/qualified gates; A15 follows that comparison.
Numeric order alone is not a prerequisite. Recursion/flow gates apply only when used.

| ID | 소유자 / 선행 | 산출물 | 완료 증거 |
| --- | --- | --- | --- |
| A00 | 양쪽 / 시작 | Java corpus·독립 label·query/model 정책; CodeQL CLI/extractor/database/query/model pin | calls/cycle/duplicate/absence/alias/sanitizer/unknown-call의 기대값과 측정 범위 고정 |
| A01-F | Semantica fact/source / A00 | 두 실제 fact adapter; schema·nominal key·closure·coverage·lookup/pushdown 계약 | 공통 key로 source-sealed row 발행; 외부 closure·잘못된 schema·불완전 owner 거절 |
| A02 | 양쪽 / A01-F | ADR-0007의 set/bag·tuple identity·dedup 위치·Option/negation/recursion/aggregate/order/path/failure 법칙과 독립 oracle | false·Incomplete·unsupported·resource failure 구분; projection/union 중복과 위험한 변환의 반례 보유 |
| A03 | frontend-contract + downstream result/consumer / A02 | V4 전체 rule/logical 계약과 별도 Result/Completion 계약; ID·capture·type·DAG·SCC validator, 지원 profile | 독립 bytes/vector·paired pin 일치; binding/basis 불일치·구버전·미지원 정책 거절; non-success를 complete answer로 해석 불가 |
| A04 | QGLang / A03 | 모든 head/body term·typed variable·occurrence·binding/correlation·조건·polarity·대안과 span을 보존하는 lowering | source→IR가 oracle과 일치; unbound/negative cycle/value-generating recursion·크기 초과 거절; physical bound/free 도출에 필요한 정보 유지 |
| A05 | Semantica ingress/provider / A01-F+A03 | artifact에 source·key·coverage/model·capability·예산 결합; 필요한 owner만 준비 | public admission 성공과 source/coverage/capability 거절; 작업 전체가 한 요청에 귀속 |
| A06 | Semantica physical/result / A04+A05 | reference evaluator, 기존 연산자 호환성표, public typed join·QueryResultV4 전송 | 설치 SDK/daemon 결과가 tuple oracle과 일치; memory/drop/cancel과 prefix→terminal 검증; coverage 없는 부재·전체 count 거절 |
| A07 | Semantica recursion / A04+A06 | typed finite domain·strata·전체 body 실행; dedup 후 main과 차집합한 new/delta | base/empty/cycle/mutual/nonlinear/negation이 fixed-point oracle과 일치; 동일 tuple의 복수 derivation은 재삽입 안 됨; 수렴 전 cap은 non-success |
| A08-Q | QGLang+Semantica / A06; 재귀 사용 시 A07 | 필요한 aggregate/sort/limit/cursor·multi-provider query | reorder/duplicate/residual/offset에서 결과·multiplicity·최종 상태 일치 |
| A09 | modules+model/taint owner / A01-F+A03 | Java pack + FlowProfileV4/FlowCoverageV4; alias/call-resolution/summary·unknown-call 정책·model pin·가정·absence authority | labeled sanitizer/alias/state/ambiguous dispatch 일치; 누락 model/summary를 식별; 보수적 fallback과 coverage gap 구분 |
| A10 | flow/check+solver/SDK / A05+A09; 필요한 result 연산자 | 새 flow/check 계약을 기존 solver·결과 경로에 연결 | 설치 positive/sanitizer-negative와 실제 context/state/source-valid witness; model gap·cap·worker 오류가 clean 판정으로 바뀌지 않음; profile/scope 밖의 안전성 주장 거절 |
| A11 | 양쪽 / 최소 A06부터 | logical/physical ID·선택 이유·추정/실제 rows·work/memory·delta·model·optimizer stop | 원인을 owner까지 추적; redaction·evidence 생성 크기 제한. rewrite 설명과 flow witness 구분 |
| A12 | Semantica / 해당 실행 연산자+A11 | 합법적 접근/join 대안·guarded rewrite·demand/SIPS의 별도 검증·동일 workload 비교 | 결과/order/witness 일치; bad stats/skew/fanout/재귀 증폭에서 bounded work·memory·typed 실패; 이후 평균 비용 개선 |
| A13 | 양쪽 / A06부터; 유지할 연산자의 gate | SCC/strata invalidation+recompute 먼저, 이후 +Δ/-Δ·replay-safe epoch·lease·증분 유지 | 매 공개 epoch가 fresh run과 일치; replay/delete/anti-join/model/retention 실패가 stale 성공을 만들지 않음 |
| A14 | 양쪽 / 비교에서 주장하는 gate | 동일 label/source/model의 CodeQL 비교, 미지원·품질·build/query/RSS 공개 | 사전 정의한 장점·허용 회귀 기준 통과. Index·증분은 구현·검증한 경우만 비교 |
| A15 | 양쪽 / A14 | 언어·framework별 fact/model/query 확대 | 추가 family마다 독립 label·실제 provider·설치 proof·새 비교 |

### Optional Index acceptance

- **A01-I / Semantica+Index:** publish analysis-source closure ↔ exact corpus relationship, workspace overlay/incarnation and snapshot serviceability.
- **A08-I / A01-I+A05+used operators:** candidate→canonical fact ID adapter retaining window/continuation/snapshot.
- Gate: admitted exact-plan Index on/off results match. Reject corpus mismatch/expiry/bad candidates; active-head movement cannot retarget held reads. Approximate/top-k/capped windows cannot become exhaustive input.

### Optimizer and incremental sub-batches

| 배치 | 작업과 gate |
| --- | --- |
| A12-P | Provider가 지원하는 scan/lookup/join 후보만 생성. 필수 schema/source/물리 속성을 검사하고 unknown/nonfinite/overflow 비용·canonical tie-break 정의 |
| A12-R | Rewrite별 독립 결과 oracle과 금지 반례. residual/limit·semi/anti·correlation·Option·multiplicity 보존. 미지원 outer/volatile 의미는 거절 |
| A12-D | A07 이후 positive recursion의 bound/free를 도출. Demand specialization과 SIPS/early filtering을 별도 변환으로 검증. Entry가 제한된 그래프에서 full-closure oracle과 scoped answer 일치·charged work 비교; negation/aggregate/flow 확장은 별도 proof 전 거절 |
| A12-M | planning+execution latency, estimation error, work·retained memory 비교. Bad stats/skew/fanout·반복 증폭에서 reservation/cancel/bounded work 검증. 선택적 optimizer cutoff는 유효 계획과 stop reason을 반환할 수 있음; request cancel/resource failure는 terminal |
| A13-C | source/provider/schema/query/contract/model dependency와 SCC/downstream strata에 따라 invalidate+fresh recompute. Query DX는 별도로 진행 |
| A13-I | owner별 기여·+Δ/-Δ·tuple equality/multiplicity·checked weight·replay-safe sequence/atomic replace·epoch input/output seal 정의; signed weight를 public negative row로 노출하지 않음 |
| A13-L | old query/cursor/evidence lease·expiry·shared memory owner·compaction 제한. 보존 압력은 명시적 거절/실패; held history를 몰래 제거하지 않음 |
| A13-O | duplicate/reorder/restart·owner-local retraction·두 재귀 경로의 순차 삭제·SCC 재계산·anti-join 첫 RHS 추가/마지막 RHS 삭제·partial coverage·model change·lease expiry를 매 epoch fresh run과 비교 |

A13-I/L/O form one publication gate. No DataFusion/Soufflé/Differential/memo/e-graph
adoption is selected without comparable workload, semantics, resource and integration-cost evidence.

Stop conditions: missing source-sealed facts precede grammar growth; absent absence
authority rejects `not`; unsupported solver policy rejects the flow/path combination.
Oracle mismatch stops optimization. Optimizer effort cutoff is distinct from request failure.
Each batch records owner, HEAD/dirty paths, source/contract/model/Index tuple, command,
actual counts and immutable receipt. Small owner rails precede repository `just ci`;
clean committed qualification remains separate.

## Closeout rule

Retire an item only when its own acceptance passes on identified source. Keep
one downstream execution map, one unfinished index and durable ADR/contract
owners. Historical plans/selectors/receipts are recoverable at
[ADR-0001's Oct-10 baseline](../adr/0001-frontend-campaign-consolidation.md#2026-10-10-reconciliation).
Repository `just ci` proves its recorded overlay; `just qualify-local` requires
clean committed HEAD. Source presence, focused passes and old receipts do not
establish paired/runtime/product qualification.
