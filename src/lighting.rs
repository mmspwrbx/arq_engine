//! Camera extension shared by the sky, material and grade shaders.
use glam::{Vec3, Vec4};
use std::{fs, path::Path};

const N: usize = 24;
pub(crate) const PHOTO_OFFSET: u64 = 6304 + 16 * N as u64;
pub(crate) const CAM_BYTES: u64 = PHOTO_OFFSET + 16;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    pub preset: u32,
    /// Sun, sky, ground bounce, coverage, shadow, local fog, saturation, exposure (%).
    pub controls: [u32; 8],
    pub seasons: [[f32; 3]; 4],
}
impl Style {
    pub const CLASSIC: Self = Self {
        preset: 0,
        controls: [100; 8],
        seasons: [[1.; 3]; 4],
    };
    pub fn save(self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        let data = self
            .controls
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        fs::write(path, format!("ARQ-light-1 {} {data}\n", self.preset))
    }
    pub fn load(&mut self, path: &Path) {
        if let Ok(data) = fs::read_to_string(path) {
            self.decode(&data);
        }
    }
    fn decode(&mut self, s: &str) -> Option<()> {
        let mut words = s.split_whitespace();
        if words.next()? != "ARQ-light-1" {
            return None;
        }
        let mut next = *self;
        next.preset = words.next()?.parse().ok()?;
        for v in &mut next.controls {
            *v = words.next()?.parse().ok()?;
        }
        if next.preset > 2 || next.controls.iter().any(|&v| v > 200) || words.next().is_some() {
            return None;
        }
        *self = next;
        Some(())
    }
}
#[derive(Default)]
pub(crate) struct Atmosphere {
    data: [Vec4; N],
    key: Option<[i32; 5]>,
}
impl Atmosphere {
    pub fn update(
        &mut self,
        style: Style,
        mask: u32,
        e: &[Vec4; 30],
        alt: f32,
        sun: Vec3,
    ) -> &[Vec4; N] {
        let v = style.controls.map(|x| x as f32 * 0.01);
        let mode = if e[10].x == 0. { style.preset } else { 0 };
        self.data[0] = Vec4::new(v[0], v[1], v[2], v[3]);
        self.data[1] = Vec4::new(v[4], v[5], v[6], v[7]);
        let season = ((e[2].x - 20.) * 4. / 365.2422).rem_euclid(4.);
        let i = season as usize % 4;
        let tint = Vec3::from_array(style.seasons[i])
            .lerp(Vec3::from_array(style.seasons[(i + 1) % 4]), season.fract());
        self.data[2] = tint.extend(if mode == 0 { 0. } else { mask as f32 });
        self.data[3] = sun.extend(mode as f32);
        if mode == 0 {
            return &self.data;
        }
        // These factors are constant across all fragments and all geometry.
        let cloud = e[3].x;
        let day = 1. - e[1].y;
        let snow = ((e[5].x - 0.004) / 0.146).clamp(0., 1.);
        let snow = snow * snow * (3. - 2. * snow);
        self.data[20] = (Vec3::new(0.54, 0.77, 1.22).lerp(Vec3::new(0.86, 0.91, 1.), cloud) * v[1])
            .extend(e[1].z * day * (1. - 0.78 * cloud));
        self.data[21] = (Vec3::new(1.09, 1., 0.844).lerp(Vec3::new(1.25, 0.84, 0.64), e[1].x)
            * v[0])
            .extend(day);
        let bounce = |albedo: Vec3| {
            (albedo.lerp(Vec3::new(1., 1.12, 1.32), snow) * (0.46 * v[2])).extend(0.)
        };
        self.data[22] = bounce(tint);
        self.data[23] = bounce(Vec3::new(0.78, 0.75, 0.73));
        // Separate angular sky radiance (RGB) and radial extinction (A).
        // Quantize inputs, including the values used to rebuild, for path independence.
        let key = [
            (alt / 4.).round() as i32,
            (e[1].x * 512.).round() as i32,
            (e[3].x * 256.).round() as i32,
            (e[16].y * 128.).round() as i32,
            (e[26].x * 128.).round() as i32,
        ];
        if self.key != Some(key) {
            self.key = Some(key);
            let [height, dusk, cover, humidity, rain] = key.map(|x| x as f32);
            let density = (-height * 4. / 1700.).clamp(-3., 0.3).exp();
            let aerosol = (humidity / 128. + cover / 256. + rain / 64.).clamp(0., 3.);
            let horizon =
                Vec3::new(0.75, 0.855, 0.912).lerp(Vec3::new(0.99, 0.61, 0.40), dusk / 512.);
            let zenith =
                Vec3::new(0.17, 0.456, 0.691).lerp(Vec3::new(0.19, 0.22, 0.44), dusk / 512.);
            for j in 0..16 {
                let t = j as f32 / 15.;
                let gradient = 1. - (-t * t * 3.1 / density.max(0.5)).exp();
                let color = horizon
                    .lerp(zenith, gradient)
                    .lerp(Vec3::new(0.65, 0.72, 0.79), cover / 256. * 0.68);
                let transmission = (-t * t * 2400. * density * (0.00029 + 0.00016 * aerosol)).exp();
                self.data[4 + j] = color.extend(transmission);
            }
        }
        &self.data
    }
}
#[test]
fn rejects_partial_profile() {
    let mut style = Style::CLASSIC;
    assert!(style.decode("ARQ-light-1 1 11 22").is_none());
    assert_eq!(style, Style::CLASSIC);
    style
        .decode("ARQ-light-1 2 110 90 75 0 100 100 95 120")
        .unwrap();
    assert_eq!(style.controls[7], 120);
}
#[test]
fn transmission_is_monotone_and_reproducible() {
    let mut a = Atmosphere::default();
    let mut s = Style::CLASSIC;
    s.preset = 1;
    let e = [Vec4::ZERO; 30];
    let first = *a.update(s, 255, &e, 12., Vec3::Y);
    assert!(first[4..20].windows(2).all(|w| w[0].w > w[1].w));
    a.update(s, 255, &e, 700., Vec3::Y);
    assert_eq!(&first, a.update(s, 255, &e, 12., Vec3::Y));
}
