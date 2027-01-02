/*
 * moxml C ABI — stable public interface (ABI version 1).
 *
 * Threading: a moxml_document, moxml_schema, moxml_stylesheet, moxml_xpath_result
 * and moxml_validation are single-owner handles; do not use one handle
 * concurrently from multiple threads. Different handles may be used
 * concurrently. Error strings and the thread-local last-error accessors are
 * per-thread.
 *
 * Memory: every char* returned by this API is owned by the caller and must be
 * released with moxml_string_free(). Every object handle must be released with
 * its matching *_free function. Passing NULL to a *_free function is safe.
 *
 * Safety defaults: XML parsing rejects DOCTYPE and external entities by
 * default, caps element depth at 256 and entity expansion at 1 MiB. Callers
 * opt into DOCTYPE only explicitly through moxml_parse_options. External
 * entities/subset are never resolved.
 */
#ifndef MOXML_H
#define MOXML_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MOXML_ABI_VERSION 1

typedef enum {
  MOXML_OK = 0,
  MOXML_ERR_INVALID_ARGUMENT = 1,
  MOXML_ERR_PARSE = 2,
  MOXML_ERR_DOCTYPE_FORBIDDEN = 3,
  MOXML_ERR_EXTERNAL_ENTITY = 4,
  MOXML_ERR_ENTITY_LIMIT = 5,
  MOXML_ERR_UNDEFINED_ENTITY = 6,
  MOXML_ERR_DEPTH_LIMIT = 7,
  MOXML_ERR_UNBOUND_PREFIX = 8,
  MOXML_ERR_DUPLICATE_ATTRIBUTE = 9,
  MOXML_ERR_INVALID_NAME = 10,
  MOXML_ERR_INVALID_CONTENT = 11,
  MOXML_ERR_ENCODING = 12,
  MOXML_ERR_XPATH = 13,
  MOXML_ERR_XSD = 14,
  MOXML_ERR_XSLT = 15,
  MOXML_ERR_PANIC = 16,
  MOXML_ERR_INTERNAL = 17
} moxml_status;

typedef enum {
  MOXML_XPATH_NODESET = 0,
  MOXML_XPATH_BOOLEAN = 1,
  MOXML_XPATH_NUMBER = 2,
  MOXML_XPATH_STRING = 3
} moxml_xpath_kind;

typedef enum {
  MOXML_NODE_ELEMENT = 1,
  MOXML_NODE_ATTRIBUTE = 2,
  MOXML_NODE_TEXT = 3,
  MOXML_NODE_OTHER = 4,
  MOXML_NODE_NAMESPACE = 5
} moxml_node_kind;

typedef struct {
  int code;
  char *message;
} moxml_error;

typedef struct moxml_document moxml_document;
typedef struct moxml_schema moxml_schema;
typedef struct moxml_stylesheet moxml_stylesheet;
typedef struct moxml_xpath_result moxml_xpath_result;
typedef struct moxml_validation moxml_validation;

typedef struct {
  size_t struct_size;
  int allow_doctype;
  size_t max_entity_expansion;
  size_t max_depth;
  /* 0 = XML, 1 = WHATWG HTML, 2 = HTML4 compatibility */
  int html_mode;
  int html_scripting;
} moxml_parse_options;

typedef struct {
  size_t struct_size;
  int xml_declaration;
  int preserve_declaration;
  /* < 0 means no indentation */
  int indent;
  int expand_empty;
  /* 0 = LF, 1 = CRLF */
  int line_ending;
  int include_prolog;
  int include_epilog;
  int include_doctype;
} moxml_serialize_options;

typedef struct {
  size_t struct_size;
  /* 0 = auto, 1 = XSD 1.0, 2 = XSD 1.1 */
  int schema_version;
} moxml_schema_options;

typedef struct {
  const char *prefix;
  const char *uri;
} moxml_ns_binding;

/* Library identity. */
const char *moxml_version(void);
uint32_t moxml_abi_version(void);

/* Default option initializers (call before customizing fields). */
void moxml_parse_options_init(moxml_parse_options *options);
void moxml_serialize_options_init(moxml_serialize_options *options);
void moxml_schema_options_init(moxml_schema_options *options);

/* Thread-local last error (valid until the next moxml call on this thread). */
int moxml_last_error_code(void);
const char *moxml_last_error_message(void);

/* Memory helpers. */
void moxml_string_free(char *string);
void moxml_error_free(moxml_error *error);

/* Documents. */
moxml_document *moxml_parse(const uint8_t *data, size_t len,
                            const moxml_parse_options *options,
                            moxml_error **error);
moxml_document *moxml_parse_html(const uint8_t *data, size_t len, int legacy,
                                 int scripting, moxml_error **error);
void moxml_document_free(moxml_document *document);
char *moxml_document_to_xml(const moxml_document *document,
                            const moxml_serialize_options *options,
                            moxml_error **error);
char *moxml_document_root_name(const moxml_document *document,
                               moxml_error **error);
char *moxml_document_canonicalize(const moxml_document *document, int exclusive,
                                  int with_comments, moxml_error **error);
char *moxml_document_canonical_digest(const moxml_document *document,
                                      int exclusive, int with_comments,
                                      moxml_error **error);

/* XPath 1.0. namespaces may be NULL when ns_count is 0. */
moxml_xpath_result *moxml_document_xpath(const moxml_document *document,
                                         const char *expression,
                                         const moxml_ns_binding *namespaces,
                                         size_t ns_count, moxml_error **error);
void moxml_xpath_result_free(moxml_xpath_result *result);
moxml_xpath_kind moxml_xpath_result_kind(const moxml_xpath_result *result);
int moxml_xpath_result_bool(const moxml_xpath_result *result);
double moxml_xpath_result_number(const moxml_xpath_result *result);
char *moxml_xpath_result_string(const moxml_xpath_result *result,
                                moxml_error **error);
size_t moxml_xpath_result_node_count(const moxml_xpath_result *result);
moxml_node_kind moxml_xpath_result_node_kind(const moxml_xpath_result *result,
                                             size_t index);
char *moxml_xpath_result_node_name(const moxml_xpath_result *result,
                                   size_t index, moxml_error **error);
char *moxml_xpath_result_node_value(const moxml_xpath_result *result,
                                    size_t index, moxml_error **error);
char *moxml_xpath_result_node_outer_xml(const moxml_document *document,
                                        const moxml_xpath_result *result,
                                        size_t index, moxml_error **error);

/* XSD schema compilation and validation. */
moxml_schema *moxml_schema_compile(const uint8_t *xsd, size_t len,
                                   const moxml_schema_options *options,
                                   moxml_error **error);
void moxml_schema_free(moxml_schema *schema);
moxml_validation *moxml_schema_validate(const moxml_schema *schema,
                                        const moxml_document *document,
                                        moxml_error **error);
void moxml_validation_free(moxml_validation *validation);
int moxml_validation_is_valid(const moxml_validation *validation);
size_t moxml_validation_error_count(const moxml_validation *validation);
char *moxml_validation_error_message(const moxml_validation *validation,
                                     size_t index, moxml_error **error);
char *moxml_validation_to_json(const moxml_validation *validation,
                               moxml_error **error);

/* XSLT 1.0/2.0/3.0 transformation through the engine. */
moxml_stylesheet *moxml_stylesheet_compile(const uint8_t *xslt, size_t len,
                                           moxml_error **error);
void moxml_stylesheet_free(moxml_stylesheet *stylesheet);
char *moxml_stylesheet_apply_string(const moxml_stylesheet *stylesheet,
                                    const moxml_document *document,
                                    moxml_error **error);
moxml_document *moxml_stylesheet_apply(const moxml_stylesheet *stylesheet,
                                       const moxml_document *document,
                                       moxml_error **error);

/*
 * XSLT extension functions (ABI v1 additive surface).
 *
 * A callback receives the stringified XPath arguments (node-sets flatten
 * to their string value) and returns a malloc()-allocated NUL-terminated
 * string, which moxml frees with free(); NULL fails the transform with
 * MOXML_ERR_XSLT. Callbacks are registered for one transform only: they
 * are installed on the engine document prepared for that call and never
 * leak into another transform or document. The Rust layer contains a
 * panic; C callbacks must not longjmp out of the callback.
 *
 * Arity: min_arity <= argc <= max_arity (inclusive). The range
 * 0..=MOXML_XSLT_MAX_ARITY means any arity; names must be an XML NCName
 * or prefix:local QName and may not shadow a standard XPath 1.0
 * function.
 */
#define MOXML_XSLT_MAX_ARITY 32

typedef char *(*moxml_xslt_function_fn)(const char *const *args,
                                        size_t argc, void *user_data);

typedef struct {
  const char *name;
  size_t min_arity;
  size_t max_arity;
  moxml_xslt_function_fn function;
  void *user_data;
} moxml_xslt_function_def;

typedef struct {
  size_t struct_size;
  const moxml_xslt_function_def *functions;
  size_t function_count;
} moxml_xslt_options;

void moxml_xslt_options_init(moxml_xslt_options *options);

char *moxml_stylesheet_apply_string_with_options(
    const moxml_stylesheet *stylesheet, const moxml_document *document,
    const moxml_xslt_options *options, moxml_error **error);
moxml_document *moxml_stylesheet_apply_with_options(
    const moxml_stylesheet *stylesheet, const moxml_document *document,
    const moxml_xslt_options *options, moxml_error **error);

/*
 * Schema-aware XSLT placeholder. The moxml 0.7.0 engine reports the
 * schema-aware capability (moxml_xslt_get_capabilities().schema_aware),
 * but the C ABI does not export schema-aware compile/apply yet: this
 * always fails with MOXML_ERR_XSLT and a message naming the unsupported
 * capability (never a simulated result).
 */
moxml_stylesheet *moxml_stylesheet_compile_schema_aware(
    const uint8_t *schema, size_t schema_len, const uint8_t *xslt, size_t len,
    moxml_error **error);

typedef struct {
  size_t struct_size;
  int transform;
  int params;
  int extension_functions;
  /* Engine result-tree streaming is automatic for qualifying
   * stylesheets (no caller flag in the C API). */
  int result_streaming;
  /* Record-window streaming through moxml_stylesheet_stream_records. */
  int record_window_streaming;
  /* Engine schema-aware XSLT capability (moxml 0.7.0 reports 1). */
  int schema_aware;
} moxml_xslt_capabilities;

/* Returns MOXML_OK (0) on success or an error code (also recorded via
 * moxml_last_error_* and the optional error out-parameter). */
int moxml_xslt_get_capabilities(moxml_xslt_capabilities *out,
                                moxml_error **error);

/*
 * Record-window streaming XSLT (bounded memory; mirrors moxml-ruby's
 * Moxml::XSLT::RecordStreamer). The source is pulled through the reader
 * callback, split at elements matching the streaming selector
 * (documented subset: element paths such as "//record"; no predicates),
 * and each record fragment is transformed and written through the writer
 * callback. Records must be independently transformable.
 *
 * Reader callback: return 0 on success and set *bytes_read (0 = EOF);
 * non-zero reports an error. Writer callback: return 0 on success;
 * non-zero reports an error.
 */
typedef int (*moxml_xslt_read_fn)(void *user_data, uint8_t *buffer,
                                  size_t capacity, size_t *bytes_read);
typedef int (*moxml_xslt_write_fn)(void *user_data, const uint8_t *data,
                                   size_t len);

typedef struct {
  size_t struct_size;
  /* Streaming selector (for example "//record"); required. */
  const char *record_selector;
  const char *separator;
  const char *prolog;
  const char *epilog;
  /* 0 selects the default per-record bound (32 MiB). */
  size_t max_record_bytes;
  /* Non-zero (the init default) strips each record's XML declaration. */
  int omit_xml_declaration;
  const moxml_xslt_function_def *functions;
  size_t function_count;
} moxml_xslt_stream_options;

typedef struct {
  size_t struct_size;
  uint64_t records;
  uint64_t bytes_written;
  uint64_t largest_record_bytes;
  uint64_t bytes_in;
  uint64_t peak_buffered_bytes;
} moxml_xslt_stream_stats;

void moxml_xslt_stream_options_init(moxml_xslt_stream_options *options);

int moxml_stylesheet_stream_records(
    const moxml_stylesheet *stylesheet, moxml_xslt_read_fn reader,
    void *reader_user_data, moxml_xslt_write_fn writer, void *writer_user_data,
    const moxml_xslt_stream_options *options, moxml_xslt_stream_stats *stats,
    moxml_error **error);

#ifdef __cplusplus
}
#endif

#endif /* MOXML_H */
