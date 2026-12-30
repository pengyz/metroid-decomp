//! Diagnostic probe for world-map reachability per area and missing-cell reasons.
//! Companion to docs/superpowers/plans/2026-12-30-modern-map-16px.md (Task 1).

use game_core::content::load_room_layout;
use game_core::map::world_room_number;
use game_core::room::room_connection_records;
use game_data::assets;
use game_domain::{DoorSide, RoomLayout};
use std::collections::{BTreeSet, VecDeque};

const W: u8 = 32;
const H: u8 = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Overlap,
    DoorEither,
    DoorBoth,
}

fn edges(l: &RoomLayout, side: &str) -> Vec<u16> {
    let rows = l.rows;
    let cols = l.columns;
    let mut v = Vec::new();
    match side {
        "l" => {
            for r in 0..rows {
                if l.is_passable(0, r) {
                    v.push(r);
                }
            }
        }
        "r" => {
            for r in 0..rows {
                if l.is_passable(cols - 1, r) {
                    v.push(r);
                }
            }
        }
        "t" => {
            for c in 0..cols {
                if l.is_passable(c, 0) {
                    v.push(c);
                }
            }
        }
        "b" => {
            for c in 0..cols {
                if l.is_passable(c, rows - 1) {
                    v.push(c);
                }
            }
        }
        _ => unreachable!(),
    }
    v
}

fn inter(a: &[u16], b: &[u16]) -> bool {
    a.iter().any(|x| b.contains(x))
}

fn neighbor(x: u8, y: u8, dx: i32, dy: i32) -> Option<(u8, u8)> {
    let nx = i32::from(x) + dx;
    let ny = i32::from(y) + dy;
    if nx < 0 || ny < 0 || nx >= i32::from(W) || ny >= i32::from(H) {
        return None;
    }
    world_room_number(nx as u8, ny as u8).map(|_| (nx as u8, ny as u8))
}

fn has_door(area: u8, room: u8, side: DoorSide) -> bool {
    room_connection_records(area, room)
        .map(|r| r.doors.iter().any(|d| d.side == side))
        .unwrap_or(false)
}

fn bfs(area: u8, rule: Rule) -> (BTreeSet<(u8, u8)>, usize, usize) {
    let hdr = assets::area_header(area);
    let start = (hdr.map_x, hdr.map_y);
    let mut seen: BTreeSet<(u8, u8)> = BTreeSet::new();
    let mut q = VecDeque::new();
    let mut room_ids: BTreeSet<u8> = BTreeSet::new();
    if world_room_number(start.0, start.1).is_none() {
        return (seen, 0, 0);
    }
    seen.insert(start);
    q.push_back(start);
    while let Some((x, y)) = q.pop_front() {
        let room = world_room_number(x, y).unwrap();
        room_ids.insert(room);
        let Some(cur) = load_room_layout(area, room) else {
            continue;
        };
        let cur_l = edges(&cur, "l");
        let cur_r = edges(&cur, "r");
        let cur_t = edges(&cur, "t");
        let cur_b = edges(&cur, "b");
        for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            let Some((nx, ny)) = neighbor(x, y, dx, dy) else {
                continue;
            };
            if seen.contains(&(nx, ny)) {
                continue;
            }
            let Some(nroom) = world_room_number(nx, ny) else {
                continue;
            };
            let Some(nl) = load_room_layout(area, nroom) else {
                continue;
            };
            let overlap = match (dx, dy) {
                (-1, 0) => inter(&cur_l, &edges(&nl, "r")),
                (1, 0) => inter(&cur_r, &edges(&nl, "l")),
                (0, -1) => inter(&cur_t, &edges(&nl, "b")),
                (0, 1) => inter(&cur_b, &edges(&nl, "t")),
                _ => false,
            };
            let door = match rule {
                Rule::Overlap => false,
                Rule::DoorEither => match (dx, dy) {
                    (-1, 0) => has_door(area, room, DoorSide::Left) || has_door(area, nroom, DoorSide::Right),
                    (1, 0) => has_door(area, room, DoorSide::Right) || has_door(area, nroom, DoorSide::Left),
                    _ => false,
                },
                Rule::DoorBoth => match (dx, dy) {
                    (-1, 0) => has_door(area, room, DoorSide::Left) && has_door(area, nroom, DoorSide::Right),
                    (1, 0) => has_door(area, room, DoorSide::Right) && has_door(area, nroom, DoorSide::Left),
                    _ => false,
                },
            };
            if overlap || door {
                seen.insert((nx, ny));
                q.push_back((nx, ny));
            }
        }
    }
    (seen, room_ids.len(), 0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "frontier" {
        frontier(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1));
        return;
    }
    if args.len() > 1 && args[1] == "room" {
        probe_room(
            args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0),
            args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0),
        );
        return;
    }
    if args.len() > 1 && args[1] == "grid" {
        print_grid();
        return;
    }
    if args.len() > 1 && args[1] == "areas" {
        print_area_grids();
        return;
    }
    let mut union: BTreeSet<(u8, u8)> = BTreeSet::new();
    let mut nonempty: BTreeSet<(u8, u8)> = BTreeSet::new();
    for y in 0..H {
        for x in 0..W {
            if world_room_number(x, y).is_some() {
                nonempty.insert((x, y));
            }
        }
    }
    for area in 0..5u8 {
        let hdr = assets::area_header(area);
        println!(
            "== area {area} start=({},{}) nonempty={}",
            hdr.map_x,
            hdr.map_y,
            nonempty.len()
        );
        for rule in [Rule::Overlap, Rule::DoorEither, Rule::DoorBoth] {
            let name = match rule {
                Rule::Overlap => "overlap",
                Rule::DoorEither => "door_either",
                Rule::DoorBoth => "door_both",
            };
            let (seen, nrooms, _) = bfs(area, rule);
            let missing: Vec<_> = nonempty.difference(&seen).cloned().collect();
            println!(
                "  {name}: cells={} rooms={} missing={}",
                seen.len(),
                nrooms,
                missing.len()
            );
            if rule == Rule::Overlap {
                for &(x, y) in &missing {
                    let room = world_room_number(x, y).unwrap();
                    println!("    missing ({x},{y}) room=0x{room:02X}");
                }
            }
            if rule == Rule::Overlap || rule == Rule::DoorEither {
                union.extend(seen.iter().copied());
            }
        }
    }
    println!("union(all areas, overlap+door_either)={}", union.len());
    // print overlap distribution
    let mut sets = Vec::new();
    for area in 0..5u8 {
        let (seen, _, _) = bfs(area, Rule::DoorEither);
        sets.push(seen);
    }
    for a in 0..5 {
        for b in a + 1..5 {
            let inter: Vec<_> = sets[a].intersection(&sets[b]).cloned().collect();
            if !inter.is_empty() {
                println!("overlap area{a}&area{b}: {} cells {:?}", inter.len(), inter);
            }
        }
    }
    let missing: Vec<_> = nonempty.difference(&union).cloned().collect();
    println!("cells missing from union: {} {:?}", missing.len(), missing);
    for &(x, y) in &missing {
        let room = world_room_number(x, y).unwrap();
        println!("  missing-union ({x},{y}) room=0x{room:02X}");
    }
}

#[allow(dead_code)]
fn frontier(area: u8) {
    use std::collections::BTreeSet;
    let hdr = assets::area_header(area);
    let start = (hdr.map_x, hdr.map_y);
    let mut seen: BTreeSet<(u8, u8)> = BTreeSet::new();
    let mut q = VecDeque::new();
    seen.insert(start);
    q.push_back(start);
    while let Some((x, y)) = q.pop_front() {
        let room = world_room_number(x, y).unwrap();
        let cur = load_room_layout(area, room).unwrap();
        for (dx, dy, side) in [(-1i32, 0i32, "L"), (1, 0, "R"), (0, -1, "T"), (0, 1, "B")] {
            let Some((nx, ny)) = neighbor(x, y, dx, dy) else {
                continue;
            };
            if seen.contains(&(nx, ny)) {
                continue;
            }
            let nroom = world_room_number(nx, ny).unwrap();
            let nl = load_room_layout(area, nroom).unwrap();
            let (ce, ne, door_cur, door_n) = match side {
                "L" => (
                    edges(&cur, "l"),
                    edges(&nl, "r"),
                    has_door(area, room, DoorSide::Left),
                    has_door(area, nroom, DoorSide::Right),
                ),
                "R" => (
                    edges(&cur, "r"),
                    edges(&nl, "l"),
                    has_door(area, room, DoorSide::Right),
                    has_door(area, nroom, DoorSide::Left),
                ),
                "T" => (edges(&cur, "t"), edges(&nl, "b"), false, false),
                "B" => (edges(&cur, "b"), edges(&nl, "t"), false, false),
                _ => unreachable!(),
            };
            if inter(&ce, &ne) || door_cur || door_n {
                seen.insert((nx, ny));
                q.push_back((nx, ny));
                println!("  expand ({x},{y}) r0x{room:02X} {side} -> ({nx},{ny}) r0x{nroom:02X} edge_overlap={} door_cur={door_cur} door_n={door_n} ce={:?} ne={:?}", inter(&ce, &ne), ce, ne);
            } else {
                println!("  reject ({x},{y}) r0x{room:02X} {side} -> ({nx},{ny}) r0x{nroom:02X} ce={:?} ne={:?} doors=({door_cur},{door_n})", ce, ne);
            }
        }
    }
    println!("area {area} reached {} cells", seen.len());
}

#[allow(dead_code)]
fn probe_room(area: u8, room: u8) {
    let Some(l) = load_room_layout(area, room) else {
        println!("room {area}/{room} missing");
        return;
    };
    let rec = room_connection_records(area, room);
    println!(
        "area{area} room0x{room:02X} passable={} l={:?} r={:?} t={:?} b={:?} doors={:?}",
        l.cells.iter().filter(|c| c.passable).count(),
        edges(&l, "l"),
        edges(&l, "r"),
        edges(&l, "t"),
        edges(&l, "b"),
        rec.as_ref().map(|r| r.doors.clone())
    );
    if let Some(f) = rec.as_ref() {
        println!("  records: doors={:?} elevators={:?}", f.doors, f.elevators);
    }
    for r in 0..l.rows {
        let mut line = String::new();
        for c in 0..l.columns {
            let cell = &l.cells[(r * l.columns + c) as usize];
            line.push(if cell.passable { '.' } else { '#' });
        }
        println!("  {r:2} {line}");
    }
}

#[allow(dead_code)]
fn print_grid() {
    // reachable under overlap-only union vs door_either union
    for (label, rule) in [("overlap", Rule::Overlap), ("door_either", Rule::DoorEither)] {
        let mut set = BTreeSet::new();
        for area in 0..5u8 {
            let (seen, _, _) = bfs(area, rule);
            set.extend(seen);
        }
        println!("=== grid {label} (# reachable by some area, ? non-empty missing, . empty)");
        for y in 0..H {
            let mut line = String::new();
            for x in 0..W {
                if world_room_number(x, y).is_none() {
                    line.push('.');
                } else if set.contains(&(x, y)) {
                    line.push('#');
                } else {
                    line.push('?');
                }
            }
            println!("{y:2} {line}");
        }
    }
}

#[allow(dead_code)]
fn print_area_grids() {
    for area in 0..5u8 {
        let (seen, cells, rooms) = bfs(area, Rule::Overlap);
        println!("=== area {area} cells={cells} rooms={rooms}");
        for y in 0..H {
            let mut line = String::new();
            for x in 0..W {
                let ch = match world_room_number(x, y) {
                    None => '.',
                    Some(_) if seen.contains(&(x, y)) => '#',
                    Some(_) => '?',
                };
                line.push(ch);
            }
            println!("{y:2} {line}");
        }
    }
}
