use asynk_strim_attr::{TryYielder, try_stream};

#[try_stream]
async fn body_span(mut y: TryYielder<u32, &'static str>) -> Result<(), &'static str> {
    let value: u32 = "not a number";
    y.yield_ok(value).await;
    Ok(())
}

fn main() {}
