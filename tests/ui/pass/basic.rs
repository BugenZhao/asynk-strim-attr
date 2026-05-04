use asynk_strim_attr::{TryYielder, Yielder, stream, try_stream};

#[stream]
async fn basic_stream(mut y: Yielder<u32>) {
    y.yield_item(1).await;
    y.yield_item(2).await;
}

#[try_stream]
async fn basic_try_stream(mut y: TryYielder<u32, &'static str>) -> Result<(), &'static str> {
    y.yield_ok(1).await;
    y.yield_ok(2).await;
    Ok(())
}

fn main() {
    let _ = basic_stream();
    let _ = basic_try_stream();
}
