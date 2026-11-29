//! webOS service access without assuming that an app owns private Luna APIs.
//!
//! The factory supplies a bounded, viewer-paired second-screen client. It
//! does not grant Luna privileges, provide a root relay, or replay a denied
//! action after pairing. Device authorization remains the TV's decision.

use std::collections::BTreeSet;
use std::fmt;
use std::net::IpAddr;

pub const CONTRACT: &str = "goya.platform.webos.service_access.v1";
pub const RECIPE_VERSION: &str = "0.0.1";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Operation {
    TuneChannel,
    ListChannels,
    ListInputs,
    SwitchInput,
}

impl Operation {
    pub const ALL: [Self; 4] = [
        Self::TuneChannel,
        Self::ListChannels,
        Self::ListInputs,
        Self::SwitchInput,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::TuneChannel => "tune",
            Self::ListChannels => "channels",
            Self::ListInputs => "inputs",
            Self::SwitchInput => "input",
        }
    }

    pub const fn permission(self) -> &'static str {
        match self {
            Self::TuneChannel | Self::SwitchInput => "CONTROL_INPUT_TV",
            Self::ListChannels => "READ_TV_CHANNEL_LIST",
            Self::ListInputs => "READ_INPUT_DEVICE_LIST",
        }
    }

    pub const fn ssap_uri(self) -> &'static str {
        match self {
            Self::TuneChannel => "ssap://tv/openChannel",
            Self::ListChannels => "ssap://tv/getChannelList",
            Self::ListInputs => "ssap://tv/getExternalInputList",
            Self::SwitchInput => "ssap://tv/switchInput",
        }
    }
}

/// Unknown is not authorization. A denial is scoped to one operation and
/// one transport; it does not imply that another transport is authorized.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Access {
    #[default]
    Unknown,
    Allowed,
    Denied,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Pairing {
    #[default]
    Unpaired,
    AwaitingApproval,
    Registered,
    Revoked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    NativeLuna,
    PairedSecondScreen,
    NeedsPairing,
    AwaitingApproval,
    Unavailable,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCapabilities {
    pub native: [Access; 4],
    pub second_screen: [Access; 4],
    pub websocket_available: bool,
    pub pairing: Pairing,
}

impl RuntimeCapabilities {
    pub fn route(&self, operation: Operation) -> Route {
        let index = operation as usize;
        if self.native[index] == Access::Allowed {
            return Route::NativeLuna;
        }
        if !self.websocket_available
            || matches!(
                self.second_screen[index],
                Access::Denied | Access::Unsupported
            )
        {
            return Route::Unavailable;
        }
        match self.pairing {
            Pairing::Registered => Route::PairedSecondScreen,
            Pairing::AwaitingApproval => Route::AwaitingApproval,
            Pairing::Unpaired | Pairing::Revoked => Route::NeedsPairing,
        }
    }

    pub fn deny_native(&mut self, operation: Operation) {
        self.native[operation as usize] = Access::Denied;
    }

    pub fn revoke_pairing(&mut self) {
        self.pairing = Pairing::Revoked;
        self.second_screen = [Access::Unknown; 4];
    }
}

pub fn is_access_denied(code: Option<i32>, text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    matches!(code, Some(401 | 403))
        || text.contains("denied method call")
        || text.contains("not permitted to send")
        || text.contains("permission denied")
        || text.contains("access denied")
}

/// A bare 401 (no session wording) denies one operation — the NEON reports
/// paired `ssap://tv/openChannel` refusals this way — and is not session
/// expiry. Only 401 replies that talk about the session/registration revoke
/// the pairing; a key that is still valid must survive an operation denial.
pub fn is_session_expiry(code: Option<i32>, text: &str) -> bool {
    if code != Some(401) {
        return false;
    }
    let text = text.to_ascii_lowercase();
    text.contains("session") || text.contains("registr") || text.contains("client-key")
}

/// Packaged web apps may use plaintext only to their own loopback service.
/// Other endpoints require TLS and normal host certificate validation.
pub fn endpoint_allowed(endpoint: &str) -> bool {
    let (secure, rest) = match endpoint.strip_prefix("wss://") {
        Some(rest) => (true, rest),
        None => match endpoint.strip_prefix("ws://") {
            Some(rest) => (false, rest),
            None => return false,
        },
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let Some((host, port)) = rest.rsplit_once(':') else {
        return false;
    };
    if port != if secure { "3001" } else { "3000" } || host.is_empty() {
        return false;
    }
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(ip) = host.parse::<IpAddr>() {
        return if secure {
            !ip.is_unspecified() && !ip.is_multicast()
        } else {
            ip.is_loopback()
        };
    }
    secure
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Declaration {
    pub client_id: String,
    pub endpoint: String,
    pub operations: Vec<Operation>,
    pub pairing_timeout_ms: u32,
    pub request_timeout_ms: u32,
    pub max_pending: u8,
}

impl Default for Declaration {
    fn default() -> Self {
        Self {
            client_id: "goya.webos.control".into(),
            endpoint: "ws://127.0.0.1:3000".into(),
            operations: Operation::ALL.to_vec(),
            pairing_timeout_ms: 60_000,
            request_timeout_ms: 8_000,
            max_pending: 8,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Diagnostic {
    InvalidEndpoint,
    InvalidClientId,
    NoOperations,
    DuplicateOperation,
    InvalidBounds,
    MissingWebSocket,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidClientId => "TV control requires an application-scoped client ID",
            Self::InvalidEndpoint => {
                "second-screen endpoint must be ws://loopback:3000 or wss://host:3001"
            }
            Self::NoOperations => "at least one TV operation must be declared",
            Self::DuplicateOperation => "TV operations must be unique",
            Self::InvalidBounds => {
                "pairing/request bounds must be 1–60 seconds and pending requests 1–8"
            }
            Self::MissingWebSocket => "the target must provide WebSocket and Promise",
        })
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ir(Declaration);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Artifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub config_json: String,
    /// Reusable factory source; constructing it proves no device access.
    pub source: String,
}

impl Declaration {
    pub fn normalize(mut self) -> Result<Ir, Diagnostic> {
        if self.client_id.is_empty()
            || self.client_id.len() > 128
            || !self
                .client_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
        {
            return Err(Diagnostic::InvalidClientId);
        }
        if !endpoint_allowed(&self.endpoint) {
            return Err(Diagnostic::InvalidEndpoint);
        }
        if self.operations.is_empty() {
            return Err(Diagnostic::NoOperations);
        }
        let set: BTreeSet<_> = self.operations.iter().copied().collect();
        if set.len() != self.operations.len() {
            return Err(Diagnostic::DuplicateOperation);
        }
        if !(1000..=60_000).contains(&self.pairing_timeout_ms)
            || !(1000..=60_000).contains(&self.request_timeout_ms)
            || !(1..=8).contains(&self.max_pending)
        {
            return Err(Diagnostic::InvalidBounds);
        }
        self.operations = set.into_iter().collect();
        Ok(Ir(self))
    }
}

impl Ir {
    pub fn lower_checked(&self, websocket_and_promise: bool) -> Result<Artifact, Diagnostic> {
        if !websocket_and_promise {
            return Err(Diagnostic::MissingWebSocket);
        }
        let d = &self.0;
        let operations = d
            .operations
            .iter()
            .map(|o| format!("\"{}\"", o.name()))
            .collect::<Vec<_>>()
            .join(",");
        let config_json = format!("{{\"endpoint\":\"{}\",\"clientId\":\"{}\",\"operations\":[{}],\"pairingTimeoutMs\":{},\"requestTimeoutMs\":{},\"maxPending\":{}}}", d.endpoint, d.client_id, operations, d.pairing_timeout_ms, d.request_timeout_ms, d.max_pending);
        let canonical_ir = format!("contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\nconfig={config_json}\nconsent=tv_registration\nreplay_after_pairing=never\nprivate_luna_escalation=none\n");
        Ok(Artifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir,
            config_json,
            source: include_str!("webos_service_runtime.js")
                .replace("__SERVICE_CONTRACT__", CONTRACT),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_observed_neon_errors_are_authorization_denials() {
        assert!(is_access_denied(
            None,
            "Denied method call getChannelList for category /"
        ));
        assert!(is_access_denied(
            None,
            "not permitted to send.com.webos.service.apiadapter"
        ));
        assert!(is_access_denied(Some(403), ""));
        assert!(!is_access_denied(Some(-1), "Unknown method"));
        assert!(!is_access_denied(None, "connection timeout"));
        assert!(is_session_expiry(Some(401), "session not registered"));
        assert!(is_session_expiry(Some(401), "unknown client-key"));
        assert!(!is_session_expiry(Some(401), "unauthorized"));
        assert!(!is_session_expiry(Some(403), "access denied"));
        assert!(!is_session_expiry(None, "session not registered"));
    }

    #[test]
    fn authorization_is_specific_and_requires_registration() {
        let mut c = RuntimeCapabilities {
            websocket_available: true,
            ..Default::default()
        };
        assert_eq!(c.route(Operation::TuneChannel), Route::NeedsPairing);
        c.deny_native(Operation::TuneChannel);
        c.pairing = Pairing::AwaitingApproval;
        assert_eq!(c.route(Operation::TuneChannel), Route::AwaitingApproval);
        c.pairing = Pairing::Registered;
        assert_eq!(c.route(Operation::TuneChannel), Route::PairedSecondScreen);
        c.second_screen[Operation::TuneChannel as usize] = Access::Denied;
        assert_eq!(c.route(Operation::TuneChannel), Route::Unavailable);
        assert_eq!(c.route(Operation::ListInputs), Route::PairedSecondScreen);
        c.revoke_pairing();
        assert_eq!(c.route(Operation::ListInputs), Route::NeedsPairing);
    }

    #[test]
    fn native_allowed_does_not_depend_on_pairing() {
        let mut c = RuntimeCapabilities::default();
        c.native[Operation::TuneChannel as usize] = Access::Allowed;
        assert_eq!(c.route(Operation::TuneChannel), Route::NativeLuna);
        c.deny_native(Operation::TuneChannel);
        assert_eq!(c.route(Operation::TuneChannel), Route::Unavailable);
    }

    #[test]
    fn endpoints_do_not_allow_remote_plaintext_or_arbitrary_uris() {
        for e in [
            "ws://127.0.0.1:3000",
            "ws://[::1]:3000/",
            "wss://192.168.1.182:3001",
            "wss://tv.local:3001",
        ] {
            assert!(endpoint_allowed(e), "{e}");
        }
        for e in [
            "ws://192.168.1.182:3000",
            "ws://tv.local:3000",
            "luna://com.webos.service.apiadapter",
            "wss://user@tv:3001",
            "wss://tv:3001/path",
            "wss://tv:3001?x=1",
            "wss://0.0.0.0:3001",
            "ws://127.0.0.1:3000\\\"",
            "wss://tv:03001",
        ] {
            assert!(!endpoint_allowed(e), "{e}");
        }
    }

    #[test]
    fn generated_factory_is_deterministic_and_least_permission() {
        let d = Declaration {
            operations: vec![Operation::TuneChannel],
            ..Default::default()
        };
        let ir = d.normalize().unwrap();
        let a = ir.lower_checked(true).unwrap();
        assert_eq!(a, ir.lower_checked(true).unwrap());
        assert!(a.config_json.contains("[\"tune\"]"));
        assert!(a.source.contains("CONTROL_INPUT_TV"));
        assert!(!a.source.contains("com.webos.service.apiadapter"));
        assert!(ir.lower_checked(false).is_err());
        assert!(Declaration {
            max_pending: 9,
            ..Default::default()
        }
        .normalize()
        .is_err());
        assert!(Declaration {
            operations: vec![],
            ..Default::default()
        }
        .normalize()
        .is_err());
        assert!(Declaration {
            operations: vec![Operation::TuneChannel; 2],
            ..Default::default()
        }
        .normalize()
        .is_err());
    }
}
