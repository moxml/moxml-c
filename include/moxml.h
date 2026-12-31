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

#ifdef __cplusplus
}
#endif

#endif /* MOXML_H */
