//! Offline PII detection and true redaction for PDFs. Nothing here opens a
//! network connection, and nothing writes document text anywhere except the
//! redacted outputs and the encrypted label vault.

pub mod captions;
pub mod classify;
pub mod export;
pub mod forms;
pub mod model;
pub mod page;
pub mod pdfium;
pub mod resolve;
pub mod rules;
pub mod session;
pub mod vault;

pub use session::{Progress, Session};
