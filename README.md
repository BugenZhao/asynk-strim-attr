# asynk-strim-attr

Attribute macros for writing `asynk-strim` streams as ordinary async functions.

## `#[stream]`

```rust
use asynk_strim_attr::{Yielder, stream};

#[stream]
async fn numbers(mut y: Yielder<u32>) {
    y.yield_item(1).await;
    y.yield_item(2).await;
}
```

The generated public function has no yielder argument:

```rust
let stream = numbers();
```

## `#[try_stream]`

```rust
use asynk_strim_attr::{TryYielder, try_stream};

#[try_stream]
async fn words<'a>(
    input: &'a str,
    mut y: TryYielder<&'a str, std::convert::Infallible>,
) -> Result<(), std::convert::Infallible> {
    for word in input.split_whitespace() {
        y.yield_ok(word).await;
    }
    Ok(())
}
```

The yielder must be the final argument. The generated public function removes
that argument and returns an `impl futures_core::Stream`.

`#[stream]` expects a final `Yielder<T>` argument and a `()` return type.
`#[try_stream]` expects a final `TryYielder<T, E>` argument and a
`Result<(), E>` return type.
