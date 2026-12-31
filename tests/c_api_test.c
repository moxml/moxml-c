#include <assert.h>
#include <stdio.h>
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

int main(void) {
  test_parse_and_serialize();
  test_xpath();
  test_xsd_and_xslt();
  test_errors_and_safety();
  puts("moxml C ABI tests PASS");
  return 0;
}
