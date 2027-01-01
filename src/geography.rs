//! Latitude and watershed landmarks. All caches are local to the streaming worker.
use crate::{
    location::SiteId,
    world::{hash, smoothstep, Biome, World},
    Vec2, Vec3,
};
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub revision: u32,
    pub origin: f32,
    pub span: f32,
    pub humidity: f32,
    pub flora: f32,
    pub frequency: f32,
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            revision: 1,
            origin: 0.,
            span: 3000.,
            humidity: 0.,
            flora: 0.,
            frequency: 0.,
        }
    }
}
impl Preset {
    pub fn parse(line: &str) -> Result<Self, String> {
        let mut it = line.split_whitespace();
        let mut read = |lo: f32, hi: f32| {
            it.next()
                .and_then(|v| v.parse::<i32>().ok())
                .map(|v| v as f32)
                .filter(|v| *v >= lo && *v <= hi)
                .ok_or("invalid climate preset")
        };
        let p = Self {
            revision: read(1., 2.)? as u32,
            origin: read(-50000., 50000.)?,
            span: read(300., 50000.)?,
            humidity: read(-100., 100.)? / 100.,
            flora: read(0., 100.)? / 100.,
            frequency: read(0., 100.)? / 100.,
        };
        if it.next().is_some() {
            return Err("unexpected climate field".into());
        }
        Ok(p)
    }
    pub fn encode(self) -> String {
        format!(
            "{} {} {} {:.0} {:.0} {:.0}",
            self.revision,
            self.origin,
            self.span,
            self.humidity * 100.,
            self.flora * 100.,
            self.frequency * 100.
        )
    }
    pub fn latitude(self, z: f32) -> f32 {
        if self.revision < 2 || z <= self.origin {
            0.
        } else {
            smoothstep(self.origin, self.origin + self.span, z)
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub heat: f32,
    pub moisture: f32,
    pub shelter: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Basin {
    pub id: SiteId,
    pub lip: Vec3,
    pub level: f32,
    pub width: f32,
    pub length: f32,
    pub relief: f32,
    pub side: f32,
}
impl Basin {
    pub fn point(self, x: f32, z: f32) -> Vec2 {
        Vec2::new(self.lip.x + x, self.lip.z + self.side * z)
    }
    pub fn local(self, p: Vec2) -> Vec2 {
        (p - self.point(0., 0.)) * Vec2::new(1., self.side)
    }
    pub fn rim(self, q: Vec2) -> f32 {
        let d = Vec2::new(
            (q.x - self.length) / self.length,
            (q.y - 2.5 * (q.x * 0.12).sin()) / self.width,
        );
        (d.length() - 1.) * self.width
    }
}
type Decision = Result<Basin, &'static str>;
pub struct Geography {
    pub preset: Preset,
    sites: RefCell<HashMap<(i32, i32), Decision>>,
}
impl Geography {
    pub fn new(preset: Preset) -> Self {
        Self {
            preset,
            sites: Default::default(),
        }
    }
}
impl<B: Biome> World<B> {
    pub fn zone(&self, p: Vec2, height: f32) -> Zone {
        let cfg = self.geography.preset;
        let lat = cfg.latitude(p.y);
        if lat == 0. {
            return Zone {
                heat: 0.,
                moisture: 0.,
                shelter: 0.,
            };
        }
        let ridge = self.atlas.get_noise_2d(p.x * 0.68, p.y * 0.68);
        let shelter = (1. - smoothstep(8., 56., height)) * (0.65 + 0.35 * ridge);
        let moisture =
            (0.51 + cfg.humidity + 0.38 * self.atlas.get_noise_2d(p.x + 90., p.y) + 0.23 * shelter)
                .clamp(0., 1.);
        let heat =
            lat * (1. - smoothstep(34., 122., height)) * (0.78 + 0.15 * moisture + 0.14 * shelter);
        Zone {
            heat: heat.min(1.),
            moisture,
            shelter,
        }
    }
    // No calls to sample_at here: this predicate also runs during channel carving.
    pub fn basin(&self, x: i32, z: i32) -> Decision {
        let cfg = self.geography.preset;
        if cfg.revision < 2 {
            return Err("Legacy");
        }
        if let Some(d) = self.geography.sites.borrow().get(&(x, z)) {
            return *d;
        }
        let template = B::locations()
            .and_then(|c| c.watershed)
            .ok_or("No template")?;
        let h = hash(x, self.seed ^ 0x516aa, z);
        let rule = B::WATER;
        let lip = rule.lip;
        let p = Vec2::new(
            lip + x as f32 * rule.basin,
            self.feeder_axis(lip, x as f32, z as f32),
        );
        let level = self.level(lip + rule.throw);
        let top = self.level(lip);
        let lift = 2.8 * ((h >> 8) % 100) as f32 / 100.;
        let c = self.zone(p, level);
        let slope = self.massif(p.x, p.y);
        let d = if c.heat < template.heat {
            Err("Cold")
        } else if c.moisture < template.moisture {
            Err("Dry")
        } else if rule.source >= lip - 24.
            || top - level < template.min_drop
            || self.level(rule.source) <= top
        {
            Err("No headwater")
        } else if slope > 54. || self.sea(p.x, p.y) < 75. || self.water_dist(p.x, p.y).x < 79. {
            Err("Exposed")
        } else if h % 10000 >= (cfg.frequency * 10000.).round() as u32 {
            Err("Rarity")
        } else {
            Ok(Basin {
                id: SiteId {
                    template: template.uid,
                    seed: self.seed,
                    x,
                    z,
                },
                lip: Vec3::new(p.x, top + lift, p.y),
                level,
                width: 13. + ((h >> 16) % 60) as f32 * 0.1,
                length: 17. + ((h >> 9) % 49) as f32 * 0.1,
                relief: 11. + ((h >> 20) % 94) as f32 * 0.1,
                side: if h & 0x80000000 == 0 { 1. } else { -1. },
            })
        };
        let mut map = self.geography.sites.borrow_mut();
        if map.len() >= 256 {
            map.clear()
        }
        map.insert((x, z), d);
        d
    }
    pub fn basin_near(&self, p: Vec2, margin: f32) -> Option<Basin> {
        if self.geography.preset.revision < 2 {
            return None;
        }
        let rule = B::WATER;
        let z = ((p.y + 685.) / rule.period).round();
        if (p.y + 685. - z * rule.period).abs() > margin + 65. {
            return None;
        }
        let x = ((p.x - rule.lip) / rule.basin).round();
        if (p.x - rule.lip - x * rule.basin).abs() > margin {
            return None;
        }
        self.basin(x as i32, z as i32)
            .ok()
            .filter(|b| b.local(p).abs().max_element() <= margin)
    }
}
