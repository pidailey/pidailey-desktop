//! Dependency-free monochrome SDK terminal glyph for native app and tray menus.
//! The shape is an alpha mask. macOS template rendering can recolor it.

pub(crate) const TERMINAL_SIZE: u32 = 16;
const TERMINAL_MASK: [[u8; 16]; 16] = [
    *b"................",
    *b"..############..",
    *b".##..........##.",
    *b".#............#.",
    *b".#............#.",
    *b".#..##........#.",
    *b".#...##.......#.",
    *b".#....##......#.",
    *b".#...##.......#.",
    *b".#..##...####.#.",
    *b".#.......####.#.",
    *b".#............#.",
    *b".#............#.",
    *b".##..........##.",
    *b"..############..",
    *b"................",
];

pub(crate) fn terminal_rgba() -> Vec<u8> {
    TERMINAL_MASK.iter().flatten()
        .flat_map(|&pixel| {
            if pixel == b'#' {
                [135, 135, 135, 255]
            } else {
                [0, 0, 0, 0]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_glyph_has_the_expected_native_rgba_mask() {
        let rgba = terminal_rgba();
        assert_eq!(rgba.len(), (TERMINAL_SIZE * TERMINAL_SIZE * 4) as usize);
        for (pixel, mask) in rgba.chunks_exact(4).zip(TERMINAL_MASK.iter().flatten()) {
            assert_eq!(pixel, if *mask == b'#' { &[135,135,135,255] } else { &[0,0,0,0] });
        }
        assert!(rgba.chunks_exact(4).any(|p| p[3] == 255));
        assert!(rgba.chunks_exact(4).any(|p| p[3] == 0));
        for i in 0..TERMINAL_SIZE as usize {
            assert_eq!(rgba[i * 4 + 3], 0);
            assert_eq!(rgba[((TERMINAL_SIZE as usize - 1) * TERMINAL_SIZE as usize + i) * 4 + 3], 0);
            assert_eq!(rgba[(i * TERMINAL_SIZE as usize) * 4 + 3], 0);
            assert_eq!(rgba[(i * TERMINAL_SIZE as usize + TERMINAL_SIZE as usize - 1) * 4 + 3], 0);
        }
    }
}
