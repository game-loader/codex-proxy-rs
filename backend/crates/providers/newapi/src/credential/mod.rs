//! 中转账号凭据与请求租约选择

mod document;
mod selector;

pub use document::{AUTHENTICATION_KIND, NewApiCredential};
pub(crate) use selector::{NewApiSelector, SelectedAccount};
