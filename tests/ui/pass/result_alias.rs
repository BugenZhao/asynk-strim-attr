use asynk_strim_attr::{TryYielder, try_stream};

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
struct Error;

#[try_stream]
async fn alias_return(mut y: TryYielder<u32, Error>) -> Result<()> {
    y.yield_ok(1).await;
    Ok(())
}

fn main() {
    let _ = alias_return();
}
