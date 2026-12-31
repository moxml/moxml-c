#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <libxml/parser.h>
#include <libxml/tree.h>
#include <libxml/xpath.h>
#include <libxml/xmlschemas.h>

static void test_parse_tree_xpath(void) {
  const char *xml = "<?xml version=\"1.0\"?><catalog xmlns:ns=\"urn:c\"><book id=\"b1\"><title>First</title></book><ns:note>hi</ns:note></catalog>";
  xmlDocPtr doc = xmlReadMemory(xml, (int)strlen(xml), NULL, NULL, 0);
  assert(doc != NULL);
  xmlNodePtr root = xmlDocGetRootElement(doc);
  assert(root != NULL && root->type == XML_ELEMENT_NODE);
  assert(strcmp((const char *)root->name, "catalog") == 0);
  assert(root->children != NULL && root->children->next != NULL);

  xmlChar *id = xmlGetProp(root->children, (const xmlChar *)"id");
  assert(id != NULL && strcmp((const char *)id, "b1") == 0);
  xmlFree(id);

  xmlChar *text = xmlNodeGetContent(root->children);
  assert(text != NULL && strcmp((const char *)text, "First") == 0);
  xmlFree(text);

  xmlXPathContextPtr ctx = xmlXPathNewContext(doc);
  assert(ctx != NULL);
  assert(xmlXPathRegisterNs(ctx, (const xmlChar *)"ns", (const xmlChar *)"urn:c") == 0);
  xmlXPathObjectPtr set = xmlXPathEvalExpression((const xmlChar *)"//book", ctx);
  assert(set != NULL && set->type == XPATH_NODESET);
  assert(set->nodesetval != NULL && set->nodesetval->nodeNr == 1);
  assert(set->nodesetval->nodeTab[0] == root->children);
  xmlXPathFreeObject(set);

  const char *note = "string(//ns:note)";
  xmlXPathObjectPtr note_obj = xmlXPathEvalExpression((const xmlChar *)note, ctx);
  assert(note_obj != NULL && note_obj->type == XPATH_STRING && strcmp((const char *)note_obj->stringval, "hi") == 0);
  xmlXPathFreeObject(note_obj);

  xmlXPathObjectPtr count = xmlXPathEvalExpression((const xmlChar *)"count(//*)", ctx);
  assert(count != NULL && count->type == XPATH_NUMBER && count->floatval == 4.0);
  xmlXPathFreeObject(count);
  xmlXPathFreeContext(ctx);

  xmlChar *mem = NULL;
  int size = 0;
  xmlDocDumpMemory(doc, &mem, &size);
  assert(mem != NULL && size > 0);
  assert(strstr((const char *)mem, "<title>First</title>") != NULL);
  xmlFree(mem);
  xmlFreeDoc(doc);
}

static void test_mutations(void) {
  const char *base = "<r><old/></r>";
  xmlDocPtr doc = xmlReadMemory(base, (int)strlen(base), NULL, NULL, 0);
  assert(doc != NULL);
  xmlNodePtr root = xmlDocGetRootElement(doc);
  xmlNodePtr added = xmlNewChild(root, NULL, (const xmlChar *)"new", (const xmlChar *)"value");
  assert(added != NULL);
  assert(xmlSetProp(root, (const xmlChar *)"k", (const xmlChar *)"v") != NULL);
  xmlChar *v = xmlGetProp(root, (const xmlChar *)"k");
  assert(v != NULL && strcmp((const char *)v, "v") == 0);
  xmlFree(v);
  xmlChar *mem = NULL;
  int size = 0;
  xmlDocDumpMemory(doc, &mem, &size);
  assert(mem != NULL && strstr((const char *)mem, "<new>value</new>") != NULL);
  assert(strstr((const char *)mem, "k=\"v\"") != NULL);
  xmlFree(mem);
  xmlFreeDoc(doc);
}

static void test_xsd(void) {
  const char *xsd =
      "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\">"
      "<xs:element name=\"note\"><xs:complexType><xs:sequence>"
      "<xs:element name=\"to\" type=\"xs:string\"/></xs:sequence></xs:complexType></xs:element></xs:schema>";
  xmlSchemaParserCtxtPtr pctxt = xmlSchemaNewMemParserCtxt(xsd, (int)strlen(xsd));
  assert(pctxt != NULL);
  xmlSchemaPtr schema = xmlSchemaParse(pctxt);
  assert(schema != NULL);
  xmlSchemaFreeParserCtxt(pctxt);
  xmlSchemaValidCtxtPtr vctxt = xmlSchemaNewValidCtxt(schema);
  assert(vctxt != NULL);

  const char *good = "<note><to>Ada</to></note>";
  xmlDocPtr ok = xmlReadMemory(good, (int)strlen(good), NULL, NULL, 0);
  assert(ok != NULL && xmlSchemaValidateDoc(vctxt, ok) == 0);
  xmlFreeDoc(ok);

  const char *bad = "<note><from>Ada</from></note>";
  xmlDocPtr nv = xmlReadMemory(bad, (int)strlen(bad), NULL, NULL, 0);
  assert(nv != NULL && xmlSchemaValidateDoc(vctxt, nv) > 0);
  xmlFreeDoc(nv);

  xmlSchemaFreeValidCtxt(vctxt);
  xmlSchemaFree(schema);
}

static void test_safety_and_errors(void) {
  const char *doctype = "<!DOCTYPE r [<!ENTITY x \"y\">]><r>&x;</r>";
  assert(xmlReadMemory(doctype, (int)strlen(doctype), NULL, NULL, 0) == NULL);
  assert(strlen((const char *)moxml_libxml2_last_error()) > 0);
  /* XML_PARSE_NOENT opts into the internal subset under the size cap. */
  xmlDocPtr doc = xmlReadMemory(doctype, (int)strlen(doctype), NULL, NULL, XML_PARSE_NOENT);
  assert(doc != NULL);
  xmlNodePtr root = xmlDocGetRootElement(doc);
  xmlChar *content = xmlNodeGetContent(root);
  assert(content != NULL && strcmp((const char *)content, "y") == 0);
  xmlFree(content);
  xmlFreeDoc(doc);

  /* External entities remain refused even with NOENT. */
  const char *xxe = "<!DOCTYPE r [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><r>&x;</r>";
  assert(xmlReadMemory(xxe, (int)strlen(xxe), NULL, NULL, XML_PARSE_NOENT) == NULL);

  /* HTML parsing compatibility entry point. */
  const char *html = "<title>hi</title><p>body";
  xmlDocPtr hdoc = htmlReadMemory(html, (int)strlen(html), NULL, NULL, 0);
  assert(hdoc != NULL && xmlDocGetRootElement(hdoc) != NULL);
  xmlFreeDoc(hdoc);
}

int main(void) {
  test_parse_tree_xpath();
  test_mutations();
  test_xsd();
  test_safety_and_errors();
  puts("moxml libxml2-compat tests PASS");
  return 0;
}
