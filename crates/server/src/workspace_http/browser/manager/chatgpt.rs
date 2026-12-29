// SPDX-License-Identifier: AGPL-3.0-or-later

//! The broker owns OAuth and the loopback callback. Classification uses
//! only topics. Sending a brief requires a separate confirmed delegation.
use super::*;

pub(super) const SOCKET: &str = "chatgpt.sock";

fn port(value: &str) -> bool {
    value
        .parse::<u16>()
        .is_ok_and(|port| port != 0 && port.to_string() == value)
}

pub(super) fn panel_origin(origin: &str) -> bool {
    ["https://127.0.0.1", "https://localhost"]
        .iter()
        .any(|host| {
            origin == *host
                || origin
                    .strip_prefix(host)
                    .and_then(|rest| rest.strip_prefix(':'))
                    .is_some_and(port)
        })
}

pub(super) fn proof(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn exchange(
    directory: &Path,
    state: &State,
    request: &Request,
    binding: &Binding,
    origin: &str,
) -> Result<Outcome, Error> {
    if !panel_origin(origin) {
        return Err(Error::Forbidden);
    }
    // Pin saved registrations to the admin key across sessions. The broker
    // sees neither the underlying identifiers nor the browser's credentials.
    let identity = serde_json::to_vec(&(
        "ccp-manager-chatgpt-account-v1",
        &state.identity.trust().instance_id,
        binding.identity.principal_id.to_string(),
        binding.identity.key_id.to_string(),
    ))
    .map_err(|_encoding| Error::Unavailable)?;
    let account = format!("{:x}", Sha256::digest(identity));
    let mut frame = serde_json::json!({
        "provider": request.provider, "operation": request.operation,
        "nonce": request.nonce, "binding": binding.code, "account": account,
        "origin": origin, "topics": request.topics, "proof": request.proof,
    });
    if let Some(task) = &request.task {
        frame
            .as_object_mut()
            .ok_or(Error::Unavailable)?
            .insert("task".into(), serde_json::json!(task));
    }
    let frame = request.encode_frame(frame)?;
    let limit = match request.operation {
        Operation::Prepare => 4096,
        // Allow JSON escapes in addition to the decoded answer's byte cap.
        Operation::Delegate => 12 * 1024,
        _ => 256,
    };
    socket::exchange(&directory.join(SOCKET), &frame, limit, 25)
}

// Accept exactly the authorization parameters emitted by the local broker.
// The literal prefix precludes credentials, alternate authorities and paths.
// Compare the decoded callback literally too, without URL normalization.
pub(super) fn authorize_url(url: &str) -> bool {
    const PREFIX: &str = "https://auth.openai.com/api/accounts/authorize?";
    let Some(query) = url.strip_prefix(PREFIX) else {
        return false;
    };
    if !query
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-_%+&=".contains(&b))
    {
        return false;
    }
    let mut seen = std::collections::HashSet::new();
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if !valid_parameter(&key, &value) || !seen.insert(key) {
            return false;
        }
    }
    seen.len() == 10 + usize::from(seen.contains("agent_name_hint"))
        && seen.len() == query.split('&').count()
}

fn valid_parameter(key: &str, value: &str) -> bool {
    match key {
        "redirect_uri" => value
            .strip_prefix("http://127.0.0.1:")
            .and_then(|host| host.strip_suffix("/auth/callback"))
            .is_some_and(port),
        "response_type" => value == "code",
        "resource" => value == "https://api.openai.com/v1",
        "scope" => {
            value == "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
        }
        "code_challenge_method" => value == "S256",
        "agent_name_hint" => value == "CCP Manager",
        "ext_agent_host_id" => Uuid::parse_str(value)
            .is_ok_and(|id| id.get_version_num() == 4 && id.urn().to_string() == value),
        "client_id" => {
            (1..=256).contains(&value.len())
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        }
        "state" | "nonce" | "code_challenge" => {
            value.len() == 43
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        }
        _ => false,
    }
}
