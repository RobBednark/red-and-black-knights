from collections import defaultdict
from dataclasses import dataclass, field
from math import isqrt, cos, sin, radians
import random
from PIL import Image

LARGEST_UNUSED_ID: int = 1
def next_id() -> int:
    global LARGEST_UNUSED_ID

    result = LARGEST_UNUSED_ID
    LARGEST_UNUSED_ID = LARGEST_UNUSED_ID << 1
    return result


def knight_style_movement(*xs: tuple[int, int]) -> set[tuple[int, int]]:
    result: set[tuple[int, int]] = set()
    
    for x in xs:
        for s1 in (1, -1):
            for s2 in (1, -1):
                result.add((s1*x[0], s2*x[1]))
                result.add((s1*x[1], s2*x[0]))

    return result


def oklch_to_rgb(L: float, C: float, h_deg: float) -> tuple[int, int, int]:
    h = radians(h_deg)
    a = C * cos(h)
    b = C * sin(h)

    l_ = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m_ = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s_ = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3

    r = +4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_
    g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_
    b = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_

    def to_srgb(c: float) -> int:
        c = max(0.0, min(1.0, c))
        if c <= 0.0031308:
            c = 12.92 * c
        else:
            c = 1.055 * c ** (1 / 2.4) - 0.055
        return int(c * 255)

    return (to_srgb(r), to_srgb(g), to_srgb(b))


def generate_colors(n: int) -> list[tuple[int, int, int]]:
    return [
        oklch_to_rgb(
            0.7 - 0.2 * i / max(n - 1, 1), 
            0.15, 
            i * 360 / n
        ) for i in range(n)
    ]


def coord_to_index(p: tuple[int, int]) -> int:
    x, y = p

    if abs(y) >= abs(x):
        if y >= x:
            return 4 * y*y - x - y      # top side (going left)
        else:
            return 4 * y*y + x - 3 * y  # bottom side (going right)
    else:
        if y >= x:
            return 4 * x*x - x - y      # left side (going down)
        else:
            return 4 * x*x - 3 * x + y  # right side (going up)

def index_to_coord(n: int) -> tuple[int, int]:
    if n == 0:
        return (0, 0)

    d = (isqrt(n) + 1) // 2           # ring number
    m = n - (2 * d - 1) ** 2          # offset within ring

    if m < 2 * d - 1:                 # right side (going up)
        return (d, m - d + 1)
    elif m < 4 * d - 1:               # top side (going left)
        return (3 * d - 1 - m, d)
    elif m < 6 * d - 1:               # left side (going down)
        return (-d, 5 * d - 1 - m)
    else:                              # bottom side (going right)
        return (m - 7 * d + 1, -d)


piece_board: dict[int, int] = defaultdict(int)
attack_board: dict[int, int] = defaultdict(int)

@dataclass
class Player:
    movement: set[tuple[int, int]]
    player_id: int = field(default_factory=next_id)
    position: int = 0

PLAYERS = [
    Player(
        movement=knight_style_movement((1,2)),
    ),
    Player(
        movement=knight_style_movement((1,2)),
    ),
    Player(
        movement=knight_style_movement((1,2)),
    ),
    Player(
        movement=knight_style_movement((1,2)),
    ),
]

colors = generate_colors(len(PLAYERS))
ID_COLOR_MAP: dict[int, tuple[int, int, int]] = {0: (255, 255, 255)}
for player, color in zip(PLAYERS, colors):
    ID_COLOR_MAP[player.player_id] = color

def place_next_piece(player: Player) -> None:
    while True:
        if piece_board[player.position] != 0:
            player.position += 1
            continue
        
        if attack_board[player.position] & ~player.player_id != 0:
            player.position += 1
            continue

        piece_board[player.position] = player.player_id
        
        for move in player.movement:
            a = index_to_coord(player.position)
            b = (a[0] + move[0], a[1] + move[1])

            attack_board[coord_to_index(b)] |= player.player_id
        
        break

TURNS = 100_000

for turn_number in range(TURNS):
    if turn_number % 100 == 0:
        print(f"Turn: {turn_number}")
    for player in PLAYERS:
        place_next_piece(player)


coords = [index_to_coord(i) for i in piece_board]
lim = max(max(abs(x), abs(y)) for x, y in coords) + 1
size = 2 * lim + 1

img = Image.new('RGB', (size, size), (255, 255, 255))

for index, player_id in piece_board.items():
    x, y = index_to_coord(index)
    px = x + lim
    py = lim - y
    img.putpixel((px, py), ID_COLOR_MAP[player_id])

img.save('output.png')