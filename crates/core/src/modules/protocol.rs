//! Typed protocol dispatch, envelopes, results, and submission uncertainty.
use anyhow::{Result, anyhow, bail};
use serde_json::Value;

/// A request may have taken effect. Callers must not automatically resubmit.
/// Retained in the anyhow error chain for duplicate-submit guards.
#[derive(Debug)]
pub struct Uncertain;

impl std::fmt::Display for Uncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("module outcome is unknown; do not retry automatically")
    }
}
impl std::error::Error for Uncertain {}

#[derive(Debug)]
struct Definitive {
    code: String,
    message: String,
}
impl std::fmt::Display for Definitive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "module error [{}]: {}", self.code, self.message)
    }
}
impl std::error::Error for Definitive {}

pub(super) fn validate_dispatch(kind: &str, method: &str) -> Result<()> {
    match (kind, method) {
        ("publisher", method) if !matches!(method, "transform" | "status") => Ok(()),
        ("transform", "transform") | ("status", "status") => Ok(()),
        _ => bail!("method is not supported by module type"),
    }
}

pub(super) fn decode_response(kind: &str, bytes: &[u8]) -> Result<Value> {
    decode_response_inner(kind, bytes).map_err(|error| {
        if error.is::<Definitive>() || error.is::<Uncertain>() {
            error
        } else {
            anyhow::Error::new(Uncertain).context(error)
        }
    })
}

fn decode_response_inner(kind: &str, bytes: &[u8]) -> Result<Value> {
    // Do not expose parser diagnostics or raw output: they may contain draft
    // text or credentials. Only sanitized provider-authored errors are shown.
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("invalid module response JSON"))?;
    let object = value
        .as_object()
        .ok_or_else(|| anyhow!("invalid module response envelope"))?;
    match object.get("ok").and_then(Value::as_bool) {
        Some(false) => {
            let error = object
                .get("error")
                .and_then(Value::as_object)
                .ok_or_else(|| anyhow!("invalid module error envelope"))?;
            if error.get("code").and_then(Value::as_str).is_none()
                || error.get("message").and_then(Value::as_str).is_none()
                || object.contains_key("result")
            {
                bail!("invalid module error envelope");
            }
            let code = error["code"].as_str().unwrap();
            if code.eq_ignore_ascii_case("unknown") || code.eq_ignore_ascii_case("outcome_unknown")
            {
                return Err(Uncertain.into());
            }
            // Provider-authored user-facing messages only; raw stderr, request
            // contents, and parser diagnostics are never surfaced or logged.
            let code: String = code
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                .take(64)
                .collect();
            let message: String = error["message"]
                .as_str()
                .unwrap()
                .chars()
                .filter(|c| !c.is_control())
                .take(240)
                .collect();
            return Err(Definitive {
                code: if code.is_empty() {
                    "provider_error".into()
                } else {
                    code
                },
                message: if message.trim().is_empty() {
                    "Check the module configuration and target.".into()
                } else {
                    message
                },
            }
            .into());
        }
        Some(true) if !object.contains_key("error") => (),
        _ => bail!("invalid module response envelope"),
    }
    let result = object
        .get("result")
        .ok_or_else(|| anyhow!("missing module result"))?;
    let valid = match kind {
        "publisher" => valid_receipt(result),
        "transform" => result.as_object().is_some_and(|r| {
            r.get("text").is_some_and(Value::is_string)
                && r.get("media").is_none_or(|m| {
                    m.as_array().is_some_and(|a| {
                        a.iter().all(|m| {
                            m.get("path").is_some_and(Value::is_string)
                                && m.get("mime").is_some_and(Value::is_string)
                        })
                    })
                })
        }),
        "status" => result.as_array().is_some_and(|items| {
            items.iter().all(|item| {
                item.get("text").is_some_and(Value::is_string)
                    && item.get("tone").is_some_and(Value::is_string)
            })
        }),
        _ => false,
    };
    if !valid {
        bail!("invalid typed module result");
    }
    Ok(result.clone())
}

fn valid_receipt(value: &Value) -> bool {
    let Some(r) = value.as_object() else {
        return false;
    };
    let Some(status) = r.get("status").and_then(Value::as_str) else {
        return false;
    };
    if !matches!(
        status,
        "published" | "scheduled" | "draft" | "accepted" | "completed"
    ) {
        return false;
    }
    if ["reference", "url", "at"]
        .iter()
        .any(|k| r.get(*k).is_some_and(|v| !v.is_null() && !v.is_string()))
    {
        return false;
    }
    if status == "scheduled" {
        return r
            .get("reference")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
            && r.get("at")
                .and_then(Value::as_str)
                .is_some_and(offset_timestamp);
    }
    true
}

fn offset_timestamp(s: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(s).is_ok()
}
