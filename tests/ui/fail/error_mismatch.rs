use asynk_strim_attr::try_stream;

#[try_stream]
async fn error_mismatch(
    mut y: asynk_strim_attr::TryYielder<u32, &'static str>,
) -> Result<(), String> {
    y.yield_ok(1).await;
    Ok(())
}

fn main() {}
