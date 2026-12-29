//! v14: stable per-Roblox-account MCP endpoint, stored on Syaa Hub's relay
//! server (`mcp.syahub.biz.id`), so deleting/reinstalling the app and signing
//! in with the same Roblox account keeps the same MCP address.
//!
//! Anti-hijack: the Roblox user id is public, so it alone never reclaims an
//! account. First claim returns a one-time recovery code (shown once, never
//! stored by the app); reclaim after a reinstall requires that code (or the
//! current token). No Roblox cookie/session ever leaves the app for this.

use serde_json::{json, Value as J};

#[derive(Clone, Debug)]
pub enum AccountResult {
    /// First claim (created) or reclaim/regenerate: adopt slug + token.
    Adopted {
        user_id: u64,
        slug: String,
        endpoint: String,
        token: String,
        recovery_code: Option<String>,
        created: bool,
    },
    /// Account already claimed; the person must enter the recovery code.
    ProofRequired { user_id: u64 },
    Error(String),
}

fn origin() -> String {
    std::env::var("RUSTUDIO_MCP_PUBLIC_ORIGIN")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://mcp.syahub.biz.id".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn post(path: &str, body: &J) -> Result<(u16, J), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent(concat!("SyaaStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    let url = format!("{}{path}", origin());
    let mut resp = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .send(body.to_string().as_bytes())
        .map_err(|e| format!("{e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(|e| format!("{e}"))?;
    let value = serde_json::from_str(&text).unwrap_or(J::Null);
    Ok((status, value))
}

#[cfg(target_arch = "wasm32")]
fn post(_path: &str, _body: &J) -> Result<(u16, J), String> {
    Err("account registry is native-only for now".to_string())
}

fn adopt(user_id: u64, v: &J) -> AccountResult {
    let slug = v["slug"].as_str().unwrap_or_default().to_string();
    let token = v["token"].as_str().unwrap_or_default().to_string();
    if slug.len() != 20 || token.len() < 16 {
        return AccountResult::Error("relay returned an incomplete account".to_string());
    }
    AccountResult::Adopted {
        user_id,
        endpoint: v["endpoint"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}/__mcp/u/{slug}", origin())),
        slug,
        token,
        recovery_code: v["recovery_code"].as_str().map(str::to_string),
        created: v["created"].as_bool().unwrap_or(false),
    }
}

/// Claim (first time) or probe: without proof an existing account answers
/// `ProofRequired` and leaks neither slug nor token.
pub fn claim(user_id: u64, username: &str) -> AccountResult {
    match post(
        "/__mcp_account/claim",
        &json!({ "user_id": user_id.to_string(), "username": username }),
    ) {
        Ok((200, v)) => adopt(user_id, &v),
        Ok((403, _)) => AccountResult::ProofRequired { user_id },
        Ok((status, v)) => AccountResult::Error(format!(
            "relay HTTP {status}: {}",
            v["error"].as_str().unwrap_or("unknown")
        )),
        Err(e) => AccountResult::Error(e),
    }
}

/// Reclaim after reinstall with the recovery code the person saved.
pub fn reclaim(user_id: u64, username: &str, recovery_code: &str) -> AccountResult {
    match post(
        "/__mcp_account/claim",
        &json!({
            "user_id": user_id.to_string(),
            "username": username,
            "proof": { "type": "recovery", "code": recovery_code },
        }),
    ) {
        Ok((200, v)) => adopt(user_id, &v),
        Ok((403, _)) => AccountResult::Error("recovery code rejected".to_string()),
        Ok((status, v)) => AccountResult::Error(format!(
            "relay HTTP {status}: {}",
            v["error"].as_str().unwrap_or("unknown")
        )),
        Err(e) => AccountResult::Error(e),
    }
}

/// Rotate the token (endpoint stays). Proof is the current token; the relay
/// also revokes paired OAuth clients for this account endpoint.
pub fn regenerate(user_id: u64, current_token: &str) -> AccountResult {
    match post(
        "/__mcp_account/regenerate",
        &json!({
            "user_id": user_id.to_string(),
            "proof": { "type": "token", "token": current_token },
        }),
    ) {
        Ok((200, v)) => adopt(user_id, &v),
        Ok((403, _)) => AccountResult::Error("current token rejected by relay".to_string()),
        Ok((status, v)) => AccountResult::Error(format!(
            "relay HTTP {status}: {}",
            v["error"].as_str().unwrap_or("unknown")
        )),
        Err(e) => AccountResult::Error(e),
    }
}
