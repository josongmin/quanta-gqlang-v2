# QGLang Language Surface

## Current Status

`quanta-gqlang-v2` is now a `v3` frontend-only repo.

The legacy monolithic `syntax -> sema -> ir` path is gone. The current
`quanta-gqlang-v2-sema` crate is a stage owner inside the live pipeline, not a
public downstream entrypoint; the deleted legacy syntax/IR crate contracts are
not compatibility surfaces.

Code status (2026-10-07, producer `50d4a6710b542eaf51a2e2ee70c4db5acb5a09d6`,
source authority over this prose):
`compile_source_document_v3` is a live transformer stack (surface → HIR →
binder/types/modules → algebra → logic/Tarjan → planning classify →
`ExecutionDocumentV3`). Conformance registers 19 source families, including
Rename Command, through the
facade. `unimplemented!`/`todo!` are denied in src. Planning is host-agnostic
classification, not a physical plan. All authored query `result_shape` forms are parse-live
and sema-RED. The specialized one-shot `admit_show_planned_source_v2`
still refuses before lexing. Pipeline staged SHOW syntax → declaration → plan
→ Execution DTO is live under the same retained root; only the syntax owner is
exported by the frontend facade. Neither path grants downstream runtime authority.
The facade also exports ordinary closed compilation with a lexical storage
owner, two request-owned scalar Source→Project compilation entries, and a
parser-owner continuation for scalar or exact one-LET Composition sources.
Their storage coverage, typed refusals and finite shape are specified in the
[V3 contract](../contracts/frontend-execution-v3.md#bounded-scalar-request-entry).

### Supported and refused frontend entries

| Entry | Current source boundary |
| --- | --- |
| Closed source compilation | Source-bound V3 execution; lexical-owner variant covers lexer/top-level parser storage only |
| Scalar request-owner compilation | Bare Query Source→Project; source/issued-root/budget checks and retained execution storage. Unsupported roots/shapes refuse without unrestricted fallback |
| Authored `query.result_shape` | Parse/format live; closed `materialize_query` rejects with typed diagnostics |
| `admit_show_planned_source_v2` | Source-cap refusal or `IncompleteSourceDiagnostics` before lexing; no diagnostic debit is issued |
| Open analysis / Rename without catalog | Typed Incomplete; no execution document |
| SHOW syntax owner | Facade-exported syntax admission; syntax alone grants no semantic plan |
| Staged SHOW owners | Syntax→declaration→plan→Execution DTO retains one root. Later stages are Pipeline owners, not facade exports or runtime authority |

The [facade](../../crates/quanta-gqlang-v2-frontend-contract/src/lib.rs) and
[V3 contract](../contracts/frontend-execution-v3.md) own exact entry coverage.
[Scalar request regressions](../../crates/quanta-gqlang-v2-pipeline/tests/v3_compiled_document_assembly/scalar_request_tests.rs)
compare execution, digests and stage debits with independent expectations and
reject foreign source/root, mismatched budget, unsupported roots and short
reservations. The [external consumer](../../tools/frontend_external_consumer/src/main.rs)
uses both scalar entries and lexical-owner compilation through the facade.
Conformance also preserves Rename preview/apply intent and result-shape refusals;
these frontend oracles grant no runtime mutation or installation authority.
Unfinished acceptance belongs to [remaining work](../work/remaining.md), and
completed owner decisions to [ADR-0004](../adr/0004-sealed-owner-facts-and-bounded-projection.md).

### Exploration profile boundary

The frontend ships no separate AI exploration profile or provider lane.
`FIND`, `EXPLAIN`, `SAMPLE`, `COMPARE` and `EXPORT` retain their existing checked
language/presentation contracts; they do not issue AI-provider or runtime
execution authority. Retired exploration carriers and their deleted-crate test
command remain historical, with no compatibility or proof surface.

The live owner stack is:

1. `surface`: parser, document parser, formatter
2. `hir`: shared item / expr / relation / result-shape carriers
3. `binder`: lexical scope, capture, module-graph-aware binding
4. `types`: closed type universe, overload legality, type env
5. `modules`: pack, manifest, lockfile, catalog, import graph
6. `algebra`: normalized relational semantics
7. `logic`: recursive predicate, graph, witness, recursion legality
8. `planning`: truth, evidence, effect, result-kind, cost
9. `pipeline`: one shared compiler service
10. `execution-contract`: execution DTO, sealed-stage projection and canonical encoding owner; consumed by Pipeline
11. `frontend-contract`: downstream facade importing compiler entries from Pipeline and DTOs from execution-contract

## Public Compile Surface

`quanta-gqlang-v2-frontend-contract` is the only public downstream boundary.
It exposes two explicit authorities:

1. `ClosedFrontendAuthorityV2`, built through
   `ClosedFrontendAuthorityBuilderV2`: closed compilation with caller-supplied
   schema, catalog, module, pack, and lockfile authority
2. `OpenAnalysisAuthorityV2`: syntax-preserving analysis without fabricated
   external authority

The facade's `compile_source_document_v3` binds original source bytes and
checked authority into `CompiledSourceDocumentV3` and its immutable
`ExecutionDocumentV3`. Open analysis does not issue that document. The exact
producer contract and unsupported payloads are in
[frontend execution V3](../contracts/frontend-execution-v3.md); runtime
admission and execution stay downstream-owned.

Interpretation rules:

1. `AnalysisStatusV2::Complete` means the analysis has all required authority
   proofs; a fully populated `OpenAnalysisAuthorityV2` can produce it too
2. missing external authority under open analysis produces
   `AnalysisStatusV2::Incomplete`, never a fabricated plan; even complete open
   analysis does not issue an `ExecutionDocumentV3`
3. parse or semantic rejection produces `AnalysisStatusV2::Error`
4. CLI, diagnostics stdio, conformance, and downstream consumers import only
   the frontend contract; pipeline internals are not a public seam
5. source parsing rejects relation paths deeper than the checked
   `FrontendBudgetV2::max_relation_depth` before HIR integrity traversal;
   the HIR owner also checks programmatically assembled trees before its
   recursive integrity walk, and Sema checks the configured budget before
   semantic traversal. The standard and maximum configurable value is 128
6. source parsing rejects expression trees deeper than
   `FrontendBudgetV2::max_expression_depth`, including left-associated operator
   chains, before formatting or semantic traversal; the maximum configurable
   value is 64; programmatic HIR also bounds nested result shapes to 64
7. parser-produced HIR uses the infallible canonical formatter; caller-built
   raw HIR should use `try_format_item` for surface representability. Its
   stack-safe full-tree comparison ignores ids, spans, and semantic-neutral
   parentheses but rejects every other parse/format structural drift. It does
   not replace HIR integrity checks or downstream semantic validation
   The bounded source-format APIs also admit canonical output under the same
   parse budget; the public frontend checks its output source-byte cap too.
   Canonical-output rejection retains the original source identity and whole
   document span. CLI omits its transport newline only when canonical text
   exactly fills the source-byte cap, keeping successful output re-feedable
8. direct Logic callers can tune `max_rule_program_rules` independently of
   graph nodes, edges, and steps before sealing authority; raw programs over
   the rule or literal cap reject before graph construction
9. local module lookup resolves declarations before direct imports before
   re-exports. A direct import is never an implicit downstream export:
   downstream lookup resolves the target module's declaration first (enforcing
   its visibility), then explicit re-export edges, so a direct import cannot
   suppress downstream re-export ambiguity

## Surface Families

Current public breadth covered by the shared pipeline:

1. relational query
2. graph query / `find` subkinds:
   `reachability`, `flow`, `slice`, `taint`, `path`, `points_to`, `summary`
3. `check`
4. presentation families:
   `explain`, `show`, `describe`, `sample`, `compare`, `export`
5. catalog registration families:
   `view`, `model`, `pack`, `profile`, `gate`, `ruledef`
6. meta families:
   `use pack`, `require certified`
7. composition:
   `let ... with ...`
8. supplemental non-relational units:
   standalone `let` -> `ValueArtifact`
   standalone horn `rule` -> `RuleArtifact`

Current non-servable truth:

1. standalone `let` compiles to `ValueArtifact` with `NoServeReasonV1::ValueDeclaration`
2. standalone horn `rule` compiles to `RuleArtifact` with
   `NoServeReasonV1::RuleArtifact`
3. unsupported mixes reject fail-closed with typed planning or logic codes
4. nothing is down-cast into legacy `RootSpecV1`

The planning owner defines the non-relational result multiplicity and ordering
contract in [Planning result semantics](../contracts/planning-results.md).
These frontend plan requirements do not grant downstream runtime support.

### Keyword context and string escapes

Keyword roles are contextual. Root-family dispatch and relation-stage dispatch
are not the same vocabulary as bare-alias restrictions. Parsing and formatting
share the bare-alias policy; `find`, `sample` and `cross` can be bare aliases,
while restricted aliases use explicit `as`.

Immediately after `let name =`, an unparenthesized `from`, `sample` or `find`
selects composition syntax. To refer to a value symbol with one of those names,
write `let name = (from)` (likewise for sample/find). A raw declaration whose
canonical spelling instead selects composition is rejected by `try_format_item`.

String scanning and decoding share one escape walker. The supported short
escapes are quote, backslash, n, r, t, b and f; Unicode escapes use one to six hex
digits inside `\u{...}` and must denote a Unicode scalar. Unknown, malformed and
unterminated escapes reject with source-byte diagnostics. Token admission occurs
before decoded payload allocation; no decoder branch silently discards an escape.

## CLI And Diagnostics Stdio

CLI:

<!-- supported-cli-commands:start -->
- `query`
- `fmt`
- `v3-query`
- `v3-fmt`
<!-- supported-cli-commands:end -->

1. `query` and `v3-query` are the same command
2. `fmt` and `v3-fmt` are the same command
3. `query` parses multi-item documents through open analysis, without a host
   catalog or execution; unresolved external authority reports `incomplete`
   with exit code 1
4. rejected analysis emits canonical diagnostics and exits non-zero; a
   successful `fmt` command is not evidence of closed compilation
5. stdout write or flush failure reports `cli.error.class=io` on stderr and
   exits 1. A failed stderr write or flush also exits 1.

Diagnostics stdio:

1. the read-only analysis method set is:

<!-- supported-diagnostics-methods:start -->
- `v3_diagnostics`
<!-- supported-diagnostics-methods:end -->

2. it runs through `OpenAnalysisAuthorityV2`
3. it returns canonical status plus ordered typed diagnostics
4. no legacy `hover` / `completion` / `symbols` / `diagnostics` / `zero_query`
   method remains
5. it is bounded NDJSON with exact request fields, not JSON-RPC or LSP; it does
   not implement `initialize` or document lifecycle methods

`v3_diagnostics` is a private, primary-location analysis protocol. Its request
has exactly `id` (string or number), `method`, `source_id` (`u32`), and `source`.
A successful response has exactly `id`, `ok`, `method`, `analysis_status`, and
`diagnostics`. Each diagnostic has exactly `stage`, `code`, `severity`, `message`,
`source_id`, `span_start`, and `span_end`; the span is a half-open byte range in
the submitted source. The analysis status may be `complete`, `incomplete`, or
`error`; a semantic error is still a successful protocol response. A protocol
error has `id`, `ok: false`, and `error` with `code` and `message`.

The frame limit counts request bytes before JSON parsing. The response limit
counts serialized JSON bytes before the NDJSON delimiter and stops encoding
when the payload exceeds that limit. Oversized frames and responses emit a
bounded error without publishing partial JSON.

The semantic diagnostic owner retains sorted secondary locations, but this
wire exports only the primary location. Authority failures use the protocol
`authority_error` code rather than a successful analysis diagnostic; its message
is human-readable and is not a structured authority identity. The repository's
parity consumer requires the exact fields
above. No external client requiring secondary locations or a typed authority
identity is registered here. Such a requirement needs a versioned wire and
consumer change, with response-budget and process coverage.

## Examples

The [examples index](examples_index.md) is the single maintained list of
repo-owned example paths. It separates query, presentation, declaration, meta,
and composition examples without claiming runtime execution.

## Proof Rails

The [test hellgate ledger](test_hellgate_ledger.md) maps current frontend
contracts to their primary owner, process, conformance, and policy rails. Cargo
and nextest discover the Rust test inventory; this README does not keep
a second file list.

## Boundary

This repo owns:

1. syntax
2. sema/binder/types/modules
3. HIR
4. normalized frontend semantics
5. planning IR
6. CLI/diagnostics-stdio/formatter
7. frontend-facing downstream contract

This repo does not own:

1. runtime substrate
2. provider registry routing
3. backend DTOs
4. semantica-native serving request contracts
5. execution/materialization claims
