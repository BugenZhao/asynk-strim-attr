use asynk_strim_attr::{TryYielder, Yielder, stream, try_stream};
use futures_util::{StreamExt as _, pin_mut};

#[stream]
async fn numbers(mut y: Yielder<u32>) {
    y.yield_item(1).await;
    y.yield_item(2).await;
}

#[try_stream]
async fn fallible(mut y: TryYielder<u32, &'static str>) -> Result<(), &'static str> {
    y.yield_ok(1).await;
    y.yield_ok(2).await;
    return Err("done");
}

#[try_stream]
async fn borrowed<'a>(
    input: &'a str,
    mut y: TryYielder<&'a str, &'static str>,
) -> Result<(), &'static str> {
    y.yield_ok(input).await;
    Ok(())
}

#[stream]
async fn pattern_arg((left, right): (u32, u32), mut y: Yielder<u32>) {
    y.yield_item(left + right).await;
}

#[tokio::test]
async fn stream_collects_items() {
    let stream = numbers();
    pin_mut!(stream);
    let values = stream.collect::<Vec<_>>().await;
    assert_eq!(values, vec![1, 2]);
}

#[tokio::test]
async fn try_stream_yields_items_then_terminal_error() {
    let stream = fallible();
    pin_mut!(stream);
    let values = stream.collect::<Vec<_>>().await;
    assert_eq!(values, vec![Ok(1), Ok(2), Err("done")]);
}

#[tokio::test]
async fn try_stream_can_borrow_from_input() {
    let value = String::from("hello");
    let stream = borrowed(&value);
    pin_mut!(stream);
    let values = stream.collect::<Vec<_>>().await;
    assert_eq!(values, vec![Ok("hello")]);
}

#[tokio::test]
async fn stream_supports_non_ident_argument_patterns() {
    let stream = pattern_arg((2, 3));
    pin_mut!(stream);
    let values = stream.collect::<Vec<_>>().await;
    assert_eq!(values, vec![5]);
}
