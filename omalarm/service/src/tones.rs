// SPDX-License-Identifier: MIT
//! The alarm sounds, computed: there is no sound file that could be missing. A WAV file of the
//! user's own works as well.
use std::f32::consts::TAU;

pub const RATE: u32 = 48_000;
pub const NAMES: [(&str, &str); 4] = [("dawn", "Dawn"), ("bells", "Bells"), ("marimba", "Marimba"), ("beacon", "Beacon")];

/// One struck note, added into `out`: overtones as (ratio, strength, seconds until it has faded).
fn note(out: &mut [f32], at: f32, pitch: f32, level: f32, partials: &[(f32, f32, f32)]) {
    let first = (at * RATE as f32) as usize;
    for &(ratio, strength, fade) in partials {
        let step = TAU * pitch * ratio / RATE as f32;
        for i in 0..(fade * 5.0 * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.004).min(1.0);
            let end = out.len();
            // What rings on past the end comes in at the start, so the loop has no seam.
            out[(first + i) % end] += (step * i as f32).sin() * strength * level * attack * (-t / fade).exp();
        }
    }
}

fn melody(seconds: f32, notes: &[(f32, f32)], partials: &[(f32, f32, f32)]) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * RATE as f32) as usize];
    for &(at, pitch) in notes {
        note(&mut out, at, pitch, 0.5, partials);
    }
    out
}

/// A loop of 16-bit mono sound at `RATE`.
pub fn render(name: &str) -> Option<Vec<i16>> {
    let raw = match name {
        "dawn" => melody(6.0, &[(0.0, 523.25), (0.4, 659.26), (0.8, 783.99), (1.2, 1046.5), (2.4, 783.99), (2.8, 1046.5), (3.2, 1318.5)],
                         &[(1.0, 1.0, 0.55), (2.0, 0.35, 0.3), (3.0, 0.12, 0.15)]),
        "bells" => melody(5.0, &[(0.0, 880.0), (0.55, 698.46), (1.1, 783.99), (1.65, 523.25), (2.6, 880.0), (3.15, 1046.5)],
                          &[(1.0, 1.0, 0.7), (2.76, 0.5, 0.25), (5.4, 0.25, 0.1), (0.5, 0.3, 0.9)]),
        "marimba" => melody(3.2, &[(0.0, 587.33), (0.2, 739.99), (0.4, 880.0), (0.6, 739.99), (0.8, 1174.7), (1.2, 880.0), (1.6, 587.33), (1.8, 880.0), (2.0, 1174.7)],
                            &[(1.0, 1.0, 0.18), (3.93, 0.4, 0.06), (9.2, 0.12, 0.02)]),
        "beacon" => melody(1.6, &[(0.0, 1975.5), (0.14, 1975.5), (0.28, 1975.5), (0.42, 1975.5)], &[(1.0, 1.0, 0.035), (2.0, 0.5, 0.03)]),
        _ => return None,
    };
    let peak = raw.iter().fold(0.001f32, |m, v| m.max(v.abs()));
    Some(raw.iter().map(|v| (v / peak * 0.85 * f32::from(i16::MAX)) as i16).collect())
}

/// Reads 16-bit PCM WAV of one or two channels, and brings it to `RATE` and mono.
pub fn wav(bytes: &[u8]) -> Result<Vec<i16>, String> {
    let word = |b: &[u8], at: usize| b.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let long = |b: &[u8], at: usize| b.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("It is not a WAV file.".into());
    }
    let (mut at, mut format) = (12, None);
    while let (Some(name), Some(size)) = (bytes.get(at..at + 4), long(bytes, at + 4)) {
        let body = &bytes[at + 8..bytes.len().min((at + 8).saturating_add(size as usize))];
        if name == b"fmt " {
            format = Some((word(body, 0), word(body, 2), long(body, 4), word(body, 14)));
        } else if name == b"data" {
            let Some((Some(1 | 0xfffe), Some(channels @ (1 | 2)), Some(rate @ 8000..=192_000), Some(16))) = format else {
                return Err("Only WAV files with 16-bit PCM sound, mono or stereo, can be used.".into());
            };
            let channels = usize::from(channels);
            let mono: Vec<f32> = body.chunks_exact(2 * channels)
                .map(|f| f.chunks_exact(2).map(|s| f32::from(i16::from_le_bytes([s[0], s[1]]))).sum::<f32>() / channels as f32).collect();
            if mono.len() < rate as usize / 10 {
                return Err("The sound is too short.".into());
            }
            if mono.iter().all(|v| v.abs() < 100.0) {
                return Err("The sound is silent.".into());
            }
            let count = (mono.len() as u64 * u64::from(RATE) / u64::from(rate)) as usize;
            return Ok((0..count).map(|i| {
                let place = i as f64 * f64::from(rate) / f64::from(RATE);
                let (i, part) = (place as usize, place.fract() as f32);
                (mono[i.min(mono.len() - 1)] * (1.0 - part) + mono[(i + 1).min(mono.len() - 1)] * part) as i16
            }).collect());
        }
        at = (at + 8).saturating_add(size as usize).saturating_add(size as usize & 1);
    }
    Err("There is no sound in this file.".into())
}

/// The largest file read into memory: ten minutes of stereo.
const MOST: u64 = 120 << 20;

/// The sound by its name or path, or why there is none.
pub fn load(sound: &str) -> Result<Vec<i16>, String> {
    if !sound.starts_with('/') {
        return render(sound).ok_or_else(|| format!("There is no sound called \"{sound}\"."));
    }
    let name = std::path::Path::new(sound);
    let about = std::fs::metadata(name).map_err(|e| format!("The sound {sound} cannot be read: {e}"))?;
    if !about.is_file() || about.len() > MOST {
        return Err(format!("{sound} is not a file, or too large."));
    }
    wav(&std::fs::read(name).map_err(|e| format!("The sound {sound} cannot be read: {e}"))?).map_err(|e| format!("The sound {sound} cannot be used. {e}"))
}

/// As a WAV file, for listening and tests.
pub fn to_wav(sound: &[i16]) -> Vec<u8> {
    let size = sound.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + size).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(b"\x02\0\x10\0data");
    out.extend_from_slice(&size.to_le_bytes());
    sound.iter().for_each(|s| out.extend_from_slice(&s.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_loud_and_loops() {
        for (name, _) in NAMES {
            let s = render(name).unwrap();
            assert!(s.iter().map(|v| v.unsigned_abs()).max().unwrap() > 27_000, "{name}");
            // No click where it starts again: the seam is no steeper than the steepest place inside.
            let steepest = s.windows(2).map(|w| (i32::from(w[1]) - i32::from(w[0])).abs()).max().unwrap();
            assert!((i32::from(s[0]) - i32::from(*s.last().unwrap())).abs() <= steepest, "{name}");
        }
    }
    #[test]
    fn wav_files() {
        let sound = render("beacon").unwrap();
        assert_eq!(wav(&to_wav(&sound)).unwrap(), sound);
        let mut half = to_wav(&sound);
        half[24..28].copy_from_slice(&24_000u32.to_le_bytes());
        assert_eq!(wav(&half).unwrap().len(), sound.len() * 2);
        let whole = to_wav(&sound);
        for cut in [0, 3, 11, 20, 40, 44, 60] {
            assert!(wav(&whole[..cut]).is_err(), "{cut}");
        }
        assert!(wav(&to_wav(&vec![0; 48_000])).unwrap_err().contains("silent"));
        let mut huge = whole.clone();
        huge[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(wav(&huge).is_err());
    }
}
