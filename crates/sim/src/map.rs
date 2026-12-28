//! Maps, drawn as text. Each character is one square tile.

use crate::{
    PLAYER_RADIUS, Stand,
    campaign::{self, Gate, Mission},
    weapon::Weapon,
};
use glam::{IVec2, Vec2};
use std::collections::VecDeque;

pub const TILE: f32 = 2.0;
pub const WALL_HEIGHT: f32 = 3.2;
pub const CRATE_HEIGHT: f32 = 0.9;
/// Feet this far below the top of a crate still make it onto it.
const STEP_UP: f32 = 0.15;

/// What the floor is made of. Players cannot see it, but they can hear it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Floor {
    Concrete,
    Grass,
    Metal,
    Water,
}

impl Floor {
    pub fn speed_factor(self) -> f32 {
        match self {
            Floor::Water => 0.6,
            _ => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Floor(Floor),
    Wall,
    /// Blocks walking but is low enough to see and shoot over.
    Crate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickupKind {
    Health,
    Ammo,
    Gun(Weapon),
}

#[derive(Clone, Copy, Debug)]
pub struct Pickup {
    pub kind: PickupKind,
    pub pos: Vec2,
}

/// What walls are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Concrete,
    Iron,
    Stone,
    Brick,
}

/// Someone with a part to play in the tutorial or the campaign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    /// Stands there and looks at the player.
    Still,
    /// Walks back and forth.
    Pacer,
    /// Fights back.
    Fighter,
    /// Has the player's face. Comes after them, but does nothing.
    Double,
    /// One of the cast of a mission.
    Cast(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub surface: Surface,
    pub sky: [f32; 3],
    /// Brightness of the ambient light, 1.0 being a cloudy day.
    pub ambient: f32,
    pub indoor: bool,
}

#[derive(Clone, Debug)]
pub struct Map {
    pub name: &'static str,
    pub theme: Theme,
    pub size: IVec2,
    tiles: Vec<Tile>,
    pub spawns: Vec<Vec2>,
    pub pickups: Vec<Pickup>,
    /// Doorways that open or shut. Those of the tutorial go from west to east,
    /// and start out shut.
    pub gates: Vec<IVec2>,
    /// Characters waiting in the tutorial.
    pub actors: Vec<(Actor, Vec2)>,
    /// The mission of the campaign that takes place here, if any.
    pub mission: Option<&'static Mission>,
    /// Seconds that sheets have been moving along their rails.
    pub time: f32,
}

/// Speed, length and distance of the sheets on an overhead rail, in metres.
const SHEET_SPEED: f32 = 1.5;
const SHEET_LENGTH: f32 = 1.9;
const SHEET_SPACING: f32 = 5.2;

struct Source {
    name: &'static str,
    theme: Theme,
    rows: &'static str,
}

/// Legend: `#` wall, `c` crate, `.` concrete, `,` grass, `=` metal, `~` water,
/// `S` spawn, `+` health, `a` ammo, `g` shotgun, `r` rifle. Things standing on
/// the floor take the floor type of the tile to their left.
const SOURCES: [Source; 3] = [
    Source {
        name: "Warehouse",
        theme: Theme {
            surface: Surface::Iron,
            sky: [0.05, 0.06, 0.08],
            ambient: 0.85,
            indoor: true,
        },
        rows: "
##################
#S....c....a....S#
#.##.....##....#.#
#.#...S..#..c..#.#
#...cc.==#======.#
#.g....==..=+==..#
#......==#======.#
#c.#...==####.##.#
#..#...====S=....#
#..##.##==#==.c..#
#......#==#==...r#
#.c..+.#==#==.#..#
#......====c=.#..#
#S.cc..=a.....#.S#
##################",
    },
    Source {
        name: "Garden",
        theme: Theme {
            surface: Surface::Stone,
            sky: [0.66, 0.62, 0.55],
            ambient: 1.0,
            indoor: false,
        },
        rows: "
####################
#,S,,,,,...,,,,,,S,#
#,,##,,,...,,,##,,,#
#,,#a,,,...,,,,#,g,#
#,,,,,c,...,c,,,,,,#
#,,,,,~~~.~~~,,,,,,#
#.....~~~.~~~......#
#..S..~~~+~~~..S...#
#.....~~~.~~~......#
#,,,,,~~~.~~~,,,,,,#
#,,,,,c,...,c,,,,,,#
#,r,#,,,...,,,,#,,,#
#,,,##,,...,,,##,a,#
#,S,,,,,.+.,,,,,,S,#
####################",
    },
    Source {
        name: "Rooftops",
        theme: Theme {
            surface: Surface::Brick,
            sky: [0.60, 0.40, 0.29],
            ambient: 0.75,
            indoor: false,
        },
        rows: "
#####################
#S...c....#....=...S#
#......a..#....=....#
#..####...=.c..=.g..#
#..#..#...#....=....#
#.....+...#..#####..#
#..#..#==========#..#
#..##.#=...S..==.c..#
#......=.c.#..==....#
###=####...#..=###=##
#......=...c..=..=..#
#.c..r.=======+..=..#
#......#...#..#..=..#
#S.....c...#a.c....S#
#####################",
    },
];

/// Lies along the x axis, one lesson per room. Rooms are separated by gates.
///
/// Extra legend: `|` gate, `l` pistol, and the actors `d` still, `p` pacer,
/// `e` fighter, `m` double.
const TUTORIAL: Source = Source {
    name: "",
    theme: Theme {
        surface: Surface::Concrete,
        sky: [0.02, 0.02, 0.03],
        ambient: 0.4,
        indoor: true,
    },
    rows: "
####################################################################################
################...d......############==========####################################
################..........##,,,#######====p=====###..........#######################
#####=======####cccccccccc##,#~#######cccccccccc###...c....e.#####,,m###############
#...#=======####..........##,#~#######==========###...c......######,################
#.S.|====d==|..l..........|,,#~#,,|..g==========|............|.+,,,,,,,,,,,,,,,|...#
#...#=======####..........##,#~#,#####==========###......c...#######################
#####=======####cccccccccc##,#~#,#####==========###..c...c...#######################
################..........##,#~,,##################..........#######################
################.......d..##########################################################
####################################################################################",
};

/// Maps that only missions of the campaign use.
const PLACES: [Source; 3] = [
    Source {
        name: "Laundry",
        theme: Theme {
            surface: Surface::Brick,
            sky: [0.10, 0.11, 0.12],
            ambient: 0.9,
            indoor: true,
        },
        // Three aisles between sorting racks, and the dispatch cage in the east.
        rows: "
######################
#...................+#
#......c=....c=......#
#...####=#####=###...#
#...####=#####=#######
#.......=.....=..#...#
#.....c.=..c..=......#
#.......=.....=..#...#
#...####=#####=#######
#...####=#####=###...#
#......c=....c=......#
#a..................+#
######################",
    },
    Source {
        name: "River gates",
        theme: Theme {
            surface: Surface::Concrete,
            sky: [0.62, 0.66, 0.68],
            ambient: 1.1,
            indoor: false,
        },
        // Two tracks from west to east, and the gatehouse over them in the north.
        // The maintenance walk is the narrow way along the south.
        rows: "
############################
#....#...........#.........#
#....#.+...................#
#....#...........#........a#
#....####ccc#ccc##.........#
#............#......#......#
#....##..##..#......#......#
#==========================#
#==========================#
#....##..##..#......#......#
#...c........#..c...#......#
#######.##########.#########
#..........................#
############################",
    },
    Source {
        name: "Exchange",
        theme: Theme {
            surface: Surface::Brick,
            sky: [0.12, 0.12, 0.13],
            ambient: 1.1,
            indoor: true,
        },
        // The gallery and the switchboard in the north, the ward in the middle,
        // the ambulance entrance in the south, and the stairwell in the west.
        rows: "
######################
#...=..............###
#...#..............###
#...#..............###
#...#ccccc==ccccccc###
#...#..............###
#...#..c........c..###
#...#....+.........###
#...=..............###
#...#..c........c..###
#...#..............###
#########==###########
#####.............####
#####........a....####
######################",
    },
];

impl Map {
    /// Number of the tutorial, which is not part of the rotation.
    pub const TUTORIAL: usize = usize::MAX;
    pub const COUNT: usize = SOURCES.len();
    /// Number of the first mission of the campaign. The others follow.
    pub const CAMPAIGN: usize = 1 << 16;
    /// Places that only missions go to.
    pub const LAUNDRY: usize = 1 << 15;
    pub const RIVER_GATES: usize = Self::LAUNDRY + 1;
    pub const EXCHANGE: usize = Self::LAUNDRY + 2;

    /// Loads a built-in map. Out-of-range numbers wrap, so that a rotation can
    /// simply keep counting.
    pub fn load(index: usize) -> Self {
        let source = if index == Self::TUTORIAL {
            &TUTORIAL
        } else if (Self::LAUNDRY..Self::CAMPAIGN).contains(&index) {
            &PLACES[index - Self::LAUNDRY]
        } else if index >= Self::CAMPAIGN {
            let missions = campaign::MISSIONS;
            return Self::stage(&missions[(index - Self::CAMPAIGN) % missions.len()]);
        } else {
            &SOURCES[index % Self::COUNT]
        };
        Self::parse(source.name, source.theme, source.rows)
    }

    /// The place of a mission, the way it is when the mission starts.
    fn stage(mission: &'static Mission) -> Self {
        let mut map = Self::load(mission.map);
        map.mission = Some(mission);
        map.spawns = vec![tile_center(mission.start.into())];
        for (at, _, open) in mission.gates {
            map.gates.push(IVec2::from(*at));
            map.set_gate(map.gates.len() - 1, *open);
        }
        map
    }

    fn parse(name: &'static str, theme: Theme, rows: &str) -> Self {
        let rows: Vec<&str> = rows.trim().lines().collect();
        let size = IVec2::new(rows[0].len() as i32, rows.len() as i32);
        let mut map = Self {
            name,
            theme,
            size,
            tiles: Vec::with_capacity((size.x * size.y) as usize),
            spawns: Vec::new(),
            pickups: Vec::new(),
            gates: Vec::new(),
            actors: Vec::new(),
            mission: None,
            time: 0.0,
        };
        for (z, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), size.x as usize, "{name}: row {z} is ragged");
            let mut floor = Floor::Concrete;
            for (x, c) in row.chars().enumerate() {
                let pos = tile_center(IVec2::new(x as i32, z as i32));
                let at = IVec2::new(x as i32, z as i32);
                let mut actor = |actor| map.actors.push((actor, pos));
                let mut pickup = |kind| map.pickups.push(Pickup { kind, pos });
                match c {
                    '#' | 'c' => {}
                    '|' => map.gates.push(at),
                    'd' => actor(Actor::Still),
                    'p' => actor(Actor::Pacer),
                    'e' => actor(Actor::Fighter),
                    'm' => actor(Actor::Double),
                    'l' => pickup(PickupKind::Gun(Weapon::Pistol)),
                    '.' => floor = Floor::Concrete,
                    ',' => floor = Floor::Grass,
                    '=' => floor = Floor::Metal,
                    '~' => floor = Floor::Water,
                    'S' => map.spawns.push(pos),
                    '+' => pickup(PickupKind::Health),
                    'a' => pickup(PickupKind::Ammo),
                    'g' => pickup(PickupKind::Gun(Weapon::Shotgun)),
                    'r' => pickup(PickupKind::Gun(Weapon::Rifle)),
                    other => panic!("{name}: unknown tile {other:?}"),
                }
                map.tiles.push(match c {
                    '#' | '|' => Tile::Wall,
                    'c' => Tile::Crate,
                    _ => Tile::Floor(floor),
                });
            }
        }
        // Found row by row, but numbered from west to east.
        map.gates.sort_by_key(|gate| gate.x);
        map
    }

    pub fn gate_open(&self, index: usize) -> bool {
        self.walkable(self.gates[index])
    }

    pub fn open_gate(&mut self, index: usize) {
        self.set_gate(index, true);
    }

    pub fn set_gate(&mut self, index: usize, open: bool) {
        let at = self.gates[index];
        self.tiles[(at.y * self.size.x + at.x) as usize] = if open {
            Tile::Floor(Floor::Metal)
        } else if self.mission.is_some_and(|mission| {
            let barrier =
                |(tile, gate, _): &(_, _, _)| IVec2::from(*tile) == at && *gate == Gate::Barrier;
            mission.gates.iter().any(barrier)
        }) {
            Tile::Crate
        } else {
            Tile::Wall
        };
    }

    /// The tile at a grid position. Everything outside the map is wall.
    pub fn tile(&self, at: IVec2) -> Tile {
        if at.cmplt(IVec2::ZERO).any() || at.cmpge(self.size).any() {
            return Tile::Wall;
        }
        self.tiles[(at.y * self.size.x + at.x) as usize]
    }

    pub fn floor_at(&self, pos: Vec2) -> Floor {
        match self.tile(tile_of(pos)) {
            Tile::Floor(floor) => floor,
            Tile::Wall | Tile::Crate => Floor::Concrete,
        }
    }

    pub fn walkable(&self, at: IVec2) -> bool {
        matches!(self.tile(at), Tile::Floor(_))
    }

    /// How high above the floor someone at a position stands.
    pub fn ground(&self, pos: Vec2) -> f32 {
        match self.tile(tile_of(pos)) {
            Tile::Crate => CRATE_HEIGHT,
            Tile::Floor(_) | Tile::Wall => 0.0,
        }
    }

    /// Whether someone whose feet are at a height can be on a tile.
    fn passable(&self, at: IVec2, height: f32) -> bool {
        match self.tile(at) {
            Tile::Floor(_) => true,
            Tile::Crate => height > CRATE_HEIGHT - STEP_UP,
            Tile::Wall => false,
        }
    }

    /// Moves a player-sized circle, sliding along obstacles. Returns the new
    /// position and how much of the movement was blocked, 0..1.
    pub fn slide(&self, from: Vec2, step: Vec2, height: f32) -> (Vec2, f32) {
        // Steps longer than the radius could jump past a corner.
        let parts = (step.length() / (PLAYER_RADIUS * 0.5)).ceil().max(1.0);
        let mut pos = from;
        for _ in 0..parts as usize {
            pos = self.push_out(pos + step / parts, height);
        }
        let wanted = step.length();
        let blocked = if wanted > 1e-6 {
            (1.0 - (pos - from).dot(step) / (wanted * wanted)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (pos, blocked)
    }

    fn push_out(&self, mut pos: Vec2, height: f32) -> Vec2 {
        let center = tile_of(pos);
        // Direct neighbours first: resolving against a corner before the face
        // next to it would make players snag on the seams of a flat wall.
        const AROUND: [(i32, i32); 8] = [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];
        for (dx, dz) in AROUND {
            let at = center + IVec2::new(dx, dz);
            if self.passable(at, height) {
                continue;
            }
            let min = at.as_vec2() * TILE;
            let nearest = pos.clamp(min, min + TILE);
            let away = pos - nearest;
            let distance = away.length();
            if distance < PLAYER_RADIUS && distance > 1e-6 {
                pos = nearest + away * (PLAYER_RADIUS / distance);
            }
        }
        pos
    }

    /// Distance a bullet travels before a wall stops it, at most `range`.
    /// Crates are low enough to shoot over.
    pub fn raycast(&self, from: Vec2, dir: Vec2, range: f32) -> f32 {
        let mut at = tile_of(from);
        let step = IVec2::new(dir.x.signum() as i32, dir.y.signum() as i32);
        let next_edge = |at: i32, step: i32, from: f32, dir: f32| {
            if dir.abs() < 1e-9 {
                return f32::INFINITY;
            }
            ((at + (step > 0) as i32) as f32 * TILE - from) / dir
        };
        loop {
            let tx = next_edge(at.x, step.x, from.x, dir.x);
            let tz = next_edge(at.y, step.y, from.y, dir.y);
            let t = tx.min(tz);
            if t >= range {
                return range;
            }
            if tx < tz {
                at.x += step.x;
            } else {
                at.y += step.y;
            }
            if self.tile(at) == Tile::Wall {
                return t.max(0.0);
            }
        }
    }

    /// Whether the head of `to` is in view from the eyes of `from`. Unlike
    /// `can_see`, this takes into account that crates hide those who duck.
    pub fn sees(&self, from: &Stand, to: &Stand) -> bool {
        self.can_see(from.pos, to.pos) && !self.covered(from, to)
    }

    /// Whether a crate is in the way.
    fn covered(&self, from: &Stand, to: &Stand) -> bool {
        let (eyes, top) = (from.eyes(), to.top());
        if eyes.min(top) >= CRATE_HEIGHT {
            return false;
        }
        let steps = (from.pos.distance(to.pos) / 0.1).ceil().max(1.0);
        (0..=steps as usize).any(|i| {
            let t = i as f32 / steps;
            eyes + (top - eyes) * t < CRATE_HEIGHT
                && self.tile(tile_of(from.pos.lerp(to.pos, t))) == Tile::Crate
        })
    }

    /// Whether there is a crate to duck behind right here.
    pub fn has_cover(&self, pos: Vec2) -> bool {
        let at = tile_of(pos);
        [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y]
            .into_iter()
            .any(|way| self.tile(at + way) == Tile::Crate)
    }

    pub fn can_see(&self, from: Vec2, to: Vec2) -> bool {
        let line = to - from;
        let distance = line.length();
        distance < 1e-4
            || self.raycast(from, line / distance, distance) >= distance
                && !self.sheets().any(|(a, b)| crosses(from, to, a, b))
    }

    /// Where sheets hang right now, from one end to the other. They stop
    /// nobody and no bullet, but nobody can see through them.
    pub fn sheets(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        let rails = self.mission.map_or(&[][..], |mission| mission.rails);
        rails.iter().flat_map(|(from, to)| {
            let from = tile_center(IVec2::from(*from));
            let line = tile_center(IVec2::from(*to)) - from;
            let (length, dir) = (line.length(), line.normalize_or_zero());
            let first = (self.time * SHEET_SPEED).rem_euclid(SHEET_SPACING) - SHEET_SPACING;
            (0..)
                .map(move |i| first + i as f32 * SHEET_SPACING)
                .take_while(move |start| *start < length)
                .map(move |start| (start.max(0.0), (start + SHEET_LENGTH).min(length)))
                .filter(|(start, end)| end > start)
                .map(move |(start, end)| (from + dir * start, from + dir * end))
        })
    }

    /// The next point to walk to on a shortest path, or `None` if there is no
    /// path or `from` is already in the same tile as `to`.
    pub fn next_step(&self, from: Vec2, to: Vec2) -> Option<Vec2> {
        let (start, goal) = (tile_of(from), tile_of(to));
        // Someone on a crate can at least be walked up to.
        if start == goal || self.tile(goal) == Tile::Wall {
            return None;
        }
        // Search backwards from the goal, so the tile that reaches the start
        // is the one to step to.
        let index = |at: IVec2| (at.y * self.size.x + at.x) as usize;
        let mut seen = vec![false; self.tiles.len()];
        let mut queue = VecDeque::from([goal]);
        seen[index(goal)] = true;
        while let Some(at) = queue.pop_front() {
            for delta in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = at + delta;
                if next == start {
                    return Some(tile_center(at));
                }
                if self.walkable(next) && !seen[index(next)] {
                    seen[index(next)] = true;
                    queue.push_back(next);
                }
            }
        }
        None
    }
}

/// Whether the line from `a` to `b` crosses the one from `c` to `d`.
fn crosses(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let sides = |p: Vec2, q: Vec2, r: Vec2, s: Vec2| {
        (q - p).perp_dot(r - p) * (q - p).perp_dot(s - p) < 0.0
    };
    sides(a, b, c, d) && sides(c, d, a, b)
}

pub fn tile_of(pos: Vec2) -> IVec2 {
    (pos / TILE).floor().as_ivec2()
}

pub fn tile_center(at: IVec2) -> Vec2 {
    (at.as_vec2() + 0.5) * TILE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = Map> {
        (0..Map::COUNT).map(Map::load)
    }

    #[test]
    fn maps_are_closed() {
        for map in all() {
            for x in 0..map.size.x {
                for z in 0..map.size.y {
                    let edge = x == 0 || z == 0 || x == map.size.x - 1 || z == map.size.y - 1;
                    if edge {
                        assert_eq!(map.tile(IVec2::new(x, z)), Tile::Wall, "{}", map.name);
                    }
                }
            }
        }
    }

    #[test]
    fn every_spawn_and_pickup_is_reachable() {
        for map in all() {
            assert!(map.spawns.len() >= 4, "{}", map.name);
            let start = map.spawns[0];
            let places = map
                .spawns
                .iter()
                .copied()
                .chain(map.pickups.iter().map(|p| p.pos));
            for place in places.skip(1) {
                assert!(
                    map.next_step(start, place).is_some(),
                    "{} {place}",
                    map.name
                );
            }
        }
    }

    #[test]
    fn the_tutorial_leads_through_its_gates_one_by_one() {
        let mut map = Map::load(Map::TUTORIAL);
        let start = map.spawns[0];
        for i in 0..map.gates.len() {
            let beyond = tile_center(map.gates[i] + IVec2::X);
            assert!(
                map.next_step(start, beyond).is_none(),
                "gate {i} can be bypassed"
            );
            map.open_gate(i);
            assert!(
                map.next_step(start, beyond).is_some(),
                "gate {i} leads nowhere"
            );
        }
        for pickup in &map.pickups {
            assert!(map.next_step(start, pickup.pos).is_some());
        }
    }

    #[test]
    fn every_map_offers_both_guns_health_and_ammo() {
        for map in all() {
            for kind in [
                PickupKind::Health,
                PickupKind::Ammo,
                PickupKind::Gun(Weapon::Shotgun),
                PickupKind::Gun(Weapon::Rifle),
            ] {
                assert!(
                    map.pickups.iter().any(|p| p.kind == kind),
                    "{} {kind:?}",
                    map.name
                );
            }
        }
    }

    #[test]
    fn nobody_can_be_pushed_into_a_wall() {
        for map in all() {
            for spawn in &map.spawns {
                for i in 0..64 {
                    let yaw = i as f32 * 0.1;
                    let mut pos = *spawn;
                    for _ in 0..400 {
                        pos = map.slide(pos, crate::forward(yaw) * 0.12, 0.0).0;
                        assert!(map.walkable(tile_of(pos)), "{} {pos}", map.name);
                    }
                }
            }
        }
    }

    #[test]
    fn walking_straight_into_a_wall_is_blocked_and_along_it_is_not() {
        let map = Map::load(0);
        let corner = tile_center(IVec2::new(1, 1));
        let against = map.slide(corner, Vec2::new(0.0, -1.5), 0.0).0;
        assert!(map.slide(against, Vec2::new(0.0, -0.1), 0.0).1 > 0.99);
        let (moved, blocked) = map.slide(against, Vec2::new(0.1, 0.0), 0.0);
        assert!(blocked < 0.01);
        assert!((moved.x - against.x - 0.1).abs() < 1e-4);
    }

    #[test]
    fn walls_stop_bullets_and_crates_do_not() {
        let map = Map::load(0);
        // Row 1 of the warehouse: spawn at x=1, crate at x=6, wall at x=17.
        let from = tile_center(IVec2::new(1, 1));
        let hit = map.raycast(from, Vec2::X, 100.0);
        assert!((hit - (17.0 * TILE - from.x)).abs() < 1e-3, "{hit}");
        assert!(!map.can_see(from, tile_center(IVec2::new(3, 3))));
    }
}
