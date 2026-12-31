use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::Path,
};
struct Sound {
    samples: Vec<[i16; 2]>,
}
type Owner = crate::ecs::Entity;
pub(crate) type Sources = Vec<(Owner, Vec<(String, f32, f32, f32)>)>;
pub(crate) fn sources(views: &[crate::motion::ActorView]) -> Sources {
    views.iter().map(|v| (v.source, v.sounds.clone())).collect()
}
struct Voice {
    owner: Option<Owner>,
    key: String,
    frame: f64,
    rate: f64,
    level: [f32; 2],
}
#[derive(Default)]
pub(crate) struct Bank {
    data: HashMap<String, Sound>,
    counts: HashMap<String, usize>,
    next: HashMap<(Option<Owner>, String), usize>,
    voices: Vec<Voice>,
    loops: Vec<(String, [f32; 2], [f32; 2])>,
    position: usize,
}
fn number(f: &mut Cursor<Vec<u8>>) -> Option<usize> {
    let mut a = [0; 4];
    f.read_exact(&mut a).ok()?;
    Some(u32::from_le_bytes(a) as usize)
}
fn bytes(f: &mut Cursor<Vec<u8>>) -> Option<Vec<u8>> {
    let n = number(f)?;
    if n > f.get_ref().len() {
        return None;
    }
    let mut b = vec![0; n];
    f.read_exact(&mut b).ok()?;
    Some(b)
}
impl Bank {
    pub fn open(path: &Path) -> Option<Self> {
        let mut f = Cursor::new(std::fs::read(path.join("walker/steps.bin")).ok()?);
        let mut result = Self::default();
        while let Some(label) = bytes(&mut f) {
            let name = String::from_utf8(label).ok()?;
            let rate = number(&mut f)?;
            let stereo = number(&mut f)? != 0;
            let pcm = bytes(&mut f)?;
            if rate != 24000 {
                continue;
            }
            let samples = pcm
                .chunks_exact(if stereo { 4 } else { 2 })
                .map(|s| {
                    [
                        i16::from_le_bytes([s[0], s[1]]),
                        i16::from_le_bytes([s[s.len() - 2], s[s.len() - 1]]),
                    ]
                })
                .collect::<Vec<_>>();
            if samples.is_empty() {
                continue;
            }
            let group = name.trim_end_matches(|c: char| c.is_ascii_digit());
            if group.len() != name.len() {
                *result.counts.entry(group.into()).or_default() += 1;
            }
            result.data.insert(name, Sound { samples });
        }
        for name in ["day", "night"] {
            if let Ok(pcm) = std::fs::read(path.join(format!("walker/{name}.pcm"))) {
                let samples = pcm
                    .chunks_exact(4)
                    .map(|s| {
                        [
                            i16::from_le_bytes([s[0], s[1]]),
                            i16::from_le_bytes([s[2], s[3]]),
                        ]
                    })
                    .collect::<Vec<_>>();
                if !samples.is_empty() {
                    result.data.insert(name.into(), Sound { samples });
                }
            }
        }
        Some(result)
    }
    pub fn active(&self) -> usize {
        self.voices.len()
            + self
                .loops
                .iter()
                .filter(|l| l.1[0] > 0.0001 || l.1[1] > 0.0001)
                .count()
    }
    pub fn enqueue(&mut self, events: &[(String, f32, f32, f32)]) {
        self.play(None, events)
    }
    pub fn actors(&mut self, sources: &Sources) {
        self.next
            .retain(|(owner, _), _| owner.is_none_or(|id| sources.iter().any(|(i, _)| *i == id)));
        self.voices.retain(|v| {
            v.owner
                .is_none_or(|id| sources.iter().any(|(i, _)| *i == id))
        });
        for (id, events) in sources {
            self.play(Some(*id), events);
        }
    }
    fn play(&mut self, owner: Option<Owner>, events: &[(String, f32, f32, f32)]) {
        for (name, g, pan, pitch) in events {
            let volume = [g * (1. - pan).min(1.), g * (1. + pan).min(1.)];
            if let Some(key) = name.strip_prefix('@') {
                if owner.is_some() || !self.data.contains_key(key) {
                    continue;
                }
                if let Some(v) = self.loops.iter_mut().find(|x| x.0 == key) {
                    v.2 = volume;
                } else {
                    self.loops.push((key.into(), [0.; 2], volume));
                }
                continue;
            }
            let mut key = name.clone();
            if let Some(n) = self.counts.get(name) {
                let idx = self.next.entry((owner, name.clone())).or_default();
                key = format!("{}{}", name, *idx % *n);
                *idx += 1;
            }
            if !self.data.contains_key(&key) {
                continue;
            }
            if self.voices.len() == 24 && owner.is_none() {
                if let Some(i) = self.voices.iter().position(|v| v.owner.is_some()) {
                    self.voices.remove(i);
                }
            }
            if self.voices.len() < 24 {
                self.voices.push(Voice {
                    owner,
                    key,
                    frame: 0.,
                    rate: pitch.clamp(0.25, 4.) as f64,
                    level: volume,
                });
            }
        }
    }
    pub fn mix(&mut self, out: &mut [i16], amp: f32, music: f32, ambient: f32) {
        for (name, now, to) in &mut self.loops {
            let clip = &self.data[name].samples;
            let is_music = matches!(name.as_str(), "day" | "night");
            let vol = if is_music { music } else { ambient };
            for (i, pair) in out.chunks_exact_mut(2).enumerate() {
                let s = clip[(self.position + i) % clip.len()];
                for c in 0..2 {
                    now[c] += (to[c] - now[c]) * if is_music { 0.000018 } else { 0.00015 };
                    pair[c] = (pair[c] as f32 + s[c] as f32 * now[c] * vol) as i16;
                }
            }
        }
        self.position += out.len() / 2;
        self.voices.retain_mut(|v| {
            let data = &self.data[&v.key].samples;
            for pair in out.chunks_exact_mut(2) {
                let i = v.frame as usize;
                if i >= data.len() {
                    break;
                }
                let a = data[i];
                let b = data[(i + 1).min(data.len() - 1)];
                for c in 0..2 {
                    let s = a[c] as f32 + (b[c] as f32 - a[c] as f32) * v.frame.fract() as f32;
                    pair[c] = (pair[c] as f32 + s * v.level[c] * amp) as i16;
                }
                v.frame += v.rate;
            }
            v.frame < data.len() as f64
        });
    }
}

#[cfg(test)]
#[test]
fn retiring_an_actor_releases_only_its_voices_and_step_sequence() {
    let mut world = crate::ecs::World::new();
    let actor = world.spawn_empty().id();
    let mut bank = Bank::default();
    for i in 0..2 {
        bank.data.insert(
            format!("step{i}"),
            Sound {
                samples: vec![[1, 1]],
            },
        );
    }
    bank.counts.insert("step".into(), 2);
    let steps = vec![("step".into(), 1., 0., 1.)];
    bank.enqueue(&steps);
    bank.actors(&vec![(actor, steps.clone())]);
    assert_eq!(bank.voices[1].key, "step0");
    bank.actors(&vec![]);
    bank.enqueue(&steps);
    assert_eq!(bank.next.len(), 1);
    assert_eq!(bank.voices.len(), 2);
    assert!(bank.voices.iter().all(|v| v.owner.is_none()));
    assert_eq!(bank.voices[1].key, "step1");
}
