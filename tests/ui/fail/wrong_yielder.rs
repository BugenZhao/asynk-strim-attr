use asynk_strim_attr::stream;

#[stream]
async fn wrong(mut y: asynk_strim_attr::TryYielder<u32, ()>) {
    y.yield_ok(1).await;
}

fn main() {}
