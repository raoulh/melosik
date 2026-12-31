use std::path::Path;
use std::time::{Duration, SystemTime};

use super::*;
use crate::folder::{RESERVE, Space};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "melosik-waveforms-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        Self(dir)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn key(url: &str, secs: u64) -> WaveformKey {
    WaveformKey {
        url: url.into(),
        duration: Duration::from_secs(secs),
    }
}

fn levels(first: u8) -> Kept {
    let mut levels = [7; Waveform::LEVELS];
    levels[0] = first;
    Kept::Levels(Waveform::new(levels))
}

fn aged(path: &Path, secs: u64) {
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(at).unwrap();
}

#[test]
fn levels_and_refusals_are_found_again_by_another_run() {
    let dir = Dir::new("again");
    let cache = WaveformCache::new(&dir.0);
    let (a, b) = (key("file:///a.flac", 60), key("file:///b.flac", 60));
    assert_eq!(cache.get(&a), None);
    cache.put(&a, &levels(1));
    cache.put(&b, &Kept::Never);
    let cache = WaveformCache::new(&dir.0);
    assert_eq!(cache.get(&a), Some(levels(1)));
    assert_eq!(cache.get(&b), Some(Kept::Never));
    assert_eq!(dir.names().len(), 2, "one file per track, no .part");
}

#[test]
fn the_url_and_the_duration_tell_tracks_apart() {
    let dir = Dir::new("key");
    let cache = WaveformCache::new(&dir.0);
    cache.put(&key("file:///a.flac", 60), &levels(1));
    assert_eq!(cache.get(&key("file:///b.flac", 60)), None);
    assert_eq!(cache.get(&key("file:///a.flac", 61)), None);
}

/// A name that changed would lose every waveform at an update.
#[test]
fn file_names_are_stable() {
    assert_eq!(
        file_name(&key("file:///a.flac", 60)),
        "dbce297b2722083ce3742d8a2b10787d.wave"
    );
}

#[test]
fn a_file_that_is_not_a_whole_waveform_is_removed() {
    let dir = Dir::new("broken");
    let cache = WaveformCache::new(&dir.0);
    let a = key("file:///a.flac", 60);
    let whole = levels(1).bytes();
    let mut other = whole.clone();
    other[0] ^= 1;
    let mut kind = whole.clone();
    kind[MAGIC.len()] = b'?';
    let mut long = whole.clone();
    long.push(0);
    let mut never = Kept::Never.bytes();
    never.push(0);
    for broken in [
        &[][..],
        &whole[..3],
        &whole[..MAGIC.len()],
        &whole[..whole.len() - 1],
        &long,
        &other,
        &kind,
        &never,
    ] {
        cache.put(&a, &levels(1));
        std::fs::write(cache.path(&a), broken).unwrap();
        assert_eq!(cache.get(&a), None, "{} bytes", broken.len());
        assert!(dir.names().is_empty(), "removed");
        cache.put(&a, &levels(2));
        assert_eq!(cache.get(&a), Some(levels(2)), "computed again");
    }
}

/// A track given up by an image that decoded fewer files may have levels now.
#[test]
fn what_an_older_image_kept_is_computed_again_in_its_place() {
    let dir = Dir::new("older");
    let cache = WaveformCache::new(&dir.0);
    let a = key("file:///a.m4a", 5400);
    cache.put(&a, &Kept::Never);
    let names = dir.names();
    let path = dir.0.join(&names[0]);
    let levels_before = [&b"MWF2L"[..], &[7; Waveform::LEVELS]].concat();
    for older in [&b"MWF2N"[..], &levels_before] {
        std::fs::write(&path, older).unwrap();
        let cache = WaveformCache::new(&dir.0);
        cache.clean();
        assert_eq!(dir.names(), names, "counted until it is played");
        assert_eq!(cache.get(&a), None);
        cache.put(&a, &levels(1));
        assert_eq!(cache.get(&a), Some(levels(1)));
        assert_eq!(dir.names(), names, "replaced, not added");
    }
}

#[test]
fn the_oldest_files_leave_over_the_bound() {
    let dir = Dir::new("bound");
    std::fs::create_dir_all(&dir.0).unwrap();
    let cache = WaveformCache::new(&dir.0);
    let track = |n: u64| key(&format!("file:///{n}.flac"), 60);
    for n in 0..MAX_FILES {
        let path = cache.path(&track(n));
        std::fs::write(&path, Kept::Never.bytes()).unwrap();
        aged(&path, n);
    }
    cache.clean();
    assert_eq!(dir.names().len() as u64, MAX_FILES, "the bound is allowed");
    cache.put(&track(MAX_FILES), &levels(1));
    let held = dir.names().len() as u64;
    assert!(held <= MAX_FILES, "{held} files");
    assert!(held > MAX_FILES / 2, "{held} files left");
    assert_eq!(cache.get(&track(0)), None);
    assert_eq!(cache.get(&track(MAX_FILES - 1)), Some(Kept::Never));
    assert_eq!(cache.get(&track(MAX_FILES)), Some(levels(1)));
}

#[test]
fn a_cut_write_leaves_the_old_file_and_no_part() {
    let dir = Dir::new("cut");
    let a = key("file:///a.flac", 60);
    WaveformCache::new(&dir.0).put(&a, &levels(1));
    let cache = WaveformCache::on(
        Disk {
            sync_file: |_| Err(io::Error::other("cut")),
            ..Disk::SYSTEM
        },
        &dir.0,
    );
    cache.put(&a, &levels(2));
    assert_eq!(cache.get(&a), Some(levels(1)));
    assert_eq!(dir.names().len(), 1);
    std::fs::write(dir.0.join("x.1.part"), b"MW").unwrap();
    cache.clean();
    assert_eq!(dir.names().len(), 1, "what a power cut left is removed");
}

#[test]
fn a_full_partition_costs_only_the_file() {
    let dir = Dir::new("full");
    let cache = WaveformCache::on(
        Disk {
            space: |_| {
                Ok(Space {
                    size: 64 << 20,
                    free: RESERVE,
                })
            },
            ..Disk::SYSTEM
        },
        &dir.0,
    );
    let a = key("file:///a.flac", 60);
    cache.put(&a, &levels(1));
    assert_eq!(cache.get(&a), None);
    assert!(dir.names().is_empty());
}

/// A partition filled by something else, where each file of the folder takes a block.
fn nearly_full(dir: &Path) -> io::Result<Space> {
    let files = std::fs::read_dir(dir)?.count() as u64;
    Ok(Space {
        size: 256 << 20,
        free: (RESERVE + (500 << 12)).saturating_sub(files << 12),
    })
}

#[test]
fn a_full_partition_evicts_a_few_files_not_the_folder() {
    let dir = Dir::new("shared");
    std::fs::create_dir_all(&dir.0).unwrap();
    let disk = Disk {
        space: nearly_full,
        ..Disk::SYSTEM
    };
    let cache = WaveformCache::on(disk, &dir.0);
    let track = |n: u64| key(&format!("file:///{n}.flac"), 60);
    for n in 0..500 {
        let path = cache.path(&track(n));
        std::fs::write(&path, levels(1).bytes()).unwrap();
        aged(&path, n);
    }
    cache.put(&track(500), &levels(2));
    assert_eq!(cache.get(&track(500)), Some(levels(2)));
    assert_eq!(cache.get(&track(0)), None, "the oldest");
    let held = dir.names().len();
    assert!((450..500).contains(&held), "{held} files left");
}

#[test]
fn a_folder_that_cannot_be_used_costs_only_the_cache() {
    let dir = Dir::new("unusable");
    std::fs::write(&dir.0, b"a file where the folder goes").unwrap();
    let cache = WaveformCache::new(&dir.0);
    let a = key("file:///a.flac", 60);
    cache.clean();
    cache.put(&a, &levels(1));
    assert_eq!(cache.get(&a), None);
    std::fs::remove_file(&dir.0).unwrap();
}

/// A folder of the same name can be neither read nor removed as a file.
#[test]
fn an_entry_that_cannot_be_read_or_removed_is_no_waveform() {
    let dir = Dir::new("entry");
    let cache = WaveformCache::new(&dir.0);
    let a = key("file:///a.flac", 60);
    std::fs::create_dir_all(cache.path(&a)).unwrap();
    assert_eq!(cache.get(&a), None);
}
