//! Playlist rotation: choosing the next wallpaper. Pure and testable.

use crate::settings::PlaylistMode;

/// Pick the next wallpaper id from a playlist.
///
/// Sequential moves to the item after the current one (wrapping);
/// Random never repeats the current wallpaper when there is a choice.
pub fn pick_next(
    ids: &[i64],
    current: Option<i64>,
    mode: PlaylistMode,
    random_seed: u64,
) -> Option<i64> {
    if ids.is_empty() {
        return None;
    }
    match mode {
        PlaylistMode::Sequential => {
            let index = current
                .and_then(|current| ids.iter().position(|&id| id == current))
                .map(|position| (position + 1) % ids.len())
                .unwrap_or(0);
            Some(ids[index])
        }
        PlaylistMode::Random => {
            if ids.len() == 1 {
                return Some(ids[0]);
            }
            let candidates: Vec<i64> = ids
                .iter()
                .copied()
                .filter(|&id| Some(id) != current)
                .collect();
            Some(candidates[(random_seed % candidates.len() as u64) as usize])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequential_wraps() {
        assert_eq!(
            pick_next(&[1, 2, 3], None, PlaylistMode::Sequential, 0),
            Some(1)
        );
        assert_eq!(
            pick_next(&[1, 2, 3], Some(1), PlaylistMode::Sequential, 0),
            Some(2)
        );
        assert_eq!(
            pick_next(&[1, 2, 3], Some(3), PlaylistMode::Sequential, 0),
            Some(1)
        );
        // Unknown current id starts from the beginning.
        assert_eq!(
            pick_next(&[1, 2, 3], Some(99), PlaylistMode::Sequential, 0),
            Some(1)
        );
    }

    #[test]
    fn random_never_repeats_when_it_can_avoid_it() {
        for seed in 0..20 {
            let pick = pick_next(&[1, 2, 3], Some(2), PlaylistMode::Random, seed);
            assert!(pick.is_some());
            assert_ne!(pick, Some(2));
        }
    }

    #[test]
    fn single_item_playlists_always_pick_that_item() {
        assert_eq!(pick_next(&[7], Some(7), PlaylistMode::Random, 5), Some(7));
        assert_eq!(
            pick_next(&[7], Some(7), PlaylistMode::Sequential, 5),
            Some(7)
        );
    }

    #[test]
    fn empty_playlists_pick_nothing() {
        assert_eq!(pick_next(&[], None, PlaylistMode::Sequential, 0), None);
    }
}
