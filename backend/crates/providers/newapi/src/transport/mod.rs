//! OpenAI Responses 兼容 HTTP 与 SSE 传输

mod canonical;
pub(crate) mod http;

pub use canonical::NewApiCanonicalDecoder;
pub(crate) use canonical::RESPONSES_PROTOCOL;
