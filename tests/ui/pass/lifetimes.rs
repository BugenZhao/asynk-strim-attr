use asynk_strim_attr::{TryYielder, Yielder, stream, try_stream};

#[stream]
async fn explicit<'a>(input: &'a str, mut y: Yielder<&'a str>) {
    y.yield_item(input).await;
}

#[stream]
async fn elided_input<T>(input: &T, mut y: Yielder<()>)
where
    T: Sync,
{
    let _ = input;
    y.yield_item(()).await;
}

#[try_stream]
async fn borrowed_output<'a, T>(input: &'a T, mut y: TryYielder<&'a T, ()>) -> Result<(), ()>
where
    T: Sync,
{
    y.yield_ok(input).await;
    Ok(())
}

fn main() {
    let text = "hello";
    let _ = explicit(text);
    let _ = elided_input(&text);
    let _ = borrowed_output(&text);
}
