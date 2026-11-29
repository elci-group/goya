# Maja Production Web Profile: `maja.web.v1`

**Status**: **Draft** — Not yet implemented
**Target**: Production qualification for browser deployment
**Based on**: GSSH/4 (decisions D1–D15) + production hardening decisions

---

## 1. Profile Definition

```text
Profile ID: maja.web.v1
Contract:   MAJA-WEB-IR/1 (to be defined)
Handoff:    GSSH/4
Qualification: Production
```

This profile admits the **full interactive construct set** from `maja.web.local.v2` plus production qualifiers:
- No experimental markers in output
- `--release` flag permitted
- All browser targets (not just desktop)
- Real assistive technology verification required
- Performance budgets enforced

---

## 2. Construct Coverage (Must Match v2/v3 + Production Qualifiers)

| Construct | v2/v3 Status | v1 Requirement |
|-----------|--------------|----------------|
| `@cell`, nesting | ✅ | ✅ |
| `position_p`, `extent_p` | ✅ | ✅ + sub-pixel accuracy |
| `text-size-p` | ✅ | ✅ |
| `stroke` + `stroke-width-p` | ✅ | ✅ |
| `text` on `@cell`/`@button` | ✅ | ✅ |
| `wrap` | ✅ | ✅ |
| `fill` | ✅ | ✅ |
| `@button` + D1 `@interaction` | ✅ | ✅ |
| `@input` | ✅ | ✅ + IME, `inputmode`, autocomplete |
| `from` bindings | ✅ | ✅ |
| `@state … session` | ✅ | ✅ |
| `@state … durable` | ✅ | ✅ + IndexedDB required for >1MiB |
| `@persistence` (GSSH/4) | ✅ | ✅ + migration `move` verified |
| `@iden` (GSSH/4) | ✅ | ✅ + real AT verification |
| `@platform` (GSSH/4) | ❌ (refused) | ✅ `browser` rules implemented |
| `@desktop` (GSSH/4) | ✅ | ✅ + mobile viewport handling |
| `scroll` | ✅ | ✅ + nested (if spec allows) |
| `text-from` (D9) | v3 only | ✅ |
| `@graphic` + `@draw` | v3 only | ✅ |
| `present-when` | ✅ | ✅ |
| `fill-to` | ✅ | ✅ |
| `appear-s` | ✅ | ✅ |

### Production-Only Additions

| Feature | Description |
|---------|-------------|
| `@platform browser` rules | Capability negotiation for fetch, storage, media, etc. |
| Service worker / offline | `maja build --offline-support` |
| HTML fallback | Server-rendered snapshot for no-JS/crawlers |
| Version skew detection | Runtime checks bundle vs. compiler version |
| Feature flags | `@feature` declarations → runtime gating |
| Error telemetry | Structured `goya:error` events |
| Performance marks | Navigation/Resource Timing API integration |

---

## 3. Browser Support Matrix (Mandatory for Qualification)

### Desktop (Automated CI)
| Browser | Versions | Platform | AT Tested |
|---------|----------|----------|-----------|
| Chrome | Latest, Latest-1 | Linux, Windows, macOS | NVDA (Win), VoiceOver (macOS) |
| Firefox | Latest, Latest-1, ESR | Linux, Windows, macOS | NVDA (Win), VoiceOver (macOS) |
| Safari | Latest, Latest-1 | macOS, iOS | VoiceOver |
| Edge | Latest, Latest-1 | Windows, macOS | NVDA |

### Mobile (Automated CI)
| Browser | Versions | Platform | AT Tested |
|---------|----------|----------|-----------|
| Chrome | Latest | Android 13+ | TalkBack |
| Safari | Latest | iOS 16+ | VoiceOver |
| Firefox | Latest | Android 13+ | TalkBack |

### Qualification Gate
- **100% pass rate** on all matrix combinations
- Zero P0 accessibility violations (WCAG 2.2 AA)
- Zero console errors
- Performance budgets met (see §6)

---

## 4. Accessibility Requirements (WCAG 2.2 AA)

### Verified with Real AT (Not Just a11y Tree)
- [ ] NVDA 2023+ on Windows 10/11
- [ ] JAWS 2023+ on Windows 10/11
- [ ] VoiceOver on macOS 13+ / iOS 16+
- [ ] TalkBack on Android 13+
- [ ] Orca on Linux (GNOME)

### Required Patterns
| Pattern | Implementation | AT Test |
|---------|----------------|---------|
| Live regions | `aria-live="polite"` for updates, `"assertive"` for errors | ✅ |
| Focus management | Visible focus rings, roving tabindex, focus trap in modals | ✅ |
| Keyboard nav | Tab, Shift+Tab, Enter, Space, Escape, Arrow keys | ✅ |
| RTL support | Logical CSS properties, mirrored layout | ✅ |
| High contrast | `forced-colors: active` media query, CSS custom properties | ✅ |
| Reduced motion | `prefers-reduced-motion: reduce` + no auto-play | ✅ |
| IME support | `compositionstart/update/end`, `inputmode` hints | ✅ |
| Language | `lang` attribute from `@ontology`/`@desktop` | ✅ |

---

## 5. Security Requirements

### Content Security Policy (Production)
```http
Content-Security-Policy:
  default-src 'none';
  script-src 'self' 'wasm-unsafe-eval';  # wasm for GVI if needed
  style-src 'self';
  img-src 'self' data:;
  font-src 'self' data:;
  connect-src 'self';  # for fetch capability
  base-uri 'none';
  form-action 'none';
  frame-ancestors 'none';
  trusted-types goya;  # DOM XSS prevention
  upgrade-insecure-requests;
```

### Supply Chain
- [ ] `cargo audit` passes with 0 critical/high
- [ ] `cargo deny` passes (licenses, bans, sources, advisories)
- [ ] SBOM generated (CycloneDX 1.6 + SPDX 2.3) for every release
- [ ] Reproducible builds verified (bit-for-bit on x86_64 + aarch64)
- [ ] Bundle signing via `cosign`/`sigstore`
- [ ] Subresource integrity in manifest for all static assets

### Runtime
- [ ] No `eval`, `new Function`, or dynamic code generation
- [ ] All storage access via capability-checked adapters
- [ ] IndexedDB transactions use `strict` durability
- [ ] CSP `trusted-types` policy enforced

---

## 6. Performance Budgets (Enforced in CI)

| Metric | Budget | Measurement |
|--------|--------|-------------|
| **Bundle size (gzipped)** | < 200 KB | `maja build --release --analyze` |
| **TTI (3G throttled)** | < 2.5 s | Lighthouse CI / WebPageTest |
| **LCP** | < 2.5 s | Core Web Vitals (p75) |
| **INP** | < 200 ms | Core Web Vitals (p75) |
| **CLS** | < 0.1 | Core Web Vitals (p75) |
| **Layout pass** | < 16 ms | `layout.js` `resolve()` at 1920×1080 |
| **D1 dispatch** | < 5 ms | 1000 iterations, median |
| **Durable restore** | < 100 ms | IndexedDB read + decode |
| **Initial paint** | < 100 ms | First contentful paint |

### Profiling Requirements
- [ ] Flame graphs for `resolve()`, `scrollLimits()`, D1 dispatch
- [ ] Memory profiling (heap snapshots) for 10k element scenes
- [ ] Long task detection (>50ms) in CI

---

## 7. Offline & Progressive Enhancement

### Service Worker (Workbox)
- [ ] Precache all static assets (`index.html`, `app.css`, `scene.js`, `layout.js`, `d1.js`, `storage.js`, `app.js`, `manifest.json`, `gvi.js`)
- [ ] Runtime caching for dynamic fetches (if `@capability network` used)
- [ ] Offline fallback page with durable state indicator
- [ ] Background sync for pending durable writes

### HTML-Only Fallback
- [ ] `maja build --html-fallback` emits `index.html` with server-rendered scene snapshot
- [ ] No-JS banner with link to enable JS
- [ ] Crawler-friendly semantic HTML (`<article>`, `<section>`, ARIA roles)

---

## 8. Version Skew & Feature Flags

### Version Skew Detection
```javascript
// Injected into scene.js
export const COMPILER_VERSION = "0.1.8";
export const RUNTIME_CONTRACT = "MAJA-D1-JS/1";
export const PROFILE = "maja.web.v1";
```

```javascript
// In app.js - runs on load
if (window.MAJA_COMPILER_VERSION !== COMPILER_VERSION) {
  console.warn(`Version skew: bundle=${COMPILER_VERSION}, runtime=${window.MAJA_COMPILER_VERSION}`);
  // Show reload banner
}
```

### Feature Flags
```gscene
@feature "new-layout-engine" { default: false; }
@feature "experimental-gvi" { default: false; }
```

```javascript
// Runtime access
if (FEATURES["new-layout-engine"]) { /* ... */ }
```

---

## 9. Observability

### Error Telemetry
```javascript
// Custom event for error reporting
document.dispatchEvent(new CustomEvent("goya:error", {
  detail: {
    code: "ARITHMETIC_OVERFLOW",
    action: "action.add",
    revision: 42n,
    timestamp: Date.now(),
    userAgent: navigator.userAgent,
    stack: new Error().stack,
  }
}));
```

### Performance Marks
```javascript
performance.mark("maja:restore:start");
await restore(...);
performance.mark("maja:restore:end");
performance.measure("maja:restore", "maja:restore:start", "maja:restore:end");
```

---

## 10. Qualification Checklist (Definition of Done)

### Admission & Emission
- [ ] `admit_web()` implemented in `maja-semantic` with full construct coverage
- [ ] `pack::write_web()` implemented in `maja` crate
- [ ] `--target web` CLI path functional
- [ ] `--release` flag permitted for v1 profile

### Testing
- [ ] All v2/v3 tests pass for v1 profile
- [ ] Browser matrix CI passes (desktop + mobile)
- [ ] Real AT verification passes (NVDA, JAWS, VoiceOver, TalkBack)
- [ ] WCAG 2.2 AA audit passes (axe-core + manual)
- [ ] Property-based tests for admission + layout + D1 (≥10k random scenes)
- [ ] Mutation testing score > 90% on `maja-semantic`, `maja-runtime`
- [ ] Fuzzing on parsers + admission logic (24h runs)
- [ ] Chaos testing: storage quota, network partition, clock skew, corrupted IDB

### Security
- [ ] `cargo audit` clean
- [ ] `cargo deny` clean
- [ ] SBOM published per release
- [ ] Reproducible builds verified
- [ ] Bundles signed
- [ ] CSP with `trusted-types` deployed

### Performance
- [ ] All budgets met on 3G throttling
- [ ] Core Web Vitals p75 in green
- [ ] Flame graphs published for key paths

### Documentation
- [ ] Migration guide from v2/v3 → v1
- [ ] API reference for `maja.web.v1` constructs
- [ ] Deployment guide (static hosting, CDN, CSP headers)
- [ ] Accessibility testing guide

---

## 11. Migration from `maja.web.local.v2/v3`

| Change | Action Required |
|--------|-----------------|
| Profile name | `--profile maja.web.v1` |
| Target | `--target web` (required) |
| Release builds | `--release` now allowed |
| `@platform browser` | Now admitted (was refused) |
| IndexedDB | Recommended for durable state >1MiB |
| Service worker | Add `--offline-support` flag |
| HTML fallback | Add `--html-fallback` flag |
| Feature flags | Optional `@feature` declarations |

---

## 12. Timeline & Milestones

| Milestone | Target | Criteria |
|-----------|--------|----------|
| **M1: Admission Complete** | Week 4 | `admit_web()` admits all v2 constructs + `@platform browser` |
| **M2: Emission Complete** | Week 8 | `maja build --profile maja.web.v1 --target web` emits valid bundle |
| **M3: Matrix CI Green** | Week 12 | All browser/AT combinations pass |
| **M4: Performance Budgets Met** | Week 14 | All §6 budgets green in CI |
| **M5: Security Gates Green** | Week 16 | Audit, deny, SBOM, reproducible, signing all pass |
| **M6: WCAG 2.2 AA Certified** | Week 18 | axe-core + manual AT testing pass |
| **M7: Release Candidate** | Week 20 | All qualification checklist items ✅ |
| **M8: GA** | Week 24 | Production deployment verified |

---

## 13. Out of Scope for v1

- Nested scroll viewports (spec clarification needed)
- D2 interactions (no browser capability adapters)
- Native mobile apps (Aragon covers Android)
- WebAssembly SIMD / threads (post-MVP)
- Collaborative editing / CRDTs
- Real-time media (WebRTC)
- Background sync beyond durable writes

---

## 14. References

- GSSH/2: `docs/gssh/GSSH-2.md`
- GSSH/3/4 decisions: `docs/gssh/decisions.md`
- Interactive profile: `docs/maja/interactive-profile.md`
- Android scene (Aragon parity): `docs/aragon/android-scene.md`
- Maja semantic admission: `crates/maja-semantic/src/interactive.rs`
- Maja codegen: `crates/maja/src/interactive_pack.rs`
- D1 runtime: `crates/maja-runtime/src/d1.rs`

---

*This document defines the qualification criteria for `maja.web.v1`. It will be updated as implementation progresses and gaps are discovered.*