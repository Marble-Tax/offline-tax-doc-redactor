//! Thin binding to the handful of PDFium functions we need.
//!
//! PDFium is not thread safe, so every call goes through one global mutex and
//! no PDFium handle ever leaves this module.

use anyhow::{anyhow, bail, Context, Result};
use libloading::Library;
use std::ffi::{c_char, c_double, c_float, c_int, c_uint, c_ulong, c_void, CString};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

type Ptr = *mut c_void;

macro_rules! bindings {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Api { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* _lib: Library }
        impl Api {
            #[allow(non_snake_case)]
            unsafe fn load(lib: Library) -> Result<Self> {
                $(let $name = *lib
                    .get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(concat!(stringify!($name), "\0").as_bytes())
                    .with_context(|| format!("PDFium is missing {}", stringify!($name)))?;)*
                Ok(Self { $($name,)* _lib: lib })
            }
        }
    };
}

bindings! {
    FPDF_InitLibrary: fn();
    FPDF_LoadMemDocument: fn(*const c_void, c_int, *const c_char) -> Ptr;
    FPDF_CloseDocument: fn(Ptr);
    FPDF_GetLastError: fn() -> c_ulong;
    FPDF_GetPageCount: fn(Ptr) -> c_int;
    FPDF_LoadPage: fn(Ptr, c_int) -> Ptr;
    FPDF_ClosePage: fn(Ptr);
    FPDF_GetPageWidthF: fn(Ptr) -> c_float;
    FPDF_GetPageHeightF: fn(Ptr) -> c_float;
    FPDF_PageToDevice: fn(Ptr, c_int, c_int, c_int, c_int, c_int, c_double, c_double, *mut c_int, *mut c_int) -> c_int;
    FPDFBitmap_Create: fn(c_int, c_int, c_int) -> Ptr;
    FPDFBitmap_FillRect: fn(Ptr, c_int, c_int, c_int, c_int, c_uint) -> c_int;
    FPDFBitmap_GetBuffer: fn(Ptr) -> *mut u8;
    FPDFBitmap_GetStride: fn(Ptr) -> c_int;
    FPDFBitmap_Destroy: fn(Ptr);
    FPDF_RenderPageBitmap: fn(Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDFText_LoadPage: fn(Ptr) -> Ptr;
    FPDFText_ClosePage: fn(Ptr);
    FPDFText_CountChars: fn(Ptr) -> c_int;
    FPDFText_GetUnicode: fn(Ptr, c_int) -> c_uint;
    FPDFText_GetFontInfo: fn(Ptr, c_int, *mut c_void, c_ulong, *mut c_int) -> c_ulong;
    FPDFText_GetFontSize: fn(Ptr, c_int) -> c_double;
    FPDFText_IsGenerated: fn(Ptr, c_int) -> c_int;
    FPDFText_HasUnicodeMapError: fn(Ptr, c_int) -> c_int;
    FPDFText_GetCharAngle: fn(Ptr, c_int) -> c_float;
    FPDFText_GetCharBox: fn(Ptr, c_int, *mut c_double, *mut c_double, *mut c_double, *mut c_double) -> c_int;
    FPDFText_GetLooseCharBox: fn(Ptr, c_int, *mut [c_float; 4]) -> c_int;
    FPDFPage_CountObjects: fn(Ptr) -> c_int;
    FPDFPage_GetObject: fn(Ptr, c_int) -> Ptr;
    FPDFPageObj_GetType: fn(Ptr) -> c_int;
    FPDFPageObj_GetBounds: fn(Ptr, *mut c_float, *mut c_float, *mut c_float, *mut c_float) -> c_int;
    FPDFFormObj_CountObjects: fn(Ptr) -> c_int;
    FPDFPage_GetRotation: fn(Ptr) -> c_int;
    FPDFPage_Flatten: fn(Ptr, c_int) -> c_int;
    FPDFPage_GetAnnotCount: fn(Ptr) -> c_int;
    FPDFPage_GetAnnot: fn(Ptr, c_int) -> Ptr;
    FPDFPage_CloseAnnot: fn(Ptr);
    FPDFAnnot_GetFormFieldValue: fn(Ptr, Ptr, *mut u16, c_ulong) -> c_ulong;
    FPDFAnnot_GetRect: fn(Ptr, *mut [c_float; 4]) -> c_int;
    FPDFAnnot_GetFormFieldType: fn(Ptr, Ptr) -> c_int;
    FPDFDOC_InitFormFillEnvironment: fn(Ptr, *mut c_void) -> Ptr;
    FPDFDOC_ExitFormFillEnvironment: fn(Ptr);
    FORM_OnAfterLoadPage: fn(Ptr, Ptr);
    FORM_OnBeforeClosePage: fn(Ptr, Ptr);
    FPDF_SaveAsCopy: fn(Ptr, *mut FileWrite, c_ulong) -> c_int;
}

struct SendApi(Api);
unsafe impl Send for SendApi {}
static PDFIUM: OnceLock<Mutex<SendApi>> = OnceLock::new();

#[repr(C)]
struct FileWrite {
    version: c_int,
    write: unsafe extern "C" fn(*mut FileWrite, *const c_void, c_ulong) -> c_int,
    out: Vec<u8>,
}

unsafe extern "C" fn write_block(this: *mut FileWrite, data: *const c_void, size: c_ulong) -> c_int {
    (*this).out.extend_from_slice(std::slice::from_raw_parts(data as *const u8, size as usize));
    1
}

/// Rectangle in points, origin at the top-left of the page as displayed.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn union(self, o: Rect) -> Rect {
        Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn cy(&self) -> f32 {
        (self.y0 + self.y1) / 2.0
    }
    pub fn cx(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
    pub fn area(&self) -> f32 {
        self.width().max(0.0) * self.height().max(0.0)
    }
    pub fn intersection(&self, o: &Rect) -> f32 {
        let w = self.x1.min(o.x1) - self.x0.max(o.x0);
        let h = self.y1.min(o.y1) - self.y0.max(o.y0);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }
}

#[derive(Clone, Debug)]
pub struct RawChar {
    pub c: char,
    pub rect: Rect,
    pub rotated: bool,
    /// PDFium synthesised this (space or line break); it has no position.
    pub generated: bool,
    pub map_error: bool,
    /// Index into `RawPage::fonts`.
    pub font: usize,
}

pub struct RawPage {
    pub width: f32,
    pub height: f32,
    pub chars: Vec<RawChar>,
    /// Share of the page covered by embedded images, 0..=1.
    pub image_cover: f32,
    /// Name and nominal size. Forms often set their own text at size 1 and
    /// scale it, so the size tells typed text apart even in the same face.
    pub fonts: Vec<String>,
}

/// 8-bit RGB, tightly packed.
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

pub struct Flattened {
    pub pdf: Vec<u8>,
    /// Text typed into fillable fields, per page. Used to confirm that the
    /// flattened page really exposes every value.
    pub field_values: Vec<Vec<(Rect, String)>>,
}

#[derive(Debug)]
pub struct PasswordRequired;
impl std::fmt::Display for PasswordRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("this PDF needs a password")
    }
}
impl std::error::Error for PasswordRequired {}

pub fn init(path: &Path) -> Result<()> {
    if PDFIUM.get().is_some() {
        return Ok(());
    }
    let lib = unsafe { Library::new(path) }.with_context(|| format!("cannot load PDFium from {}", path.display()))?;
    let loaded = unsafe { Api::load(lib)? };
    let _ = PDFIUM.set(Mutex::new(SendApi(loaded)));
    with_api(|a| unsafe { a.init() });
    Ok(())
}

fn with_api<T>(f: impl FnOnce(&Api) -> T) -> T {
    let lock = PDFIUM.get().expect("pdfium::init must be called first");
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    f(&guard.0)
}

struct Doc<'a>(&'a Api, Ptr);
impl Drop for Doc<'_> {
    fn drop(&mut self) {
        unsafe { self.0.close_doc(self.1) }
    }
}
struct Page<'a>(&'a Api, Ptr);
impl Drop for Page<'_> {
    fn drop(&mut self) {
        unsafe { self.0.close_page(self.1) }
    }
}

fn open<'a>(a: &'a Api, pdf: &[u8], password: Option<&str>) -> Result<Doc<'a>> {
    let pw = password.map(CString::new).transpose()?;
    let len = c_int::try_from(pdf.len()).map_err(|_| anyhow!("PDF is larger than 2 GB"))?;
    unsafe {
        let h = a.load_doc(pdf.as_ptr(), len, pw.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()));
        if h.is_null() {
            if a.last_error() == 4 {
                return Err(PasswordRequired.into());
            }
            bail!("this file could not be read as a PDF");
        }
        Ok(Doc(a, h))
    }
}

fn load_page<'a>(a: &'a Api, d: &Doc<'a>, i: usize) -> Result<Page<'a>> {
    let p = unsafe { a.load_page(d.1, i as c_int) };
    if p.is_null() {
        bail!("page {} could not be read", i + 1);
    }
    Ok(Page(a, p))
}

/// Burn form fields and annotations into the page content, so that text
/// extraction and rendering see the same thing the reader sees.
pub fn flatten(pdf: &[u8], password: Option<&str>) -> Result<Flattened> {
    with_api(|a| {
        let doc = open(a, pdf, password)?;
        let n = unsafe { a.page_count(doc.1) };
        let mut field_values = Vec::new();
        // FPDF_FORMFILLINFO: version 1, every callback null. Oversized on purpose.
        let mut info = [0u64; 64];
        unsafe {
            *(info.as_mut_ptr() as *mut c_int) = 1;
            let form = a.init_form(doc.1, info.as_mut_ptr() as *mut c_void);
            let result = (|| -> Result<()> {
                for i in 0..n as usize {
                    let page = load_page(a, &doc, i)?;
                    if !form.is_null() {
                        a.after_load(page.1, form);
                    }
                    field_values.push(if form.is_null() { vec![] } else { a.field_values(form, page.1) });
                    let status = a.flatten(page.1);
                    if !form.is_null() {
                        a.before_close(page.1, form);
                    }
                    if status == 0 {
                        bail!("form fields on page {} could not be flattened", i + 1);
                    }
                }
                Ok(())
            })();
            if !form.is_null() {
                a.exit_form(form);
            }
            result?;
            let mut w = FileWrite { version: 1, write: write_block, out: Vec::new() };
            // 3 = FPDF_REMOVE_SECURITY: later opens need no password.
            if a.save(doc.1, &mut w, 3) == 0 {
                bail!("the flattened PDF could not be saved");
            }
            Ok(Flattened { pdf: w.out, field_values })
        }
    })
}

pub fn read_pages(pdf: &[u8]) -> Result<Vec<RawPage>> {
    with_api(|a| {
        let doc = open(a, pdf, None)?;
        let n = unsafe { a.page_count(doc.1) } as usize;
        (0..n).map(|i| Ok(unsafe { a.read_page(load_page(a, &doc, i)?.1) })).collect()
    })
}

pub fn render(pdf: &[u8], page: usize, scale: f32) -> Result<Bitmap> {
    with_api(|a| {
        let doc = open(a, pdf, None)?;
        let p = load_page(a, &doc, page)?;
        unsafe { a.render(p.1, scale) }
    })
}

// The raw calls, kept in one place.
impl Api {
    unsafe fn init(&self) {
        (self.FPDF_InitLibrary)()
    }
    unsafe fn close_doc(&self, d: Ptr) {
        (self.FPDF_CloseDocument)(d)
    }
    unsafe fn close_page(&self, p: Ptr) {
        (self.FPDF_ClosePage)(p)
    }
    unsafe fn load_doc(&self, p: *const u8, n: c_int, pw: *const c_char) -> Ptr {
        (self.FPDF_LoadMemDocument)(p as *const c_void, n, pw)
    }
    unsafe fn last_error(&self) -> c_ulong {
        (self.FPDF_GetLastError)()
    }
    unsafe fn load_page(&self, d: Ptr, i: c_int) -> Ptr {
        (self.FPDF_LoadPage)(d, i)
    }
    unsafe fn page_count(&self, d: Ptr) -> c_int {
        (self.FPDF_GetPageCount)(d)
    }
    unsafe fn init_form(&self, d: Ptr, info: *mut c_void) -> Ptr {
        (self.FPDFDOC_InitFormFillEnvironment)(d, info)
    }
    unsafe fn exit_form(&self, f: Ptr) {
        (self.FPDFDOC_ExitFormFillEnvironment)(f)
    }
    unsafe fn after_load(&self, p: Ptr, f: Ptr) {
        (self.FORM_OnAfterLoadPage)(p, f)
    }
    unsafe fn before_close(&self, p: Ptr, f: Ptr) {
        (self.FORM_OnBeforeClosePage)(p, f)
    }
    unsafe fn flatten(&self, p: Ptr) -> c_int {
        (self.FPDFPage_Flatten)(p, 0)
    }
    unsafe fn save(&self, d: Ptr, w: &mut FileWrite, flags: c_ulong) -> c_int {
        (self.FPDF_SaveAsCopy)(d, w, flags)
    }

    unsafe fn field_values(&self, form: Ptr, page: Ptr) -> Vec<(Rect, String)> {
        let mut out = vec![];
        let (w, h) = ((self.FPDF_GetPageWidthF)(page), (self.FPDF_GetPageHeightF)(page));
        for i in 0..(self.FPDFPage_GetAnnotCount)(page) {
            let annot = (self.FPDFPage_GetAnnot)(page, i);
            if annot.is_null() {
                continue;
            }
            // 4 = combo box, 6 = text field
            if matches!((self.FPDFAnnot_GetFormFieldType)(form, annot), 4 | 6) {
                let bytes = (self.FPDFAnnot_GetFormFieldValue)(form, annot, std::ptr::null_mut(), 0);
                let mut buf = vec![0u16; bytes as usize / 2 + 1];
                (self.FPDFAnnot_GetFormFieldValue)(form, annot, buf.as_mut_ptr(), bytes);
                let s: String = String::from_utf16_lossy(&buf).trim_matches('\0').trim().to_string();
                if !s.is_empty() {
                    // FS_RECTF is {left, top, right, bottom}.
                    let mut r = [0f32; 4];
                    (self.FPDFAnnot_GetRect)(annot, &mut r);
                    out.push((self.to_view(page, w, h, r[0] as f64, r[3] as f64, r[2] as f64, r[1] as f64), s));
                }
            }
            (self.FPDFPage_CloseAnnot)(annot);
        }
        out
    }

    /// Page space to top-left points, honouring page rotation and crop box.
    unsafe fn to_view(&self, page: Ptr, w: f32, h: f32, l: f64, b: f64, r: f64, t: f64) -> Rect {
        const K: f32 = 64.0;
        let (sx, sy) = ((w * K) as c_int, (h * K) as c_int);
        let mut p = [0 as c_int; 4];
        (self.FPDF_PageToDevice)(page, 0, 0, sx, sy, 0, l, t, &mut p[0], &mut p[1]);
        (self.FPDF_PageToDevice)(page, 0, 0, sx, sy, 0, r, b, &mut p[2], &mut p[3]);
        let f = |v: c_int| v as f32 / K;
        Rect {
            x0: f(p[0].min(p[2])),
            y0: f(p[1].min(p[3])),
            x1: f(p[0].max(p[2])),
            y1: f(p[1].max(p[3])),
        }
    }

    unsafe fn read_page(&self, page: Ptr) -> RawPage {
        let width = (self.FPDF_GetPageWidthF)(page);
        let height = (self.FPDF_GetPageHeightF)(page);
        let (mut chars, mut fonts) = (vec![], vec![]);
        let tp = (self.FPDFText_LoadPage)(page);
        if !tp.is_null() {
            let n = (self.FPDFText_CountChars)(tp);
            let mut high: Option<u32> = None;
            // Angles are in page space; what matters is how it is displayed.
            let turn = (self.FPDFPage_GetRotation)(page) as f32 * std::f32::consts::FRAC_PI_2;
            for i in 0..n {
                let u = (self.FPDFText_GetUnicode)(tp, i);
                let code = match (high.take(), u) {
                    (_, 0xD800..=0xDBFF) => {
                        high = Some(u);
                        continue;
                    }
                    (Some(h), 0xDC00..=0xDFFF) => 0x10000 + ((h - 0xD800) << 10) + (u - 0xDC00),
                    _ => u,
                };
                let c = char::from_u32(code).unwrap_or('\u{FFFD}');
                let (mut l, mut r, mut b, mut t) = (0.0, 0.0, 0.0, 0.0);
                (self.FPDFText_GetCharBox)(tp, i, &mut l, &mut r, &mut b, &mut t);
                let tight = self.to_view(page, width, height, l, b, r, t);
                // FS_RECTF is {left, top, right, bottom}.
                let mut fl = [0f32; 4];
                let mut rect = tight;
                if (self.FPDFText_GetLooseCharBox)(tp, i, &mut fl) != 0 {
                    let loose = self.to_view(page, width, height, fl[0] as f64, fl[3] as f64, fl[2] as f64, fl[1] as f64);
                    let limit = 2.5 * tight.height().max(tight.width()).max(4.0);
                    if loose.height() <= limit.max(16.0) && loose.width() <= limit.max(16.0) {
                        rect = if tight.area() > 0.0 { tight.union(loose) } else { loose };
                    }
                }
                let angle = (self.FPDFText_GetCharAngle)(tp, i) + turn;
                let mut name = [0u8; 128];
                let mut flags = 0;
                let len = (self.FPDFText_GetFontInfo)(tp, i, name.as_mut_ptr() as *mut c_void, name.len() as c_ulong, &mut flags) as usize;
                let name = format!("{} {:.0}", String::from_utf8_lossy(&name[..len.clamp(1, name.len()) - 1]), (self.FPDFText_GetFontSize)(tp, i));
                let font = fonts.iter().position(|f| *f == name).unwrap_or_else(|| {
                    fonts.push(name);
                    fonts.len() - 1
                });
                chars.push(RawChar {
                    font,
                    c,
                    rect,
                    rotated: angle.sin().abs() > 0.1 || angle.cos() < 0.0,
                    generated: (self.FPDFText_IsGenerated)(tp, i) == 1,
                    map_error: (self.FPDFText_HasUnicodeMapError)(tp, i) == 1,
                });
            }
            (self.FPDFText_ClosePage)(tp);
        }
        let mut covered = 0.0;
        for i in 0..(self.FPDFPage_CountObjects)(page) {
            let o = (self.FPDFPage_GetObject)(page, i);
            let kind = (self.FPDFPageObj_GetType)(o);
            // 3 = image, 5 = form XObject (scanners often wrap the image in one).
            if kind == 3 || (kind == 5 && (self.FPDFFormObj_CountObjects)(o) == 1) {
                let (mut l, mut b, mut r, mut t) = (0f32, 0f32, 0f32, 0f32);
                if (self.FPDFPageObj_GetBounds)(o, &mut l, &mut b, &mut r, &mut t) != 0 {
                    let rect = self.to_view(page, width, height, l as f64, b as f64, r as f64, t as f64);
                    covered += rect.intersection(&Rect { x0: 0.0, y0: 0.0, x1: width, y1: height });
                }
            }
        }
        RawPage { width, height, chars, fonts, image_cover: (covered / (width * height).max(1.0)).min(1.0) }
    }

    unsafe fn render(&self, page: Ptr, scale: f32) -> Result<Bitmap> {
        let w = ((self.FPDF_GetPageWidthF)(page) * scale).round().max(1.0) as c_int;
        let h = ((self.FPDF_GetPageHeightF)(page) * scale).round().max(1.0) as c_int;
        if w as i64 * h as i64 > 120_000_000 {
            bail!("page is too large to render");
        }
        let bmp = (self.FPDFBitmap_Create)(w, h, 0);
        if bmp.is_null() {
            bail!("not enough memory to render the page");
        }
        (self.FPDFBitmap_FillRect)(bmp, 0, 0, w, h, 0xFFFF_FFFF);
        // 1 = FPDF_ANNOT
        (self.FPDF_RenderPageBitmap)(bmp, page, 0, 0, w, h, 0, 1);
        let stride = (self.FPDFBitmap_GetStride)(bmp) as usize;
        let buf = std::slice::from_raw_parts((self.FPDFBitmap_GetBuffer)(bmp), stride * h as usize);
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        for row in buf.chunks_exact(stride) {
            for px in row[..w as usize * 4].chunks_exact(4) {
                rgb.extend_from_slice(&[px[2], px[1], px[0]]);
            }
        }
        (self.FPDFBitmap_Destroy)(bmp);
        Ok(Bitmap { width: w as usize, height: h as usize, rgb })
    }
}
