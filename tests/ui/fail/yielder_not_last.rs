use asynk_strim_attr::stream;

#[stream]
async fn yielder_not_last(mut y: asynk_strim_attr::Yielder<u32>, value: u32) {
    y.yield_item(value).await;
}

fn main() {}
