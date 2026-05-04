use asynk_strim_attr::stream;

#[stream]
fn not_async(mut y: asynk_strim_attr::Yielder<u32>) {
    let _ = &mut y;
}

fn main() {}
