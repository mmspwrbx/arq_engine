#![allow(unused_mut, unused_parens)]
use super::*;
impl<B: Biome> World<B> {
    pub fn axis(&self, z: f32, branch: f32) -> f32 {
        let mut x = branch * B::WATER.basin + 124.;
        let mut old_bank =
            33. * f32::sin(0.017 * z + branch) + 27. * self.atlas.get_noise_2d(x, z * 2.);
        let mut meander_weight = smoothstep(121., 434., f32::abs(z) + f32::abs(branch) * 520.);
        let mut trough = self.atlas.get_noise_2d(x - 742., z * 0.48);
        let mut meander = self.atlas.get_noise_2d(x + 211., z * 1.35 + trough * 183.);
        let mut braid = f32::sin(z * 0.021 + meander * 2.7 + branch) * 22.;
        return x
            + mix(
                old_bank,
                104. * trough + 53. * meander + braid,
                meander_weight,
            )
            + 6. * self.noise.get_noise_2d(x, z * 0.6);
    }
    pub fn shoreline(&self, cx: f32, cz: f32, dx: f32, dz: f32, radius: f32) -> f32 {
        let mut distance = f32::sqrt(dx * dx + dz * dz);
        let mut t = distance / radius;
        if t < 0.24 || t > 2.2 {
            return distance - radius;
        }
        let mut u = dx / distance;
        let mut v = dz / distance;
        let mut x = cx + u * 52.;
        let mut z = cz + v * 52.;
        let mut left = self.noise.get_noise_2d(x - 6. * v, z + 6. * u);
        let mut right = self.noise.get_noise_2d(x + 6. * v, z - 6. * u);
        let mut bays = 0.46 * self.noise.get_noise_2d(x, z) + 0.27 * (left + right);
        let mut notch = self.noise.get_noise_2d(cx + v * 116. + 507., cz - u * 116.);
        let mut shift = f32::clamp(
            0.62 * bays + 0.068 * notch * smoothstep(8., 26., radius),
            -0.42,
            0.43,
        );
        let mut weight = smoothstep(0.24, 0.57, t) * (1. - smoothstep(1.44, 2.2, t));
        let mut delta = distance - radius * (1. + shift * weight);
        return delta / f32::sqrt(1. + 3. * (left - right) * (left - right) * weight);
    }
    pub fn confluence(&self, a: f32, b: f32, width_m: f32) -> f32 {
        let mut overlap = f32::max(0., width_m - f32::abs(a - b));
        return f32::min(a, b) - 0.25 * overlap * overlap / width_m;
    }
    pub fn sea(&self, x: f32, z: f32) -> f32 {
        let mut dx = wrapf(x - 124., -B::WATER.basin, B::WATER.basin);
        let mut dz = wrapf(z - 1180., -B::WATER.period * 0.5, B::WATER.period * 0.5);
        if f32::abs(dz) > 595. || f32::abs(dx) > 960. {
            return 10000.;
        }
        let mut distance = Vec2::new(dx * 0.55, dz).length();
        let mut shelter = 1. - smoothstep(412., 525., distance);
        let mut bays = self.atlas.get_noise_2d(x * 1.6, z * 1.6) * 127.
            + self.noise.get_noise_2d(x * 0.52, z * 0.52) * 33.;
        return distance - 381. + bays * shelter + self.noise.get_noise_2d(x, z) * 11.;
    }
    pub fn terminal_lake(&self, x: f32, z: f32, branch: f32) -> f32 {
        if branch % 2. == 0. {
            return 10000.;
        }
        let mut dz = wrapf(z - 1180., -B::WATER.period * 0.5, B::WATER.period * 0.5);
        if f32::abs(dz) > 320. {
            return 10000.;
        }
        let mut middle = self.axis(z - dz, branch);
        let mut dx = x - middle;
        let mut radius = 93. + 34. * self.atlas.get_noise_2d(middle, z - dz);
        let mut tilt = 0.52 * self.noise.get_noise_2d(middle, z - dz);
        return self.shoreline(middle, z - dz, dx + dz * tilt, dz * 0.84, radius)
            + self.noise.get_noise_2d(x * 0.7, z * 0.7) * 4.;
    }
    pub fn width(&self, z: f32, branch: f32) -> f32 {
        let mut x = branch * B::WATER.basin + 124.;
        let mut size = 7.6 + 4. * self.atlas.get_noise_2d(x - 1300., z * 3.);
        let mut valley = self.atlas.get_noise_2d(x - 742., z * 0.48);
        let mut pinch = smoothstep(0.15, 0.71, f32::abs(valley));
        size += smoothstep(124., 435., f32::abs(z) + f32::abs(branch) * 780.)
            * (13. + 9. * self.atlas.get_noise_2d(x, z) - 10. * pinch);
        size = f32::max(4.5, size);
        if f32::abs(wrapf(
            z - 1180.,
            -B::WATER.period * 0.5,
            B::WATER.period * 0.5,
        )) < 600.
        {
            size += 25. * (1. - smoothstep(-50., 165., self.sea(self.axis(z, branch), z)));
        }
        return size;
    }
    pub fn feeder_axis(&self, u: f32, column: f32, row: f32) -> f32 {
        let mut x = f32::min(-48., u) + column * B::WATER.basin;
        let mut z = self.feeder_z(row);
        let mut bend = self.atlas.get_noise_2d(x * 0.91, z) * 54.
            + f32::sin(0.043 * x) * 7.
            + self.noise.get_noise_2d(x, z) * 2.;
        let mut fall_x = B::WATER.lip + column * B::WATER.basin;
        let mut spill =
            self.atlas.get_noise_2d(fall_x * 0.91, z) * 54. + f32::sin(0.043 * fall_x) * 7.;
        // Keep the main current opposite the walk-in shelf until it clears the pool.
        let reach = u - B::WATER.lip;
        if self.geography.preset.revision >= 4
            && reach > 0.
            && self.geography.preset.latitude(z) > 0.75
        {
            return z + mix(spill, bend, smoothstep(38., 99., reach));
        }
        return z + mix(spill, bend, smoothstep(5., 40., reach.abs()));
    }
    pub fn rock_level(&self, u: f32) -> f32 {
        return 23. * (1. - smoothstep(B::WATER.source - 8., B::WATER.lip + 8., u))
            + 11. * (1. - smoothstep(B::WATER.lip, B::WATER.lip + 1., u))
            + 10. * (1. - smoothstep(-160., -52., u));
    }
    pub fn level(&self, u: f32) -> f32 {
        if u < B::WATER.lip || u > B::WATER.lip + B::WATER.throw {
            return self.rock_level(u);
        }
        let mut t = (u - B::WATER.lip) / B::WATER.throw;
        return self.rock_level(B::WATER.lip) * (1. - t * t)
            + self.rock_level(B::WATER.lip + B::WATER.throw) * t * t;
    }
    pub fn lip_shift(&self, v: f32) -> f32 {
        return 1.86 * smoothstep(0.35, 3.8, v) - 1.12 * smoothstep(0.7, 3.2, -v);
    }
    pub fn ledge(&self, u: f32, v: f32) -> f32 {
        if f32::abs(u - B::WATER.lip) > 14. {
            return u;
        }
        let mut skew = self.lip_shift(v);
        return u - skew * (1. - smoothstep(4., 14., f32::abs(u - B::WATER.lip)));
    }
    // Offset successive lips across the width, with zero displacement on
    // the centreline. Retain the original plunge and its collision profile.
    fn water_station(&self, u: f32, v: f32, row: f32) -> f32 {
        let reach = (u - B::WATER.lip).abs();
        if self.geography.preset.revision < 4
            || reach <= 14.
            || self.geography.preset.latitude(self.feeder_z(row)) <= 0.75
        {
            return self.ledge(u, v);
        }
        let skew = (0.53 * v).sin() * (0.157 * u).cos() + 0.58 * (0.17 * v * v).sin();
        u + 1.41 * skew * smoothstep(14., 26., reach) * (1. - smoothstep(6., 14., v.abs()))
    }
    // Ease the upper reach into short shelves. Interpolate only between
    // monotone profiles, so no terrace can send the river uphill.
    fn terrace(&self, u: f32, row: f32, col: f32) -> f32 {
        let h = self.level(u);
        let cfg = self.geography.preset;
        if cfg.revision >= 4 {
            let weight = smoothstep(0.35, 0.9, cfg.latitude(self.feeder_z(row)));
            if weight == 0. || h <= 0. {
                return h;
            }
            // Fit stepped reaches between fixed source, plunge and outlet levels.
            // One monotone function serves water geometry, current and foam.
            let k = hash(col as i32, self.seed ^ 717, row as i32);
            let bias = (k % 101) as f32 * 0.028 - 1.4;
            let stair = |a: f32, b: f32| smoothstep(a, b, h);
            let stepped = if h > 22. && h < 44. {
                let pair = if k & 256 == 0 {
                    7. * stair(28.8 + bias, 29.46 + bias)
                } else {
                    2.5 * stair(27.5 + bias, 27.91 + bias) + 4.5 * stair(29.4 + bias, 29.98 + bias)
                };
                22. + 2. * stair(22.65, 22.89)
                    + 3. * stair(23.85, 24.15)
                    + pair
                    + 6. * stair(36. - bias, 36.8 - bias)
                    + 4. * stair(41., 41.55)
            } else if h < 10. {
                if k & 128 == 0 {
                    4. * stair(1.65, 2.05) + 6. * stair(6. + bias, 6.46 + bias)
                } else {
                    3. * stair(0.6, 1.05)
                        + 4. * stair(4.4 + bias, 4.91 + bias)
                        + 3. * stair(8.1, 8.52)
                }
            } else {
                h
            };
            return mix(h, stepped, weight * 0.94);
        }
        if cfg.revision < 3 || u >= B::WATER.lip || !(30.0..42.0).contains(&h) {
            return h;
        }
        let mix = smoothstep(0.35, 0.9, cfg.latitude(self.feeder_z(row)));
        let base = (h * 0.5).floor() * 2.;
        h + mix * (base + 2. * smoothstep(0., 0.52, h - base) - h)
    }
    /// Speed in the horizontal plane (metres/second) and whitewater fraction.
    pub fn current(&self, x: f32, z: f32) -> (Vec2, f32) {
        let col = ((x - 124.) / B::WATER.basin).round();
        let axis = self.axis(z, col);
        let width = self.width(z, col);
        let delta = (x - axis).abs();
        let mut velocity = Vec2::ZERO;
        let mut foam = 0f32;
        if delta < width + 3. {
            let tangent =
                Vec2::new(self.axis(z + 1., col) - self.axis(z - 1., col), 2.).normalize();
            let core = 1. - smoothstep(0.26, 1.08, delta / width);
            let rate = (1.37 + self.noise.get_noise_2d(axis, z * 0.41) * 1.13 + 5. / width)
                .clamp(0.48, 2.88);
            let half = B::WATER.period * 0.5;
            let drain = wrapf(z + 600., -half, half);
            let direction = (drain / 37.).tanh() * smoothstep(0., 95., half - drain.abs());
            velocity = tangent
                * direction
                * rate
                * (0.11 + 0.89 * core)
                * smoothstep(-90., 12., self.sea(x, z));
            foam = core * smoothstep(1.64, 2.66, velocity.length()) * 0.42;
        }
        let c = self.channel(x, z);
        if c.y < 3. {
            let u = c.z;
            let branch = ((x - u) / B::WATER.basin).round();
            let row = self.feeder_row(z);
            let tangent = Vec2::new(
                2.,
                self.feeder_axis(u + 1., branch, row) - self.feeder_axis(u - 1., branch, row),
            )
            .normalize();
            let profile = self.water_station(u, c.w, row);
            let grade =
                self.terrace(profile - 1., row, branch) - self.terrace(profile + 1., row, branch);
            let d = (u - B::WATER.pond).abs();
            let lake = (1. - smoothstep(8., 32., d))
                .max((1. - smoothstep(30., 36., d)) * smoothstep(3., 8., c.w.abs()));
            let core = 1. - smoothstep(-2., 1.4, c.y);
            let lip = B::WATER.lip;
            let end = lip + B::WATER.throw;
            let torrent =
                smoothstep(lip - 3., lip + 1., profile) * (1. - smoothstep(end, end + 5., profile));
            let rate = (0.91 + grade * 5.4 + torrent * 1.85).clamp(0.4, 4.2)
                * smoothstep(B::WATER.source - 3., B::WATER.source + 9., u)
                * (1. - 0.91 * lake)
                * core;
            let t = if u < -52. {
                1.
            } else {
                1. - smoothstep(-width * 0.85, 0., x - axis)
            };
            velocity = velocity.lerp(tangent * rate, t);
            foam = foam.max(torrent.max(smoothstep(1.6, 3.8, rate) * 0.66) * core);
        }
        (velocity, foam)
    }
    pub fn channel(&self, x: f32, z: f32) -> Vec4 {
        let mut row = self.feeder_row(z);
        if f32::abs(z - self.feeder_z(row)) > 176. {
            return DRY;
        }
        let mut col = f32::round((x + 120.) / B::WATER.basin);
        let mut u = x - col * B::WATER.basin;
        if u < B::WATER.source - 142. || u > 284. {
            return DRY;
        }
        let mut center = self.feeder_axis(u, col, row);
        let mut v = z - center;
        if f32::abs(v) > 78.
            && f32::abs(u - B::WATER.pond) > 90.
            && f32::abs(u - B::WATER.source + 34.) > 102.
        {
            return DRY;
        }
        let mut end = self.axis(center, col) - col * B::WATER.basin;
        let mut radius = f32::max(
            1.34,
            1.58 + 2.6 * smoothstep(-412., -281., u) + 0.79 * self.noise.get_noise_2d(x, center),
        );
        let cascades = self.geography.preset.revision >= 4
            && self.geography.preset.latitude(self.feeder_z(row)) > 0.75;
        if cascades {
            let ripple = self.atlas.get_noise_2d(x * 2.8, center);
            let broad = smoothstep(B::WATER.source, -370., u) * (1. - smoothstep(-85., -50., u));
            radius += broad * (1.65 + 1.32 * ripple + 1.1 * (0.117 * u).sin());
        }
        radius += 2.5 * smoothstep(-128., -44., u);
        let mut bank = f32::max(f32::abs(v) - radius, f32::max(B::WATER.source - u, u - end));
        if f32::abs(u - B::WATER.source + 34.) < 108. {
            let mut spring = self.feeder_axis(B::WATER.source, col, row);
            let mut inlet = self.shoreline(
                B::WATER.source + col * B::WATER.basin,
                spring,
                (u - B::WATER.source) * 0.85,
                z - spring,
                9.,
            );
            bank = self.confluence(bank, inlet, 4.);
            let mut cx = B::WATER.source - 34. + col * B::WATER.basin;
            let mut span = 24. + 6. * self.atlas.get_noise_2d(cx, spring);
            let mut upper = self.shoreline(
                cx,
                spring,
                (x - cx) * 0.81,
                z - spring + 0.18 * (x - cx),
                span,
            );
            bank = self.confluence(bank, f32::max(upper, u - B::WATER.source + 8.), 8.);
        }
        if f32::abs(u - B::WATER.pond) < 92. {
            let mut cx = B::WATER.pond + col * B::WATER.basin;
            let mut cz = self.feeder_axis(B::WATER.pond, col, row);
            let mut along = u - B::WATER.pond;
            let mut bend = 0.64 * self.noise.get_noise_2d(cx, cz);
            let mut span = 19.5 + 4.8 * self.atlas.get_noise_2d(cx, cz);
            let mut taper = 0.79 + 0.26 * smoothstep(20., 34., f32::abs(along));
            let mut pond = self.shoreline(cx, cz, along * taper, z - cz + along * bend, span);
            bank = self.confluence(bank, pond, 7.5);
        }
        if f32::abs(u - B::WATER.lip - 7.) < 25. {
            let mut plunge = self.shoreline(
                B::WATER.lip + 7. + col * B::WATER.basin,
                self.feeder_axis(B::WATER.lip, col, row),
                (u - B::WATER.lip - 7.) * 0.88,
                v,
                6.5,
            );
            bank = self.confluence(bank, plunge, 2.6);
        }
        let mut lift = 0.;
        if (u - B::WATER.lip).abs() < 70. && v.abs() < 75. {
            if let Some(site) = self.basin_near(Vec2::new(x, z), 70.) {
                let q = site.local(Vec2::new(x, z));
                // Follow the upstream grade to avoid a secondary uphill reach.
                let at = self.water_station(u, v, row);
                let crest = site.lip.y - self.level(B::WATER.lip);
                let gradient = |u| {
                    if self.geography.preset.revision >= 4 {
                        self.terrace(u, row, col)
                    } else {
                        self.level(u)
                    }
                };
                let rise = (gradient(B::WATER.lip - 68.) - self.level(B::WATER.lip)).max(0.);
                lift = (crest
                    - (gradient(at) - self.level(B::WATER.lip)).max(0.) * crest
                        / rise.max(crest + 0.01))
                .max(0.)
                    * (1. - smoothstep(B::WATER.lip, B::WATER.lip + B::WATER.throw, at));
                if q.x > 2. {
                    let mut outline = site.rim(q);
                    if cascades {
                        let shape = site.shape();
                        let bay = match shape {
                            1 => Vec2::new(0.83, -0.85),
                            2 => Vec2::new(1.38, -0.64),
                            _ => Vec2::new(1., -0.43),
                        };
                        let offset = q - bay * Vec2::new(site.length, site.width);
                        outline = self.confluence(outline, offset.length() - site.width * 0.58, 3.);
                    }
                    let edge = outline + self.noise.get_noise_2d(x * 1.35, z * 1.35) * 1.6;
                    let wet = self.confluence(bank, edge, 4.);
                    let terrace =
                        Vec2::new(q.x - site.length - 8., (q.y - site.width - 5.).min(0.)).length();
                    let wet = wet.max((9. - terrace) * 0.55);
                    bank = mix(
                        bank,
                        wet,
                        smoothstep(2., 8., q.x)
                            * (1. - smoothstep(46., 68., q.abs().max_element())),
                    );
                }
            }
        }
        if bank > 47. {
            return DRY;
        }
        return Vec4::new(
            (self.terrace(self.water_station(u, v, row), row, col) + lift)
                * (1. - smoothstep(3., 29., bank)),
            bank,
            u,
            v,
        );
    }
    pub fn carve(&self, c: Vec4, y: f32, grit: f32) -> f32 {
        if c.y >= 47. {
            return y;
        }
        let mut u = c.z;
        let mut depth = 0.37 + 0.29 * smoothstep(-393., -285., u) + 0.16 * grit;
        depth += 1.84 * (1. - smoothstep(5., 25., f32::abs(u - B::WATER.pond)))
            + 0.86 * (1. - smoothstep(0., 9., f32::abs(u - B::WATER.source)));
        depth += 1.32 * (1. - smoothstep(1., 8., f32::abs(u - B::WATER.lip - 6.)));
        let mut upper = 1. - smoothstep(B::WATER.source - 26., B::WATER.source, u);
        depth += upper * (5.2 + grit);
        let mut bed = f32::max(c.y * mix(0.51, 0.28 + 0.16 * grit, upper), -depth);
        let mut rock_u = self.ledge(u, c.w);
        let mut drop = if f32::abs(u - B::WATER.lip) <= 4. {
            self.rock_level(rock_u) - self.rock_level(rock_u + 0.92)
        } else {
            0.
        };
        bed -= drop * (1. - smoothstep(-1., 1., c.y));
        let mut bank = smoothstep(0.35, 11., c.y);
        let mut cut = rock_u + bank * (5.2 * f32::sin(c.w * 0.51) + 3.6 * grit);
        let mut valley =
            self.rock_level(cut) + bed + bank * grit * 2.7 + upper * bank * (5. + grit * 4.);
        let delta = c.x - self.level(rock_u);
        // Keep submerged shelves below the matching water surface, including
        // lowered steps. Do not copy the dry bank's water attenuation into land.
        let uplift = if self.geography.preset.revision >= 4 {
            delta.max(0.) + delta.min(0.) * (1. - smoothstep(1., 3., c.y))
        } else {
            delta.max(0.)
        };
        valley += uplift;
        let mut stone = self.rock_level(rock_u) + uplift;
        valley = f32::max(f32::min(c.x, stone) + f32::min(0., bed), valley);
        if f32::abs(u - B::WATER.lip) < 10. {
            valley = f32::max(valley, c.x + bed - 12. * (1. - smoothstep(-1.55, 0.0, c.y)));
        }
        if u > -52. {
            valley = f32::min(y, valley);
        }
        return mix(valley, y, smoothstep(6., 47., c.y));
    }
    pub fn basin_distance(&self, x: f32, z: f32, pond: bool) -> f32 {
        let mut row = f32::round(z / B::WATER.period);
        if f32::abs(z - row * B::WATER.period - (if pond { -314. } else { 319. })) > 230. {
            return 10000.;
        }
        let mut origin = self.backwater(f32::round((x - 124.) / B::WATER.basin), row, pond);
        let mut dx = x - origin.x;
        let mut dz = z - origin.y;
        if f32::abs(dx) > 150. || f32::abs(dz) > 130. {
            return 10000.;
        }
        if pond {
            return self.shoreline(
                origin.x,
                origin.y,
                dx + 0.23 * dz,
                dz * 0.81,
                15. + 6. * self.atlas.get_noise_2d(origin.x, origin.y),
            );
        }
        return Vec2::new(dx + 0.24 * dz, dz * 0.71).length() - 48.
            + self.noise.get_noise_2d(x * 0.61, z * 0.61) * 21.;
    }
    pub fn fen_weight(&self, x: f32, z: f32) -> f32 {
        return 1. - smoothstep(-2., 17., self.basin_distance(x, z, false));
    }
    pub fn water_dist(&self, x: f32, z: f32) -> Vec2 {
        let mut branch = f32::round((x - 124.) / B::WATER.basin);
        let mut river = f32::abs(x - self.axis(z, branch)) - self.width(z, branch);
        let mut lake = B::local_lake(self, x, z);
        let mut terminal = self.terminal_lake(x, z, branch);
        if f32::abs(terminal) < 14. && f32::abs(river) < 14. {
            terminal -= 5.
                * (1. - smoothstep(0., 14., f32::abs(terminal)))
                * (1. - smoothstep(0., 14., f32::abs(river)));
        }
        lake = f32::min(lake, terminal);
        let mut other = 10000.;
        if river < 354. {
            let mut cut = self.atlas.get_noise_2d(x * 0.84 + 1000., z * 1.14);
            let mut belt = f32::abs(river - 121. - cut * 92.);
            other = f32::max(belt - 34. - cut * 31., (0.34 - cut) * 182.)
                + 4. * self.noise.get_noise_2d(x, z);
            other = f32::max(other, f32::max(26. - river, river - 211.));
            other = f32::max(
                other,
                310. - Vec2::new(x, z).distance(self.region.lowland()),
            );
        }
        return Vec2::new(
            river,
            f32::min(lake, f32::max(other, 218. - f32::sqrt(x * x + z * z))),
        );
    }
    pub fn sample_at(&self, x: f32, z: f32) -> Vec4 {
        return self.sample_channel(x, z, self.channel(x, z));
    }
    pub fn sample_channel(&self, x: f32, z: f32, channel: Vec4) -> Vec4 {
        let mut r = f32::sqrt(x * x + z * z);
        let mut weather = B::climate(self, x, z);
        let mut dist = self.water_dist(x, z);
        let mut n = self.noise.get_noise_2d(x, z);
        let mut grit = self.detail.get_noise_2d(x, z);
        let mut plains = smoothstep(66., 166., r);
        let mut regional = self.atlas.get_noise_2d(x * 0.56, z * 0.56);
        let mut rolls = self.atlas.get_noise_2d(x * 1.43, z * 1.43);
        let mut peak = self.massif(x, z);
        let mut coast = self.sea(x, z);
        if peak > 0. {
            let mut runout = smoothstep(0., 285., f32::min(dist.x, coast));
            peak *= 0.24 + 0.76 * runout;
        }
        dist.y = f32::max(dist.y, peak * 2.15 - 18.);
        let mut pond = self.basin_distance(x, z, true);
        dist.y = f32::min(dist.y, f32::max(pond, peak * 2.15 - 18.));
        let mut bank = f32::min(coast, f32::min(dist.x, dist.y));
        let mut runoff = smoothstep(8., 186., f32::max(0., bank) + rolls * 27.);
        let mut basin = smoothstep(80., 354., dist.x);
        let mut meadow = self
            .atlas
            .get_noise_2d(x * 0.93 + rolls * 71., z * 1.48 + 321.);
        let mut spine = 1. - smoothstep(0.0, 0.56, f32::abs(meadow + 0.24 * regional));
        let mut bulk = weather.y * weather.y;
        let mut wheat = f32::max(0., -weather.z);
        let mut relief = smoothstep(4., 78., peak);
        let mut pasture =
            6. + 7. * runoff + 9. * basin + regional * 11. + rolls * 10. + meadow * 10.;
        let mut high_bank = bulk * (14. + basin * 24. + spine * 28.) * (0.46 + 0.54 * runoff);
        let mut hills = mix(
            6. + 7. * n + grit * 0.54,
            pasture + high_bank + 1.65 * n + 0.23 * grit,
            plains,
        );
        hills = mix(
            hills,
            12. + 17. * basin + 10. * regional + 9. * rolls + 0.85 * n + 0.18 * grit,
            wheat,
        );
        let mut terraces = Vec2::new(x, z) - self.region.lowland();
        hills += wheat
            * 16.
            * f32::exp(-f32::powf(
                (terraces.y + 0.38 * terraces.x + rolls * 15.) / 64.,
                2.,
            ));
        hills = f32::max(1.7 + 0.23 * n, mix(hills, 12. + 6. * rolls, relief)) + peak;
        let mut rim = smoothstep(7., 33., peak) * (1. - smoothstep(81., 126., peak));
        let mut damp = (1. - smoothstep(9., 61., bank)) * smoothstep(2., 11., bank);
        let mut moisture = 0.35 * regional + 0.47 * meadow + 0.21 * n + 0.32 * spine + 0.29 * damp;
        weather.z = mix(
            weather.z,
            0.28 + 0.72 * smoothstep(-0.28, 0.26, moisture),
            rim,
        );
        if weather.z > 0. {
            weather.z = f32::max(
                0.,
                weather.z
                    + plains
                        * (1. - rim)
                        * (0.26 * damp - 0.23 * (1. - runoff) + 0.20 * moisture)
                        * smoothstep(0.0, 0.13, weather.z),
            );
        }
        weather.z = f32::clamp(weather.z, -1., 1.);
        let mut pasture_edge = smoothstep(0.44, 0.94, bulk) * smoothstep(27., 52., hills);
        weather.z *= 1. - 0.94 * pasture_edge;
        weather.x *= 1. - 0.91 * rim;
        let mut shallows =
            1. - smoothstep(3., 11., f32::abs(fposmod(z + 51. + n * 2., 102.) - 51.));
        let mut bed = mix(-2.25, -0.28, shallows);
        let mut shelf = 1. - smoothstep(4., 10., f32::abs(fposmod(z + 29. + n, 102.) - 51.));
        bed = mix(bed, -0.72 + 0.16 * grit, shelf);
        let mut shore = f32::min(f32::max(dist.x * 0.32, bed), f32::max(-3., dist.y * 0.30));
        shore = f32::min(shore, f32::max(-8. + n, coast * 0.21));
        let mut valley = mix(
            f32::min(shore, 3.8 + 0.45 * n),
            f32::min(hills, 7. + n * 2.),
            smoothstep(6., 25., bank),
        );
        let mut y = mix(
            valley,
            hills,
            smoothstep(12., 55. + plains * 34. + f32::min(52., peak * 0.38), bank),
        );
        y = B::local_height(self, x, z, r, y);
        if y > 24. && (peak > 0. || bulk > 0.04) {
            let mut exposure = smoothstep(24., 51., y)
                * smoothstep(3., 16., channel.y)
                * f32::max(smoothstep(19., 94., peak), smoothstep(0.04, 0.4, bulk));
            let mut u = x + 0.34 * z + rolls * 14.;
            let mut v = z - 0.29 * x + regional * 23.;
            let mut joint = 1. + self.joints.get_noise_2d(u * 0.84, v * 1.22);
            let mut rib = 1. + self.joints.get_noise_2d(u * 2.35 + 72., v * 1.63);
            let mut fracture = 2.46 * f32::min(joint, 0.57) + 0.82 * f32::min(rib, 0.6) - 1.04;
            let mut strike = 0.19 * u - 0.131 * v + 4.4 * n + 3.1 * rolls;
            let mut layer = fposmod(y + strike, 9.7);
            let mut step = smoothstep(2.94, 6.17, layer) * 9.7 - layer;
            y += exposure * (fracture + 0.54 * step);
        }
        if pond < 24. && peak < 13. {
            let mut rim_wood = (1. - smoothstep(4., 24., pond)) * (1. - smoothstep(0., 13., peak));
            weather.z = mix(weather.z, 0.86, rim_wood);
            if pond < 5. {
                y = mix(
                    y,
                    f32::max(-2.2, pond * (0.16 + 0.095 * grit)),
                    rim_wood * (1. - smoothstep(0., 5., pond)) * smoothstep(1., 9., dist.x),
                );
            }
        }
        let mut fen = self.fen_weight(x, z);
        if fen > 0. {
            let mut peat = fen * smoothstep(-1., 9., dist.x) * (1. - smoothstep(1., 22., peak));
            let mut turf = f32::sin(0.44 * x + 0.16 * z + 4. * n + grit);
            let mut floor_y =
                f32::clamp(-0.076 + 0.62 * n + 0.44 * grit + 0.29 * turf, -0.61, 0.62);
            floor_y +=
                0.87 * smoothstep(0.35, 0.68, n + 0.24 * grit) * smoothstep(0.0, 0.32, floor_y);
            y = mix(y, floor_y, peat);
            weather.z = mix(
                weather.z,
                0.08 + 0.25 * smoothstep(0.22, 0.55, floor_y),
                peat,
            );
            weather.x *= 1. - peat;
        }
        y = B::finish_surface(self, x, z, self.carve(channel, y, grit));
        if let Some(site) = self.basin_near(Vec2::new(x, z), 62.) {
            let q = site.local(Vec2::new(x, z));
            let approach = 1. - smoothstep(4., 12., (q.x - site.length - 8.).abs());
            let access = approach
                * smoothstep(site.width - 6., site.width - 1., q.y)
                * (1. - smoothstep(site.width + 5., 56., q.y));
            let path = site.level + 0.51 + 0.08 * grit + (q.y - site.width - 2.).max(0.) * 0.17;
            y = mix(y, path, access);
        }
        #[cfg(feature = "editor")]
        if let Some(&[relief, _, _, biome]) = crate::editor::PROFILE.get() {
            y *= relief as f32 / 100.;
            match biome {
                1 => weather.x = 1.,
                2 => weather.x = 0.,
                3 => weather.y = 1.,
                _ => {}
            }
        }
        let mut alpine = f32::max(
            smoothstep(
                31. + 31. * plains + 12. * wheat + relief * (17. + meadow * 16.),
                85. + 37. * plains + 12. * wheat + relief * 16.,
                y,
            ),
            weather.y * 0.46 * smoothstep(4., 17., y) * (1. - 0.86 * plains),
        );
        if weather.z < 0. {
            weather.z *= smoothstep(1.7, 5., y) * (1. - smoothstep(0.0, 0.32, alpine));
        }
        return Vec4::new(y, weather.x * (1. - alpine), alpine, weather.z);
    }
    pub fn rockiness(&self, alpine: f32, up: f32) -> f32 {
        return f32::max(alpine + 0.88 * (1. - up), 1.58 * (1. - up));
    }
}
