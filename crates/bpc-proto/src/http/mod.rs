mod build;
mod headers;
mod parse;

pub use build::{RequestBuilder, ResponseBuilder};
pub use headers::{Header, HeaderIter, Headers};
pub use parse::{Request, Response};

use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HttpVersion {
    Http10,
    Http11,
}

impl HttpVersion {
    pub fn parse(text: &str) -> Result<Self, ProtoError> {
        match text {
            "HTTP/1.0" => Ok(Self::Http10),
            "HTTP/1.1" => Ok(Self::Http11),
            _ => Err(ProtoError::Unsupported("http version")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Http10 => "HTTP/1.0",
            Self::Http11 => "HTTP/1.1",
        }
    }
}
