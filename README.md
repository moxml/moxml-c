# moxml-c

The moxml C library — a stable C ABI over the moxml processing model and Rust
engine, plus a documented libxml2-compatible migration subset.

**Status: ABI v1 implemented** (parse/serialize/canonicalize/XPath/XSD/XSLT
core; libxml2 compatibility subset for parse/tree/XPath/XSD). See
[docs/libxml2-migration.md](docs/libxml2-migration.md) for the supported
migration surface and known differences.

## What it is

- One stable C ABI over the Rust `moxml` engine (`moxml = 0.7.0`).
- The same processing model as the Ruby, Rust, Python and TypeScript runtimes.
- ABI version 1: `moxml_abi_version()` returns `MOXML_ABI_VERSION`; every
  options struct starts with `struct_size` for forward-compatible growth.
- Panic-safe FFI: every exported entry point catches panics and reports them
  through the thread-local last error and the optional `moxml_error**`.
- Safe defaults: DOCTYPE rejected, external entities never resolved, entity
  expansion capped at 1 MiB and nesting depth at 256 unless explicitly
  overridden.

## Build

```sh
cargo build --release
cargo test
```

The shared library is `target/release/libmoxml_c.{so,dylib}` (or the `.a` /
`.dll` variants). Consumers compile with `-Iinclude` and link `-lmoxml_c`.
`moxml-c.pc` is a pkg-config template; `pkgconfig/moxml-libxml2-compat.pc`
describes the compatibility layer (same library, same headers).

Run the C, C++ and libxml2-compat tests locally:

```sh
scripts/test-c.sh
```

## Core API overview

| Area | Functions |
| --- | --- |
| Identity | `moxml_version`, `moxml_abi_version` |
| Errors | `moxml_error`, `moxml_error_free`, `moxml_last_error_code`, `moxml_last_error_message` |
| Parse | `moxml_parse` (`moxml_parse_options`: allow_doctype, limits, HTML mode), `moxml_parse_html` |
| Serialize | `moxml_document_to_xml` (`moxml_serialize_options`), `moxml_document_root_name` |
| Canonicalization | `moxml_document_canonicalize`, `moxml_document_canonical_digest` (inclusive/exclusive, with comments option) |
| XPath 1.0 | `moxml_document_xpath` (namespace bindings), result kind/bool/number/string/node accessors, node outer XML |
| XSD | `moxml_schema_compile` (`auto`/`1.0`/`1.1`), `moxml_schema_validate`, validation accessors + `moxml_validation_to_json` |
| XSLT | `moxml_stylesheet_compile`, `moxml_stylesheet_apply_string`, `moxml_stylesheet_apply`; extension functions: `moxml_xslt_options`, `moxml_stylesheet_apply_string_with_options`, `moxml_stylesheet_apply_with_options`; streaming: `moxml_xslt_stream_options`, `moxml_stylesheet_stream_records`; capabilities: `moxml_xslt_get_capabilities`; schema-aware placeholder: `moxml_stylesheet_compile_schema_aware` |
| Memory | `moxml_string_free`, `moxml_document_free`, `moxml_schema_free`, `moxml_stylesheet_free`, `moxml_xpath_result_free`, `moxml_validation_free` |

All returned `char*` strings are owned by the caller (`moxml_string_free`).
Error objects returned through `moxml_error**` are owned by the caller
(`moxml_error_free`); the thread-local message pointer returned by
`moxml_last_error_message()` is valid until the next moxml call on that
thread.

## XSLT extension functions, streaming and capabilities (ABI v1 additions)

The XSLT additions are append-only within ABI v1: existing symbols and
struct layouts are unchanged, and every new options struct starts with
`struct_size` and has an `_init` helper.

```c
/* Extension functions, registered for this transform only. */
moxml_xslt_function_def defs[1] = {
  { "upper", 1, 1, upper_callback, NULL }
};
moxml_xslt_options opts;
moxml_xslt_options_init(&opts);
opts.functions = defs;
opts.function_count = 1;

char *out = moxml_stylesheet_apply_string_with_options(ss, doc, &opts, &err);
moxml_document *result = moxml_stylesheet_apply_with_options(ss, doc, &opts, &err);
```

- A callback receives `argc` stringified XPath arguments (node-sets
  flatten to their string value) and returns a `malloc()`-allocated
  NUL-terminated string, which moxml frees with `free()`; `NULL` fails
  the transform with `MOXML_ERR_XSLT`. The Rust layer catches panics;
  C callbacks must not `longjmp` out.
- Arity: inclusive `min_arity`..=`max_arity`; the range `0..=32`
  (`MOXML_XSLT_MAX_ARITY`) means any arity. Names must be an XML
  NCName or `prefix:local` QName and may not shadow a standard XPath
  1.0 function. Registration is scoped to the one transform — it never
  leaks into another transform or document.
- Record-window streaming: `moxml_stylesheet_stream_records` pulls the
  source through a reader callback, splits it at elements matching the
  streaming selector (`moxml_xslt_stream_options.record_selector`, for
  example `"//record"`; element paths without predicates), transforms
  each record fragment in bounded memory and writes the results through
  a writer callback. `max_record_bytes` bounds a record (0 = default
  32 MiB); `omit_xml_declaration` defaults to 1; `separator`, `prolog`,
  `epilog` and extension functions are supported. Records must be
  independently transformable (no whole-document lookahead).
- `moxml_xslt_get_capabilities` reports `transform`, `params`,
  `extension_functions`, `result_streaming` (engine-automatic for
  qualifying stylesheets; there is no caller flag), `record_window_streaming`
  and `schema_aware` (engine capability; moxml 0.7.0 reports 1).
- The C ABI does not export schema-aware compile/apply yet:
  `moxml_stylesheet_compile_schema_aware` always returns `NULL` with
  `MOXML_ERR_XSLT` naming the unsupported capability instead of
  simulating a transform.
- **Tracking (SOTA 2027)**: this C ABI addition is the moxml-c slice of
  moxml/moxml-rs#111. The engine-side acceptance items still landing in
  leptris are leptris/leptris#2693 (transform-scoped extension API:
  expanded QName + arity, typed values, focus/context/params,
  xsl:try-catchable errors, extension instructions, Xalan/EXSLT
  aliases, wasm/native), leptris/leptris#2691 (XSLT 3.0 streaming
  mode, event/result sink, virtual result-document output) and
  leptris/leptris#2692 (schema-aware XSLT). Until they land, this ABI
  wraps the existing string-valued per-transform callbacks and
  record-window streaming, and reports the rest unsupported.

## Libxml2 migration layer

Include `<moxml/libxml2_compat.h>` (or the forwarding headers under
`include/libxml/`: `parser.h`, `tree.h`, `xpath.h`, `xmlschemas.h`,
`HTMLparser.h`, `xmlstring.h`, `xmlversion.h`) to compile a common subset of
libxml2 code against moxml:

```c
#include <libxml/parser.h>
#include <libxml/tree.h>
#include <libxml/xpath.h>

xmlDocPtr doc = xmlReadMemory(xml, (int)strlen(xml), NULL, NULL, 0);
xmlNodePtr root = xmlDocGetRootElement(doc);
xmlChar *id = xmlGetProp(root, (const xmlChar *)"id");
/* ... */
xmlFree(id);
xmlFreeDoc(doc);
```

This is a **subset**, not a drop-in replacement for all of libxml2. See
[docs/libxml2-migration.md](docs/libxml2-migration.md) for the compatibility
matrix, safe-default differences and migration steps.

## The family

- Rust: [moxml/moxml-rs](https://github.com/moxml/moxml-rs)
- Ruby: [moxml/moxml-ruby](https://github.com/moxml/moxml-ruby)
- Python: [moxml/moxml-py](https://github.com/moxml/moxml-py)
- TypeScript: [moxml/moxml-ts](https://github.com/moxml/moxml-ts)
- Conformance suite: [moxml/moxml-testsuite](https://github.com/moxml/moxml-testsuite)
- Website and guides: https://www.moxml.org/docs/c
- Adoption path and ABI v1 decision: [docs/libxml2-migration.md](docs/libxml2-migration.md#adoption-path-abi-v1-decision)

## Team

Permissions mirror the moxml org (staff admin; developers/ci/editors push).
All changes via PRs.
