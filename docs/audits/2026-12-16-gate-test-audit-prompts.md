# 게이트·테스트 정적 감사 프롬프트

기준 소스는 `quanta-gqlang-v2`의 `25c0fecd6f6fa16949cd61cb0676ac3547ab1a7a`다. 조사 시작 시 `main`은 clean이었다. 01–11은 각 코드 블록을 별도 세션에 그대로 붙여넣는다. 결과를 모은 뒤 12를 사용한다. 조사와 통합 모두 읽기 전용이다.

## 감사 영역

| 세션 | 담당 | 주요 판단 |
| --- | --- | --- |
| 01 | Git 훅·로컬 게이트·다중 세션 | 훅에 걸 작업, 세션별 확인, 전체 검증 담당과 잠금 범위 |
| 02 | CircleCI·툴체인·캐시·의존성 | 일반 PR·main·수동 실행 조건, 반복 설치·fetch·컴파일 |
| 03 | Surface·HIR·Types | 고정 입력 테스트의 의미 중복, 진단·타입·한계 계약 |
| 04 | Binder·Modules·Sema | 요청 저장소·문서 권위·이름 해석의 중복과 실패 경계 |
| 05 | Logic·Algebra·Planning | 그래프·정규화·계획 불변식과 실행할 가치가 있는 독립 기대값 |
| 06 | Pipeline·실행 계약·Conformance | 단계 합성, 실행 계약에서 보존할 정보, fanout 중복 |
| 07 | CLI·stdio·예제·문서 | 실제 프로세스 계약과 예제 전수 재실행 비용 |
| 08 | Property·fuzz·대규모 테스트 | 입력 크기·조합 수·child process·테스트 바이너리 비용과 실행 조건 |
| 09 | 정적 정책·Prompt Manager | 정적 검사끼리의 중복, false positive, 정책 자체 테스트 빈도 |
| 10 | 외부 소비자·공개 API·compile-fail | 살아 있는 외부 계약, 겹치는 컴파일 실패, nightly 비용 |
| 11 | Qualification·Nextest·증거 검증 | clean SHA 증거의 최소 요건과 검증 도구 자체 테스트 |

## 시작점에서 확인한 사실

- 현재 체크아웃의 `core.hooksPath`는 미설정이고 기본 hooks 디렉터리에는 샘플만 있다. CircleCI의 실제 프로젝트 트리거와 auto-cancel 상태는 확인 범위 밖이다. 감사 시 저장소 설정과 각 세션 환경을 구분한다. [`CircleCI 설정`](../../.circleci/config.yml#L3)
- 전체 로컬 CI는 `doctor → external-consumer-preflight → static → test → policy`를 순차 호출한다. 시작 전에 소스 전체를 해시하고 각 그룹 뒤 다시 검사하며, 같은 체크아웃에서 전체 CI가 겹치면 즉시 거절한다. [`run_local.py`](../../tools/ci/run_local.py#L146)
- 전체 경로에 current/MSRV Clippy가 있고, 기본 hosted workflow도 `just ci`를 호출한다. `run_heavy`를 지정하면 기본 `verify` workflow를 건너뛰고 별도 fuzz workflow를 실행한다. [`Justfile`](../../Justfile#L12) · [`.circleci/config.yml`](../../.circleci/config.yml#L104)
- 예제는 Surface 라운드트립, Conformance의 선택 예제 컴파일, CLI 파일 입력에서 각각 소비된다. 입력이 겹치더라도 기대값과 관찰 경계가 같은지는 함수 본문을 대조해야 한다. [`Surface corpus`](../../crates/quanta-gqlang-v2-surface/tests/v3_examples_corpus.rs#L139) · [`Conformance`](../../crates/quanta-gqlang-v2-conformance/tests/self_validation.rs#L502) · [`CLI`](../../crates/quanta-gqlang-v2-cli/tests/v3_cli_fmt_idempotence.rs#L135)
- Qualification은 관리 worktree에서 같은 `just ci`를 다시 수행해 SHA별 receipt를 발행한다. 외부 소비자 게이트는 positive 실행, 30개 negative 소스를 검사하는 한 번의 배치 체크, nightly API inventory를 포함한다. 기존 qualification 문서의 증명 조건을 현재 소스에서 재확인했다. [`Qualification`](../../tools/qualification/README.md#L3) · [`외부 소비자 게이트`](../../tools/test_frontend_external_consumer.py#L1172)

어떤 테스트·빌드·훅·게이트도 실행하지 않았다. 비용 순위는 입력 규모와 호출 구조로 좁힐 수 있으며 실제 소요 시간은 미측정이다.

## 01 · Git 훅, 로컬 게이트, 다중 세션

```text
quanta-gqlang-v2의 01 감사. 개인 개발자 한 명이 여러 AI 세션에서 병렬 작업한다. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스를 조사하라. HEAD가 이동했다면 커밋의 파일을 읽고 로컬 설정과 섞지 마라. 소스·설정·기존 로그 읽기만 허용한다. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

Justfile, tools/ci/run_local.py, environment.py, tools/process_guard.py와 Git 훅 설정을 읽어라. tracked hook 관리자와 실효 core.hooksPath, 실제 훅 디렉터리의 활성 파일을 구분하라. 로컬 진입점별 호출 그래프를 그리고 전체 소스 재해시, 디렉터리 ctime, 환경 복사, 작업별 target·Cargo home, 락의 범위를 정리하라. 한 체크아웃을 여러 세션이 수정할 때와 독립 worktree에서 같은 명령을 쓰는 경우의 실패·재시도 비용을 나눠라. 02는 hosted 설치·트리거, 11은 receipt 내용을 맡는다.

편집 중, 커밋 전, push 전, 통합용 별도 세션에서 각각 실행할 최소 조합을 제안하라. 자동 훅이 필요할 때만 설치 위치와 실행 상한을 제시하라. 전체 검증이 필요한 조건과 중복 호출을 피할 실행권을 정하라. 결과는 근거 경로:줄, 막는 실패, 관측한 구조적 비용/미측정 시간, 유지·통합·이동·삭제·보류, 권장 트리거, 변경 후 남길 증거 순으로 반환하라.
```

## 02 · Hosted CI, 툴 설치, 빌드 캐시

```text
quanta-gqlang-v2의 02 감사. 개인 개발자 한 명과 여러 AI 세션이 전제다. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준으로 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

.circleci/config.yml, tools/ci/circleci-install.sh, toolchain.lock.toml, doctor.py, advisory_db.py, deny_gate.py, clippy_gate.py, Cargo.toml, rust-toolchain.toml, Justfile을 읽어라. regular/수동 heavy, 설치, 잠금 파일별 fetch, advisory refresh, 캐시 복원·저장, full CI를 호출 그래프로 정리하라. MSRV 빌드·MSRV Clippy·current Clippy·nightly rustdoc이 보장하는 내용을 구별하라. 툴 설치와 검증의 반복, prefetch와 offline preflight의 비용, cache hit/miss, artifact 누락, 짧은 PR에서 병목이 생길 경로를 찾으라. YAML 주석으로만 아는 hosted 설정은 미확인으로 표시하라.

문서/예제, 내부 Rust, 공개 계약, Cargo manifest/lock, CI·툴체인, release 변경별 PR/main/수동 실행 후보를 정하라. 의존 crate로 전파되는 변경과 분류 불가 경로를 빠뜨리지 마라. RustSec 갱신을 옮길 경우 취약점 검출 지연과 데이터 신선도 실패 경로를 적어라. 결과는 근거 경로:줄, 현재 보장, 반복·비용 원인, 조정안, 빠질 수 있는 실패, 남길 증거 순으로 반환하라. 비용은 실측과 구조적 추정을 구분하라.
```

## 03 · Surface, HIR, Types의 고정 테스트

```text
quanta-gqlang-v2의 03 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

docs/language/test_hellgate_ledger.md의 해당 부분과 crates/quanta-gqlang-v2-{surface,hir,types}/{src,tests}를 조사하라. parser unit, family/expr/format/budget/lexer/mutation rails, HIR builder/traversal/integrity/span, 타입 universe·rule solver·projection, spec_cases를 함수 본문까지 대조하라. 기능별로 입력, 호출 API, 독립 기대값, typed code·span·순서·경계값 중 실제로 단언하는 것, 같은 회귀가 두 테스트에서 검출되는지를 매핑하라. 실패 경로가 다른 exact/over-budget, 생명주기, 정규화, 스택 안전성을 구별하라. property/fuzz/깊이의 실행 위치는 08, 예제 전수는 07로 연결하라.

동일 실패를 잡는 복제, 테이블화 가능한 반복, 생산 구현을 다시 써서 기대값을 만든 사례, 이름만 남은 레거시, 보존할 대표 독립 테스트를 제시하라. 결과는 중복 쌍 경로:줄, 공유 실패를 만드는 구체적인 결함, 한쪽만 잡는 결함, 남길 대표 테스트, 제안과 확신도 순으로 반환하라. 삭제 후보가 없는 그룹도 이유를 써라.
```

## 04 · Binder, Modules, Sema의 권위와 거절

```text
quanta-gqlang-v2의 04 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

docs/language/test_hellgate_ledger.md의 semantic-stage와 crates/quanta-gqlang-v2-{binder,modules,sema}/{src,tests}를 읽어라. binder scope·relation source·projection, filter/composition request storage, modules predeclaration·SCC·activation·authority/storage, sema document transaction·reference resolution·incremental frames·budget을 비교하라. 같은 입력이 해석·권위·소유권 단계에서 어떤 서로 다른 검증을 통과하는지, 누락 권위의 typed Incomplete·잘못된 입력 거절·실패 후 상태를 어디서 보장하는지 찾아라. 별개 저장소 및 수명 계약이 동일한 테이블에 안전하게 들어가는지도 평가하라. 조합 규모와 스택/메모리 비용은 08, pipeline 합성은 06으로 연결하라.

중복군별로 남길 소유자 테스트와 잡아야 할 실패를 지정하라. 과하게 생성한 fixture, 같은 거절을 반복하는 assertion, 테스트 helper가 생산 로직을 대체하는 경우를 찾아라. 결과는 중복군 경로:줄, 입력·호출 경계·기대값, 실제 검출 결함, 남길 테스트, 통합 또는 유지 이유, 새 실행 조건 순으로 반환하라.
```

## 05 · Logic, Algebra, Planning의 IR 테스트

```text
quanta-gqlang-v2의 05 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

crates/quanta-gqlang-v2-{logic,algebra,planning}/{src,tests}와 ledger의 해당 rail을 비교하라. recursion·SCC·graph witness·aggregate policy, normalization·mutants·probe, capability·cost·EXPLAIN/provenance·NoPlan을 다뤄라. 같은 그래프·IR을 도는 각 테스트의 독립 oracle, rejection witness, stable order/identity, exact payload와 shape-only 단언을 명시하라. generic 매트릭스와 과거 회귀의 증명 가치가 겹치는지, helper가 실제 구현과 동일한 알고리즘을 공유하는지 확인하라. Pipeline/Conformance는 교차 참조만 남기고 06에서 판정한다. 대량 반복을 어디서 돌릴지는 08에 넘겨라.

중복 후보마다 한 테스트에서 없어도 검출되는 변종과, 삭제하면 놓치는 변종을 적어라. 유지·테이블 통합·owner로 이동·삭제·보류를 적용할 단위와 근거 경로:줄을 반환하라. 정규화나 계약상 IR 검증을 downstream 실행 보장으로 확대하지 마라.
```

## 06 · Pipeline, 실행 계약, Conformance

```text
quanta-gqlang-v2의 06 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

crates/quanta-gqlang-v2-{pipeline,execution-contract,frontend-contract,conformance}와 docs/contracts/frontend-execution-v3.md의 관련 경계를 읽어라. pipeline assembly, request body, scalar·filter·composition, session, analysis 문서 조립, execution-v3-vectors.tsv, conformance self_validation/type_shape_fanout을 대조하라. 같은 입력이 owner→pipeline→conformance를 통과할 때 조립 단계에서만 생기는 오류, wire/shape/순서/ID/진단/누락 검사가 추가되는 지점을 매핑하라. 같은 fixture의 여러 소비자가 동일한 방식으로 기대 벡터를 만들 경우 독립성이 있는지 확인하라. 예제 반복 순회 자체는 07, 외부 compile-fail/API inventory는 10에 맡겨라.

각 위험당 최소 owner proof와 대표 composition proof를 고르고, end-to-end에서 유지할 계약 벡터와 중복 assertion의 이동·삭제 후보를 제시하라. 예제 무효화·필드 누락·순서 변형·wrong-stage rejection 중 어떤 구체적인 변화가 각 후보 테스트를 실패시키는지 경로:줄로 설명하라. 결과는 근거, 유지/변경 판단, 소비자 영향, 교차 검증 의존성 순으로 반환하라.
```

## 07 · CLI, diagnostics stdio, 예제·문서

```text
quanta-gqlang-v2의 07 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

crates/quanta-gqlang-v2-{cli,diagnostics-stdio}/tests, tools/test_frontdoor_parity.py, tools/qualification/tests/test_frontdoor_parity.py, Surface v3_examples_corpus/v3_doc_inventory, Conformance self_validation, examples/, docs/language/examples_index.md를 읽어라. CLI query/fmt와 v3 별칭, stdio NDJSON framing, stderr/stdout, exit, malformed/oversize/unknown method, parity의 책임을 비교하라. 같은 입력이 공통 Rust API, 실제 CLI, stdio 바이너리, parity Python wrapper에서 반복되는 경로와 새로 단언하는 필드를 매핑하라. docs token inventory, spec corpus, shipped examples, doctest가 예제 전수 프로세스 실행을 각각 필요로 하는지 검토하라. doctest 실행 증거는 11의 책임이다.

프로세스 수, 예제당 호출 수, 빌드 재호출을 가능한 범위에서 코드로 산출하라. 실측 시간은 미확인으로 둬라. 의미 검증을 owner로 내리고 binary에서 대표 경계 사례만 남길 수 있는지, 문서·예제 변경 시 검사 범위를 어디까지 넓혀야 하는지 제안하라. 각 후보는 경로:줄, 중복 또는 독립 계약, 남길 사례, 줄어드는 호출, 놓칠 회귀 순으로 반환하라.
```

## 08 · Property, fuzz, 조합·깊이·child process 비용

```text
quanta-gqlang-v2의 08 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 벤치, 빌드, 훅, just, CI, fuzz, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

Surface proptest/model properties/format-deep, HIR depth, Types dependency stack, Modules DAG/SCC, Logic recursion/witness, tools/test_support/process.rs, .config/nextest.toml, fuzz/와 tools/ci/fuzz_smoke.py를 출발점으로 전체 crates를 정적 검색하라. 반복 수·생성기 케이스 수·입력 깊이·child process와 타임아웃·중복 생성/순회·Rust integration target가 미치는 실행 시간과 컴파일 비용을 분리하라. sleep/폴링/프로세스 종료 검사를 찾아라. independent model과 roundtrip 속성, 실제 fuzz seed의 겹치는 불변식 및 서로 다른 결함을 구별하라. 03–07의 내용·삭제 판정과 교차 참조하라.

각 고비용 후보에 정적 규모 또는 기존 로그의 출처와 SHA를 붙이고, 일상적으로 남길 결정적 회귀/대표 경계와 규모를 키워 수동 또는 특정 변경에서만 확인할 후보를 정하라. gating에서 빠지는 보호와 대체 증거를 적어라. 기존 fuzz가 기본 CI 밖인 점과 현재 runner가 ignored test를 거절하는 점을 반영하라. 결과는 경로:줄, 비용 형태, 상한, 고유 실패, 권장 계층, 이후 실측할 항목 순으로 반환하라.
```

## 09 · 정적 정책, Prompt Manager, 정책 자체 테스트

```text
quanta-gqlang-v2의 09 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, Semgrep, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

tools/architecture/{check_architecture.py,policy.toml,tests}, tools/lint/와 .semgrep/qglang-frontend.yml, Cargo.toml의 lints, tools/ci/tests/test_size_policy.py, tools/ci/tests/test_gates.py의 size 관련 부분, tools/prompt-manager/를 읽어라. architecture exact topology, Clippy suppression, 파일·함수 크기, Semgrep+AST backstop, semantic honesty, 생성 지침 drift와 context ratchet의 소유자·입력·거절 케이스·false positive를 비교하라. production source 재스캔과 공유 AST 경로, 정책 fixture 실행과 실제 source 검사를 구별하라. 바뀌지 않은 정책 fixture를 모든 변경에서 재실행할 근거를 확인하라. 외부 facade 검사와 겹치는 것만 10에 넘겨라. 보안 advisory 실행 조건은 02가 맡는다.

각 정책마다 가장 최근 현재 코드가 보호하는 실패를 소스로 특정하고, 같은 위험을 막는 더 직접적이고 유지 비용이 낮은 경계가 있는지 적어라. 위반 방치 비용, 실패 대응과 예외 관리 부담, 전체 CI와 정책 변경 전용으로 둘 검사를 비교하라. 결과는 경로:줄, 보호 실패와 오탐 조건, 중복 여부, 유지·통합·이동·삭제·보류, 적용 트리거와 예상 사각지대 순으로 반환하라.
```

## 10 · 외부 소비자, 공개 API, compile-fail

```text
quanta-gqlang-v2의 10 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, CI, cargo metadata, 공개 API 도구, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

tools/test_frontend_external_consumer.py, tools/frontend_external_consumer/{src,negatives,Cargo.toml,Cargo.lock}, frontend-contract와 실행 계약 owner, docs/contracts/frontend-execution-v3.md의 public boundary를 읽어라. preflight stamp, 외부 positive 실행, negative 배치 cargo check, per-bin 진단 위치·코드 검증, facade reexport allowlist와 nightly public inventory 각각의 실패 모델과 비용을 적어라. d01–d30을 필드 접근, 생성, 불법 import, 수명 분리, 소유/복제 등 실제 금지 행위로 분류하고 같은 오류 코드가 서로 다른 회귀를 잡는지 확인하라. 벡터 재사용은 06, hosted 도구 설치는 02, architecture overlap은 09와 연결하라.

공개 계약이 발생시키는 실패를 계속 잡으면서 preflight·positive smoke·full negative/API 검사를 어떤 변경에서 각각 수행할지 제안하라. 심볼 경로·Rust feature·lock 변경이 공개 API에 간접 영향을 미치는 사례, 잘못된 이유로 컴파일 실패하는 false green, 무관한 nightly/진단 drift를 포함하라. 결과는 경로:줄, 실패 모드, 해당 케이스, 중복/유지 판단, 필요한 변경 조건, 향후 검증 증거 순으로 반환하라. 이 저장소의 외부 fixture와 downstream Host 수용을 구별하라.
```

## 11 · Clean SHA qualification, Nextest와 증거 검증

```text
quanta-gqlang-v2의 11 감사. git으로 루트·HEAD·dirty 상태를 확인하고 25c0fecd 기준 소스·설정·기존 로그만 읽어라. 테스트, 빌드, 훅, just, qualification, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다. 결과는 채팅으로 반환하라.

tools/qualification/{README.md,qualify-local.sh,qualify_local.py,tests}, tools/ci/{nextest_gate.py,doctest_gate.py,evidence.py,unittest_gate.py,run_local.py,tests/test_gates.py}, docs/language/release_discipline.md의 해당 부분을 읽어라. inventory→events→gate evidence→CI 재검증→receipt 연결, 시험 body가 빠지는 경우, fail-closed timeout/skip, source SHA/tree·실행 환경 바인딩, per-SHA receipt, 관리 worktree, 캐시, tool/advisory provenance를 그려라. 같은 자료의 재검증, gate의 자체 테스트, 기존 hosted 결과의 활용 가능성을 실제 위협 모델에 맞춰 평가하라. routine unittest 발견 대상과 별도 Cargo rebuild smoke의 비용을 구분하라. 같은 checkout의 실행 lock 배치는 01, 외부 fixture 세부 검증은 10에 맡긴다.

개인 개발의 편집·통합 체크, clean commit qualification, 공개·소비자 전달에서 필요한 증거와 단순화 가능한 보호를 구분하라. 날짜가 다른 receipt, 다른 플랫폼/툴체인, warm build cache, 빈 Nextest/doctest/negative 결과가 어떤 조건에서 무효인지 명시하라. 동일 SHA의 다른 실행으로 대체하는 방안을 제시하면 검증 대상·환경·검사집합·증거 발행자의 동등 조건을 적어라. 결과는 경로:줄, 보장, 실제 실패 사례 또는 검증 가설, 유지·통합·이동·삭제·보류, 권장 실행 빈도 순으로 반환하라.
```

## 12 · 결과 통합과 상황별 게이트 설계

```text
아래에 붙인 quanta-gqlang-v2 01–11 감사 결과로 단일 정적 결론을 작성하라. 기준은 25c0fecd다. 필요한 소스·설정만 읽을 수 있다. 테스트, 빌드, 훅, just, qualification, CI, 저장소 스크립트, 런타임, 네트워크 호출 실행 및 파일 수정은 금지한다.

1. 결과를 SHA와 경로:줄로 대조하라. 반복 실행, 의미 중복, 데이터·fixture 중복, 정책 drift, 실행 비용을 구별하라. 같은 결함을 여러 세션이 보고했다면 소유 단계에서 하나의 항목으로 묶고 추가 관찰 경계는 보존하라. 같은 이름이나 입력만 공유하는 경우에는 후보 상태를 유지하라.
2. 우선순위는 개발마다 반복되는 비용과 놓치는 계약의 위험을 함께 고려하라. 각 후보에 현행 호출 경로, 없어지는 반복, 남는 독립 oracle, 손실되는 보호, 필요한 보강 또는 보류 조건을 붙여라. 실측 기록의 SHA·환경이 다르면 절대값 비교를 보류하라.
3. 행은 docs-only, example/spec, crate 내부 동작, 공개 API/manifest/lock, CI/정책/PM, merge/main, release/consumer handoff, 탐색적 fuzz/stress로 나눠라. 열은 세션별 focused, 로컬 통합, hosted, clean SHA qualification, 발동 조건 및 생략 근거로 구성하라. shared 파일·의존 crate의 영향과 분류 실패 시 전체로 확장하는 조건을 포함하라. 활성 훅이 없다면 무거운 자동 훅을 기본 도입하지 마라.
4. 한 통합 세션이 기준 SHA나 확인할 변경을 고정하고, 중복 full run과 target/evidence 충돌을 조정하는 최소 운영 규칙을 제안하라. repo-wide 확인은 현재 just ci 규칙을 기준으로 하고, 게이트 계약과 AGENTS.md를 바꿀 후보는 별도 변경으로 표시하라. 지금 실행, 수정, commit, 배포를 하지 마라.
5. 최종 답변에 바로 단순화할 후보, 후속 실측 또는 독립 증명이 필요한 후보, 반드시 유지할 항목, 영향 범위와 되돌림 조건을 포함하라. 비용 실측은 추후 승인된 한 실행 세션이 동일 SHA와 cold/warm 조건을 고정하고 수행할 수 있게 지표만 정의하라.

아래에 세션 01–11의 결과를 붙인다.
```
