//! Canonical JSON encoding and decoding of the neutral PCB document, with its generated schema.
//!
//! Decoding is bounded and strict (no duplicate keys, closed core fields). Encoding follows
//! RFC 8785, so re-encoding canonical bytes gives the same bytes.

mod canonical;
mod decode;
mod encode;
mod schema;

pub use canonical::{canonical_bytes, format_f64, pretty_bytes};
pub use decode::{decode, parse_value, DecodeResult};
pub use encode::{dump, encode, sha256_hex, Encoded};
pub use schema::schema;
