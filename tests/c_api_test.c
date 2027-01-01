#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <moxml.h>

static void test_parse_and_serialize(void) {
  const char *xml = "<?xml version=\"1.0\"?><root id=\"7\"><item>one</item><item>two</item></root>";
  moxml_error *err = NULL;
  moxml_document *doc = moxml_parse((const uint8_t *)xml, strlen(xml), NULL, &err);
  assert(doc != NULL && err == NULL);
  char *root = moxml_document_root_name(doc, &err);
  assert(root != NULL && strcmp(root, "root") == 0);
  moxml_string_free(root);

  moxml_serialize_options sopts;
  moxml_serialize_options_init(&sopts);
  sopts.expand_empty = 0;
  char *out = moxml_document_to_xml(doc, &sopts, &err);
  assert(out != NULL && strstr(out, "<item>one</item>") != NULL);
  moxml_string_free(out);

  char *canon = moxml_document_canonicalize(doc, 0, 0, &err);
  assert(canon != NULL && strstr(canon, "<root id=\"7\">") != NULL);
  moxml_string_free(canon);
  char *digest = moxml_document_canonical_digest(doc, 0, 0, &err);
  assert(digest != NULL && strlen(digest) == 64);
  moxml_string_free(digest);
  char *xdigest = moxml_document_canonical_digest(doc, 1, 0, &err);
  assert(xdigest != NULL && strlen(xdigest) == 64);
  moxml_string_free(xdigest);

  moxml_document_free(doc);
}

static void test_xpath(void) {
  const char *xml = "<r xmlns:ns=\"urn:t\"><ns:a>1</ns:a><ns:a>2</ns:a><b>hi</b></r>";
  moxml_document *doc = moxml_parse((const uint8_t *)xml, strlen(xml), NULL, NULL);
  assert(doc != NULL);
  moxml_error *err = NULL;
  moxml_ns_binding ns = {"ns", "urn:t"};
  moxml_xpath_result *count = moxml_document_xpath(doc, "count(//ns:a)", &ns, 1, &err);
  assert(count != NULL && err == NULL);
  assert(moxml_xpath_result_kind(count) == MOXML_XPATH_NUMBER);
  assert(moxml_xpath_result_number(count) == 2.0);
  moxml_xpath_result_free(count);

  moxml_xpath_result *nodes = moxml_document_xpath(doc, "//ns:a", &ns, 1, &err);
  assert(nodes != NULL && moxml_xpath_result_node_count(nodes) == 2);
  char *name = moxml_xpath_result_node_name(nodes, 0, &err);
  assert(name != NULL && strcmp(name, "a") == 0);
  moxml_string_free(name);
  char *value = moxml_xpath_result_node_value(nodes, 1, &err);
  assert(value != NULL && strcmp(value, "2") == 0);
  moxml_string_free(value);
  char *outer = moxml_xpath_result_node_outer_xml(doc, nodes, 0, &err);
  assert(outer != NULL && strstr(outer, ">1</") != NULL);
  moxml_string_free(outer);
  moxml_xpath_result_free(nodes);

  moxml_xpath_result *str = moxml_document_xpath(doc, "string(//b)", NULL, 0, &err);
  assert(str != NULL && moxml_xpath_result_kind(str) == MOXML_XPATH_STRING);
  char *sval = moxml_xpath_result_string(str, &err);
  assert(sval != NULL && strcmp(sval, "hi") == 0);
  moxml_string_free(sval);
  moxml_xpath_result_free(str);
  moxml_document_free(doc);
}

static void test_xsd_and_xslt(void) {
  const char *xsd =
      "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\">"
      "<xs:element name=\"note\"><xs:complexType><xs:sequence>"
      "<xs:element name=\"to\" type=\"xs:string\"/>"
      "</xs:sequence></xs:complexType></xs:element></xs:schema>";
  const char *valid = "<note><to>Ada</to></note>";
  const char *invalid = "<note><from>Ada</from></note>";
  moxml_error *err = NULL;
  moxml_schema *schema = moxml_schema_compile((const uint8_t *)xsd, strlen(xsd), NULL, &err);
  assert(schema != NULL && err == NULL);
  moxml_document *v = moxml_parse((const uint8_t *)valid, strlen(valid), NULL, &err);
  assert(v != NULL);
  moxml_validation *ok = moxml_schema_validate(schema, v, &err);
  assert(ok != NULL && moxml_validation_is_valid(ok) == 1);
  char *json = moxml_validation_to_json(ok, &err);
  assert(json != NULL && strstr(json, "\"valid\":true") != NULL);
  moxml_string_free(json);
  moxml_validation_free(ok);
  moxml_document_free(v);

  moxml_document *bad = moxml_parse((const uint8_t *)invalid, strlen(invalid), NULL, &err);
  assert(bad != NULL);
  moxml_validation *nv = moxml_schema_validate(schema, bad, &err);
  assert(nv != NULL && moxml_validation_is_valid(nv) == 0);
  assert(moxml_validation_error_count(nv) >= 1);
  char *msg = moxml_validation_error_message(nv, 0, &err);
  assert(msg != NULL && strlen(msg) > 0);
  moxml_string_free(msg);
  moxml_validation_free(nv);
  moxml_document_free(bad);
  moxml_schema_free(schema);

  const char *xslt =
      "<xsl:stylesheet version=\"1.0\" xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\">"
      "<xsl:template match=\"/\"><out><xsl:value-of select=\"//to\"/></out></xsl:template>"
      "</xsl:stylesheet>";
  moxml_stylesheet *ss = moxml_stylesheet_compile((const uint8_t *)xslt, strlen(xslt), &err);
  assert(ss != NULL && err == NULL);
  moxml_document *doc = moxml_parse((const uint8_t *)valid, strlen(valid), NULL, &err);
  char *result = moxml_stylesheet_apply_string(ss, doc, &err);
  assert(result != NULL && strstr(result, "Ada") != NULL);
  moxml_string_free(result);
  moxml_document *out = moxml_stylesheet_apply(ss, doc, &err);
  assert(out != NULL);
  char *outxml = moxml_document_to_xml(out, NULL, &err);
  assert(outxml != NULL && strstr(outxml, "Ada") != NULL);
  moxml_string_free(outxml);
  moxml_document_free(out);
  moxml_document_free(doc);
  moxml_stylesheet_free(ss);
}

static void test_errors_and_safety(void) {
  moxml_error *err = NULL;
  moxml_document *bad = moxml_parse((const uint8_t *)"<a><b></a>", 10, NULL, &err);
  assert(bad == NULL && err != NULL);
  assert(err->code != MOXML_OK);
  assert(strstr(err->message, "line") != NULL);
  assert(moxml_last_error_code() == err->code);
  assert(strlen(moxml_last_error_message()) > 0);
  moxml_error_free(err);

  const char *doctype = "<!DOCTYPE r [<!ENTITY x \"y\">]><r>&x;</r>";
  err = NULL;
  moxml_document *d = moxml_parse((const uint8_t *)doctype, strlen(doctype), NULL, &err);
  assert(d == NULL && err != NULL && err->code == MOXML_ERR_DOCTYPE_FORBIDDEN);
  moxml_error_free(err);

  moxml_parse_options opts;
  moxml_parse_options_init(&opts);
  opts.allow_doctype = 1;
  opts.max_entity_expansion = 50;
  const char *bomb =
      "<!DOCTYPE r [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\">]><r>&b;</r>";
  err = NULL;
  d = moxml_parse((const uint8_t *)bomb, strlen(bomb), &opts, &err);
  assert(d == NULL && err != NULL && err->code == MOXML_ERR_ENTITY_LIMIT);
  moxml_error_free(err);

  assert(moxml_document_root_name(NULL, &err) == NULL && err != NULL);
  moxml_error_free(err);
  moxml_document_free(NULL);
  moxml_string_free(NULL);
  moxml_error_free(NULL);
  assert(moxml_abi_version() == MOXML_ABI_VERSION);
  assert(strlen(moxml_version()) > 0);
}

static char *c_upper(const char *const *args, size_t argc, void *user_data) {
  (void)user_data;
  if (argc != 1 || args == NULL || args[0] == NULL) return NULL;
  size_t len = strlen(args[0]);
  char *out = (char *)malloc(len + 1);
  if (out == NULL) return NULL;
  for (size_t i = 0; i < len; i++) {
    char c = args[0][i];
    out[i] = (c >= 'a' && c <= 'z') ? (char)(c - 32) : c;
  }
  out[len] = '\0';
  return out;
}

static char *c_join(const char *const *args, size_t argc, void *user_data) {
  (void)user_data;
  if (argc != 2 || args == NULL || args[0] == NULL || args[1] == NULL) return NULL;
  size_t len = strlen(args[0]) + 1 + strlen(args[1]);
  char *out = (char *)malloc(len + 1);
  if (out == NULL) return NULL;
  snprintf(out, len + 1, "%s:%s", args[0], args[1]);
  return out;
}

static char *c_fail(const char *const *args, size_t argc, void *user_data) {
  (void)args;
  (void)argc;
  (void)user_data;
  return NULL;
}

static void test_xslt_extension_functions(void) {
  const char *xslt =
      "<xsl:stylesheet version=\"1.0\" xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\">"
      "<xsl:template match=\"/\"><out>"
      "<a><xsl:value-of select=\"upper(//item)\"/></a>"
      "<b><xsl:value-of select=\"join(//item, 'x')\"/></b>"
      "</out></xsl:template></xsl:stylesheet>";
  const char *xml = "<root><item>hello</item></root>";
  moxml_error *err = NULL;
  moxml_stylesheet *ss =
      moxml_stylesheet_compile((const uint8_t *)xslt, strlen(xslt), &err);
  assert(ss != NULL && err == NULL);
  moxml_document *doc =
      moxml_parse((const uint8_t *)xml, strlen(xml), NULL, &err);
  assert(doc != NULL);

  moxml_xslt_function_def defs[2];
  memset(defs, 0, sizeof(defs));
  defs[0].name = "upper";
  defs[0].min_arity = 1;
  defs[0].max_arity = 1;
  defs[0].function = c_upper;
  defs[1].name = "join";
  defs[1].min_arity = 2;
  defs[1].max_arity = 2;
  defs[1].function = c_join;
  moxml_xslt_options opts;
  moxml_xslt_options_init(&opts);
  opts.functions = defs;
  opts.function_count = 2;

  char *result =
      moxml_stylesheet_apply_string_with_options(ss, doc, &opts, &err);
  assert(result != NULL && err == NULL);
  assert(strstr(result, "<a>HELLO</a>") != NULL);
  assert(strstr(result, "<b>hello:x</b>") != NULL);
  moxml_string_free(result);

  moxml_document *out =
      moxml_stylesheet_apply_with_options(ss, doc, &opts, &err);
  assert(out != NULL && err == NULL);
  moxml_document_free(out);

  /* Registrations do not leak into the next transform. */
  err = NULL;
  result = moxml_stylesheet_apply_string(ss, doc, &err);
  assert(result == NULL && err != NULL && err->code == MOXML_ERR_XSLT);
  moxml_error_free(err);

  /* Arity mismatch is an error naming the function. */
  const char *bad_xslt =
      "<xsl:stylesheet version=\"1.0\" xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\">"
      "<xsl:template match=\"/\"><out><xsl:value-of select=\"upper(//item, 'extra')\"/></out></xsl:template>"
      "</xsl:stylesheet>";
  err = NULL;
  moxml_stylesheet *bad =
      moxml_stylesheet_compile((const uint8_t *)bad_xslt, strlen(bad_xslt), &err);
  assert(bad != NULL && err == NULL);
  err = NULL;
  result = moxml_stylesheet_apply_string_with_options(bad, doc, &opts, &err);
  assert(result == NULL && err != NULL && err->code == MOXML_ERR_XSLT);
  assert(strstr(err->message, "extension function `upper`") != NULL);
  assert(strstr(err->message, "expects exactly 1 argument, got 2") != NULL);
  moxml_error_free(err);
  moxml_stylesheet_free(bad);

  /* NULL callback result fails the transform. */
  moxml_xslt_function_def fail_def;
  memset(&fail_def, 0, sizeof(fail_def));
  fail_def.name = "upper";
  fail_def.min_arity = 1;
  fail_def.max_arity = 1;
  fail_def.function = c_fail;
  moxml_xslt_options fail_opts;
  moxml_xslt_options_init(&fail_opts);
  fail_opts.functions = &fail_def;
  fail_opts.function_count = 1;
  err = NULL;
  result = moxml_stylesheet_apply_string_with_options(ss, doc, &fail_opts, &err);
  assert(result == NULL && err != NULL && err->code == MOXML_ERR_XSLT);
  assert(strstr(err->message, "callback returned null") != NULL);
  moxml_error_free(err);

  moxml_xslt_capabilities caps;
  memset(&caps, 0, sizeof(caps));
  err = NULL;
  assert(moxml_xslt_get_capabilities(&caps, &err) == MOXML_OK && err == NULL);
  assert(caps.transform == 1);
  assert(caps.extension_functions == 1);
  assert(caps.result_streaming == 1);
  assert(caps.record_window_streaming == 1);
  assert(caps.schema_aware == 0);

  err = NULL;
  const char *schema = "<xs:schema/>";
  moxml_stylesheet *sa = moxml_stylesheet_compile_schema_aware(
      (const uint8_t *)schema, strlen(schema), (const uint8_t *)xslt,
      strlen(xslt), &err);
  assert(sa == NULL && err != NULL && err->code == MOXML_ERR_XSLT);
  assert(strstr(err->message, "schema-aware") != NULL);
  moxml_error_free(err);

  moxml_document_free(doc);
  moxml_stylesheet_free(ss);
}

struct mem_source {
  const char *data;
  size_t len;
  size_t pos;
};

static int c_read(void *user_data, uint8_t *buffer, size_t capacity,
                  size_t *bytes_read) {
  struct mem_source *src = (struct mem_source *)user_data;
  size_t remaining = src->len - src->pos;
  size_t n = remaining < capacity ? remaining : capacity;
  memcpy(buffer, src->data + src->pos, n);
  src->pos += n;
  *bytes_read = n;
  return 0;
}

struct mem_sink {
  char *data;
  size_t len;
  size_t cap;
};

static int c_write(void *user_data, const uint8_t *data, size_t len) {
  struct mem_sink *sink = (struct mem_sink *)user_data;
  if (sink->len + len + 1 > sink->cap) {
    size_t cap = sink->cap ? sink->cap * 2 : 64;
    while (cap < sink->len + len + 1) cap *= 2;
    char *grown = (char *)realloc(sink->data, cap);
    if (grown == NULL) return 1;
    sink->data = grown;
    sink->cap = cap;
  }
  memcpy(sink->data + sink->len, data, len);
  sink->len += len;
  sink->data[sink->len] = '\0';
  return 0;
}

static void test_xslt_record_streaming(void) {
  const char *xslt =
      "<xsl:stylesheet version=\"1.0\" xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\">"
      "<xsl:template match=\"/\"><item><xsl:value-of select=\"/*/@id\"/>:"
      "<xsl:value-of select=\"upper(/*/name)\"/></item></xsl:template></xsl:stylesheet>";
  const char *xml =
      "<feed><record id=\"1\"><name>a</name></record>"
      "<record id=\"2\"><name>b</name></record></feed>";
  moxml_error *err = NULL;
  moxml_stylesheet *ss =
      moxml_stylesheet_compile((const uint8_t *)xslt, strlen(xslt), &err);
  assert(ss != NULL && err == NULL);

  moxml_xslt_function_def upper;
  memset(&upper, 0, sizeof(upper));
  upper.name = "upper";
  upper.min_arity = 1;
  upper.max_arity = 1;
  upper.function = c_upper;

  moxml_xslt_stream_options opts;
  moxml_xslt_stream_options_init(&opts);
  opts.record_selector = "//record";
  opts.separator = "\n";
  opts.functions = &upper;
  opts.function_count = 1;

  struct mem_source src = {xml, strlen(xml), 0};
  struct mem_sink sink = {NULL, 0, 0};
  moxml_xslt_stream_stats stats;
  memset(&stats, 0, sizeof(stats));
  int status = moxml_stylesheet_stream_records(
      ss, c_read, &src, c_write, &sink, &opts, &stats, &err);
  assert(status == MOXML_OK && err == NULL);
  assert(stats.records == 2);
  assert(stats.bytes_in == strlen(xml));
  assert(stats.bytes_written == sink.len);
  assert(stats.largest_record_bytes > 0);
  assert(sink.data != NULL);
  assert(strstr(sink.data, "<item>1:A</item>") != NULL);
  assert(strstr(sink.data, "<item>2:B</item>") != NULL);
  assert(strstr(sink.data, "<?xml") == NULL);
  free(sink.data);

  opts.max_record_bytes = 8;
  err = NULL;
  struct mem_source src2 = {xml, strlen(xml), 0};
  struct mem_sink sink2 = {NULL, 0, 0};
  status = moxml_stylesheet_stream_records(
      ss, c_read, &src2, c_write, &sink2, &opts, NULL, &err);
  assert(status != MOXML_OK && err != NULL);
  assert(strstr(err->message, "max_record_bytes") != NULL);
  moxml_error_free(err);
  free(sink2.data);

  moxml_stylesheet_free(ss);
}

int main(void) {
  test_parse_and_serialize();
  test_xpath();
  test_xsd_and_xslt();
  test_errors_and_safety();
  test_xslt_extension_functions();
  test_xslt_record_streaming();
  puts("moxml C ABI tests PASS");
  return 0;
}
