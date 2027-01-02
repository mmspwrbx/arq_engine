//! ARQ procedural renderer for Windows x64 and Vulkan 1.3.
#[cfg_attr(not(feature="editor"),allow(dead_code))]
mod composition;
mod kit;
pub mod location;
pub mod geography;
pub mod settlement;
pub mod ecs;
pub mod lighting;
pub mod breeze;
pub mod climate;
pub mod motion;
pub mod physics;
pub mod ledges;
pub use glam::{Mat4, Quat};
mod render;
#[cfg(feature = "editor")]
pub use render::editor;
pub mod sky;
pub mod world;
pub use glam::{Vec2, Vec3, Vec4};
pub use render::{adapter, run};
use std::path::PathBuf;
use world::{Biome, World};
/// Stable client-owned save key. Names are display text, never filesystem paths.
#[derive(Clone, Debug, Default)]
pub struct SaveSlot {
    pub key: String,
    pub world: String,
    pub name: String,
    pub seed: i32,
}
/// Per-project hooks. Methods must not depend on frame order or worker identity.
pub trait Project: Biome {
    #[cfg(feature = "editor")]
    const EDITOR: bool = false;
    const SUPPORT_MODEL: Option<usize> = None;
    fn is_support(index: usize) -> bool {
        Self::SUPPORT_MODEL == Some(index)
    }
    fn actor(
        _content: &std::path::Path,
        _seed: i32,
        _args: &[String],
    ) -> Option<Box<dyn motion::Actor>> {
        None
    }
    /// None keeps projects without persistent gameplay on the simple menu.
    fn saves() -> Option<Vec<SaveSlot>> {
        None
    }
    fn select_world(_slot: &SaveSlot) -> Result<(), String> {
        Ok(())
    }
    fn title_flight(w: &World<Self>, shot: usize, t: f32) -> (Vec3, Vec3) {
        Self::flight(
            (shot as i32 * 900) + (t * 60.) as i32,
            w,
            Self::start(w, "forest").0,
        )
    }
    const LIGHTING: lighting::Style = lighting::Style::CLASSIC;
    /// Wood implements fragment specialization 32 for depth-only coverage.
    const WOOD_PREPASS: bool = false;
    /// Horizon uses invariant clip positions and specialization 32 after its radial discard.
    const HORIZON_PREPASS: bool = false;
    /// Upright trees with root retirement and morph targets in UV2 / color.b.
    const TREE_BOUNDS: bool = false;
    const TITLE: &'static str;
    const ENVIRONMENT: sky::Environment;
    const SITES: usize;
    const SITE_NAMES: &'static [&'static str] = &["Старт", "Предгорья", "Поля", "Высокогорье", "Обзор I", "Обзор II"];
    const BREEZES: Option<&'static breeze::Profiles> = None;
    const WEATHER: Option<&'static sky::weather::Profiles> = None;
    fn climate_config() -> climate::Climate {
        Default::default()
    }
    const FRAMES: i32;
    const TEST_SEED: i32;
    fn start(w: &World<Self>, scene: &str) -> (Vec3, Vec3);
    fn visit(w: &World<Self>, site: usize) -> (Vec3, Vec3);
    fn flight(frame: i32, w: &World<Self>, home: Vec3) -> (Vec3, Vec3);
}
pub struct Launch {
    pub seed: i32,
    pub tag: &'static str,
    pub content: PathBuf,
    pub output: PathBuf,
    pub args: Vec<String>,
}
