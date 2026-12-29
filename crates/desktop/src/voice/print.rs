use std::{fs, io::{self, Read, Write}, path::Path};

pub type Sample = [f32; 8];
pub type Profile = [Sample; 3];
pub const FILE: &str = "voice-print-v1";
pub const RETRY: &str = "The samples sounded too different. Start again with sentence 1.";
pub const UNCERTAIN: &str = "Voice match uncertain.";
pub const DIFFERENT: &str = "Voice ignored.";
pub const UNAVAILABLE: &str = "Only my voice uses on-device speech. Live audio is unavailable while it’s on.";

extern "C" {
    fn openfall_voice_features(samples: *const i16, count: i32, out: *mut f32) -> i32;
    fn openfall_voice_consistent(profile: *const f32, count: i32) -> i32;
    fn openfall_voice_compare(profile: *const f32, features: *const f32, frames: i32) -> i32;
}

pub fn features(pcm: &[i16]) -> (Sample, i32) {
    let mut sample = Sample::default();
    let count = unsafe { openfall_voice_features(pcm.as_ptr(), pcm.len() as i32, sample.as_mut_ptr()) };
    (sample, count)
}

pub fn compare(profile: &Profile, sample: &Sample, count: i32) -> i32 {
    unsafe { openfall_voice_compare(profile.as_ptr().cast(), sample.as_ptr(), count) }
}

pub fn consistent(samples: &[Sample]) -> bool {
    unsafe { openfall_voice_consistent(samples.as_ptr().cast(), samples.len() as i32) != 0 }
}

fn valid(profile: &Profile) -> bool {
    profile.iter().all(|sample| sample.iter().all(|v| (0.0..=1.0).contains(v))
        && (sample.iter().sum::<f32>() - 1.0).abs() < 0.01) && consistent(profile)
}

pub fn load(dir: &Path) -> Option<Profile> {
    let mut data = Vec::new();
    fs::File::open(dir.join(FILE)).ok()?.take(1025).read_to_end(&mut data).ok()?;
    let profile = serde_json::from_slice(&data).ok()?;
    valid(&profile).then_some(profile)
}

pub fn save(dir: &Path, profile: &Profile) -> io::Result<()> {
    if !valid(profile) { return Err(io::Error::other("Invalid voice print")); }
    fs::create_dir_all(dir)?;
    let mut nonce = [0; 8];
    getrandom::fill(&mut nonce).map_err(|_| io::Error::other("Could not create voice print"))?;
    let next = dir.join(format!(".{FILE}-{}", u64::from_ne_bytes(nonce)));
    let mut open = fs::OpenOptions::new();
    open.create_new(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut file = open.open(&next)?;
    let result = file.write_all(&serde_json::to_vec(profile)?);
    drop(file);
    let result = result.and_then(|()| fs::rename(&next, dir.join(FILE)));
    if result.is_err() { let _ = fs::remove_file(next); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn voice_print_enrolls_three_samples_and_keeps_uncertainty() {
        fn tone(hz: f32, volume: f32, len: usize) -> Vec<i16> {
            (0..len).map(|i| (volume * (i as f32 * hz * std::f32::consts::TAU / 16000.).sin()) as i16).collect()
        }
        let profile = [320., 325., 340.].map(|hz| features(&tone(hz, 8000., 16000)).0);
        let (mine, frames) = features(&tone(330., 4600., 16000));
        let (other, _) = features(&tone(2200., 5200., 16000));
        assert!(consistent(&profile));
        assert!(!consistent(&[profile[0], other]));
        assert_eq!(compare(&profile, &mine, frames), 1);
        assert_eq!(compare(&profile, &other, frames), -1);
        let (_, short) = features(&tone(2200., 5200., 3000));
        assert_eq!(compare(&profile, &other, short), 0);
        assert_eq!(features(&[0; 16000]).1, 0);
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).is_none());
        save(dir.path(), &profile).unwrap();
        assert_eq!(load(dir.path()), Some(profile));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(dir.path().join(FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::write(dir.path().join(FILE), b"[[0.25").unwrap();
        assert!(load(dir.path()).is_none());
    }
}
