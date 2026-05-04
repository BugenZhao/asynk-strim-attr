use asynk_strim_attr::{Yielder, stream};

#[stream]
async fn pattern((left, right): (u32, u32), ref label: String, mut y: Yielder<String>) {
    y.yield_item(format!("{label}:{left}:{right}")).await;
}

fn main() {
    let _ = pattern((1, 2), String::from("sum"));
}
