//! Attribute macros for writing [`asynk_strim`] streams as async functions.
//!
//! The macros keep the source body as ordinary Rust, so rustfmt and
//! rust-analyzer can work on the function before the yielder argument is
//! lowered into an `asynk_strim` closure.
//!
//! # `#[stream]`
//!
//! ```
//! use asynk_strim_attr::{Yielder, stream};
//!
//! #[stream]
//! async fn numbers(mut y: Yielder<u32>) {
//!     y.yield_item(1).await;
//!     y.yield_item(2).await;
//! }
//! ```
//!
//! # `#[try_stream]`
//!
//! ```
//! use asynk_strim_attr::{TryYielder, try_stream};
//!
//! #[derive(Debug, PartialEq)]
//! struct Error;
//!
//! #[try_stream]
//! async fn words<'a>(
//!     input: &'a str,
//!     mut y: TryYielder<&'a str, Error>,
//! ) -> Result<(), Error> {
//!     for word in input.split_whitespace() {
//!         y.yield_ok(word).await;
//!     }
//!     Ok(())
//! }
//! ```
//!
//! The yielder must be the final function argument. The generated public
//! function removes that argument and returns an `impl futures_core::Stream`.

#[doc(hidden)]
extern crate self as asynk_strim_attr;

#[doc(inline)]
pub use asynk_strim::{TryYielder, Yielder};
#[doc(inline)]
pub use asynk_strim_attr_macro::{stream, try_stream};

#[doc(hidden)]
pub mod __private {
    pub use asynk_strim;
    pub use futures_core;
}
