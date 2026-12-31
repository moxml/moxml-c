#include <cassert>
#include <cstring>
#include <vector>
#include <moxml.h>

int main() {
  const char *xml = "<r><a>1</a><a>2</a></r>";
  moxml_error *err = nullptr;
  moxml_document *doc = moxml_parse(reinterpret_cast<const uint8_t *>(xml), std::strlen(xml), nullptr, &err);
  assert(doc != nullptr && err == nullptr);
  char *out = moxml_document_to_xml(doc, nullptr, &err);
  assert(out != nullptr && std::strstr(out, "<a>1</a>") != nullptr);
  moxml_string_free(out);
  moxml_xpath_result *res = moxml_document_xpath(doc, "count(//a)", nullptr, 0, &err);
  assert(res != nullptr && moxml_xpath_result_number(res) == 2.0);
  moxml_xpath_result_free(res);
  moxml_document_free(doc);
  return 0;
}
