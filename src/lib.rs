//! Stable C ABI for the moxml XML processing model (ABI version 1).
//!
//! Every exported function is panic-safe (caught at the boundary), validates
//! its pointers and records failures in a thread-local last error as well as
//! the optional `moxml_error**` out-parameter.

#![allow(non_camel_case_types)]
#![allow(
    clippy::missing_safety_doc,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::collapsible_if,
    clippy::too_many_arguments,
    clippy::needless_return
)]

#[cfg(feature = "libxml2-compat")]
pub mod libxml2_compat;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::io::{Read, Write};
use std::os::raw::{c_char, c_double, c_int, c_void};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use moxml::document::{
    Document, Error, HtmlParseMode, HtmlParseOptions, LineEnding, ParserPolicy, SerializeOptions,
};
use moxml::extension::{Arity, ExtensionError, ExtensionFunction, ExtensionFunctions};
use moxml::pipeline::Selector;
use moxml::xpath::{XPathNode, XPathNodeKind, XPathValue};
use moxml::xsd::{Schema, SchemaVersion, ValidationError};
use moxml::xslt::{self, RecordStreamer, SchemaAwareStylesheet, Stylesheet, TransformOptions};

extern "C" {
    /// Extension-function callbacks return `malloc`-allocated strings;
    /// moxml-c copies them and frees them with libc `free`.
    fn free(pointer: *mut c_void);
}

pub const MOXML_ABI_VERSION: u32 = 1;

const MOXML_OK: c_int = 0;
const MOXML_ERR_INVALID_ARGUMENT: c_int = 1;
const MOXML_ERR_PARSE: c_int = 2;
const MOXML_ERR_DOCTYPE_FORBIDDEN: c_int = 3;
const MOXML_ERR_EXTERNAL_ENTITY: c_int = 4;
const MOXML_ERR_ENTITY_LIMIT: c_int = 5;
const MOXML_ERR_UNDEFINED_ENTITY: c_int = 6;
const MOXML_ERR_DEPTH_LIMIT: c_int = 7;
const MOXML_ERR_UNBOUND_PREFIX: c_int = 8;
const MOXML_ERR_DUPLICATE_ATTRIBUTE: c_int = 9;
const MOXML_ERR_INVALID_NAME: c_int = 10;
const MOXML_ERR_INVALID_CONTENT: c_int = 11;
const MOXML_ERR_ENCODING: c_int = 12;
const MOXML_ERR_XPATH: c_int = 13;
const MOXML_ERR_XSD: c_int = 14;
const MOXML_ERR_XSLT: c_int = 15;
const MOXML_ERR_PANIC: c_int = 16;
#[allow(dead_code)]
const MOXML_ERR_INTERNAL: c_int = 17;

const MOXML_XPATH_NODESET: c_int = 0;
const MOXML_XPATH_BOOLEAN: c_int = 1;
const MOXML_XPATH_NUMBER: c_int = 2;
const MOXML_XPATH_STRING: c_int = 3;

const MOXML_NODE_ELEMENT: c_int = 1;
const MOXML_NODE_ATTRIBUTE: c_int = 2;
const MOXML_NODE_TEXT: c_int = 3;
const MOXML_NODE_OTHER: c_int = 4;
const MOXML_NODE_NAMESPACE: c_int = 5;

#[repr(C)]
pub struct moxml_error {
    pub code: c_int,
    pub message: *mut c_char,
}

#[repr(C)]
pub struct moxml_parse_options {
    pub struct_size: usize,
    pub allow_doctype: c_int,
    pub max_entity_expansion: usize,
    pub max_depth: usize,
    pub html_mode: c_int,
    pub html_scripting: c_int,
}

#[repr(C)]
pub struct moxml_serialize_options {
    pub struct_size: usize,
    pub xml_declaration: c_int,
    pub preserve_declaration: c_int,
    pub indent: c_int,
    pub expand_empty: c_int,
    pub line_ending: c_int,
    pub include_prolog: c_int,
    pub include_epilog: c_int,
    pub include_doctype: c_int,
}

#[repr(C)]
pub struct moxml_schema_options {
    pub struct_size: usize,
    pub schema_version: c_int,
}

#[repr(C)]
pub struct moxml_ns_binding {
    pub prefix: *const c_char,
    pub uri: *const c_char,
}

/// XSLT extension-function callback. `args` holds `argc` stringified
/// XPath arguments (owned by moxml-c, valid for the call only). Return
/// a `malloc`-allocated NUL-terminated string (moxml-c frees it with
/// libc `free`), or NULL to fail the transform.
pub type moxml_xslt_function_fn = Option<
    unsafe extern "C" fn(
        args: *const *const c_char,
        argc: usize,
        user_data: *mut c_void,
    ) -> *mut c_char,
>;

#[repr(C)]
pub struct moxml_xslt_function_def {
    pub name: *const c_char,
    /// Inclusive arity bounds; 0..=32 (`max_arity = 32`) means any arity.
    pub min_arity: usize,
    pub max_arity: usize,
    pub function: moxml_xslt_function_fn,
    pub user_data: *mut c_void,
}

#[repr(C)]
pub struct moxml_xslt_options {
    pub struct_size: usize,
    pub functions: *const moxml_xslt_function_def,
    pub function_count: usize,
}

pub type moxml_xslt_read_fn = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        buffer: *mut u8,
        capacity: usize,
        bytes_read: *mut usize,
    ) -> c_int,
>;

pub type moxml_xslt_write_fn =
    Option<unsafe extern "C" fn(user_data: *mut c_void, data: *const u8, len: usize) -> c_int>;

#[repr(C)]
pub struct moxml_xslt_stream_options {
    pub struct_size: usize,
    /// Streaming selector subset (for example `//record`); required.
    pub record_selector: *const c_char,
    pub separator: *const c_char,
    pub prolog: *const c_char,
    pub epilog: *const c_char,
    /// 0 selects the default bound (32 MiB).
    pub max_record_bytes: usize,
    pub omit_xml_declaration: c_int,
    pub functions: *const moxml_xslt_function_def,
    pub function_count: usize,
}

#[repr(C)]
pub struct moxml_xslt_stream_stats {
    pub struct_size: usize,
    pub records: u64,
    pub bytes_written: u64,
    pub largest_record_bytes: u64,
    pub bytes_in: u64,
    pub peak_buffered_bytes: u64,
}

#[repr(C)]
pub struct moxml_xslt_capabilities {
    pub struct_size: usize,
    pub transform: c_int,
    pub params: c_int,
    pub extension_functions: c_int,
    pub result_streaming: c_int,
    pub record_window_streaming: c_int,
    pub schema_aware: c_int,
}

pub struct moxml_document {
    inner: Document,
}

pub struct moxml_schema {
    inner: Schema,
}

pub struct moxml_stylesheet {
    inner: Stylesheet,
}

pub struct moxml_xpath_result {
    kind: c_int,
    boolean: bool,
    number: f64,
    string: String,
    nodes: Vec<XPathNode>,
}

pub struct moxml_validation {
    valid: bool,
    errors: Vec<ValidationError>,
}

struct FfiFailure {
    code: c_int,
    message: String,
}

impl FfiFailure {
    fn new(code: c_int, message: impl Into<String>) -> Self {
        FfiFailure {
            code,
            message: sanitize_message(message.into()),
        }
    }

    fn arg(message: impl Into<String>) -> Self {
        FfiFailure::new(MOXML_ERR_INVALID_ARGUMENT, message)
    }
}

impl From<Error> for FfiFailure {
    fn from(err: Error) -> Self {
        let code = match &err {
            Error::Malformed { .. } => MOXML_ERR_PARSE,
            Error::Encoding => MOXML_ERR_ENCODING,
            Error::DoctypeForbidden => MOXML_ERR_DOCTYPE_FORBIDDEN,
            Error::ExternalEntity => MOXML_ERR_EXTERNAL_ENTITY,
            Error::EntityLimit => MOXML_ERR_ENTITY_LIMIT,
            Error::UndefinedEntity(_) => MOXML_ERR_UNDEFINED_ENTITY,
            Error::DepthLimit => MOXML_ERR_DEPTH_LIMIT,
            Error::UnboundPrefix(_) => MOXML_ERR_UNBOUND_PREFIX,
            Error::DuplicateAttribute(_) => MOXML_ERR_DUPLICATE_ATTRIBUTE,
            Error::InvalidName(_) => MOXML_ERR_INVALID_NAME,
            Error::InvalidContent(_) | Error::InvalidNode => MOXML_ERR_INVALID_CONTENT,
            Error::XPath(_) | Error::Css(_) => MOXML_ERR_XPATH,
            Error::Xslt(_) => MOXML_ERR_XSLT,
            Error::RelaxNg(_) | Error::Schematron(_) => MOXML_ERR_INVALID_CONTENT,
            Error::Engine(_) | Error::Catalog(_) | Error::XInclude(_) => {
                MOXML_ERR_INVALID_CONTENT
            }
        };
        FfiFailure::new(code, err.to_string())
    }
}

fn sanitize_message(message: String) -> String {
    if message.contains('\0') {
        message.replace('\0', "?")
    } else {
        message
    }
}

thread_local! {
    static LAST_ERROR: RefCell<Option<(c_int, CString)>> = const { RefCell::new(None) };
}

fn record_error(error_out: *mut *mut moxml_error, code: c_int, message: &str) {
    let clean = sanitize_message(message.to_string());
    let c_message = CString::new(clean.as_str()).unwrap_or_else(|_| {
        CString::new("moxml error").unwrap_or_else(|_| CString::new("").unwrap())
    });
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some((code, c_message));
    });
    if !error_out.is_null() {
        let msg_c = CString::new(clean.as_str())
            .unwrap_or_else(|_| {
                CString::new("moxml error").unwrap_or_else(|_| CString::new("").unwrap())
            })
            .into_raw();
        let err = Box::new(moxml_error {
            code,
            message: msg_c,
        });
        unsafe {
            *error_out = Box::into_raw(err);
        }
    }
}

fn ffi_catch<T>(
    error_out: *mut *mut moxml_error,
    f: impl FnOnce() -> Result<T, FfiFailure>,
) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => Some(value),
        Ok(Err(failure)) => {
            record_error(error_out, failure.code, &failure.message);
            None
        }
        Err(payload) => {
            let message = if let Some(text) = payload.downcast_ref::<&str>() {
                format!("moxml panicked across the C ABI: {text}")
            } else if let Some(text) = payload.downcast_ref::<String>() {
                format!("moxml panicked across the C ABI: {text}")
            } else {
                "moxml panicked across the C ABI".to_string()
            };
            record_error(error_out, MOXML_ERR_PANIC, &message);
            None
        }
    }
}

fn ok_string(value: String, error_out: *mut *mut moxml_error) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(|| CString::new(value))) {
        Ok(Ok(c)) => c.into_raw(),
        Ok(Err(_)) => {
            record_error(
                error_out,
                MOXML_ERR_INVALID_CONTENT,
                "result contains an interior NUL byte",
            );
            ptr::null_mut()
        }
        Err(_) => {
            record_error(
                error_out,
                MOXML_ERR_PANIC,
                "moxml panicked across the C ABI",
            );
            ptr::null_mut()
        }
    }
}

fn input_bytes<'a>(data: *const u8, len: usize, what: &str) -> Result<&'a [u8], FfiFailure> {
    if len == 0 {
        return Ok(&[]);
    }
    if data.is_null() {
        return Err(FfiFailure::arg(format!("{what}: data pointer is null")));
    }
    Ok(unsafe { std::slice::from_raw_parts(data, len) })
}

fn utf8_input<'a>(data: *const u8, len: usize, what: &str) -> Result<&'a str, FfiFailure> {
    let bytes = input_bytes(data, len, what)?;
    std::str::from_utf8(bytes).map_err(|e| FfiFailure::new(MOXML_ERR_ENCODING, e.to_string()))
}

fn c_str<'a>(ptr: *const c_char, what: &str) -> Result<&'a str, FfiFailure> {
    if ptr.is_null() {
        return Err(FfiFailure::arg(format!("{what} pointer is null")));
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| FfiFailure::new(MOXML_ERR_ENCODING, format!("{what} is not valid UTF-8")))
}

fn optional_c_str<'a>(ptr: *const c_char, what: &str) -> Result<Option<&'a str>, FfiFailure> {
    if ptr.is_null() {
        return Ok(None);
    }
    Ok(Some(c_str(ptr, what)?))
}

fn parse_options(options: *const moxml_parse_options) -> Result<moxml_parse_options, FfiFailure> {
    if options.is_null() {
        return Ok(default_parse_options());
    }
    let opts = unsafe { ptr::read(options) };
    if opts.struct_size != 0 && opts.struct_size < std::mem::size_of::<moxml_parse_options>() {
        return Err(FfiFailure::arg(
            "moxml_parse_options.struct_size is smaller than ABI v1",
        ));
    }
    Ok(opts)
}

fn default_parse_options() -> moxml_parse_options {
    let defaults = ParserPolicy::default();
    moxml_parse_options {
        struct_size: std::mem::size_of::<moxml_parse_options>(),
        allow_doctype: 0,
        max_entity_expansion: defaults.max_entity_expansion,
        max_depth: defaults.max_depth,
        html_mode: 0,
        html_scripting: 0,
    }
}

fn default_serialize_options() -> moxml_serialize_options {
    moxml_serialize_options {
        struct_size: std::mem::size_of::<moxml_serialize_options>(),
        xml_declaration: 0,
        preserve_declaration: 1,
        indent: -1,
        expand_empty: 1,
        line_ending: 0,
        include_prolog: 1,
        include_epilog: 1,
        include_doctype: 1,
    }
}

fn default_schema_options() -> moxml_schema_options {
    moxml_schema_options {
        struct_size: std::mem::size_of::<moxml_schema_options>(),
        schema_version: 0,
    }
}

#[no_mangle]
pub extern "C" fn moxml_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn moxml_abi_version() -> u32 {
    MOXML_ABI_VERSION
}

#[no_mangle]
pub extern "C" fn moxml_parse_options_init(options: *mut moxml_parse_options) {
    if !options.is_null() {
        unsafe {
            *options = default_parse_options();
        }
    }
}

#[no_mangle]
pub extern "C" fn moxml_serialize_options_init(options: *mut moxml_serialize_options) {
    if !options.is_null() {
        unsafe {
            *options = default_serialize_options();
        }
    }
}

#[no_mangle]
pub extern "C" fn moxml_schema_options_init(options: *mut moxml_schema_options) {
    if !options.is_null() {
        unsafe {
            *options = default_schema_options();
        }
    }
}

fn default_xslt_options() -> moxml_xslt_options {
    moxml_xslt_options {
        struct_size: std::mem::size_of::<moxml_xslt_options>(),
        functions: ptr::null(),
        function_count: 0,
    }
}

fn default_xslt_stream_options() -> moxml_xslt_stream_options {
    moxml_xslt_stream_options {
        struct_size: std::mem::size_of::<moxml_xslt_stream_options>(),
        record_selector: ptr::null(),
        separator: ptr::null(),
        prolog: ptr::null(),
        epilog: ptr::null(),
        max_record_bytes: 0,
        omit_xml_declaration: 1,
        functions: ptr::null(),
        function_count: 0,
    }
}

#[no_mangle]
pub extern "C" fn moxml_xslt_options_init(options: *mut moxml_xslt_options) {
    if !options.is_null() {
        unsafe {
            *options = default_xslt_options();
        }
    }
}

#[no_mangle]
pub extern "C" fn moxml_xslt_stream_options_init(options: *mut moxml_xslt_stream_options) {
    if !options.is_null() {
        unsafe {
            *options = default_xslt_stream_options();
        }
    }
}

#[no_mangle]
pub extern "C" fn moxml_last_error_code() -> c_int {
    LAST_ERROR.with(|slot| slot.borrow().as_ref().map_or(MOXML_OK, |(code, _)| *code))
}

#[no_mangle]
pub extern "C" fn moxml_last_error_message() -> *const c_char {
    LAST_ERROR.with(|slot| {
        slot.borrow()
            .as_ref()
            .map_or(c"".as_ptr(), |(_, message)| message.as_ptr())
    })
}

#[no_mangle]
pub unsafe extern "C" fn moxml_string_free(string: *mut c_char) {
    if !string.is_null() {
        drop(CString::from_raw(string));
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_error_free(error: *mut moxml_error) {
    if error.is_null() {
        return;
    }
    let boxed = Box::from_raw(error);
    if !boxed.message.is_null() {
        drop(CString::from_raw(boxed.message));
    }
}

fn parse_xml_inner(data: &[u8], opts: &moxml_parse_options) -> Result<Document, FfiFailure> {
    if opts.html_mode != 0 {
        let mode = if opts.html_mode == 2 {
            HtmlParseMode::Html4
        } else {
            HtmlParseMode::Whatwg
        };
        let html_opts = HtmlParseOptions {
            mode,
            scripting: opts.html_scripting != 0,
        };
        return Document::parse_html_with(data, &html_opts).map_err(FfiFailure::from);
    }
    let policy = ParserPolicy {
        allow_doctype: opts.allow_doctype != 0,
        max_entity_expansion: if opts.max_entity_expansion == 0 {
            ParserPolicy::default().max_entity_expansion
        } else {
            opts.max_entity_expansion
        },
        max_depth: if opts.max_depth == 0 {
            ParserPolicy::default().max_depth
        } else {
            opts.max_depth
        },
    };
    match Document::parse_with(data, &policy) {
        Ok(doc) => Ok(doc),
        Err(Error::Malformed { at, message }) => {
            let (line, column) = moxml::document::line_column(data, at);
            Err(FfiFailure::new(
                MOXML_ERR_PARSE,
                format!("malformed XML at line {line} column {column} (byte {at}): {message}"),
            ))
        }
        Err(err) => Err(FfiFailure::from(err)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_parse(
    data: *const u8,
    len: usize,
    options: *const moxml_parse_options,
    error: *mut *mut moxml_error,
) -> *mut moxml_document {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let opts = parse_options(options)?;
        if opts.html_scripting < -1 || opts.html_mode < 0 || opts.html_mode > 2 {
            return Err(FfiFailure::arg("invalid moxml_parse_options value"));
        }
        let bytes = input_bytes(data, len, "parse")?;
        let doc = parse_xml_inner(bytes, &opts)?;
        Ok(Box::into_raw(Box::new(moxml_document { inner: doc })))
    });
    result.unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_parse_html(
    data: *const u8,
    len: usize,
    legacy: c_int,
    scripting: c_int,
    error: *mut *mut moxml_error,
) -> *mut moxml_document {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let bytes = input_bytes(data, len, "parse_html")?;
        let mode = if legacy != 0 {
            HtmlParseMode::Html4
        } else {
            HtmlParseMode::Whatwg
        };
        let opts = HtmlParseOptions {
            mode,
            scripting: scripting != 0,
        };
        let doc = Document::parse_html_with(bytes, &opts).map_err(FfiFailure::from)?;
        Ok(Box::into_raw(Box::new(moxml_document { inner: doc })))
    });
    result.unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_document_free(document: *mut moxml_document) {
    if !document.is_null() {
        drop(Box::from_raw(document));
    }
}

fn serialize_options(
    options: *const moxml_serialize_options,
) -> Result<SerializeOptions, FfiFailure> {
    let opts = if options.is_null() {
        default_serialize_options()
    } else {
        let raw = unsafe { ptr::read(options) };
        if raw.struct_size != 0 && raw.struct_size < std::mem::size_of::<moxml_serialize_options>()
        {
            return Err(FfiFailure::arg(
                "moxml_serialize_options.struct_size is smaller than ABI v1",
            ));
        }
        raw
    };
    Ok(SerializeOptions {
        xml_declaration: opts.xml_declaration != 0,
        preserve_declaration: opts.preserve_declaration != 0,
        indent: if opts.indent < 0 {
            None
        } else {
            Some(opts.indent as usize)
        },
        indent_text: None,
        expand_empty: opts.expand_empty != 0,
        line_ending: if opts.line_ending == 1 {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        },
        include_prolog: opts.include_prolog != 0,
        include_epilog: opts.include_epilog != 0,
        include_doctype: opts.include_doctype != 0,
    })
}

#[no_mangle]
pub unsafe extern "C" fn moxml_document_to_xml(
    document: *const moxml_document,
    options: *const moxml_serialize_options,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let doc = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let opts = serialize_options(options)?;
        let xml = doc.inner.to_xml_with(&opts).map_err(FfiFailure::from)?;
        Ok(xml)
    });
    match result {
        Some(xml) => ok_string(xml, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_document_root_name(
    document: *const moxml_document,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let doc = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let root = doc.inner.root();
        let name = doc.inner.name(root).map_err(FfiFailure::from)?;
        Ok(name.qualified())
    });
    match result {
        Some(name) => ok_string(name, error),
        None => ptr::null_mut(),
    }
}

fn canonicalize_inner(
    document: *const moxml_document,
    exclusive: bool,
    with_comments: bool,
    digest: bool,
) -> Result<String, FfiFailure> {
    let doc =
        unsafe { document.as_ref() }.ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
    if exclusive {
        let opts = moxml::c14n::ExclusiveOptions {
            with_comments,
            inclusive_namespaces: Vec::new(),
        };
        if digest {
            let canonical = doc
                .inner
                .canonicalize_exclusive_with(&opts)
                .map_err(FfiFailure::from)?;
            return Ok(sha256_hex(canonical.as_bytes()));
        }
        doc.inner
            .canonicalize_exclusive_with(&opts)
            .map_err(FfiFailure::from)
    } else {
        let opts = moxml::c14n::CanonicalizeOptions { with_comments };
        if digest {
            doc.inner
                .canonical_digest_with(&opts)
                .map_err(FfiFailure::from)
        } else {
            doc.inner.canonicalize_with(&opts).map_err(FfiFailure::from)
        }
    }
}

// Keep the digest implementation independent of extra crate dependencies for
// exclusive C14N, where moxml only exposes the canonical form through this
// surface. Inclusive digests use moxml's own implementation.
fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    // sha2 is already a dependency of moxml, but not re-exported. Compute the
    // digest with a small, dependency-free SHA-256 implementation so the C ABI
    // crate stays at one direct dependency.
    let digest = sha256(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn moxml_document_canonicalize(
    document: *const moxml_document,
    exclusive: c_int,
    with_comments: c_int,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        canonicalize_inner(document, exclusive != 0, with_comments != 0, false)
    });
    match result {
        Some(value) => ok_string(value, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_document_canonical_digest(
    document: *const moxml_document,
    exclusive: c_int,
    with_comments: c_int,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        canonicalize_inner(document, exclusive != 0, with_comments != 0, true)
    });
    match result {
        Some(value) => ok_string(value, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_document_xpath(
    document: *const moxml_document,
    expression: *const c_char,
    namespaces: *const moxml_ns_binding,
    ns_count: usize,
    error: *mut *mut moxml_error,
) -> *mut moxml_xpath_result {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let doc = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let expr = c_str(expression, "expression")?;
        let mut ns = HashMap::new();
        if ns_count > 0 {
            if namespaces.is_null() {
                return Err(FfiFailure::arg(
                    "namespaces pointer is null while ns_count > 0",
                ));
            }
            for binding in std::slice::from_raw_parts(namespaces, ns_count) {
                let prefix = c_str(binding.prefix, "namespace prefix")?;
                let uri = c_str(binding.uri, "namespace uri")?;
                ns.insert(prefix.to_string(), uri.to_string());
            }
        }
        let value = doc.inner.xpath_with(expr, &ns).map_err(FfiFailure::from)?;
        let wrapped = match value {
            XPathValue::NodeSet(nodes) => moxml_xpath_result {
                kind: MOXML_XPATH_NODESET,
                boolean: !nodes.is_empty(),
                number: 0.0,
                string: String::new(),
                nodes,
            },
            XPathValue::Boolean(b) => moxml_xpath_result {
                kind: MOXML_XPATH_BOOLEAN,
                boolean: b,
                number: if b { 1.0 } else { 0.0 },
                string: String::new(),
                nodes: Vec::new(),
            },
            XPathValue::Number(n) => moxml_xpath_result {
                kind: MOXML_XPATH_NUMBER,
                boolean: !n.is_nan() && n != 0.0,
                number: n,
                string: String::new(),
                nodes: Vec::new(),
            },
            XPathValue::String(s) => moxml_xpath_result {
                kind: MOXML_XPATH_STRING,
                boolean: !s.is_empty(),
                number: s.trim().parse().unwrap_or(f64::NAN),
                string: s,
                nodes: Vec::new(),
            },
        };
        Ok(Box::into_raw(Box::new(wrapped)))
    });
    result.unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_free(result: *mut moxml_xpath_result) {
    if !result.is_null() {
        drop(Box::from_raw(result));
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_kind(result: *const moxml_xpath_result) -> c_int {
    result.as_ref().map_or(-1, |r| r.kind)
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_bool(result: *const moxml_xpath_result) -> c_int {
    result.as_ref().map_or(0, |r| if r.boolean { 1 } else { 0 })
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_number(result: *const moxml_xpath_result) -> c_double {
    result.as_ref().map_or(f64::NAN, |r| r.number)
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_string(
    result: *const moxml_xpath_result,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let r = result
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("xpath result pointer is null"))?;
        Ok(r.string.clone())
    });
    match result {
        Some(value) => ok_string(value, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_node_count(result: *const moxml_xpath_result) -> usize {
    result.as_ref().map_or(0, |r| r.nodes.len())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_node_kind(
    result: *const moxml_xpath_result,
    index: usize,
) -> c_int {
    let Some(r) = result.as_ref() else {
        return -1;
    };
    let Some(node) = r.nodes.get(index) else {
        return -1;
    };
    match node.kind {
        XPathNodeKind::Element => MOXML_NODE_ELEMENT,
        XPathNodeKind::Attribute => MOXML_NODE_ATTRIBUTE,
        XPathNodeKind::Text => MOXML_NODE_TEXT,
        XPathNodeKind::Other => MOXML_NODE_OTHER,
        XPathNodeKind::Namespace => MOXML_NODE_NAMESPACE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_node_name(
    result: *const moxml_xpath_result,
    index: usize,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let value = ffi_catch(error, || {
        let r = result
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("xpath result pointer is null"))?;
        let node = r
            .nodes
            .get(index)
            .ok_or_else(|| FfiFailure::arg("node index out of range"))?;
        Ok(node.name.clone().unwrap_or_default())
    });
    match value {
        Some(v) => ok_string(v, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_node_value(
    result: *const moxml_xpath_result,
    index: usize,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let value = ffi_catch(error, || {
        let r = result
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("xpath result pointer is null"))?;
        let node = r
            .nodes
            .get(index)
            .ok_or_else(|| FfiFailure::arg("node index out of range"))?;
        Ok(node.value.clone().unwrap_or_default())
    });
    match value {
        Some(v) => ok_string(v, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xpath_result_node_outer_xml(
    document: *const moxml_document,
    result: *const moxml_xpath_result,
    index: usize,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let value = ffi_catch(error, || {
        let doc = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let r = result
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("xpath result pointer is null"))?;
        let node = r
            .nodes
            .get(index)
            .ok_or_else(|| FfiFailure::arg("node index out of range"))?;
        let id = node
            .node
            .ok_or_else(|| FfiFailure::arg("node has no document arena handle"))?;
        doc.inner.to_xml_node(id).map_err(FfiFailure::from)
    });
    match value {
        Some(v) => ok_string(v, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_schema_compile(
    xsd: *const u8,
    len: usize,
    options: *const moxml_schema_options,
    error: *mut *mut moxml_error,
) -> *mut moxml_schema {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let raw = if options.is_null() {
            default_schema_options()
        } else {
            let o = ptr::read(options);
            if o.struct_size != 0 && o.struct_size < std::mem::size_of::<moxml_schema_options>() {
                return Err(FfiFailure::arg(
                    "moxml_schema_options.struct_size is smaller than ABI v1",
                ));
            }
            o
        };
        let version = match raw.schema_version {
            0 => SchemaVersion::Auto,
            1 => SchemaVersion::Xsd10,
            2 => SchemaVersion::Xsd11,
            _ => return Err(FfiFailure::arg("schema_version must be 0, 1 or 2")),
        };
        let text = utf8_input(xsd, len, "xsd")?;
        let schema = Schema::compile_with_version(text, version)
            .map_err(|err| FfiFailure::new(MOXML_ERR_XSD, format!("XSD compile failed: {err}")))?;
        Ok(Box::into_raw(Box::new(moxml_schema { inner: schema })))
    });
    result.unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_schema_free(schema: *mut moxml_schema) {
    if !schema.is_null() {
        drop(Box::from_raw(schema));
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_schema_validate(
    schema: *const moxml_schema,
    document: *const moxml_document,
    error: *mut *mut moxml_error,
) -> *mut moxml_validation {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let schema = schema
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("schema pointer is null"))?;
        let document = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let errors = schema.inner.validate(&document.inner);
        let valid = errors.is_empty();
        Ok(Box::into_raw(Box::new(moxml_validation { valid, errors })))
    });
    result.unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_validation_free(validation: *mut moxml_validation) {
    if !validation.is_null() {
        drop(Box::from_raw(validation));
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_validation_is_valid(validation: *const moxml_validation) -> c_int {
    validation
        .as_ref()
        .map_or(0, |v| if v.valid { 1 } else { 0 })
}

#[no_mangle]
pub unsafe extern "C" fn moxml_validation_error_count(
    validation: *const moxml_validation,
) -> usize {
    validation.as_ref().map_or(0, |v| v.errors.len())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_validation_error_message(
    validation: *const moxml_validation,
    index: usize,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let v = validation
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("validation pointer is null"))?;
        let err = v
            .errors
            .get(index)
            .ok_or_else(|| FfiFailure::arg("validation error index out of range"))?;
        Ok(err.message.clone())
    });
    match result {
        Some(msg) => ok_string(msg, error),
        None => ptr::null_mut(),
    }
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for c in input.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[no_mangle]
pub unsafe extern "C" fn moxml_validation_to_json(
    validation: *const moxml_validation,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let v = validation
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("validation pointer is null"))?;
        let mut out = String::new();
        out.push_str("{\"valid\":");
        out.push_str(if v.valid { "true" } else { "false" });
        out.push_str(",\"errors\":[");
        for (i, err) in v.errors.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"message\":");
            out.push_str(&json_escape(&err.message));
            out.push_str(",\"line\":");
            match err.line {
                Some(line) => out.push_str(&line.to_string()),
                None => out.push_str("null"),
            }
            out.push_str(",\"column\":");
            match err.column {
                Some(column) => out.push_str(&column.to_string()),
                None => out.push_str("null"),
            }
            out.push_str(",\"path\":");
            match &err.path {
                Some(path) => out.push_str(&json_escape(path)),
                None => out.push_str("null"),
            }
            out.push_str(",\"span\":");
            match &err.span {
                Some(span) => out.push_str(&format!("[{},{}]", span.start, span.end)),
                None => out.push_str("null"),
            }
            out.push('}');
        }
        out.push_str("]}");
        Ok(out)
    });
    match result {
        Some(value) => ok_string(value, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_compile(
    xslt: *const u8,
    len: usize,
    error: *mut *mut moxml_error,
) -> *mut moxml_stylesheet {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let text = utf8_input(xslt, len, "xslt")?;
        let stylesheet = Stylesheet::compile(text).map_err(|err| {
            FfiFailure::new(MOXML_ERR_XSLT, format!("XSLT compile failed: {err}"))
        })?;
        Ok(Box::into_raw(Box::new(moxml_stylesheet {
            inner: stylesheet,
        })))
    });
    result.unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_free(stylesheet: *mut moxml_stylesheet) {
    if !stylesheet.is_null() {
        drop(Box::from_raw(stylesheet));
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_apply_string(
    stylesheet: *const moxml_stylesheet,
    document: *const moxml_document,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let stylesheet = stylesheet
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("stylesheet pointer is null"))?;
        let document = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        stylesheet
            .inner
            .apply_to_string(&document.inner)
            .map_err(FfiFailure::from)
    });
    match result {
        Some(value) => ok_string(value, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_apply(
    stylesheet: *const moxml_stylesheet,
    document: *const moxml_document,
    error: *mut *mut moxml_error,
) -> *mut moxml_document {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let stylesheet = stylesheet
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("stylesheet pointer is null"))?;
        let document = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let output = stylesheet
            .inner
            .apply_to(&document.inner)
            .map_err(FfiFailure::from)?;
        Ok(Box::into_raw(Box::new(moxml_document { inner: output })))
    });
    result.unwrap_or(ptr::null_mut())
}

/// Wrapper making a C `user_data` pointer safe to capture in the
/// `Send + Sync` extension-function closure (the callback is invoked
/// synchronously inside the transform on the calling thread).
struct SendPtr(*mut c_void);

unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

impl SendPtr {
    /// Accessor keeping closure capture on the `Send + Sync` wrapper as
    /// a whole (Rust 2021 disjoint capture would otherwise capture the
    /// bare `*mut c_void` field).
    fn ptr(&self) -> *mut c_void {
        self.0
    }
}

fn xslt_functions_from_raw(
    functions: *const moxml_xslt_function_def,
    count: usize,
) -> Result<ExtensionFunctions, FfiFailure> {
    if count == 0 {
        return Ok(ExtensionFunctions::new());
    }
    if functions.is_null() {
        return Err(FfiFailure::arg("functions pointer is null"));
    }
    let defs = unsafe { std::slice::from_raw_parts(functions, count) };
    let mut set = ExtensionFunctions::new();
    for def in defs {
        let name = c_str(def.name, "extension function name")?.to_string();
        let Some(function) = def.function else {
            return Err(FfiFailure::arg(format!(
                "extension function `{name}` callback is null"
            )));
        };
        let arity = if def.min_arity == 0 && def.max_arity == 32 {
            Arity::Any
        } else {
            Arity::Range {
                min: def.min_arity,
                max: def.max_arity,
            }
        };
        arity
            .validate()
            .map_err(|err| FfiFailure::arg(format!("extension function `{name}`: {err}")))?;
        let user_data = SendPtr(def.user_data);
        let callback = move |args: &[String]| -> Result<String, ExtensionError> {
            let c_args: Vec<CString> = args
                .iter()
                .map(|arg| CString::new(arg.as_str()))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| ExtensionError::new("argument contains a NUL byte"))?;
            let pointers: Vec<*const c_char> = c_args.iter().map(|arg| arg.as_ptr()).collect();
            let pointer: *const *const c_char = if pointers.is_empty() {
                ptr::null()
            } else {
                pointers.as_ptr()
            };
            let returned = unsafe { function(pointer, args.len(), user_data.ptr()) };
            if returned.is_null() {
                return Err(ExtensionError::new("callback returned null"));
            }
            let text = unsafe { CStr::from_ptr(returned) }
                .to_string_lossy()
                .into_owned();
            unsafe { free(returned as *mut c_void) };
            Ok(text)
        };
        let declared = ExtensionFunction::new(name, callback).with_arity(arity);
        declared
            .validate()
            .map_err(|err| FfiFailure::arg(err.to_string()))?;
        set.insert(declared);
    }
    Ok(set)
}

fn xslt_options_from_raw(
    options: *const moxml_xslt_options,
) -> Result<TransformOptions, FfiFailure> {
    let Some(opts) = (unsafe { options.as_ref() }) else {
        return Ok(TransformOptions::new());
    };
    if opts.struct_size != 0 && opts.struct_size < std::mem::size_of::<moxml_xslt_options>() {
        return Err(FfiFailure::arg(
            "moxml_xslt_options.struct_size is smaller than ABI v1",
        ));
    }
    let functions = xslt_functions_from_raw(opts.functions, opts.function_count)?;
    Ok(TransformOptions::new().with_functions(&functions))
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_apply_string_with_options(
    stylesheet: *const moxml_stylesheet,
    document: *const moxml_document,
    options: *const moxml_xslt_options,
    error: *mut *mut moxml_error,
) -> *mut c_char {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let stylesheet = stylesheet
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("stylesheet pointer is null"))?;
        let document = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let options = xslt_options_from_raw(options)?;
        stylesheet
            .inner
            .apply_to_string_with_options(&document.inner, &options)
            .map_err(FfiFailure::from)
    });
    match result {
        Some(value) => ok_string(value, error),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_apply_with_options(
    stylesheet: *const moxml_stylesheet,
    document: *const moxml_document,
    options: *const moxml_xslt_options,
    error: *mut *mut moxml_error,
) -> *mut moxml_document {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let stylesheet = stylesheet
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("stylesheet pointer is null"))?;
        let document = document
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("document pointer is null"))?;
        let options = xslt_options_from_raw(options)?;
        let output = stylesheet
            .inner
            .apply_to_with_options(&document.inner, &options)
            .map_err(FfiFailure::from)?;
        Ok(Box::into_raw(Box::new(moxml_document { inner: output })))
    });
    result.unwrap_or(ptr::null_mut())
}

/// Schema-aware XSLT placeholder: the current engine has no
/// schema-aware XSLT API, so this reports unsupported (NULL with
/// `MOXML_ERR_XSLT`) instead of simulating a transform.
#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_compile_schema_aware(
    schema: *const u8,
    schema_len: usize,
    xslt: *const u8,
    len: usize,
    error: *mut *mut moxml_error,
) -> *mut moxml_stylesheet {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let result = ffi_catch(error, || {
        let schema_text = utf8_input(schema, schema_len, "schema")?;
        let xslt_text = utf8_input(xslt, len, "xslt")?;
        match SchemaAwareStylesheet::compile(schema_text, xslt_text) {
            Ok(_) => Err::<*mut moxml_stylesheet, FfiFailure>(FfiFailure::new(
                MOXML_ERR_XSLT,
                "schema-aware XSLT is not supported by the current engine",
            )),
            Err(err) => Err(FfiFailure::from(err)),
        }
    });
    result.unwrap_or(ptr::null_mut())
}

fn xslt_status(outcome: Option<c_int>) -> c_int {
    outcome.unwrap_or_else(|| {
        let code = moxml_last_error_code();
        if code != MOXML_OK {
            code
        } else {
            MOXML_ERR_INTERNAL
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn moxml_xslt_get_capabilities(
    out: *mut moxml_xslt_capabilities,
    error: *mut *mut moxml_error,
) -> c_int {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let outcome = ffi_catch(error, || {
        let out = out
            .as_mut()
            .ok_or_else(|| FfiFailure::arg("capabilities out pointer is null"))?;
        if out.struct_size != 0 && out.struct_size < std::mem::size_of::<moxml_xslt_capabilities>()
        {
            return Err(FfiFailure::arg(
                "moxml_xslt_capabilities.struct_size is smaller than ABI v1",
            ));
        }
        let caps = xslt::capabilities();
        out.struct_size = std::mem::size_of::<moxml_xslt_capabilities>();
        out.transform = caps.transform as c_int;
        out.params = caps.params as c_int;
        out.extension_functions = caps.extension_functions as c_int;
        out.result_streaming = caps.result_streaming as c_int;
        out.record_window_streaming = caps.record_window_streaming as c_int;
        out.schema_aware = caps.schema_aware as c_int;
        Ok(MOXML_OK)
    });
    xslt_status(outcome)
}

struct CReader {
    function: unsafe extern "C" fn(*mut c_void, *mut u8, usize, *mut usize) -> c_int,
    user_data: *mut c_void,
}

impl Read for CReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut bytes_read = 0usize;
        let status = unsafe {
            (self.function)(self.user_data, buf.as_mut_ptr(), buf.len(), &mut bytes_read)
        };
        if status != 0 {
            return Err(std::io::Error::other(format!(
                "reader callback failed (status {status})"
            )));
        }
        if bytes_read > buf.len() {
            return Err(std::io::Error::other(
                "reader callback reported more bytes than the buffer capacity",
            ));
        }
        Ok(bytes_read)
    }
}

struct CWriter {
    function: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> c_int,
    user_data: *mut c_void,
}

impl Write for CWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let status = unsafe { (self.function)(self.user_data, buf.as_ptr(), buf.len()) };
        if status != 0 {
            return Err(std::io::Error::other(format!(
                "writer callback failed (status {status})"
            )));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[no_mangle]
pub unsafe extern "C" fn moxml_stylesheet_stream_records(
    stylesheet: *const moxml_stylesheet,
    reader: moxml_xslt_read_fn,
    reader_user_data: *mut c_void,
    writer: moxml_xslt_write_fn,
    writer_user_data: *mut c_void,
    options: *const moxml_xslt_stream_options,
    stats: *mut moxml_xslt_stream_stats,
    error: *mut *mut moxml_error,
) -> c_int {
    if !error.is_null() {
        *error = ptr::null_mut();
    }
    let outcome = ffi_catch(error, || {
        let stylesheet = stylesheet
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("stylesheet pointer is null"))?;
        let read_fn = reader.ok_or_else(|| FfiFailure::arg("reader callback is null"))?;
        let write_fn = writer.ok_or_else(|| FfiFailure::arg("writer callback is null"))?;
        let opts = options
            .as_ref()
            .ok_or_else(|| FfiFailure::arg("stream options pointer is null"))?;
        if opts.struct_size != 0
            && opts.struct_size < std::mem::size_of::<moxml_xslt_stream_options>()
        {
            return Err(FfiFailure::arg(
                "moxml_xslt_stream_options.struct_size is smaller than ABI v1",
            ));
        }
        if let Some(out) = stats.as_ref() {
            if out.struct_size != 0
                && out.struct_size < std::mem::size_of::<moxml_xslt_stream_stats>()
            {
                return Err(FfiFailure::arg(
                    "moxml_xslt_stream_stats.struct_size is smaller than ABI v1",
                ));
            }
        }
        let selector_text = c_str(opts.record_selector, "record_selector")?;
        let selector =
            Selector::parse(selector_text).map_err(|err| FfiFailure::arg(err.to_string()))?;
        let functions = xslt_functions_from_raw(opts.functions, opts.function_count)?;
        let mut streamer = RecordStreamer::new(&stylesheet.inner, selector)
            .with_functions(&functions)
            .with_omit_xml_declaration(opts.omit_xml_declaration != 0);
        if let Some(separator) = optional_c_str(opts.separator, "separator")? {
            streamer = streamer.with_separator(separator);
        }
        if let Some(prolog) = optional_c_str(opts.prolog, "prolog")? {
            streamer = streamer.with_prolog(prolog);
        }
        if let Some(epilog) = optional_c_str(opts.epilog, "epilog")? {
            streamer = streamer.with_epilog(epilog);
        }
        if opts.max_record_bytes > 0 {
            streamer = streamer.with_max_record_bytes(opts.max_record_bytes);
        }
        let mut c_reader = CReader {
            function: read_fn,
            user_data: reader_user_data,
        };
        let mut c_writer = CWriter {
            function: write_fn,
            user_data: writer_user_data,
        };
        let result = streamer
            .run(&mut c_reader, &mut c_writer)
            .map_err(|err| FfiFailure::new(MOXML_ERR_XSLT, err.to_string()))?;
        if let Some(out) = stats.as_mut() {
            out.struct_size = std::mem::size_of::<moxml_xslt_stream_stats>();
            out.records = result.records;
            out.bytes_written = result.bytes_written;
            out.largest_record_bytes = result.largest_record_bytes as u64;
            out.bytes_in = result.bytes_in;
            out.peak_buffered_bytes = result.peak_buffered_bytes as u64;
        }
        Ok(MOXML_OK)
    });
    xslt_status(outcome)
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
