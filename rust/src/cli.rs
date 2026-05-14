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

    /// Movement shape as x,y (e.g. 1,2 for chess knight). Can be specified multiple times.
    #[arg(short = 'm', long = "move", value_parser = parse_move)]
    moves: Vec<(i64, i64)>,

    /// Output file path
    #[arg(short, long, default_value = "output.png")]
    output: String,
}

fn parse_move(s: &str) -> Result<(i64, i64), String> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 2 {
        return Err("expected format: x,y".to_string());
    }
    let x = parts[0].trim().parse::<i64>().map_err(|e| e.to_string())?;
    let y = parts[1].trim().parse::<i64>().map_err(|e| e.to_string())?;
    Ok((x, y))
}

fn main() {
    let args = Args::parse();

    let moves: Vec<(i64, i64)> = if args.moves.is_empty() {
        vec![(1, 2); args.players]
    } else {
        (0..args.players)
            .map(|i| args.moves[i.min(args.moves.len() - 1)])
            .collect()
    };

    let mut players: Vec<Player> = (0..args.players)
        .map(|i| Player {
            movement: knight_style_movement(&[moves[i]]),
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
