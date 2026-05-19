mod simulation;

use clap::Parser;
use image::RgbImage;
use indicatif::ProgressBar;
use simulation::*;
use std::collections::HashMap;

#[derive(Parser)]
#[command(name = "red-and-black-knights", about = "Simulate knight-style piece placement on an infinite board")]
struct Args {
    /// Number of turns to simulate
    #[arg(short, long, default_value_t = 100_000)]
    turns: u64,

    /// Number of players
    #[arg(short, long, default_value_t = 2)]
    players: usize,

    /// Movement shape. Knight-style "dx,dy" expands to all 8 symmetric variants (e.g. "1,2").
    /// Prefix with "@" for an exact single square without expansion (e.g. "@3,1", "@-2,3").
    /// Combine with "+" (union) or "*" (compose): "1,2+@3,1", "0,1*1,1".
    /// Can be specified multiple times for different players.
    #[arg(short = 'm', long = "move", value_parser = parse_compound_move)]
    moves: Vec<Vec<(TermOp, MoveTerm)>>,

    /// Output file path
    #[arg(short, long, default_value = "output.png")]
    output: String,
}

fn main() {
    let args = Args::parse();

    let moves: Vec<Vec<(TermOp, MoveTerm)>> = if args.moves.is_empty() {
        vec![vec![(TermOp::Compose, MoveTerm::KnightStyle(1, 2))]; args.players]
    } else {
        (0..args.players)
            .map(|i| args.moves[i.min(args.moves.len() - 1)].clone())
            .collect()
    };

    let mut players: Vec<Player> = (0..args.players)
        .map(|i| Player {
            movement: compound_movement(&moves[i]),
            player_id: 1u64 << i,
            ignored_threats: 1u64 << i,
            position: 0,
        })
        .collect();

    let colors = generate_colors(args.players);
    let mut color_map: HashMap<u64, (u8, u8, u8)> = HashMap::new();
    color_map.insert(0, (255, 255, 255));
    for (i, &color) in colors.iter().enumerate() {
        color_map.insert(1u64 << i, color);
    }

    let mut board = Board::new();

    let bar = ProgressBar::new(args.turns);
    for _ in 0..args.turns {
        for player in &mut players {
            place_next_piece(player, &mut board);
        }
        bar.inc(1);
    }
    bar.finish();

    let lim = board.lim + 1;
    let size = (2 * lim + 1) as u32;
    let mut img = RgbImage::from_pixel(size, size, image::Rgb([255, 255, 255]));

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

    img.save(&args.output).expect("failed to save image");
    println!("Saved {} ({}x{})", args.output, size, size);
}
