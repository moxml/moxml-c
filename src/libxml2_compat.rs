//! libxml2-compatible migration subset (moxml/moxml-c#1, moxml/moxml-rs#87).
//!
//! The compatibility layer builds an owned C mirror tree from a parsed moxml
//! document and implements the documented parse/tree/XPath/XSD subset. See
//! `docs/libxml2-migration.md` for the exact matrix and known differences.

#![allow(non_camel_case_types)]
#![allow(
    clippy::missing_safety_doc,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::collapsible_if,
    clippy::too_many_arguments,
    clippy::needless_return,
    clippy::manual_c_str_literals
)]

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::ptr;

use moxml::document::{Document, NodeId, NodeKind};
use moxml::xpath::{XPathNodeKind, XPathValue};
use moxml::xsd::{Schema, SchemaVersion};

use crate::{
    moxml_document, record_error, MOXML_ERR_INVALID_ARGUMENT, MOXML_ERR_PARSE, MOXML_ERR_XSD,
};

const XML_ELEMENT_NODE: c_int = 1;
const XML_ATTRIBUTE_NODE: c_int = 2;
const XML_TEXT_NODE: c_int = 3;
const XML_CDATA_SECTION_NODE: c_int = 4;
const XML_ENTITY_REF_NODE: c_int = 5;
const XML_PI_NODE: c_int = 7;
const XML_COMMENT_NODE: c_int = 8;
const XML_DOCUMENT_NODE: c_int = 9;
const XML_HTML_DOCUMENT_NODE: c_int = 13;

const XML_PARSE_NOENT: c_int = 2;
const XML_PARSE_DTDLOAD: c_int = 4;

const XPATH_NODESET: c_int = 1;
const XPATH_BOOLEAN: c_int = 2;
const XPATH_NUMBER: c_int = 3;
const XPATH_STRING: c_int = 4;

#[repr(C)]
pub struct xmlNs {
    pub next: *mut xmlNs,
    pub type_: c_int,
    pub href: *const u8,
    pub prefix: *const u8,
    pub _private: *mut c_void,
    pub context: *mut xmlDoc,
}

#[repr(C)]
pub struct xmlAttr {
    pub _private: *mut c_void,
    pub type_: c_int,
    pub name: *const u8,
    pub children: *mut xmlNode,
    pub last: *mut xmlNode,
    pub parent: *mut xmlNode,
    pub next: *mut xmlAttr,
    pub prev: *mut xmlAttr,
    pub doc: *mut xmlDoc,
    pub ns: *mut xmlNs,
    pub atype: *const u8,
    pub psvi: *mut c_void,
}

#[repr(C)]
pub struct xmlNode {
    pub _private: *mut c_void,
    pub type_: c_int,
    pub name: *const u8,
    pub children: *mut xmlNode,
    pub last: *mut xmlNode,
    pub parent: *mut xmlNode,
    pub next: *mut xmlNode,
    pub prev: *mut xmlNode,
    pub doc: *mut xmlDoc,
    pub ns: *mut xmlNs,
    pub content: *mut u8,
    pub properties: *mut xmlAttr,
    pub ns_def: *mut xmlNs,
    pub psvi: *mut c_void,
    pub line: u16,
    pub extra: u16,
}

#[repr(C)]
pub struct xmlDoc {
    pub _private: *mut c_void,
    pub type_: c_int,
    pub name: *const u8,
    pub children: *mut xmlNode,
    pub last: *mut xmlNode,
    pub parent: *mut xmlNode,
    pub next: *mut xmlNode,
    pub prev: *mut xmlNode,
    pub doc: *mut xmlDoc,
    pub compression: c_int,
    pub standalone: c_int,
    pub _moxml: *mut c_void,
}

#[repr(C)]
pub struct xmlNodeSet {
    pub node_nr: c_int,
    pub node_max: c_int,
    pub node_tab: *mut *mut xmlNode,
}

#[repr(C)]
pub struct xmlXPathObject {
    pub type_: c_int,
    pub nodesetval: *mut xmlNodeSet,
    pub boolval: c_int,
    pub floatval: f64,
    pub stringval: *mut u8,
    pub user: *mut c_void,
    pub index: *mut c_void,
    pub user2: *mut c_void,
    pub index2: *mut c_void,
}

pub struct xmlXPathContext {
    doc: *mut xmlDoc,
    namespaces: HashMap<String, String>,
}

pub struct xmlSchemaParserCtxt {
    source: Vec<u8>,
}

pub struct xmlSchema {
    inner: Schema,
}

pub struct xmlSchemaValidCtxt {
    schema: *mut xmlSchema,
}

struct MirrorIndex {
    nodes: HashMap<NodeId, *mut xmlNode>,
    namespaces: Vec<*mut xmlNs>,
}

unsafe fn alloc_cstr(value: &str) -> *mut c_char {
    let clean = if value.contains('\0') {
        value.replace('\0', "")
    } else {
        value.to_string()
    };
    CString::new(clean)
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

unsafe fn free_cstr(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

unsafe fn cstr_to_string(ptr: *const u8) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr as *const c_char)
        .to_str()
        .ok()
        .map(str::to_string)
}

unsafe fn cstr_eq(ptr: *const u8, name: &str) -> bool {
    if ptr.is_null() {
        return false;
    }
    CStr::from_ptr(ptr as *const c_char)
        .to_str()
        .map(|s| s == name)
        .unwrap_or(false)
}

unsafe fn alloc_ns(
    index: &mut MirrorIndex,
    prefix: Option<&str>,
    href: Option<&str>,
) -> *mut xmlNs {
    let ns = Box::new(xmlNs {
        next: ptr::null_mut(),
        type_: 18,
        href: href
            .map(|h| alloc_cstr(h) as *const u8)
            .unwrap_or(ptr::null()),
        prefix: prefix
            .filter(|p| !p.is_empty())
            .map(|p| alloc_cstr(p) as *const u8)
            .unwrap_or(ptr::null()),
        _private: ptr::null_mut(),
        context: ptr::null_mut(),
    });
    let ptr = Box::into_raw(ns);
    index.namespaces.push(ptr);
    ptr
}

unsafe fn empty_node(type_: c_int) -> *mut xmlNode {
    Box::into_raw(Box::new(xmlNode {
        _private: ptr::null_mut(),
        type_,
        name: ptr::null(),
        children: ptr::null_mut(),
        last: ptr::null_mut(),
        parent: ptr::null_mut(),
        next: ptr::null_mut(),
        prev: ptr::null_mut(),
        doc: ptr::null_mut(),
        ns: ptr::null_mut(),
        content: ptr::null_mut(),
        properties: ptr::null_mut(),
        ns_def: ptr::null_mut(),
        psvi: ptr::null_mut(),
        line: 0,
        extra: 0,
    }))
}

unsafe fn empty_attr() -> *mut xmlAttr {
    Box::into_raw(Box::new(xmlAttr {
        _private: ptr::null_mut(),
        type_: XML_ATTRIBUTE_NODE,
        name: ptr::null(),
        children: ptr::null_mut(),
        last: ptr::null_mut(),
        parent: ptr::null_mut(),
        next: ptr::null_mut(),
        prev: ptr::null_mut(),
        doc: ptr::null_mut(),
        ns: ptr::null_mut(),
        atype: ptr::null(),
        psvi: ptr::null_mut(),
    }))
}

unsafe fn append_child(parent: *mut xmlNode, child: *mut xmlNode) {
    if parent.is_null() || child.is_null() {
        return;
    }
    (*child).parent = parent;
    (*child).next = ptr::null_mut();
    (*child).prev = (*parent).last;
    if (*parent).last.is_null() {
        (*parent).children = child;
    } else {
        (*(*parent).last).next = child;
    }
    (*parent).last = child;
}

unsafe fn append_attr(parent: *mut xmlNode, attr: *mut xmlAttr) {
    if parent.is_null() || attr.is_null() {
        return;
    }
    (*attr).parent = parent;
    (*attr).next = ptr::null_mut();
    (*attr).prev = ptr::null_mut();
    let mut tail = (*parent).properties;
    if tail.is_null() {
        (*parent).properties = attr;
        return;
    }
    while !(*tail).next.is_null() {
        tail = (*tail).next;
    }
    (*tail).next = attr;
    (*attr).prev = tail;
}

unsafe fn build_mirror_node(
    doc: &Document,
    id: NodeId,
    parent: *mut xmlNode,
    xmldoc: *mut xmlDoc,
    index: &mut MirrorIndex,
) -> *mut xmlNode {
    let kind = doc.node_kind(id).unwrap_or(NodeKind::Element);
    let node_type = match kind {
        NodeKind::Element => XML_ELEMENT_NODE,
        NodeKind::Text => XML_TEXT_NODE,
        NodeKind::CData => XML_CDATA_SECTION_NODE,
        NodeKind::Comment => XML_COMMENT_NODE,
        NodeKind::ProcessingInstruction => XML_PI_NODE,
        NodeKind::EntityReference => XML_ENTITY_REF_NODE,
    };
    let node = empty_node(node_type);
    (*node).parent = parent;
    (*node).doc = xmldoc;
    index.nodes.insert(id, node);

    match kind {
        NodeKind::Element => {
            if let Ok(qname) = doc.name(id) {
                (*node).name = alloc_cstr(&qname.local) as *const u8;
                if qname.prefix.is_some() || qname.namespace.is_some() {
                    let ns = alloc_ns(index, qname.prefix.as_deref(), qname.namespace.as_deref());
                    (*node).ns = ns;
                }
            }
            if let Ok(decls) = doc.namespace_declarations(id) {
                let mut tail: *mut xmlNs = ptr::null_mut();
                for decl in decls {
                    let ns = alloc_ns(
                        index,
                        decl.prefix.as_deref(),
                        if decl.uri.is_empty() {
                            None
                        } else {
                            Some(decl.uri.as_str())
                        },
                    );
                    (*ns).next = ptr::null_mut();
                    if tail.is_null() {
                        (*node).ns_def = ns;
                    } else {
                        (*tail).next = ns;
                    }
                    tail = ns;
                }
            }
            if let Ok(attrs) = doc.attributes(id) {
                for attribute in attrs {
                    let attr = empty_attr();
                    (*attr).parent = node;
                    (*attr).doc = xmldoc;
                    (*attr).name = alloc_cstr(&attribute.name.local) as *const u8;
                    if attribute.name.prefix.is_some() || attribute.name.namespace.is_some() {
                        let ns = alloc_ns(
                            index,
                            attribute.name.prefix.as_deref(),
                            attribute.name.namespace.as_deref(),
                        );
                        (*attr).ns = ns;
                    }
                    let value_node = empty_node(XML_TEXT_NODE);
                    (*value_node).content = alloc_cstr(&attribute.value) as *mut u8;
                    (*value_node).parent = attr as *mut xmlNode;
                    (*value_node).doc = xmldoc;
                    (*attr).children = value_node;
                    (*attr).last = value_node;
                    append_attr(node, attr);
                }
            }
            let mut current = doc.first_child(id).ok().flatten();
            while let Some(child_id) = current {
                let child = build_mirror_node(doc, child_id, node, xmldoc, index);
                append_child(node, child);
                current = doc.next_sibling(child_id).ok().flatten();
            }
        }
        NodeKind::Text | NodeKind::CData | NodeKind::Comment => {
            if let Ok(content) = doc.content(id) {
                (*node).content = alloc_cstr(&content) as *mut u8;
            }
        }
        NodeKind::ProcessingInstruction => {
            if let Ok(name) = doc.node_name(id) {
                (*node).name = alloc_cstr(&name) as *const u8;
            }
            if let Ok(data) = doc.content(id) {
                (*node).content = alloc_cstr(&data) as *mut u8;
            }
        }
        NodeKind::EntityReference => {
            if let Ok(name) = doc.node_name(id) {
                (*node).name = alloc_cstr(&name) as *const u8;
            }
        }
    }
    node
}

unsafe fn build_xml_doc(handle: Box<moxml_document>, html: bool) -> *mut xmlDoc {
    let mut index = Box::new(MirrorIndex {
        nodes: HashMap::new(),
        namespaces: Vec::new(),
    });
    let doc = &handle.inner;
    let root_id = doc.root();
    let xml_doc = Box::into_raw(Box::new(xmlDoc {
        _private: ptr::null_mut(),
        type_: if html {
            XML_HTML_DOCUMENT_NODE
        } else {
            XML_DOCUMENT_NODE
        },
        name: alloc_cstr("moxml") as *const u8,
        children: ptr::null_mut(),
        last: ptr::null_mut(),
        parent: ptr::null_mut(),
        next: ptr::null_mut(),
        prev: ptr::null_mut(),
        doc: ptr::null_mut(),
        compression: 0,
        standalone: 0,
        _moxml: ptr::null_mut(),
    }));
    let root = build_mirror_node(doc, root_id, xml_doc as *mut xmlNode, xml_doc, &mut index);
    (*xml_doc).children = root;
    (*xml_doc).last = root;
    let handle_ptr = Box::into_raw(handle) as *mut c_void;
    (*xml_doc)._moxml = handle_ptr;
    (*xml_doc)._private = Box::into_raw(index) as *mut c_void;
    xml_doc
}

unsafe fn free_node_tree(node: *mut xmlNode) {
    if node.is_null() {
        return;
    }
    let mut child = (*node).children;
    while !child.is_null() {
        let next = (*child).next;
        (*child).parent = ptr::null_mut();
        free_node_tree(child);
        child = next;
    }
    let mut attr = (*node).properties;
    while !attr.is_null() {
        let next = (*attr).next;
        let attr_children = (*attr).children;
        if !attr_children.is_null() {
            free_node_tree(attr_children);
        }
        free_cstr((*attr).name as *mut c_char);
        drop(Box::from_raw(attr));
        attr = next;
    }
    free_cstr((*node).name as *mut c_char);
    free_cstr((*node).content as *mut c_char);
    drop(Box::from_raw(node));
}

unsafe fn free_ns_strings(index: *mut MirrorIndex) {
    if index.is_null() {
        return;
    }
    for ns in (*index).namespaces.iter() {
        if !(**ns).href.is_null() {
            free_cstr((**ns).href as *mut c_char);
        }
        if !(**ns).prefix.is_null() {
            free_cstr((**ns).prefix as *mut c_char);
        }
        drop(Box::from_raw(*ns));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlFreeDoc(doc: *mut xmlDoc) {
    if doc.is_null() {
        return;
    }
    let root = (*doc).children;
    if !root.is_null() {
        (*root).parent = ptr::null_mut();
        free_node_tree(root);
    }
    let index = (*doc)._private as *mut MirrorIndex;
    free_ns_strings(index);
    if !index.is_null() {
        drop(Box::from_raw(index));
    }
    let handle = (*doc)._moxml as *mut moxml_document;
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
    free_cstr((*doc).name as *mut c_char);
    drop(Box::from_raw(doc));
}

fn parse_options_for_libxml(options: c_int) -> crate::moxml_parse_options {
    let mut opts = crate::default_parse_options();
    if options & (XML_PARSE_NOENT | XML_PARSE_DTDLOAD) != 0 {
        opts.allow_doctype = 1;
    }
    opts
}

#[no_mangle]
pub unsafe extern "C" fn xmlReadMemory(
    buffer: *const c_char,
    size: c_int,
    _url: *const c_char,
    _encoding: *const c_char,
    options: c_int,
) -> *mut xmlDoc {
    if size < 0 || (buffer.is_null() && size > 0) {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlReadMemory: invalid buffer/size",
        );
        return ptr::null_mut();
    }
    let data: &[u8] = if size == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(buffer as *const u8, size as usize)
    };
    let opts = parse_options_for_libxml(options);
    match crate::parse_xml_inner(data, &opts) {
        Ok(doc) => build_xml_doc(Box::new(moxml_document { inner: doc }), false),
        Err(err) => {
            record_error(ptr::null_mut(), err.code, &err.message);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlReadFile(
    filename: *const c_char,
    encoding: *const c_char,
    options: c_int,
) -> *mut xmlDoc {
    let Some(path) = cstr_to_string(filename as *const u8) else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlReadFile: invalid filename",
        );
        return ptr::null_mut();
    };
    match std::fs::read(&path) {
        Ok(bytes) => xmlReadMemory(
            bytes.as_ptr() as *const c_char,
            bytes.len() as c_int,
            ptr::null(),
            encoding,
            options,
        ),
        Err(err) => {
            record_error(
                ptr::null_mut(),
                MOXML_ERR_PARSE,
                &format!("xmlReadFile: {err}"),
            );
            ptr::null_mut()
        }
    }
}

unsafe fn read_html(buffer: *const c_char, size: c_int, legacy: bool) -> *mut xmlDoc {
    if size < 0 || (buffer.is_null() && size > 0) {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "htmlReadMemory: invalid buffer/size",
        );
        return ptr::null_mut();
    }
    let data: &[u8] = if size == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(buffer as *const u8, size as usize)
    };
    let opts = moxml::document::HtmlParseOptions {
        mode: if legacy {
            moxml::document::HtmlParseMode::Html4
        } else {
            moxml::document::HtmlParseMode::Whatwg
        },
        scripting: false,
    };
    match Document::parse_html_with(data, &opts) {
        Ok(doc) => build_xml_doc(Box::new(moxml_document { inner: doc }), true),
        Err(err) => {
            record_error(ptr::null_mut(), MOXML_ERR_PARSE, &err.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn htmlReadMemory(
    buffer: *const c_char,
    size: c_int,
    _url: *const c_char,
    _encoding: *const c_char,
    _options: c_int,
) -> *mut xmlDoc {
    read_html(buffer, size, false)
}

#[no_mangle]
pub unsafe extern "C" fn htmlReadFile(
    filename: *const c_char,
    _encoding: *const c_char,
    _options: c_int,
) -> *mut xmlDoc {
    let Some(path) = cstr_to_string(filename as *const u8) else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "htmlReadFile: invalid filename",
        );
        return ptr::null_mut();
    };
    match std::fs::read(&path) {
        Ok(bytes) => read_html(bytes.as_ptr() as *const c_char, bytes.len() as c_int, false),
        Err(err) => {
            record_error(
                ptr::null_mut(),
                MOXML_ERR_PARSE,
                &format!("htmlReadFile: {err}"),
            );
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlDocGetRootElement(doc: *const xmlDoc) -> *mut xmlNode {
    let Some(doc) = doc.as_ref() else {
        return ptr::null_mut();
    };
    doc.children
}

unsafe fn set_doc_recursive(node: *mut xmlNode, doc: *mut xmlDoc) {
    if node.is_null() {
        return;
    }
    (*node).doc = doc;
    let mut child = (*node).children;
    while !child.is_null() {
        set_doc_recursive(child, doc);
        child = (*child).next;
    }
    let mut attr = (*node).properties;
    while !attr.is_null() {
        (*attr).doc = doc;
        let mut ac = (*attr).children;
        while !ac.is_null() {
            (*ac).doc = doc;
            ac = (*ac).next;
        }
        attr = (*attr).next;
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlDocSetRootElement(
    doc: *mut xmlDoc,
    root: *mut xmlNode,
) -> *mut xmlNode {
    if doc.is_null() {
        return ptr::null_mut();
    }
    let old = (*doc).children;
    if root.is_null() {
        (*doc).children = ptr::null_mut();
        (*doc).last = ptr::null_mut();
        return old;
    }
    if !old.is_null() {
        (*old).parent = ptr::null_mut();
    }
    (*doc).children = root;
    (*doc).last = root;
    (*root).parent = doc as *mut xmlNode;
    (*root).next = ptr::null_mut();
    (*root).prev = ptr::null_mut();
    set_doc_recursive(root, doc);
    old
}

fn escape_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
}

fn escape_attr(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            _ => out.push(c),
        }
    }
}

unsafe fn qname_for(node: *mut xmlNode, name: *const u8) -> String {
    let local = cstr_to_string(name).unwrap_or_default();
    let ns = (*node).ns;
    if !ns.is_null() {
        if let Some(prefix) = cstr_to_string((*ns).prefix) {
            if !prefix.is_empty() {
                return format!("{prefix}:{local}");
            }
        }
    }
    local
}

unsafe fn serialize_node(node: *mut xmlNode, out: &mut String) {
    if node.is_null() {
        return;
    }
    match (*node).type_ {
        XML_ELEMENT_NODE => {
            let qname = qname_for(node, (*node).name);
            out.push('<');
            out.push_str(&qname);
            let mut ns = (*node).ns_def;
            while !ns.is_null() {
                let prefix = cstr_to_string((*ns).prefix);
                let href = cstr_to_string((*ns).href).unwrap_or_default();
                if let Some(prefix) = prefix {
                    out.push_str(&format!(" xmlns:{prefix}=\""));
                } else {
                    out.push_str(" xmlns=\"");
                }
                escape_attr(&href, out);
                out.push('"');
                ns = (*ns).next;
            }
            let mut attr = (*node).properties;
            while !attr.is_null() {
                out.push(' ');
                out.push_str(&qname_for(attr as *mut xmlNode, (*attr).name));
                out.push_str("=\"");
                let child = (*attr).children;
                if !child.is_null() {
                    if let Some(value) = cstr_to_string((*child).content) {
                        escape_attr(&value, out);
                    }
                }
                out.push('"');
                attr = (*attr).next;
            }
            if (*node).children.is_null() {
                out.push_str("/>");
            } else {
                out.push('>');
                let mut child = (*node).children;
                while !child.is_null() {
                    serialize_node(child, out);
                    child = (*child).next;
                }
                out.push_str("</");
                out.push_str(&qname);
                out.push('>');
            }
        }
        XML_TEXT_NODE => {
            if let Some(text) = cstr_to_string((*node).content) {
                escape_text(&text, out);
            }
        }
        XML_CDATA_SECTION_NODE => {
            out.push_str("<![CDATA[");
            if let Some(text) = cstr_to_string((*node).content) {
                out.push_str(&text);
            }
            out.push_str("]]>");
        }
        XML_COMMENT_NODE => {
            out.push_str("<!--");
            if let Some(text) = cstr_to_string((*node).content) {
                out.push_str(&text);
            }
            out.push_str("-->");
        }
        XML_PI_NODE => {
            out.push_str("<?");
            if let Some(target) = cstr_to_string((*node).name) {
                out.push_str(&target);
            }
            if let Some(data) = cstr_to_string((*node).content) {
                if !data.is_empty() {
                    out.push(' ');
                    out.push_str(&data);
                }
            }
            out.push_str("?>");
        }
        XML_ENTITY_REF_NODE => {
            out.push('&');
            if let Some(name) = cstr_to_string((*node).name) {
                out.push_str(&name);
            }
            out.push(';');
        }
        _ => {}
    }
}

unsafe fn dump_doc(doc: *mut xmlDoc) -> Option<String> {
    let doc = doc.as_ref()?;
    let mut out = String::new();
    let mut child = doc.children;
    while !child.is_null() {
        serialize_node(child, &mut out);
        child = (*child).next;
    }
    Some(out)
}

#[no_mangle]
pub unsafe extern "C" fn xmlDocDumpMemory(doc: *mut xmlDoc, mem: *mut *mut u8, size: *mut c_int) {
    let Some(text) = dump_doc(doc) else {
        if !mem.is_null() {
            *mem = ptr::null_mut();
        }
        if !size.is_null() {
            *size = 0;
        }
        return;
    };
    if !mem.is_null() {
        *mem = alloc_cstr(&text) as *mut u8;
    }
    if !size.is_null() {
        *size = text.len() as c_int;
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlDocDumpFormatMemoryEnc(
    doc: *mut xmlDoc,
    mem: *mut *mut u8,
    size: *mut c_int,
    _encoding: *const c_char,
    _format: c_int,
) {
    xmlDocDumpMemory(doc, mem, size)
}

#[no_mangle]
pub unsafe extern "C" fn xmlFree(mem: *mut c_void) {
    if !mem.is_null() {
        free_cstr(mem as *mut c_char);
    }
}

unsafe fn node_content(node: *const xmlNode) -> Option<String> {
    let node = node.as_ref()?;
    match node.type_ {
        XML_TEXT_NODE | XML_CDATA_SECTION_NODE | XML_COMMENT_NODE | XML_PI_NODE => {
            cstr_to_string(node.content)
        }
        XML_ATTRIBUTE_NODE => {
            let attr = node as *const xmlNode as *const xmlAttr;
            let child = (*attr).children;
            if child.is_null() {
                None
            } else {
                cstr_to_string((*child).content)
            }
        }
        XML_ELEMENT_NODE => {
            let mut out = String::new();
            fn walk(node: *mut xmlNode, out: &mut String) {
                unsafe {
                    let mut child = (*node).children;
                    while !child.is_null() {
                        if matches!((*child).type_, XML_TEXT_NODE | XML_CDATA_SECTION_NODE) {
                            if let Some(text) = cstr_to_string((*child).content) {
                                out.push_str(&text);
                            }
                        } else if (*child).type_ == XML_ELEMENT_NODE {
                            walk(child, out);
                        }
                        child = (*child).next;
                    }
                }
            }
            walk(node as *const xmlNode as *mut xmlNode, &mut out);
            Some(out)
        }
        _ => cstr_to_string(node.content),
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlNodeGetContent(node: *const xmlNode) -> *mut u8 {
    match node_content(node) {
        Some(content) => alloc_cstr(&content) as *mut u8,
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlNodeSetContent(node: *mut xmlNode, content: *const u8) {
    let Some(node) = node.as_mut() else {
        return;
    };
    let value = cstr_to_string(content).unwrap_or_default();
    match node.type_ {
        XML_ELEMENT_NODE => {
            let mut child = node.children;
            while !child.is_null() {
                let next = (*child).next;
                (*child).parent = ptr::null_mut();
                free_node_tree(child);
                child = next;
            }
            node.children = ptr::null_mut();
            node.last = ptr::null_mut();
            if !value.is_empty() {
                let text = empty_node(XML_TEXT_NODE);
                (*text).content = alloc_cstr(&value) as *mut u8;
                (*text).doc = node.doc;
                append_child(node as *mut xmlNode, text);
            }
        }
        XML_ATTRIBUTE_NODE => {
            let attr = node as *mut xmlNode as *mut xmlAttr;
            let mut child = (*attr).children;
            while !child.is_null() {
                let next = (*child).next;
                free_node_tree(child);
                child = next;
            }
            let text = empty_node(XML_TEXT_NODE);
            (*text).content = alloc_cstr(&value) as *mut u8;
            (*text).parent = node as *mut xmlNode;
            (*text).doc = node.doc;
            (*attr).children = text;
            (*attr).last = text;
        }
        _ => {
            free_cstr(node.content as *mut c_char);
            node.content = alloc_cstr(&value) as *mut u8;
        }
    }
}

unsafe fn find_attr(node: *const xmlNode, name: &str, namespace: Option<&str>) -> *mut xmlAttr {
    let Some(node) = node.as_ref() else {
        return ptr::null_mut();
    };
    let mut attr = node.properties;
    while !attr.is_null() {
        if cstr_eq((*attr).name, name) {
            let matches_ns = match namespace {
                None => true,
                Some(uri) => {
                    let ns = (*attr).ns;
                    !ns.is_null() && cstr_to_string((*ns).href).as_deref() == Some(uri)
                }
            };
            if matches_ns {
                return attr;
            }
        }
        attr = (*attr).next;
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn xmlGetProp(node: *const xmlNode, name: *const u8) -> *mut u8 {
    let Some(name) = cstr_to_string(name) else {
        return ptr::null_mut();
    };
    let attr = find_attr(node, &name, None);
    if attr.is_null() {
        return ptr::null_mut();
    }
    let child = (*attr).children;
    if child.is_null() {
        ptr::null_mut()
    } else {
        match cstr_to_string((*child).content) {
            Some(value) => alloc_cstr(&value) as *mut u8,
            None => ptr::null_mut(),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlGetNsProp(
    node: *const xmlNode,
    name: *const u8,
    namespace: *const u8,
) -> *mut u8 {
    let Some(name) = cstr_to_string(name) else {
        return ptr::null_mut();
    };
    let ns = cstr_to_string(namespace);
    let attr = find_attr(node, &name, ns.as_deref());
    if attr.is_null() {
        return ptr::null_mut();
    }
    let child = (*attr).children;
    if child.is_null() {
        ptr::null_mut()
    } else {
        match cstr_to_string((*child).content) {
            Some(value) => alloc_cstr(&value) as *mut u8,
            None => ptr::null_mut(),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlHasProp(node: *const xmlNode, name: *const u8) -> *mut xmlAttr {
    let Some(name) = cstr_to_string(name) else {
        return ptr::null_mut();
    };
    find_attr(node, &name, None)
}

#[no_mangle]
pub unsafe extern "C" fn xmlSetProp(
    node: *mut xmlNode,
    name: *const u8,
    value: *const u8,
) -> *mut xmlAttr {
    let (Some(node_ref), Some(name)) = (node.as_ref(), cstr_to_string(name)) else {
        return ptr::null_mut();
    };
    let value = cstr_to_string(value).unwrap_or_default();
    let _ = node_ref;
    let attr = find_attr(node, &name, None);
    if !attr.is_null() {
        let text = (*attr).children;
        if !text.is_null() {
            free_cstr((*text).content as *mut c_char);
            (*text).content = alloc_cstr(&value) as *mut u8;
        } else {
            let text = empty_node(XML_TEXT_NODE);
            (*text).content = alloc_cstr(&value) as *mut u8;
            (*text).parent = attr as *mut xmlNode;
            (*text).doc = (*node).doc;
            (*attr).children = text;
            (*attr).last = text;
        }
        return attr;
    }
    let attr = empty_attr();
    (*attr).parent = node;
    (*attr).doc = (*node).doc;
    (*attr).name = alloc_cstr(&name) as *const u8;
    let text = empty_node(XML_TEXT_NODE);
    (*text).content = alloc_cstr(&value) as *mut u8;
    (*text).parent = attr as *mut xmlNode;
    (*text).doc = (*node).doc;
    (*attr).children = text;
    (*attr).last = text;
    append_attr(node, attr);
    attr
}

#[no_mangle]
pub unsafe extern "C" fn xmlNewNode(ns: *mut xmlNs, name: *const u8) -> *mut xmlNode {
    if name.is_null() {
        return ptr::null_mut();
    }
    let node = empty_node(XML_ELEMENT_NODE);
    (*node).name = alloc_cstr(&cstr_to_string(name).unwrap_or_default()) as *const u8;
    (*node).ns = ns;
    node
}

#[no_mangle]
pub unsafe extern "C" fn xmlNewText(content: *const u8) -> *mut xmlNode {
    let node = empty_node(XML_TEXT_NODE);
    if !content.is_null() {
        (*node).content = alloc_cstr(&cstr_to_string(content).unwrap_or_default()) as *mut u8;
    }
    node
}

#[no_mangle]
pub unsafe extern "C" fn xmlNewChild(
    parent: *mut xmlNode,
    ns: *mut xmlNs,
    name: *const u8,
    content: *const u8,
) -> *mut xmlNode {
    let node = xmlNewNode(ns, name);
    if node.is_null() {
        return ptr::null_mut();
    }
    if !content.is_null() {
        let text = xmlNewText(content);
        append_child(node, text);
    }
    xmlAddChild(parent, node)
}

#[no_mangle]
pub unsafe extern "C" fn xmlAddChild(parent: *mut xmlNode, child: *mut xmlNode) -> *mut xmlNode {
    if parent.is_null() || child.is_null() {
        return ptr::null_mut();
    }
    xmlUnlinkNode(child);
    append_child(parent, child);
    set_doc_recursive(child, (*parent).doc);
    child
}

#[no_mangle]
pub unsafe extern "C" fn xmlUnlinkNode(node: *mut xmlNode) {
    if node.is_null() {
        return;
    }
    let parent = (*node).parent;
    let prev = (*node).prev;
    let next = (*node).next;
    if !prev.is_null() {
        (*prev).next = next;
    } else if !parent.is_null()
        && (*parent).type_ != XML_DOCUMENT_NODE
        && (*parent).type_ != XML_HTML_DOCUMENT_NODE
    {
        (*parent).children = next;
    }
    if !next.is_null() {
        (*next).prev = prev;
    } else if !parent.is_null()
        && (*parent).type_ != XML_DOCUMENT_NODE
        && (*parent).type_ != XML_HTML_DOCUMENT_NODE
    {
        (*parent).last = prev;
    }
    (*node).parent = ptr::null_mut();
    (*node).prev = ptr::null_mut();
    (*node).next = ptr::null_mut();
}

#[no_mangle]
pub unsafe extern "C" fn xmlFreeNode(node: *mut xmlNode) {
    if !node.is_null() {
        free_node_tree(node);
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlFreeNodeList(node: *mut xmlNode) {
    let mut current = node;
    while !current.is_null() {
        let next = (*current).next;
        (*current).next = ptr::null_mut();
        free_node_tree(current);
        current = next;
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlNodeAddContent(node: *mut xmlNode, content: *const u8) {
    if node.is_null() || content.is_null() {
        return;
    }
    let Some(addition) = cstr_to_string(content) else {
        return;
    };
    if (*node).type_ == XML_ELEMENT_NODE {
        let text = xmlNewText(content);
        (*text).doc = (*node).doc;
        append_child(node, text);
    } else {
        let current = cstr_to_string((*node).content).unwrap_or_default();
        free_cstr((*node).content as *mut c_char);
        (*node).content = alloc_cstr(&format!("{current}{addition}")) as *mut u8;
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlStrcmp(a: *const u8, b: *const u8) -> c_int {
    match (cstr_to_string(a), cstr_to_string(b)) {
        (Some(a), Some(b)) => match a.cmp(&b) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        },
        (None, None) => 0,
        (None, Some(_)) => -1,
        (Some(_), None) => 1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlStrEqual(a: *const u8, b: *const u8) -> c_int {
    if xmlStrcmp(a, b) == 0 {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlStrncmp(a: *const u8, b: *const u8, len: c_int) -> c_int {
    if len <= 0 {
        return 0;
    }
    let a = cstr_to_string(a).unwrap_or_default();
    let b = cstr_to_string(b).unwrap_or_default();
    let n = len as usize;
    let a_prefix: Vec<char> = a.chars().take(n).collect();
    let b_prefix: Vec<char> = b.chars().take(n).collect();
    match a_prefix.cmp(&b_prefix) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlStrlen(s: *const u8) -> c_int {
    cstr_to_string(s).map(|v| v.len() as c_int).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn xmlStrdup(s: *const u8) -> *mut u8 {
    match cstr_to_string(s) {
        Some(value) => alloc_cstr(&value) as *mut u8,
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlStrndup(s: *const u8, len: c_int) -> *mut u8 {
    if len < 0 {
        return ptr::null_mut();
    }
    match cstr_to_string(s) {
        Some(value) => {
            let truncated: String = value.chars().take(len as usize).collect();
            alloc_cstr(&truncated) as *mut u8
        }
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn moxml_libxml2_last_error() -> *const u8 {
    crate::moxml_last_error_message() as *const u8
}

#[no_mangle]
pub unsafe extern "C" fn xmlXPathNewContext(doc: *mut xmlDoc) -> *mut xmlXPathContext {
    if doc.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(xmlXPathContext {
        doc,
        namespaces: HashMap::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn xmlXPathFreeContext(ctx: *mut xmlXPathContext) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlXPathRegisterNs(
    ctx: *mut xmlXPathContext,
    prefix: *const u8,
    uri: *const u8,
) -> c_int {
    let Some(ctx) = ctx.as_mut() else {
        return -1;
    };
    let (Some(prefix), Some(uri)) = (cstr_to_string(prefix), cstr_to_string(uri)) else {
        return -1;
    };
    ctx.namespaces.insert(prefix, uri);
    0
}

unsafe fn mirror_for_xpath_node(
    index: *mut MirrorIndex,
    node: &moxml::xpath::XPathNode,
) -> *mut xmlNode {
    if index.is_null() {
        return ptr::null_mut();
    }
    match node.kind {
        XPathNodeKind::Attribute | XPathNodeKind::Namespace => {
            let Some(owner_id) = node.owner else {
                return ptr::null_mut();
            };
            let Some(owner) = (*index).nodes.get(&owner_id).copied() else {
                return ptr::null_mut();
            };
            let Some(name) = node.name.as_deref() else {
                return ptr::null_mut();
            };
            let local = name.rsplit(':').next().unwrap_or(name);
            if node.kind == XPathNodeKind::Attribute {
                let attr = find_attr(owner, local, None);
                if !attr.is_null() {
                    return attr as *mut xmlNode;
                }
            }
            ptr::null_mut()
        }
        _ => match node.node {
            Some(id) => (*index).nodes.get(&id).copied().unwrap_or(ptr::null_mut()),
            None => ptr::null_mut(),
        },
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlXPathEvalExpression(
    expression: *const u8,
    ctx: *mut xmlXPathContext,
) -> *mut xmlXPathObject {
    let Some(ctx) = ctx.as_ref() else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlXPathEvalExpression: null context",
        );
        return ptr::null_mut();
    };
    let Some(expr) = cstr_to_string(expression) else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlXPathEvalExpression: null expression",
        );
        return ptr::null_mut();
    };
    if ctx.doc.is_null() || (*ctx.doc)._moxml.is_null() {
        return ptr::null_mut();
    }
    let handle = &*((*ctx.doc)._moxml as *const moxml_document);
    let index = (*ctx.doc)._private as *mut MirrorIndex;
    let value = match handle.inner.xpath_with(&expr, &ctx.namespaces) {
        Ok(value) => value,
        Err(err) => {
            record_error(ptr::null_mut(), crate::MOXML_ERR_XPATH, &err.to_string());
            return ptr::null_mut();
        }
    };
    let object = Box::into_raw(Box::new(xmlXPathObject {
        type_: 0,
        nodesetval: ptr::null_mut(),
        boolval: 0,
        floatval: 0.0,
        stringval: ptr::null_mut(),
        user: ptr::null_mut(),
        index: ptr::null_mut(),
        user2: ptr::null_mut(),
        index2: ptr::null_mut(),
    }));
    match value {
        XPathValue::NodeSet(nodes) => {
            let mut mapped: Vec<*mut xmlNode> = Vec::new();
            for node in &nodes {
                let mirror = mirror_for_xpath_node(index, node);
                if !mirror.is_null() {
                    mapped.push(mirror);
                }
            }
            let len = mapped.len() as c_int;
            let (tab, node_nr, node_max) = if mapped.is_empty() {
                (ptr::null_mut(), 0, 0)
            } else {
                let mut boxed = mapped.into_boxed_slice();
                let ptr = boxed.as_mut_ptr();
                let cap = boxed.len() as c_int;
                std::mem::forget(boxed);
                (ptr, len, cap)
            };
            let nodeset = Box::into_raw(Box::new(xmlNodeSet {
                node_nr,
                node_max,
                node_tab: tab,
            }));
            (*object).type_ = XPATH_NODESET;
            (*object).nodesetval = nodeset;
            (*object).boolval = if node_nr > 0 { 1 } else { 0 };
        }
        XPathValue::Boolean(value) => {
            (*object).type_ = XPATH_BOOLEAN;
            (*object).boolval = if value { 1 } else { 0 };
        }
        XPathValue::Number(value) => {
            (*object).type_ = XPATH_NUMBER;
            (*object).floatval = value;
        }
        XPathValue::String(value) => {
            (*object).type_ = XPATH_STRING;
            (*object).stringval = alloc_cstr(&value) as *mut u8;
        }
    }
    object
}

#[no_mangle]
pub unsafe extern "C" fn xmlXPathFreeObject(obj: *mut xmlXPathObject) {
    if obj.is_null() {
        return;
    }
    let nodeset = (*obj).nodesetval;
    if !nodeset.is_null() {
        if !(*nodeset).node_tab.is_null() && (*nodeset).node_max > 0 {
            let _ = Vec::from_raw_parts(
                (*nodeset).node_tab,
                (*nodeset).node_nr.max(0) as usize,
                (*nodeset).node_max as usize,
            );
        }
        drop(Box::from_raw(nodeset));
    }
    if !(*obj).stringval.is_null() {
        free_cstr((*obj).stringval as *mut c_char);
    }
    drop(Box::from_raw(obj));
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaNewParserCtxt(url: *const c_char) -> *mut xmlSchemaParserCtxt {
    let Some(path) = cstr_to_string(url as *const u8) else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlSchemaNewParserCtxt: null URL",
        );
        return ptr::null_mut();
    };
    match std::fs::read(&path) {
        Ok(source) => Box::into_raw(Box::new(xmlSchemaParserCtxt { source })),
        Err(err) => {
            record_error(
                ptr::null_mut(),
                MOXML_ERR_XSD,
                &format!("xmlSchemaNewParserCtxt: {err}"),
            );
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaNewMemParserCtxt(
    buffer: *const c_char,
    size: c_int,
) -> *mut xmlSchemaParserCtxt {
    if size < 0 || (buffer.is_null() && size > 0) {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlSchemaNewMemParserCtxt: invalid buffer",
        );
        return ptr::null_mut();
    }
    let source = if size == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(buffer as *const u8, size as usize).to_vec()
    };
    Box::into_raw(Box::new(xmlSchemaParserCtxt { source }))
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaParse(ctxt: *mut xmlSchemaParserCtxt) -> *mut xmlSchema {
    let Some(ctxt) = ctxt.as_ref() else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlSchemaParse: null context",
        );
        return ptr::null_mut();
    };
    let text = match std::str::from_utf8(&ctxt.source) {
        Ok(text) => text,
        Err(err) => {
            record_error(
                ptr::null_mut(),
                MOXML_ERR_XSD,
                &format!("XSD schema is not UTF-8: {err}"),
            );
            return ptr::null_mut();
        }
    };
    match Schema::compile_with_version(text, SchemaVersion::Auto) {
        Ok(inner) => Box::into_raw(Box::new(xmlSchema { inner })),
        Err(err) => {
            record_error(
                ptr::null_mut(),
                MOXML_ERR_XSD,
                &format!("XSD compile failed: {err}"),
            );
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaFreeParserCtxt(ctxt: *mut xmlSchemaParserCtxt) {
    if !ctxt.is_null() {
        drop(Box::from_raw(ctxt));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaFree(schema: *mut xmlSchema) {
    if !schema.is_null() {
        drop(Box::from_raw(schema));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaNewValidCtxt(schema: *mut xmlSchema) -> *mut xmlSchemaValidCtxt {
    if schema.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(xmlSchemaValidCtxt { schema }))
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaValidateDoc(
    ctxt: *mut xmlSchemaValidCtxt,
    doc: *mut xmlDoc,
) -> c_int {
    let Some(ctxt) = ctxt.as_ref() else {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlSchemaValidateDoc: null context",
        );
        return -1;
    };
    if ctxt.schema.is_null() || doc.is_null() || (*doc)._moxml.is_null() {
        record_error(
            ptr::null_mut(),
            MOXML_ERR_INVALID_ARGUMENT,
            "xmlSchemaValidateDoc: null schema/document",
        );
        return -1;
    }
    let schema = &(*ctxt.schema).inner;
    let handle = &*((*doc)._moxml as *const moxml_document);
    let errors = schema.validate(&handle.inner);
    if errors.is_empty() {
        0
    } else {
        let message = errors
            .iter()
            .take(3)
            .map(|e| e.message.clone())
            .collect::<Vec<_>>()
            .join("; ");
        record_error(ptr::null_mut(), MOXML_ERR_XSD, &message);
        errors.len() as c_int
    }
}

#[no_mangle]
pub unsafe extern "C" fn xmlSchemaFreeValidCtxt(ctxt: *mut xmlSchemaValidCtxt) {
    if !ctxt.is_null() {
        drop(Box::from_raw(ctxt));
    }
}
