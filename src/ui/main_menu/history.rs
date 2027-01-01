//! Persistent history of the seven most recent distinct seeds.

use std::{fs, io::ErrorKind, path::PathBuf};

use bevy::{asset::io::file::FileAssetReader, prelude::*};

const FILE: &str = "recent-seeds.txt";
const LIMIT: usize = 7;

#[derive(Resource)]
pub(super) struct SeedHistory {
    path: PathBuf,
    seeds: Vec<u64>,
}

impl SeedHistory {
    pub(super) fn load() -> Self {
        Self::read(FileAssetReader::get_base_path().join(FILE))
    }

    pub(super) fn read(path: PathBuf) -> Self {
        let seeds = match fs::read(&path) {
            Ok(bytes) => parse(&String::from_utf8_lossy(&bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                warn!(
                    "Could not read recent seeds from {}: {error}",
                    path.display()
                );
                Vec::new()
            }
        };
        Self { path, seeds }
    }

    pub(super) fn seeds(&self) -> &[u64] {
        &self.seeds
    }

    pub(super) fn remember(&mut self, seed: u64) {
        self.seeds.retain(|&previous| previous != seed);
        self.seeds.insert(0, seed);
        self.seeds.truncate(LIMIT);

        let text = self
            .seeds
            .iter()
            .map(|seed| format!("{seed}\n"))
            .collect::<String>();
        let pending = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        // Keep the previous history intact if writing the replacement fails.
        if let Err(error) =
            fs::write(&pending, text).and_then(|()| fs::rename(&pending, &self.path))
        {
            let _ = fs::remove_file(pending);
            warn!(
                "Could not save recent seeds to {}: {error}",
                self.path.display()
            );
        }
    }
}

fn parse(text: &str) -> Vec<u64> {
    let mut seeds = Vec::new();
    for seed in text.lines().filter_map(|line| line.trim().parse().ok()) {
        if !seeds.contains(&seed) {
            seeds.push(seed);
        }
        if seeds.len() == LIMIT {
            break;
        }
    }
    seeds
}

#[cfg(test)]
pub(super) fn test_history_path() -> PathBuf {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&target).unwrap();
    target.join(format!("walkr-recent-seeds-{}.txt", rand::random::<u64>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_valid_distinct_seeds_in_file_order() {
        let text = format!("no seed\n 4\r\n\n{0}\n4\n0\n3\n2\n1\n5\n6\n", u64::MAX);
        assert_eq!(parse(&text), [4, u64::MAX, 0, 3, 2, 1, 5]);
    }

    #[test]
    fn saves_seven_recent_seeds_and_moves_reused_seed_to_front() {
        let path = test_history_path();
        let mut history = SeedHistory::read(path.clone());
        for seed in 0..8 {
            history.remember(seed);
        }
        history.remember(4);
        let saved = SeedHistory::read(path.clone());
        fs::remove_file(path).unwrap();
        assert_eq!(history.seeds(), [4, 7, 6, 5, 3, 2, 1]);
        assert_eq!(saved.seeds(), history.seeds());
    }
}
