# goya-disparate-electron

Status: **v0.3.0, extraction only.** This is the Disparates programme's Electron
extractor (GY-ENT-001, Phase 1). Directive DEL-TD-001 calls it Delectable. It
reads an Electron application and writes a [GY-FAIR/2](../../docs/disparates/contracts/fair-2.md)
document: elements, typed relationships, and a project record. It does not
run the application, use the network, judge representability, or generate
Goya source. GY-ENT-001 withholds reconstruction.

```sh
cargo run -p goya-disparate-electron -- extract fixtures/disparates/electron-counter --summary
cargo run -p goya-disparate-electron -- extract path/to/app.asar --root-label app.asar
```

The canonical FAIR JSON goes to stdout. `--summary` writes counts per status to
stderr. Exit codes: 0 done, 2 usage, 3 I/O, 4 invalid input or budget
exceeded, 5 the extractor produced an invalid FAIR document (a bug).

## Packed distribution targets

Beside `app.asar`, three of `electron-builder`'s distribution targets are
unpacked in memory with the same budgets and refusal discipline:
`.tar.gz`/`.tgz` (GNU and PAX long names supported, checksums verified, links
and devices recorded and skipped), `.zip` (the central directory is
authoritative, stored and deflate methods decoded, CRC32 verified against the
directory, ZIP64 sizes read, encryption refused) and `.deb` (the `ar`
container is opened, `debian-binary` is checked, `control.tar` is recorded as
metadata and `data.tar` is decoded when gzip-compressed). A Debian package
compressed with xz or zstd is refused with a note to rebuild with
`compression=gzip` — a half-read tree is never emitted. AppImage, RPM
packages, NSIS installers and macOS DMG are not implemented and are refused
as unsupported input.

## Installed dependencies

When the input is a directory with a `node_modules` directory on disk, the
manifest's direct dependencies are classified: each dependency's installed
`package.json` is read from `node_modules/<name>` (scopes included) and the
manifest records `dependencies_installed` — the version, or `false` when the
dependency is not installed, or `invalid name` for a name that could not
safely be a path under `node_modules`. Only direct dependencies are read;
the transitive tree stays excluded, and an `app.asar` input — whose
`node_modules` is excluded material either way — is never classified.

## Source maps

A generated file with a sibling `.map` (source-map v3, as `vite build`
emits with `build.sourcemap: true`) is annotated: every span-bearing
element gains a `source_origin` semantics entry recording the original
source and 1-based line behind its start (the last mapping at or before
that position on its line). The bundle stays the provenance of record —
its spans are exact and its files are what the manifest binds — so the
original files, which live outside an extracted bundle tree, are named
in semantics and never as provenance. A `.map` that is missing, invalid
JSON or not v3 leaves the file unmapped; nothing is invented.

## Input

* **A directory.** Entries are read in byte order. Symbolic links are recorded
  and never followed. `node_modules` and `.git` are recorded and not
  descended into.
* **An `app.asar` archive.** It is read entirely in memory and nothing is
  written to disk, so no entry can escape a root. Entry names must be single
  path components; `..`, `/`, `\` and NUL are refused. Offsets and sizes are
  bounds-checked, and SHA-256 integrity records are verified. Links and
  `unpacked` entries are recorded and not read, because
  `app.asar.unpacked` is not supplied.
* **Budgets** (`material::Budgets`): 20,000 files, 32 MiB per file, 512 MiB in
  total, nesting depth 64, and a 64 MiB ASAR header. Exceeding any of them
  stops extraction (exit 4).

Every file read is in the SHA-256 source manifest. A directory and the ASAR
built from it give byte-identical FAIR (tested).

## What it extracts

Oxc remains the JavaScript/JSX/TypeScript parser for now (owner decision,
26 November 2026). A Goya-owned replacement is a **high-priority planned work
item**; implementation has not started. See the
[forward plan and replacement gates](../../docs/disparates/roadmap.md#forward-planning-replace-oxc-high-priority).

| Source | Pass | Elements |
| --- | --- | --- |
| `package.json` | serde_json | `package_manifest` with name, version, `main`, licence and dependency maps |
| `.js .cjs .mjs .jsx .ts .tsx …` | Oxc 0.146 | `window_lifecycle` (`new BrowserWindow` with literal options, `app.*`, window and `BrowserWindow` static calls `loadFile`/`loadURL`, `getAllWindows`), `ipc_channel` (both sides, channel, method, module state the handler mutates), `preload_bridge` (key, members, the IPC each member calls; the exposed object may be an inline literal or a module-scope `const` named in the call — `exposed_via: "literal"` or `"binding"` — and nested objects flatten to dotted member names, so `window.<key>.fs.readFile` and `fs.readFile` name the same member), `event_handler` (`addEventListener` and `on<event> =`, with DOM target, `preventDefault` and `window.*` calls), `state_store` (module-scope `let`/`var` assigned inside a function; `localStorage`, `sessionStorage`, `indexedDB.open`), `os_api_call`, `filesystem_operation`, `child_process`, `native_module`, `dynamic_module_resolution`, `module_import`, `logic_unit` (top-level function declarations), `bridge_call` (`window.<key>.<member>()` and deeper `window.<key>.<member>.<sub>()` chains where a preload exposes `<key>`), and `unknown` for unclassified Electron APIs. IPC and DOM handlers also record the module-scope state they `reads` and `mutates`. |
| `.jsx .tsx` (React) | Oxc 0.146 | `component` for every JSX element, with tag, attributes, direct text and parent (fragments are transparent: children attach to the nearest real ancestor); `hook` for every `react.use…` call except `useState` (name, callback scan, dependency list); `state_store` for `useState` with the destructured state name and initial value; `event_handler` for every lowercase `on*` prop (`via: "jsx_prop"`), with the host element's `id` as target, `preventDefault`, bridge calls, and the hook state it `reads`/`mutates` — a handler written as a bare identifier resolves to the body of that local (`const handleAdd = useCallback(…)`, `function handleAdd() {…}`). React state set through its setter (`setCount(…)`) is recorded as a mutation of the state. |
| `.html .htm` | [`goya-html-tokenizer`](../goya-html-tokenizer) | `component` for every start tag, with attributes, direct text and parent; `event_handler` for inline `on*` attributes |
| `.css` | [`goya-css-syntax`](../goya-css-syntax) | `style_rule` with selector and declarations in source order (duplicates kept; declarations the CSS specification discards are kept as `unparsed`) |

Each element carries `process`: `main`, `preload` or `renderer` if
topology reached its file, otherwise `unresolved`. `main` comes from
`package.json`. `preload` comes from the window's
`webPreferences.preload` when it is `path.join(__dirname, '…')`. The renderer
page comes from `loadFile`, and renderer scripts and styles come from that
page's `<script src>` and `<link rel=stylesheet>`.

IDs follow `<file>#<kind>.<nnnn>`, numbered per kind per file in emission order
(`ID_RULE` in `src/lib.rs`).

## Relationships and the project record (FAIR/2)

`src/relate.rs` builds these from the elements:

| Relation | From → to | Basis |
| --- | --- | --- |
| `contains` | parent component → child component | extracted (markup nesting) |
| `exposes` | preload bridge → IPC call inside one of its members | extracted (span containment for an inline object; same file when the object is a module-scope `const` exposed by name) |
| `invokes` | renderer IPC sender → main IPC receiver with the same literal channel (`invoke`→`handle`/`handleOnce`, `send`/`sendSync`/`postMessage`→`on`/`once`, `webContents.send`→renderer `on`/`once`) | derived |
| `invokes` | DOM handler or bridge call → the preload bridge with that key and member | derived |
| `handles` | DOM handler → the component with the target's `id` | derived |
| `styles` | `#id` style rule → the component with that `id` (unique; zero or several matches produce nothing) and a simple `.class` rule → every component carrying that class token (`class` in markup, `className` in JSX) | derived |
| `reads`, `mutates` | IPC or DOM handler → module-scope state of the same name in the same file | derived |
| `loads` | window `loadFile` → the loaded page's first root component | derived |

A derived relationship names both ends as evidence. If a join matches zero
elements, or more than one, no relationship is produced.

`project.entry_points` records `main` (from `package.json`), `preload` (from the
window options), the renderer page (from `loadFile`) and the page's scripts and
stylesheets, each with the element that establishes it. Every page in the tree
makes its scripts and stylesheets renderer code, reached from `main` or not: a
root-relative reference (`/src/main.tsx`, the shape bundlers emit for a root
directory beside the page) resolves when exactly one candidate — against the
page's directory or the tree root — exists in the tree, and a renderer
script's relative imports follow it with a fixed extension order
(`.ts .tsx .js .jsx .mts .cts .mjs .cjs`, then `index` with each). An
ambiguous reference — several existing candidates — joins nothing.
`project.framework_detections` records Electron and React, each with its
declared version when the manifest depends on it, and its module imports as
evidence (`react-dom/client` evidences `react`).

## What it does not do

Each of the following is recorded as an `undetermined` element with a reason
code from the [FAIR/2 register](../../docs/disparates/contracts/reason-codes.md),
never left out:

| Code | Meaning |
| --- | --- |
| `DYNAMIC_REQUIRE_UNRESOLVED` | `require()` or `import()` with a computed specifier |
| `IPC_CHANNEL_COMPUTED`, `BRIDGE_KEY_COMPUTED` | the channel or bridge key is not a string literal |
| `ELECTRON_API_UNCLASSIFIED` | an Electron API outside this version's tables |
| `INLINE_SCRIPT_NOT_ANALYSED`, `INLINE_STYLE_NOT_ANALYSED`, `INLINE_HANDLER_NOT_ANALYSED` | inline code in HTML |
| `CSS_AT_RULE_NOT_ANALYSED` | `@media`, `@font-face` and other at-rules |
| `PARSE_FAILED` | a syntax error. Oxc stops at fatal errors, so the file then has only this element |
| `NON_UTF8_SOURCE` | the source text is not UTF-8 |
| `SYMLINK_NOT_FOLLOWED`, `DEPENDENCY_TREE_NOT_ANALYSED`, `EXCLUDED_DIRECTORY`, `ASAR_UNPACKED_NOT_SUPPLIED` | material that was seen and not read |

Known limits of v0.3.0:

* Names are resolved through bindings only, with no scope analysis. A local
  that shadows `ipcMain` is read as `ipcMain`.
* There are no control-flow, data-flow or call graphs. Relationships join
  literal values (channels, bridge keys, DOM IDs, binding names). A computed
  channel or ID produces no relationship. `reads` and `mutates` match by
  binding name and inherit the no-scope-analysis limit above.
* HTML is tokenized, not tree-built: implied end tags, foster parenting and the
  other tree-construction repairs are not applied, so parents come from the
  literal tag nesting. Every component carries the exact span of its start
  tag. A tag the input ends inside is recorded as `html_unterminated_tag`
  (`PARSE_FAILED`) rather than dropped.
* The `loads` relationship still needs the page to be named by a window in
  the tree; a source tree whose window loads the built page records no
  `loads`, and the page itself is not an entry point.
* React analysis is source-level only and bounded: a `useState` call classifies
  as state only when the call is a variable declarator (so the destructured
  name is the state name); every assignment inside a callback body is counted,
  whatever the branches (a `setCount` after `await` lands in the same handler);
  custom hooks (not imported from `react`) and hooks called outside a
  declarator that is not `useState` are recorded as `hook` elements with their
  scan, not resolved further; props are read per JSX element, with no
  component-instance or prop-drilling analysis; `react-dom/client` mounts are
  module imports only.
* There is no framework analysis beyond Electron and React (Vue and the
  rest), and no bundle splitting — a bundler that has compiled JSX away
  yields no React structure (the built `dist/` of the React fixture extracts
  as plain JavaScript). AppImage, Debian/RPM packages, NSIS installers and
  macOS DMG are not unpacked; the `tar.gz`/`.tgz` and `.zip` targets are.

## Tests

`tests/extract.rs` covers:

* a byte-for-byte golden file for the DEL-B01 fixture, including its 30
  relationships and project record
  (`tests/golden/electron-counter.fair.json`; regenerate with `GOLDEN_UPDATE=1`)
* a byte-for-byte golden file for the DEL-B01-REACT fixture extracted from
  source (`tests/golden/electron-react-counter.fair.json`): 55 elements, 34
  relationships, none `undetermined`, with the React constructs asserted —
  hooks, the JSX tree, and the chain from the `onClick` prop through the
  preload bridge to the `useState` state
* byte-for-byte golden files for the other four fixtures' source trees
  (`tests/golden/electron-{file-explorer,text-editor,task-manager,markdown-preview}.fair.json`),
  with assertions that their bridges — inline, named-`const` and nested —
  join to their channels, and that no fixture has a parse failure
* determinism
* the fixture README's oracle, as assertions, and the full chain from the
  click handler to the `count` state
* no relationship from an ambiguous join
* ASAR-versus-directory equivalence
* hostile archives (escaping names, out-of-range data, a wrong integrity hash,
  bad headers)
* budgets, links and dependency directories
* the constructs the fixture does not exercise
