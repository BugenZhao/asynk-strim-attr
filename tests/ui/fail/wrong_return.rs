use asynk_strim_attr::try_stream;

#[try_stream]
async fn wrong_return(mut y: asynk_strim_attr::TryYielder<u32, &'static str>) {
    y.yield_ok(1).await;
}

fn main() {}
