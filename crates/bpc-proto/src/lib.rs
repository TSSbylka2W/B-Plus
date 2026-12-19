#![forbid(unsafe_code)]

pub mod checksum;
pub mod http;
pub mod packet;
pub mod websocket;

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtoError {
    Incomplete,
    Invalid(&'static str),
    Unsupported(&'static str),
    BufferTooSmall,
    HeaderLimit,
}

impl fmt::Display for ProtoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => formatter.write_str("incomplete input"),
            Self::Invalid(reason) => write!(formatter, "invalid input: {reason}"),
            Self::Unsupported(reason) => write!(formatter, "unsupported feature: {reason}"),
            Self::BufferTooSmall => formatter.write_str("output buffer is too small"),
            Self::HeaderLimit => formatter.write_str("too many headers"),
        }
    }
}

impl std::error::Error for ProtoError {}
