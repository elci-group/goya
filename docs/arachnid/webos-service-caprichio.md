# webOS Service Access Caprichio

Contract: `goya.platform.webos.service_access.v1` · recipe `0.0.1`.

## NEON paired-tune denial (27 November 2026)

On the NEON, a paired client's `ssap://tv/openChannel` request is refused
with `errorCode` 401 and no session wording — the pairing is valid (channel
discovery through the same session works). A bare 401 therefore refuses that
one request only: the pairing and its saved key survive, the operation stays
allowed, and the next explicit selection asks the TV again (no sticky
lockout). The raw TV refusal text is surfaced in the card notice
(`TV refused this paired request; the pairing stands (<raw>)`) for
diagnosis. Only a 401 whose text mentions the session or registration
(`is_session_expiry`) is genuine expiry that revokes pairing. Earlier
behaviour revoked the pairing on every refused tune, which is why
forgetting and re-pairing never resolved the failure.

The NEON also resets SSAP connections from the LAN; the second-screen
endpoint is reachable only from the TV itself (loopback), so pairing and
denials can only be exercised by the app on the TV, not by LAN probes.

The NEON owner observed both `Denied method call getChannelList` from
`iepg` and `not permitted to send.com.webos.service.apiadapter` while
tuning. Those replies describe the calling app's access to private Luna
services. A Chromium version or a successful Developer Mode install does
not grant that access. Adding an arbitrary permission to `appinfo.json`
does not establish authorization either.

This caprichio provides an independent, viewer-authorized route through
LG's second-screen protocol (SSAP). It includes a dependency-free Rust
capability policy, declaration normalization and deterministic browser
factory generation. Arachnid lowers it into its generated `apps.js` for
scenes that explicitly declare a control endpoint. The recipe does not
change system roles, impersonate an LG app, forge a signed manifest, use
root, proxy arbitrary Luna messages or use Developer Mode SSH for actions.

## Declaration and use

The launcher remains `.gscene`. Its existing television declaration adds:

```text
@state { tv_control_status: text = "Select Connect and approve the TV prompt." host; }
@apps tv {
  id: "apps.tv";
  television: "uk";
  control-endpoint: "ws://127.0.0.1:3000";
  field control_status: state.tv_control_status;
  // Existing television fields, preview cells and declared apps go here.
}
```

The fragment shows additions to an existing, complete `@apps` declaration;
it is not a standalone scene. Its D2 network requests may address:

| Request | Behaviour |
| --- | --- |
| `tv control pair` | Connect and register with the TV; wait for its approval |
| `tv control disconnect` | Close the session and reject outstanding requests |
| `tv control forget` | Disconnect and remove this app's locally saved client credential |
| `tv tune SLOT` | Select that card's mapped channel using the registered session |
| `tv input SLOT` | Switch that detected HDMI source using the registered session |

`Settings → TV control` exposes Connect, Disconnect and Forget connection.
No connection is opened at startup. Connect initiates the ordinary TV
pairing prompt; the TV decides whether to register the client. A saved key
is presented only during a later explicit Connect. Forget removes the
local credential, not the TV's record of previously trusted clients.

Pairing never queues or replays a channel selection or input switch. Once
registration completes, read-only discovery can populate native channel
IDs and HDMI cards. The viewer then selects the desired card again.
Mapped XMLTV IDs never stand in for native tuner IDs. A native channel ID
returned by authorized discovery can enable a tuner preview, but does not
prove that the TV permits the preview MIME type or decoder.

## Reuse outside Arachnid

```rust
use goya_caprichios::webos_service_caprichio::{Declaration, Operation};

let artifact = Declaration {
    client_id: "com.example.tv.guide".into(),
    operations: vec![Operation::TuneChannel],
    ..Default::default()
}.normalize()?.lower_checked(true)?;
```

`artifact.source` defines `GoyaWebosControl.create` in a browser environment;
`artifact.config_json` is the normalized configuration. Construction makes
no connection. The host supplies a user-facing Connect action and handles
the returned promises:

```javascript
const tv = GoyaWebosControl.create({
  endpoint: "ws://127.0.0.1:3000",
  clientId: "com.example.tv.guide",
  operations: ["tune"],
  onStatus: status => showConnectionStatus(status)
});
await tv.pair();                         // TV approves registration
await tv.request("tune", {channelNumber: "1"}); // a separate user action
```

The factory is a direct platform-caprichio export, like the webOS engine
fact table; it is not advertised as a new generic draft-catalog recipe.
`lower_checked(true)` reports that the target has WebSocket and Promise.
It is not a device-access attestation. The browser factory independently
checks transport presence before connecting.

## Capability and lifecycle contract

| Operation | SSAP URI | Requested permission |
| --- | --- | --- |
| Tune channel | `tv/openChannel` | `CONTROL_INPUT_TV` |
| Read channel identities | `tv/getChannelList` | `READ_TV_CHANNEL_LIST` |
| Read inputs | `tv/getExternalInputList` | `READ_INPUT_DEVICE_LIST` |
| Switch HDMI input | `tv/switchInput` | `CONTROL_INPUT_TV` |

Only permissions for declared operations enter the registration manifest.
There are no launch, power, text-input, keyboard, mouse or settings grants.
The transport exposes named operations, not an arbitrary URI relay.
Channel numbers and HDMI IDs are validated and serialized as JSON.

The Rust policy distinguishes Unknown, Allowed, Denied and Unsupported for
each operation and transport. Unknown never authorizes native Luna access.
An observed native denial stays denied until the host supplies new
evidence. Pairing state cannot turn a private Luna denial into a native
grant. SSAP 403 denies that operation for the current session; 401 clears
the credential and invalidates the whole session. A new registration is
needed after revocation. Pairing itself is not proof that every requested
operation will succeed.

Keys are scoped to endpoint, application ID and declared operations. They
are stored through the app's local storage, with memory-only behaviour if
storage is unavailable. Credentials never enter scene source, canonical
IR, status callbacks or public state inspection. Debug output does not
contain server payloads. Endpoints allow plaintext only on loopback port
3000; other hosts require `wss` on port 3001 with normal certificate checks.
There is no TLS-validation override, origin spoofing or endpoint scanning.

Pairing and action requests have finite timeouts; there are at most eight
pending action requests. Responses are correlated to their request IDs.
Disconnect, cancellation and revocation reject outstanding promises and
cancel their timers. Connection generations reject stale responses.
Mutating requests are never automatically retried: a timeout or dropped
connection can leave the outcome unknown. The launcher disconnects when
hidden or closed. It does not silently reconnect on resume.

## Validation and device limits

The Rust tests cover both reported NEON denial formats, per-operation
routes, revocation, endpoint restrictions and deterministic normalization.
JavaScript fixtures cover registration versus a prompt, consent, minimal
permissions, credential scope, denial, revocation, cancellation, timeout,
late/duplicate responses and bounded concurrency. The launcher browser
harness explicitly approves a simulated TV prompt, then checks SSAP
tuning, input selection, native-ID preview mapping and the absence of
private tuning/EPG calls. These are protocol fixtures, not real TV playback.

A separate unauthenticated SSAP hello attempt to the NEON's network
endpoint was reset before registration. That is not evidence that pairing
works or that the endpoint can be reached from the app itself. Physical
registration and tuning remain unverified until the owner connects and
the TV approves it. A webOS Hub licensee may omit or restrict this service.
If connection, TLS, origin policy, pairing or an operation is refused, the
caprichio reports the refusal and retains the numbered-guide/manual-remote
fallback. It cannot manufacture platform privileges.

## Sources

* [LG public Luna service API inventory](https://webostv.developer.lge.com/develop/references/luna-service-introduction)
* [LG Connect SDK registration implementation](https://github.com/ConnectSDK/Connect-SDK-Android-Core/blob/master/src/com/connectsdk/service/webos/WebOSTVServiceSocketClient.java)
* [LG Connect SDK permission sets and channel list parsing](https://github.com/ConnectSDK/Connect-SDK-Android-Core/blob/master/src/com/connectsdk/service/webos/WebOSTVDeviceService.java)
* [LG Connect SDK channel and input control implementation](https://github.com/ConnectSDK/Connect-SDK-Android-Core/blob/master/src/com/connectsdk/service/WebOSTVService.java)

Sources were checked on 27 November 2026. API references do not establish
compatibility with the NEON; its denial observations are device evidence.
