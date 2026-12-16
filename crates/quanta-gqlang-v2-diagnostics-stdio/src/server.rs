//! Typed private NDJSON protocol. This is not JSON-RPC or LSP.

use std::io::{self, Write};

use quanta_gqlang_v2_frontend_contract::{FrontendBudgetV2, OpenAnalysisAuthorityV2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::handlers::v3_diagnostics::{handle_v3_diagnostics_v2, AnalysisPayloadV2};

pub const READ_ONLY_METHOD_NAMES_V2: [&str; 1] = ["v3_diagnostics"];
const RESPONSE_LIMIT_FALLBACK_V2: &[u8] =
    br#"{"id":null,"ok":false,"error":{"code":"response_limit_exceeded","message":"response exceeds configured limit"}}"#;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestV2 {
    pub id: Value,
    pub method: String,
    pub source_id: u32,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WireDiagnosticV2 {
    pub stage: &'static str,
    pub code: &'static str,
    pub severity: &'static str,
    pub message: String,
    pub source_id: u32,
    pub span_start: usize,
    pub span_end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProtocolErrorV2 {
    pub code: &'static str,
    pub message: String,
}

impl ProtocolErrorV2 {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[derive(Debug, Serialize)]
struct SuccessResponseV2<'a> {
    id: &'a Value,
    ok: bool,
    method: &'static str,
    #[serde(flatten)]
    payload: AnalysisPayloadV2,
}

#[derive(Debug, Serialize)]
struct ErrorResponseV2<'a> {
    id: &'a Value,
    ok: bool,
    error: ProtocolErrorV2,
}

/// Private staging buffer. The writer never copies a chunk beyond the payload
/// limit, and only a fully serialized value can reach the transport.
struct ResponseBuffer {
    bytes: Vec<u8>,
    limit: usize,
    exceeded: bool,
}

impl Write for ResponseBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let Some(end) = self
            .bytes
            .len()
            .checked_add(bytes.len())
            .filter(|&end| end <= self.limit)
        else {
            self.exceeded = true;
            return Err(io::Error::other(
                "serialized response exceeds its byte limit",
            ));
        };
        if end > self.bytes.capacity() {
            // Match serde_json's small starting buffer and retain geometric
            // growth while keeping requested capacity within the limit.
            let growth = self.bytes.capacity().saturating_mul(2).max(128);
            let capacity = end.max(growth.min(self.limit));
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct DiagnosticsServerV2 {
    authority: OpenAnalysisAuthorityV2,
}

impl DiagnosticsServerV2 {
    pub fn try_standard() -> Result<Self, ProtocolErrorV2> {
        let budget = FrontendBudgetV2::standard_v2().map_err(|error| {
            ProtocolErrorV2::new(
                "configuration_error",
                format!("{}: {}", error.code(), error.message()),
            )
        })?;
        Self::try_with_budget(budget)
    }

    pub fn try_with_budget(budget: FrontendBudgetV2) -> Result<Self, ProtocolErrorV2> {
        if usize::try_from(budget.max_response_bytes()).unwrap_or(usize::MAX)
            < RESPONSE_LIMIT_FALLBACK_V2.len()
        {
            return Err(ProtocolErrorV2::new(
                "configuration_error",
                format!(
                    "max_response_bytes must be at least {}",
                    RESPONSE_LIMIT_FALLBACK_V2.len()
                ),
            ));
        }
        let authority = OpenAnalysisAuthorityV2::try_empty_v2(budget).map_err(|error| {
            ProtocolErrorV2::new(
                "configuration_error",
                format!("{}: {}", error.code(), error.message()),
            )
        })?;
        Ok(Self { authority })
    }

    #[must_use]
    pub const fn budget(&self) -> &FrontendBudgetV2 {
        self.authority.budget()
    }

    pub(crate) fn frame_limit(&self) -> usize {
        usize::try_from(self.budget().max_frame_bytes()).unwrap_or(usize::MAX)
    }

    pub(crate) fn frame_limit_error(&self) -> ProtocolErrorV2 {
        ProtocolErrorV2::new(
            "frame_limit_exceeded",
            format!("request exceeds max_frame_bytes {}", self.frame_limit()),
        )
    }

    pub fn dispatch(&self, line: &[u8]) -> Result<Vec<u8>, ProtocolErrorV2> {
        if line.len() > self.frame_limit() {
            return Err(self.frame_limit_error());
        }
        let request: RequestV2 = serde_json::from_slice(line)
            .map_err(|error| ProtocolErrorV2::new("invalid_request", error.to_string()))?;
        validate_id(&request.id)?;
        if request.method != READ_ONLY_METHOD_NAMES_V2[0] {
            return self.serialize_error(
                &request.id,
                ProtocolErrorV2::new(
                    "method_not_allowed",
                    format!("method `{}` is not allowed", request.method),
                ),
            );
        }
        let source_limit = usize::try_from(self.budget().max_source_bytes()).unwrap_or(usize::MAX);
        if request.source.len() > source_limit {
            return self.serialize_error(
                &request.id,
                ProtocolErrorV2::new(
                    "source_limit_exceeded",
                    format!("source exceeds max_source_bytes {source_limit}"),
                ),
            );
        }
        match handle_v3_diagnostics_v2(request.source_id, &request.source, &self.authority) {
            Ok(payload) => self.serialize_bounded(&SuccessResponseV2 {
                id: &request.id,
                ok: true,
                method: READ_ONLY_METHOD_NAMES_V2[0],
                payload,
            }),
            Err(error) => self.serialize_error(&request.id, error),
        }
    }

    pub fn render_transport_error(&self, error: ProtocolErrorV2) -> Vec<u8> {
        self.serialize_error(&Value::Null, error)
            .unwrap_or_else(|_| RESPONSE_LIMIT_FALLBACK_V2.to_vec())
    }

    fn serialize_error(
        &self,
        id: &Value,
        error: ProtocolErrorV2,
    ) -> Result<Vec<u8>, ProtocolErrorV2> {
        self.serialize_bounded(&ErrorResponseV2 {
            id,
            ok: false,
            error,
        })
    }

    fn serialize_bounded<T: Serialize>(&self, value: &T) -> Result<Vec<u8>, ProtocolErrorV2> {
        let limit = usize::try_from(self.budget().max_response_bytes()).unwrap_or(usize::MAX);
        serialize_response(value, limit)
    }
}

fn serialize_response<T: Serialize>(value: &T, limit: usize) -> Result<Vec<u8>, ProtocolErrorV2> {
    let mut output = ResponseBuffer {
        bytes: Vec::new(),
        limit,
        exceeded: false,
    };
    let serialized = serde_json::to_writer(&mut output, value);
    if output.exceeded {
        return Err(ProtocolErrorV2::new(
            "response_limit_exceeded",
            format!("serialized response exceeds max_response_bytes {limit}"),
        ));
    }
    serialized.map_err(|error| ProtocolErrorV2::new("serialization_error", error.to_string()))?;
    Ok(output.bytes)
}

#[cfg(test)]
mod tests {
    use super::serialize_response;
    use serde::ser::SerializeSeq;
    use serde::{Serialize, Serializer};
    use std::cell::Cell;

    #[expect(
        clippy::expect_used,
        reason = "pin exact serializer refusal and tail visitation"
    )]
    #[test]
    fn oversized_response_stops_before_serializing_later_fields() {
        struct Projection<'a> {
            first: &'a str,
            visited_tail: &'a Cell<bool>,
        }

        impl Serialize for Projection<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut seq = serializer.serialize_seq(Some(2))?;
                seq.serialize_element(&self.first)?;
                self.visited_tail.set(true);
                seq.serialize_element(&0_u8)?;
                seq.end()
            }
        }

        let visited_tail = Cell::new(false);
        let projection = Projection {
            first: "🙂\n",
            visited_tail: &visited_tail,
        };
        // The escaped first element consumes nine bytes including the opening
        // bracket. The rejected projection must never visit the second element.
        let error = serialize_response(&projection, 8).expect_err("first element exceeds cap");
        assert_eq!(error.code, "response_limit_exceeded");
        assert!(!visited_tail.get());
        let expected = b"[\"\xf0\x9f\x99\x82\\n\",0]";
        assert_eq!(
            serialize_response(&projection, expected.len())
                .expect("exact cap")
                .as_slice(),
            expected
        );
        assert!(visited_tail.get());
    }
}

fn validate_id(id: &Value) -> Result<(), ProtocolErrorV2> {
    if matches!(id, Value::String(_) | Value::Number(_)) {
        Ok(())
    } else {
        Err(ProtocolErrorV2::new(
            "invalid_id",
            "id must be a JSON string or number",
        ))
    }
}
