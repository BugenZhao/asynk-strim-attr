use asynk_strim_attr::stream;

struct Owner;

impl Owner {
    #[stream]
    async fn method(&self, mut y: asynk_strim_attr::Yielder<u32>) {
        y.yield_item(1).await;
    }
}

fn main() {}
