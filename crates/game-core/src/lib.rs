//! 阶段 1 模拟内核骨架（确定性、无 I/O、无平台依赖）。

#![forbid(unsafe_code)]

pub mod collision;
pub mod content;
pub mod door;
pub mod elevator;
pub mod ending;
pub mod enemies;
pub mod flow;
pub mod hud;
pub mod input;
pub mod map;
pub mod password;
pub mod pickup;
pub mod player;
pub mod projectile;
pub mod room;
pub mod scroll;
pub mod sim;
pub mod solid;
pub mod sound;
pub mod statues;
pub mod tile_blast;
pub mod tourian;
pub mod weapons;
pub mod world;
