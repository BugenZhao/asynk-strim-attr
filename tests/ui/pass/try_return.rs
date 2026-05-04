use asynk_strim_attr::{TryYielder, try_stream};

#[derive(Debug)]
struct Error;

fn fail() -> Result<(), Error> {
    Err(Error)
}

#[try_stream]
async fn returns_error(mut y: TryYielder<u32, Error>) -> Result<(), Error> {
    y.yield_ok(1).await;
    fail()?;
    y.yield_ok(2).await;
    Ok(())
}

fn main() {
    let _ = returns_error();
}
