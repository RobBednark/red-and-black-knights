use image::RgbImage;
use indicatif::ProgressBar;
use std::collections::{HashMap, HashSet};

fn knight_style_movement(xs: &[(i64, i64)]) -> HashSet<(i64, i64)> {
    let mut result = HashSet::new();
    for &(a, b) in xs {
        for &s1 in &[1i64, -1] {
            for &s2 in &[1i64, -1] {
                result.insert((s1 * a, s2 * b));
                result.insert((s1 * b, s2 * a));
            }
        }
    }
    result
}

fn oklch_to_rgb(l: f64, c: f64, h_deg: f64) -> (u8, u8, u8) {
    let h = h_deg.to_radians();
    let a = c * h.cos();
    let b = c * h.sin();

    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);

    let r = 4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_;
    let g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_;
    let b = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_;

    fn to_srgb(c: f64) -> u8 {
        let c = c.clamp(0.0, 1.0);
        let c = if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (c * 255.0) as u8
    }

    (to_srgb(r), to_srgb(g), to_srgb(b))
}

fn generate_colors(n: usize) -> Vec<(u8, u8, u8)> {
    (0..n)
        .map(|i| {
            let l = 0.7 - 0.2 * i as f64 / (n - 1).max(1) as f64;
            let h = i as f64 * 360.0 / n as f64;
            oklch_to_rgb(l, 0.15, h)
        })
        .collect()
}

fn coord_to_index(x: i64, y: i64) -> i64 {
    if y.abs() >= x.abs() {
        if y >= x {
            4 * y * y - x - y
        } else {
            4 * y * y + x - 3 * y
        }
    } else {
        if y >= x {
            4 * x * x - x - y
        } else {
            4 * x * x - 3 * x + y
        }
    }
}

fn index_to_coord(n: i64) -> (i64, i64) {
    if n == 0 {
        return (0, 0);
    }

    let sqrt_n = (n as f64).sqrt() as i64;
    let d = (sqrt_n + 1) / 2;
    let m = n - (2 * d - 1) * (2 * d - 1);

    if m < 2 * d - 1 {
        (d, m - d + 1)
    } else if m < 4 * d - 1 {
        (3 * d - 1 - m, d)
    } else if m < 6 * d - 1 {
        (-d, 5 * d - 1 - m)
    } else {
        (m - 7 * d + 1, -d)
    }
}

#[test]
fn test_coord_index_roundtrip() {
    for n in 0..10_000i64 {
        let (x, y) = index_to_coord(n);
        assert_eq!(n, coord_to_index(x, y), "roundtrip failed for n={n}");
    }
}

struct Board {
    pieces: Vec<u64>,
    attacks: Vec<u64>,
    lim: i64,
}

impl Board {
    fn new() -> Self {
        Board {
            pieces: Vec::new(),
            attacks: Vec::new(),
            lim: 0,
        }
    }

    fn ensure_len(vec: &mut Vec<u64>, idx: usize) {
        if idx >= vec.len() {
            vec.resize((idx + 1) * 2, 0);
        }
    }

    fn update_lim(&mut self, pos: i64) {
        let (x, y) = index_to_coord(pos);
        self.lim = self.lim.max(x.abs()).max(y.abs());
    }
}

struct Player {
    movement: HashSet<(i64, i64)>,
    player_id: u64,
    position: i64,
}

fn place_next_piece(player: &mut Player, board: &mut Board) {
    loop {
        let pos = player.position as usize;
        Board::ensure_len(&mut board.pieces, pos);
        Board::ensure_len(&mut board.attacks, pos);

        if (board.pieces[pos] != 0) || (board.attacks[pos] & !player.player_id != 0) {
            player.position += 1;
            continue;
        }

        board.pieces[pos] = player.player_id;
        board.update_lim(player.position);

        let (ax, ay) = index_to_coord(player.position);
        for &(mx, my) in &player.movement {
            let idx = coord_to_index(ax + mx, ay + my) as usize;
            Board::ensure_len(&mut board.attacks, idx);
            board.attacks[idx] |= player.player_id;
        }

        break;
    }
}

fn main() {
    const NUM_PLAYERS: usize = 2;
    const TURNS: u64 = 1_000_000;

    let mut players: Vec<Player> = (0..NUM_PLAYERS)
        .map(|i| Player {
            movement: knight_style_movement(&[(1, 2)]),
            player_id: 1u64 << i,
            position: 0,
        })
        .collect();

    // let colors: Vec<(u8, u8, u8)> = generate_colors(NUM_PLAYERS);
    let colors: Vec<(u8, u8, u8)> = vec![
        (0, 0, 0),
        (255, 0, 0),
        (0, 255, 0),
        (0, 0, 255),
        (255, 255, 0),
        (255, 0, 255),
        (0, 255, 255),
    ];
    let mut color_map: HashMap<u64, (u8, u8, u8)> = HashMap::new();
    color_map.insert(0, (255, 255, 255));
    for (i, &color) in colors.iter().enumerate() {
        color_map.insert(1u64 << i, color);
    }

    let mut board = Board::new();

    let bar = ProgressBar::new(TURNS);
    for _ in 0..TURNS {
        for player in &mut players {
            place_next_piece(player, &mut board);
        }
        bar.inc(1);
    }
    bar.finish();

    let lim = board.lim + 1;

    let size = (2 * lim + 1) as u32;
    let mut img = RgbImage::from_pixel(
        size, 
        size, 
        image::Rgb([255, 255, 255])
    );

    for (idx, &player_id) in board.pieces.iter().enumerate() {
        if player_id == 0 {
            continue;
        }

        let (x, y) = index_to_coord(idx as i64);
        let px = (x + lim) as u32;
        let py = (lim - y) as u32;
        let (r, g, b) = color_map[&player_id];
        img.put_pixel(px, py, image::Rgb([r, g, b]));
    }

    img.save("output.png").expect("failed to save image");
    println!("Saved output.png ({size}x{size})");
}
