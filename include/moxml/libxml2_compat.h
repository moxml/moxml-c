/*
 * moxml libxml2-compatible migration layer (subset).
 *
 * This header is a deliberately small, documented compatibility surface for
 * C/C++ code migrating from libxml2's parse/tree/XPath/XSD APIs to moxml. It
 * is NOT a full libxml2 reimplementation: see docs/libxml2-migration.md in the
 * moxml-c repository for the exact supported subset, semantics and known
 * differences. It is built into libmoxml_c when the `libxml2-compat` feature
 * is enabled (the default); link either real libxml2 or moxml-c, never both.
 *
 * Safety differences from libxml2 defaults:
 *  - External entities and external DTD subsets are NEVER resolved.
 *  - DOCTYPE is rejected unless XML_PARSE_NOENT or XML_PARSE_DTDLOAD is
 *    passed; even then only an internal subset with entity-expansion caps
 *    is accepted.
 *  - xmlReadMemory/xmlReadFile use strict UTF-8 input.
 */
#ifndef MOXML_LIBXML2_COMPAT_H
#define MOXML_LIBXML2_COMPAT_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef unsigned char xmlChar;

typedef struct _xmlDoc xmlDoc;
typedef xmlDoc *xmlDocPtr;
typedef struct _xmlNode xmlNode;
typedef xmlNode *xmlNodePtr;
typedef struct _xmlAttr xmlAttr;
typedef xmlAttr *xmlAttrPtr;
typedef struct _xmlNs xmlNs;
typedef xmlNs *xmlNsPtr;
typedef struct _xmlXPathContext xmlXPathContext;
typedef xmlXPathContext *xmlXPathContextPtr;
typedef struct _xmlXPathObject xmlXPathObject;
typedef xmlXPathObject *xmlXPathObjectPtr;
typedef struct _xmlNodeSet xmlNodeSet;
typedef xmlNodeSet *xmlNodeSetPtr;
typedef struct _xmlSchemaParserCtxt xmlSchemaParserCtxt;
typedef xmlSchemaParserCtxt *xmlSchemaParserCtxtPtr;
typedef struct _xmlSchema xmlSchema;
typedef xmlSchema *xmlSchemaPtr;
typedef struct _xmlSchemaValidCtxt xmlSchemaValidCtxt;
typedef xmlSchemaValidCtxt *xmlSchemaValidCtxtPtr;
typedef void *xmlSchemaValidityErrorFunc;
typedef void *xmlSchemaValidityWarningFunc;

/* libxml2 parser option bits (only NOENT/DTDLOAD affect this subset). */
#define XML_PARSE_RECOVER 1
#define XML_PARSE_NOENT 2
#define XML_PARSE_DTDLOAD 4
#define XML_PARSE_DTDATTR 8
#define XML_PARSE_DTDVALID 16
#define XML_PARSE_NOERROR 32
#define XML_PARSE_NOWARNING 64
#define XML_PARSE_PEDANTIC 128
#define XML_PARSE_NOBLANKS 256
#define XML_PARSE_SAX1 512
#define XML_PARSE_NONET 2048
#define XML_PARSE_NOCDATA 16384
#define XML_PARSE_NOXINCNODE 32768
#define XML_PARSE_COMPACT 65536
#define XML_PARSE_OLD10 131072
#define XML_PARSE_BIG_LINES 4194304

/* Node type constants (libxml2 values). */
#define XML_ELEMENT_NODE 1
#define XML_ATTRIBUTE_NODE 2
#define XML_TEXT_NODE 3
#define XML_CDATA_SECTION_NODE 4
#define XML_ENTITY_REF_NODE 5
#define XML_ENTITY_NODE 6
#define XML_PI_NODE 7
#define XML_COMMENT_NODE 8
#define XML_DOCUMENT_NODE 9
#define XML_HTML_DOCUMENT_NODE 13
#define XML_NAMESPACE_DECL 18

/* XPath object types (libxml2 values). */
#define XPATH_UNDEFINED 0
#define XPATH_NODESET 1
#define XPATH_BOOLEAN 2
#define XPATH_NUMBER 3
#define XPATH_STRING 4

typedef struct _xmlNs {
  struct _xmlNs *next;
  int type;
  const xmlChar *href;
  const xmlChar *prefix;
  void *_private;
  xmlDocPtr context;
} xmlNs;

typedef struct _xmlAttr {
  void *_private;
  int type;
  const xmlChar *name;
  xmlNodePtr children;
  xmlNodePtr last;
  xmlNodePtr parent;
  struct _xmlAttr *next;
  struct _xmlAttr *prev;
  xmlDocPtr doc;
  xmlNsPtr ns;
  const xmlChar *atype;
  void *psvi;
} xmlAttr;

typedef struct _xmlNode {
  void *_private;
  int type;
  const xmlChar *name;
  xmlNodePtr children;
  xmlNodePtr last;
  xmlNodePtr parent;
  xmlNodePtr next;
  xmlNodePtr prev;
  xmlDocPtr doc;
  xmlNsPtr ns;
  xmlChar *content;
  xmlAttrPtr properties;
  xmlNsPtr nsDef;
  void *psvi;
  unsigned short line;
  unsigned short extra;
} xmlNode;

typedef struct _xmlDoc {
  void *_private;
  int type;
  const xmlChar *name;
  xmlNodePtr children;
  xmlNodePtr last;
  xmlNodePtr parent;
  xmlNodePtr next;
  xmlNodePtr prev;
  xmlDocPtr doc;
  int compression;
  int standalone;
  /* Internal moxml handle/index; do not access directly. */
  void *_moxml;
} xmlDoc;

typedef struct _xmlNodeSet {
  int nodeNr;
  int nodeMax;
  xmlNodePtr *nodeTab;
} xmlNodeSet;

typedef struct _xmlXPathObject {
  int type;
  xmlNodeSetPtr nodesetval;
  int boolval;
  double floatval;
  xmlChar *stringval;
  void *user;
  void *index;
  void *user2;
  void *index2;
} xmlXPathObject;

/* Core libxml2-compatible parse/tree API. */
xmlDocPtr xmlReadMemory(const char *buffer, int size, const char *URL,
                        const char *encoding, int options);
xmlDocPtr xmlReadFile(const char *filename, const char *encoding, int options);
xmlDocPtr htmlReadMemory(const char *buffer, int size, const char *URL,
                         const char *encoding, int options);
xmlDocPtr htmlReadFile(const char *filename, const char *encoding, int options);
void xmlFreeDoc(xmlDocPtr doc);
xmlNodePtr xmlDocGetRootElement(const xmlDoc *doc);
xmlNodePtr xmlDocSetRootElement(xmlDocPtr doc, xmlNodePtr root);
void xmlDocDumpMemory(xmlDocPtr doc, xmlChar **mem, int *size);
void xmlDocDumpFormatMemoryEnc(xmlDocPtr doc, xmlChar **mem, int *size,
                               const char *encoding, int format);
void xmlFree(void *mem);
xmlChar *xmlNodeGetContent(const xmlNode *node);
void xmlNodeSetContent(xmlNodePtr node, const xmlChar *content);
xmlChar *xmlGetProp(const xmlNode *node, const xmlChar *name);
xmlChar *xmlGetNsProp(const xmlNode *node, const xmlChar *name,
                      const xmlChar *namespace);
xmlAttrPtr xmlSetProp(xmlNodePtr node, const xmlChar *name,
                      const xmlChar *value);
xmlAttrPtr xmlHasProp(const xmlNode *node, const xmlChar *name);
xmlNodePtr xmlNewNode(xmlNsPtr ns, const xmlChar *name);
xmlNodePtr xmlNewText(const xmlChar *content);
xmlNodePtr xmlNewChild(xmlNodePtr parent, xmlNsPtr ns, const xmlChar *name,
                       const xmlChar *content);
xmlNodePtr xmlAddChild(xmlNodePtr parent, xmlNodePtr child);
void xmlUnlinkNode(xmlNodePtr node);
void xmlFreeNode(xmlNodePtr node);
void xmlFreeNodeList(xmlNodePtr node);
void xmlNodeAddContent(xmlNodePtr node, const xmlChar *content);
int xmlStrcmp(const xmlChar *a, const xmlChar *b);
int xmlStrEqual(const xmlChar *a, const xmlChar *b);
int xmlStrncmp(const xmlChar *a, const xmlChar *b, int len);
int xmlStrlen(const xmlChar *s);
xmlChar *xmlStrdup(const xmlChar *s);
xmlChar *xmlStrndup(const xmlChar *s, int len);
const xmlChar *moxml_libxml2_last_error(void);

/* XPath 1.0 compatibility subset. */
xmlXPathContextPtr xmlXPathNewContext(xmlDocPtr doc);
void xmlXPathFreeContext(xmlXPathContextPtr ctx);
int xmlXPathRegisterNs(xmlXPathContextPtr ctx, const xmlChar *prefix,
                       const xmlChar *uri);
xmlXPathObjectPtr xmlXPathEvalExpression(const xmlChar *expression,
                                         xmlXPathContextPtr ctx);
void xmlXPathFreeObject(xmlXPathObjectPtr obj);

/* XSD schema validation compatibility subset. */
xmlSchemaParserCtxtPtr xmlSchemaNewParserCtxt(const char *URL);
xmlSchemaParserCtxtPtr xmlSchemaNewMemParserCtxt(const char *buffer, int size);
xmlSchemaPtr xmlSchemaParse(xmlSchemaParserCtxtPtr ctxt);
void xmlSchemaFreeParserCtxt(xmlSchemaParserCtxtPtr ctxt);
void xmlSchemaFree(xmlSchemaPtr schema);
xmlSchemaValidCtxtPtr xmlSchemaNewValidCtxt(xmlSchemaPtr schema);
int xmlSchemaValidateDoc(xmlSchemaValidCtxtPtr ctxt, xmlDocPtr doc);
void xmlSchemaFreeValidCtxt(xmlSchemaValidCtxtPtr ctxt);

#ifdef __cplusplus
}
#endif

#endif /* MOXML_LIBXML2_COMPAT_H */
