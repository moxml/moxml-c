# libxml2 compatibility layer and migration guide

`moxml-c` ships an opt-in libxml2-compatible subset (ABI v1). It exists for
teams migrating C/C++ libxml2 code to a memory-safe, actively maintained
Rust core — not as a claim of full libxml2 compatibility.

## Linkage

The compatibility symbols are built into `libmoxml_c` when the
`libxml2-compat` Cargo feature is enabled (the default). Link **either**
real libxml2 or `moxml-c`, never both in the same target: both export
`xmlReadMemory`, `xmlFreeDoc`, `xmlXPathEvalExpression` and related names.
Place `-I<moxml-c>/include` before any system libxml2 include path so the
forwarding headers under `include/libxml/` are selected.

To build core-only (no compatibility symbols), use
`cargo build --no-default-features`.

## Compatibility matrix

| Area | Supported in ABI v1 | Notes / known differences |
| --- | --- | --- |
| `xmlReadMemory` / `xmlReadFile` | Yes | Strict UTF-8; `URL`/`encoding` arguments ignored; DOCTYPE rejected unless `XML_PARSE_NOENT` or `XML_PARSE_DTDLOAD` is set, and even then external entities/subsets are never resolved |
| `htmlReadMemory` / `htmlReadFile` | Yes | WHATWG HTML parsing lane |
| `xmlFreeDoc`, `xmlDocGetRootElement`, `xmlDocSetRootElement` | Yes | Root pointer is held by the mirror tree |
| `xmlNode` public fields | Yes | `type`, `name`, `children`, `last`, `parent`, `next`, `prev`, `doc`, `ns`, `content`, `properties`, `nsDef`, `line`, `extra` |
| `xmlAttr` / `xmlNs` public fields | Yes | `xmlGetProp`, `xmlHasProp`, `xmlGetNsProp`, `xmlSetProp` |
| `xmlNodeGetContent`, `xmlNodeSetContent`, `xmlNodeAddContent` | Yes | Element content replacement/set works on the mirror tree and is reflected in `xmlDocDumpMemory` |
| `xmlDocDumpMemory`, `xmlDocDumpFormatMemoryEnc` | Yes | Serializes the mirror tree; empty elements use `<a/>`; formatting/encoding arguments ignored; XML declaration/DOCTYPE not re-emitted |
| `xmlNewNode`, `xmlNewText`, `xmlNewChild`, `xmlAddChild`, `xmlUnlinkNode`, `xmlFreeNode`, `xmlFreeNodeList` | Yes | Tree edits update the mirror only; re-parse to re-evaluate XPath/XSD against edited content |
| `xmlStrcmp`, `xmlStrEqual`, `xmlStrncmp`, `xmlStrlen`, `xmlStrdup`, `xmlStrndup`, `xmlFree` | Yes | UTF-8 byte-compatible comparisons; `xmlFree` frees strings returned by this layer |
| XPath 1.0: `xmlXPathNewContext`, `xmlXPathFreeContext`, `xmlXPathRegisterNs`, `xmlXPathEvalExpression`, `xmlXPathFreeObject` | Yes | `xmlXPathObject` exposes `type`, `nodesetval` (`nodeNr`, `nodeTab`), `boolval`, `floatval`, `stringval`; attributes appear as attribute nodes; namespace result nodes are omitted |
| XSD: `xmlSchemaNewParserCtxt`, `xmlSchemaNewMemParserCtxt`, `xmlSchemaParse`, `xmlSchemaNewValidCtxt`, `xmlSchemaValidateDoc`, and the free functions | Yes | Returns 0 valid, >0 error count, -1 internal error; `xmlSchemaSet*Errors` callbacks are not implemented |
| `xmlNodeDump`, `xmlSave*`, XPath expressions with EXSLT/extension functions, XPointer, XInclude, catalog APIs | No | Use the core `moxml_*` API or serialize with `xmlDocDumpMemory` |
| libxslt (`xsltParseStylesheet*`, `xsltApplyStylesheet*`) | No | Use `moxml_stylesheet_compile` / `moxml_stylesheet_apply_string` / `moxml_stylesheet_apply` |
| XML Security, RELAX NG, Schematron, streaming SAX pull parser | No in this shim | Available through the core moxml C ABI or the Rust/other runtime APIs |
| `xmlFree` as a reassignable function pointer | No | `xmlFree` is a function symbol in this layer |

## Safe-default differences from libxml2

1. **External entities and external DTD subsets are never resolved**, even
   with `XML_PARSE_NOENT`, `XML_PARSE_DTDLOAD` or `XML_PARSE_NONET`.
   libxml2 historically resolved them unless `NONET`/loader hooks were set;
   moxml's default is strict refusal.
2. **DOCTYPE is rejected by default.** Pass `XML_PARSE_NOENT` or
   `XML_PARSE_DTDLOAD` to allow an internal subset; entity expansion is still
   capped at 1 MiB and nesting at 256 by default. Requesting a larger budget
   requires the core moxml API (`moxml_parse_options`).
3. **Strict UTF-8 input.** Non-UTF-8 byte streams return `NULL` (libxml2 may
   honor an encoding argument). Transcode to UTF-8 first.
4. **Canonicalization** is not exposed through these libxml2 names; use
   `moxml_document_canonicalize` / `moxml_document_canonical_digest`.
5. **Mutations are mirror-local.** `xmlSetProp`/`xmlNewChild`/`xmlNodeSetContent`
   affect the mirror tree and `xmlDocDumpMemory`, but XPath and XSD validation
   evaluate the originally parsed moxml document. After structural edits,
   serialize and re-parse (or move to the core API) before validating/XPath.

## Migration checklist

1. Replace `#include <libxml/parser.h>`/`<libxml/tree.h>`/`<libxml/xpath.h>`/
   `<libxml/xmlschemas.h>` include paths with moxml-c's `include/` first.
2. Replace libxslt calls with the core `moxml_stylesheet_*` API (and update
   XSLT error handling to inspect `moxml_error`).
3. Remove reliance on network/external entity loading; pre-resolve external
   resources before parsing or use the core API explicitly.
4. Link only `moxml-c` (not system libxml2) in the migrated target.
5. Run the compatibility tests (`scripts/test-c.sh`) and your own parser/XPath
   suite; treat unsupported rows above as migration tasks.

## Verification

`tests/libxml2_compat_test.c` exercises parse/tree traversal, attributes,
content, XPath nodeset/string/number, tree mutations + serialization, XSD
validation, HTML parsing, DOCTYPE opt-in, XXE refusal and error reporting.

## Adoption path (ABI v1 decision)

For ABI v1, `moxml-c` is the stable C substrate and libxml2 migration layer for
C/C++ consumers; it is not yet wired under the Ruby, Python or TypeScript
bindings, which continue to use their existing FFI/WASM adapters. The
libxml2-compatible subset is the documented migration path for libxml2/libxslt
users, alongside direct use of the core `moxml_*` ABI. Adoption evidence for a
runtime migration is tracked in moxml/moxml-c#1.
