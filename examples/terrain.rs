use arq_engine::{
    world::{Biome, World},
    Vec3,
};
struct Highlands;
impl Biome for Highlands {
    const NOISE: [f32; 4] = [0.017, 0.004, 0.068, 0.08];
    fn new(_: i32) -> Self {
        Self
    }
    fn climate(_: &World<Self>, _: f32, _: f32) -> Vec3 {
        Vec3::new(0., 0.6, 0.2)
    }
}
fn main() {
    println!(
        "ARQ Vulkan  {}",
        arq_engine::adapter().expect("Vulkan 1.3 adapter")
    );
    let world = World::<Highlands>::new(123);
    for x in 0..10 {
        let p = world.sample_at(x as f32 * 32., -170.);
        println!("{} m   {:.2} m", x * 32, p.x);
    }
}
