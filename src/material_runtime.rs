//! Optional, cooked colour-pass overrides. Same trust boundary as shipped SPIR-V.
//! The checksum detects stale/partial builds, not malicious input.
use super::{build_pipeline, vk, Device, HashMap, Image};
use std::{fs, io::Read, path::Path};

pub struct Material {
    stage: String,
    signature: u32,
    pub params: [f32; 4],
    pub maps: [Option<usize>; 12],
    fragment: Vec<u32>,
}

fn hash(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2166136261, |h, b| {
        (h ^ u32::from(*b)).wrapping_mul(16777619)
    })
}
fn word(reader: &mut &[u8]) -> Option<u32> {
    let mut b = [0; 4];
    reader.read_exact(&mut b).ok()?;
    Some(u32::from_le_bytes(b))
}
fn decode(mut data: &[u8]) -> Option<HashMap<usize, Material>> {
    if word(&mut data)? != u32::from_le_bytes(*b"ARQM")
        || word(&mut data)? != 1
        || word(&mut data)? != hash(data)
    {
        return None;
    }
    let count = word(&mut data)?;
    if count > 4096 {
        return None;
    }
    let mut out = HashMap::new();
    for _ in 0..count {
        let slot = word(&mut data)? as usize;
        let size = word(&mut data)? as usize;
        let stage = std::str::from_utf8(data.get(..size)?).ok()?.to_owned();
        if !matches!(
            stage.as_str(),
            "ground" | "lawn" | "fargrass" | "finegrass" | "water" | "wood"
        ) {
            return None;
        }
        data = &data[size..];
        let signature = word(&mut data)?;
        let mut params = [0.; 4];
        for (i, p) in params.iter_mut().enumerate() {
            *p = f32::from_bits(word(&mut data)?);
            if !(0.0..=if i == 3 { 2.0 } else { 1.0 }).contains(p) {
                return None;
            }
        }
        let mut maps = [None; 12];
        for (i, m) in maps.iter_mut().enumerate() {
            let id = word(&mut data)?;
            if id != u32::MAX {
                if i == 3 && matches!(stage.as_str(), "ground" | "lawn" | "finegrass" | "fargrass")
                {
                    return None;
                }
                *m = Some(id as usize);
            }
        }
        let n = word(&mut data)? as usize;
        if !(20..=8388608).contains(&n) || n % 4 != 0 {
            return None;
        }
        let fragment = ash::util::read_spv(&mut std::io::Cursor::new(data.get(..n)?)).ok()?;
        data = &data[n..];
        if out
            .insert(
                slot,
                Material {
                    stage,
                    signature,
                    params,
                    maps,
                    fragment,
                },
            )
            .is_some()
        {
            return None;
        }
    }
    data.is_empty().then_some(out)
}
pub fn load(content: &Path) -> HashMap<usize, Material> {
    let file = content.join("materials.bin");
    if !file.exists() {
        return HashMap::new();
    }
    fs::File::open(file)
        .ok()
        .and_then(|f| {
            let mut data = Vec::new();
            f.take(64 * 1024 * 1024).read_to_end(&mut data).ok()?;
            decode(&data)
        })
        .unwrap_or_else(|| {
            eprintln!("Invalid materials.bin, using original surfaces");
            HashMap::new()
        })
}

impl Material {
    pub unsafe fn pipeline(
        &self,
        dir: &Path,
        d: &Device,
        layout: vk::PipelineLayout,
        name: &str,
        equal: bool,
        indirect: bool,
        record: &[u8],
        textures: &[Image],
    ) -> Option<vk::Pipeline> {
        if self.stage != name {
            return None;
        }
        for (i, m) in self.maps.iter().enumerate() {
            if let Some(id) = m {
                let mut src = &record[32 + 2048 + 8 * i..];
                if textures.get(*id)?.layers != 1
                    || textures.get(word(&mut src)? as usize)?.layers != 1
                    || word(&mut src)? >= 8
                {
                    return None;
                }
            }
        }
        let v = fs::read(dir.join(format!("{name}.v.spv"))).ok()?;
        let f = fs::read(dir.join(format!("{name}.f.spv"))).ok()?;
        if self.signature != hash(record) ^ hash(&v) ^ hash(&f) {
            return None;
        }
        let vs = ash::util::read_spv(&mut std::io::Cursor::new(v)).ok()?;
        let pass = if equal && name == "wood" {
            "wood_equal"
        } else {
            name
        };
        build_pipeline(
            dir,
            d,
            layout,
            pass,
            false,
            indirect,
            Some(&[vs, self.fragment.clone()]),
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pack(body: &[u8]) -> Vec<u8> {
        [
            b"ARQM".as_slice(),
            &1u32.to_le_bytes(),
            &hash(body).to_le_bytes(),
            body,
        ]
        .concat()
    }
    #[test]
    fn rejects_damaged_or_incompatible_materials() {
        let mut empty = pack(&[0; 4]);
        assert!(decode(&empty).unwrap().is_empty());
        empty[4] = 2;
        assert!(decode(&empty).is_none());
        let mut body = vec![1, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0];
        body.extend(b"ground");
        body.extend([0; 20]);
        body.extend([255; 48]);
        body.extend(20u32.to_le_bytes());
        body.extend(0x07230203u32.to_le_bytes());
        body.extend([0; 16]);
        let mut file = pack(&body);
        assert!(decode(&file).is_some());
        for i in 0..file.len() {
            assert!(decode(&file[..i]).is_none());
        }
        file[45] ^= 1;
        assert!(decode(&file).is_none());
        body[50] = 0;
        assert!(decode(&pack(&body)).is_none());
    }
}
