use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TermOp {
    Compose,
    Union,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MoveTerm {
    KnightStyle(i64, i64),
    Exact(i64, i64),
}

pub fn knight_style_movement(xs: &[(i64, i64)]) -> HashSet<(i64, i64)> {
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

fn parse_xy(s: &str) -> Result<(i64, i64), String> {
    let trimmed = s.trim();
    let pair: Vec<&str> = trimmed.split(',').collect();
    if pair.len() != 2 {
        return Err(format!("'{}' should be 'x,y'", trimmed));
    }
    let x = pair[0].trim().parse::<i64>()
        .map_err(|_| format!("'{}' is not a valid integer", pair[0].trim()))?;
    let y = pair[1].trim().parse::<i64>()
        .map_err(|_| format!("'{}' is not a valid integer", pair[1].trim()))?;
    Ok((x, y))
}

fn parse_move_term(s: &str) -> Result<MoveTerm, String> {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix('@') {
        let (x, y) = parse_xy(rest)?;
        Ok(MoveTerm::Exact(x, y))
    } else {
        let (x, y) = parse_xy(trimmed)?;
        Ok(MoveTerm::KnightStyle(x, y))
    }
}

pub fn parse_compound_move(s: &str) -> Result<Vec<(TermOp, MoveTerm)>, String> {
    let mut terms = Vec::new();
    let mut current_op = TermOp::Compose;
    let mut term_start = 0;
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'+' || bytes[i] == b'*' {
            let term_str = &s[term_start..i];
            if !term_str.trim().is_empty() {
                terms.push((current_op, parse_move_term(term_str)?));
            }
            current_op = if bytes[i] == b'+' { TermOp::Union } else { TermOp::Compose };
            term_start = i + 1;
        }
    }
    let last = &s[term_start..];
    if !last.trim().is_empty() {
        terms.push((current_op, parse_move_term(last)?));
    }
    if terms.is_empty() {
        return Err("At least one sub-move required (e.g. '1,2' or '@3,1')".to_string());
    }
    Ok(terms)
}

fn expand_term(term: &MoveTerm) -> HashSet<(i64, i64)> {
    match term {
        MoveTerm::KnightStyle(a, b) => {
            let mut s = HashSet::new();
            for &s1 in &[1i64, -1] {
                for &s2 in &[1i64, -1] {
                    s.insert((s1 * a, s2 * b));
                    s.insert((s1 * b, s2 * a));
                }
            }
            s
        }
        MoveTerm::Exact(dx, dy) => {
            let mut s = HashSet::new();
            s.insert((*dx, *dy));
            s
        }
    }
}

pub fn compound_movement(terms: &[(TermOp, MoveTerm)]) -> HashSet<(i64, i64)> {
    if terms.is_empty() {
        return HashSet::new();
    }
    let mut result = expand_term(&terms[0].1);
    for (op, term) in &terms[1..] {
        let next = expand_term(term);
        result = match op {
            TermOp::Compose => result.iter()
                .flat_map(|&(x1, y1)| next.iter().map(move |&(x2, y2)| (x1 + x2, y1 + y2)))
                .collect(),
            TermOp::Union => result.union(&next).copied().collect(),
        };
    }
    result
}

pub fn compound_movement_with_exact(terms: &[(TermOp, MoveTerm)]) -> (HashSet<(i64, i64)>, HashSet<(i64, i64)>) {
    if terms.is_empty() {
        return (HashSet::new(), HashSet::new());
    }

    let exact_set = |term: &MoveTerm| -> HashSet<(i64, i64)> {
        match term {
            MoveTerm::Exact(dx, dy) => { let mut s = HashSet::new(); s.insert((*dx, *dy)); s }
            MoveTerm::KnightStyle(_, _) => HashSet::new(),
        }
    };

    let mut result_all = expand_term(&terms[0].1);
    let mut result_exact = exact_set(&terms[0].1);

    for (op, term) in &terms[1..] {
        let next_all = expand_term(term);
        let next_exact = exact_set(term);
        match op {
            TermOp::Union => {
                result_all = result_all.union(&next_all).copied().collect();
                result_exact = result_exact.union(&next_exact).copied().collect();
            }
            TermOp::Compose => {
                let new_all: HashSet<(i64, i64)> = result_all.iter()
                    .flat_map(|&(x1, y1)| next_all.iter().map(move |&(x2, y2)| (x1 + x2, y1 + y2)))
                    .collect();
                let exact_from_left: HashSet<(i64, i64)> = result_exact.iter()
                    .flat_map(|&(x1, y1)| next_all.iter().map(move |&(x2, y2)| (x1 + x2, y1 + y2)))
                    .collect();
                let exact_from_right: HashSet<(i64, i64)> = result_all.iter()
                    .flat_map(|&(x1, y1)| next_exact.iter().map(move |&(x2, y2)| (x1 + x2, y1 + y2)))
                    .collect();
                result_exact = exact_from_left.union(&exact_from_right).copied().collect();
                result_all = new_all;
            }
        }
    }
    (result_all, result_exact)
}

pub fn oklch_to_rgb(l: f64, c: f64, h_deg: f64) -> (u8, u8, u8) {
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

pub fn generate_colors(n: usize) -> Vec<(u8, u8, u8)> {
    (0..n)
        .map(|i| {
            let l = 0.7 - 0.2 * i as f64 / (n - 1).max(1) as f64;
            let h = i as f64 * 360.0 / n as f64;
            oklch_to_rgb(l, 0.15, h)
        })
        .collect()
}

pub fn coord_to_index(x: i64, y: i64) -> i64 {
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

pub fn index_to_coord(n: i64) -> (i64, i64) {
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

pub struct Board {
    pub pieces: Vec<u64>,
    pub attacks: Vec<u64>,
    pub lim: i64,
}

impl Board {
    pub fn new() -> Self {
        Board {
            pieces: Vec::new(),
            attacks: Vec::new(),
            lim: 0,
        }
    }

    pub fn ensure_len(vec: &mut Vec<u64>, idx: usize) {
        if idx >= vec.len() {
            vec.resize((idx + 1) * 2, 0);
        }
    }

    pub fn update_lim(&mut self, pos: i64) {
        let (x, y) = index_to_coord(pos);
        self.lim = self.lim.max(x.abs()).max(y.abs());
    }
}

pub struct Player {
    pub movement: HashSet<(i64, i64)>,
    pub player_id: u64,
    pub ignored_threats: u64,
    pub position: i64,
}

pub fn place_next_piece(player: &mut Player, board: &mut Board) {
    loop {
        let pos = player.position as usize;
        Board::ensure_len(&mut board.pieces, pos);
        Board::ensure_len(&mut board.attacks, pos);

        if (board.pieces[pos] != 0) || (board.attacks[pos] & !player.ignored_threats != 0) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coord_index_roundtrip() {
        for n in 0..10_000i64 {
            let (x, y) = index_to_coord(n);
            assert_eq!(n, coord_to_index(x, y), "roundtrip failed for n={n}");
        }
    }

    #[test]
    fn test_parse_plus_operator() {
        let terms = parse_compound_move("0,1+1,1").unwrap();
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::KnightStyle(0, 1)));
        assert_eq!(terms[1], (TermOp::Union, MoveTerm::KnightStyle(1, 1)));
    }

    #[test]
    fn test_parse_star_operator_unchanged() {
        let terms = parse_compound_move("1,2*2,3").unwrap();
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::KnightStyle(1, 2)));
        assert_eq!(terms[1], (TermOp::Compose, MoveTerm::KnightStyle(2, 3)));
    }

    #[test]
    fn test_parse_mixed_operators() {
        let terms = parse_compound_move("1,2+0,1*1,1").unwrap();
        assert_eq!(terms.len(), 3);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::KnightStyle(1, 2)));
        assert_eq!(terms[1], (TermOp::Union, MoveTerm::KnightStyle(0, 1)));
        assert_eq!(terms[2], (TermOp::Compose, MoveTerm::KnightStyle(1, 1)));
    }

    #[test]
    fn test_parse_exact_move() {
        let terms = parse_compound_move("@3,1").unwrap();
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::Exact(3, 1)));
    }

    #[test]
    fn test_parse_exact_negative() {
        let terms = parse_compound_move("@-2,3").unwrap();
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::Exact(-2, 3)));
    }

    #[test]
    fn test_parse_exact_zero() {
        let terms = parse_compound_move("@0,0").unwrap();
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::Exact(0, 0)));
    }

    #[test]
    fn test_parse_exact_in_union() {
        let terms = parse_compound_move("@3,1+1,2").unwrap();
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[0], (TermOp::Compose, MoveTerm::Exact(3, 1)));
        assert_eq!(terms[1], (TermOp::Union, MoveTerm::KnightStyle(1, 2)));
    }

    #[test]
    fn test_exact_single_square() {
        let terms = parse_compound_move("@3,1").unwrap();
        let squares = compound_movement(&terms);
        assert_eq!(squares.len(), 1);
        assert!(squares.contains(&(3, 1)));
    }

    #[test]
    fn test_exact_zero_square() {
        let terms = parse_compound_move("@0,0").unwrap();
        let squares = compound_movement(&terms);
        assert_eq!(squares.len(), 1);
        assert!(squares.contains(&(0, 0)));
    }

    #[test]
    fn test_exact_union_knight() {
        let terms = parse_compound_move("@3,1+1,2").unwrap();
        let squares = compound_movement(&terms);
        // 8 knight squares + (3,1) = 9 total (3,1 is not a knight square)
        assert_eq!(squares.len(), 9);
        assert!(squares.contains(&(3, 1)));
        assert!(squares.contains(&(1, 2)));
        assert!(squares.contains(&(-1, 2)));
    }

    #[test]
    fn test_knight_compose_exact() {
        // 1,2 knight (8 squares) composed with @1,0 (single offset) = 8 squares each shifted by (1,0)
        // Knight squares: (1,2),(1,-2),(-1,2),(-1,-2),(2,1),(2,-1),(-2,1),(-2,-1)
        // Each shifted +1 in x: (2,2),(2,-2),(0,2),(0,-2),(3,1),(3,-1),(-1,1),(-1,-1)
        let terms = parse_compound_move("1,2*@1,0").unwrap();
        let squares = compound_movement(&terms);
        let expected: HashSet<(i64, i64)> = [
            (2, 2), (2, -2), (0, 2), (0, -2),
            (3, 1), (3, -1), (-1, 1), (-1, -1),
        ].iter().copied().collect();
        assert_eq!(squares, expected);
    }

    #[test]
    fn test_compound_movement_with_exact_single() {
        let terms = parse_compound_move("@3,1").unwrap();
        let (all, exact) = compound_movement_with_exact(&terms);
        assert_eq!(all.len(), 1);
        assert!(all.contains(&(3, 1)));
        assert_eq!(exact.len(), 1);
        assert!(exact.contains(&(3, 1)));
    }

    #[test]
    fn test_compound_movement_with_exact_union() {
        let terms = parse_compound_move("@3,1+1,2").unwrap();
        let (all, exact) = compound_movement_with_exact(&terms);
        assert_eq!(all.len(), 9);
        assert_eq!(exact.len(), 1);
        assert!(exact.contains(&(3, 1)));
        assert!(!exact.contains(&(1, 2)));
    }

    #[test]
    fn test_compound_movement_with_exact_knight_only() {
        let terms = parse_compound_move("1,2").unwrap();
        let (all, exact) = compound_movement_with_exact(&terms);
        assert_eq!(all.len(), 8);
        assert!(exact.is_empty());
    }

    #[test]
    fn test_union_king_move() {
        // 0,1 (orthogonals) + 1,1 (diagonals) = all 8 surrounding squares (king's move)
        let terms = parse_compound_move("0,1+1,1").unwrap();
        let squares = compound_movement(&terms);
        let expected: HashSet<(i64, i64)> = [
            (0, 1), (0, -1), (1, 0), (-1, 0),
            (1, 1), (1, -1), (-1, 1), (-1, -1),
        ].iter().copied().collect();
        assert_eq!(squares, expected);
    }

    #[test]
    fn test_compose_unchanged() {
        // Single-term compose should give the same result as before
        let terms = parse_compound_move("1,2").unwrap();
        let squares = compound_movement(&terms);
        let expected: HashSet<(i64, i64)> = [
            (1, 2), (1, -2), (-1, 2), (-1, -2),
            (2, 1), (2, -1), (-2, 1), (-2, -1),
        ].iter().copied().collect();
        assert_eq!(squares, expected);
    }

    #[test]
    fn test_mixed_left_to_right() {
        // "0,1+0,1" should just be the orthogonal set (union with itself)
        let terms = parse_compound_move("0,1+0,1").unwrap();
        let squares = compound_movement(&terms);
        let expected: HashSet<(i64, i64)> = [(0, 1), (0, -1), (1, 0), (-1, 0)].iter().copied().collect();
        assert_eq!(squares, expected);

        // "0,1*1,1": compose orthogonals with diagonals = 8 squares offset by (1,1) from each orthogonal
        let terms2 = parse_compound_move("0,1*1,1").unwrap();
        let squares2 = compound_movement(&terms2);
        // (0,1)+(1,1)=(1,2), (0,1)+(1,-1)=(1,0), (0,1)+(-1,1)=(-1,2), (0,1)+(-1,-1)=(-1,0) etc.
        let expected2: HashSet<(i64, i64)> = [
            (1, 2), (1, 0), (-1, 2), (-1, 0),
            (1, -2), (1, 0), (-1, -2), (-1, 0),
            (2, 1), (0, 1), (2, -1), (0, -1),
            (-2, 1), (0, 1), (-2, -1), (0, -1),
        ].iter().copied().collect();
        assert_eq!(squares2, expected2);
    }
}
