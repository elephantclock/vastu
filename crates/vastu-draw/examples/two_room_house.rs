//! Two-room drawing set. Run with `cargo run -p vastu-draw --example two_room_house`.

mod common;
#[path = "common/house.rs"]
mod house;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    common::emit(
        &house::two_room(),
        vastu_draw::Paper::A3,
        50,
        "two-room-house",
    )
}
