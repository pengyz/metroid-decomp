//! 现代内核契约观测：语义状态/事件投影为规范 JSONL。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use game_core::ability::AbilitySet;
use game_core::enemies::{EnemyExplosionSlot, EnemySlot, MellowSlot, PipeBugHoleSlot, SkreeProjectileSlot};
use game_core::event::GameEvent;
use game_core::item::{ItemHistory, ItemKind, PowerUpSlot};
use game_core::mode::Mode;
use game_core::player::Facing;
use game_core::sim::Sim;

use crate::manifest::{header_line, json_string, local_frame, Provision, ScenarioSpec, EVENT_ORDER};

/// 顶层模式→契约 `flow.mode` 字符串。
pub fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Title => "title",
        Mode::Game => "game",
        Mode::Ending => "ending",
    }
}

/// 语义能量（十进制 0..=9999）→契约 `player.health` 原始两字节小端值
/// （四位 BCD：6999 → 0x6999；300 → 0x0300 = 768）。
pub fn health_raw(energy: u16) -> u16 {
    let thousands = (energy / 1000) % 10;
    let hundreds = (energy / 100) % 10;
    let tens = (energy / 10) % 10;
    let ones = energy % 10;
    (thousands << 12) | (hundreds << 8) | (tens << 4) | ones
}

/// 旧 `$6878` gear 位→语义能力（壳层 gear→语义边界；与 `Player::gear_from_abilities`
/// 互为逆映射，`MISSILES` 无 gear 位）。
pub fn abilities_from_gear(gear: u8) -> AbilitySet {
    let mut abilities = AbilitySet::empty();
    if gear & 1 != 0 {
        abilities = abilities.with(AbilitySet::BOMBS);
    }
    if gear & 2 != 0 {
        abilities = abilities.with(AbilitySet::HIGH_JUMP);
    }
    if gear & 4 != 0 {
        abilities = abilities.with(AbilitySet::LONG_BEAM);
    }
    if gear & 8 != 0 {
        abilities = abilities.with(AbilitySet::SCREW_ATTACK);
    }
    if gear & 16 != 0 {
        abilities = abilities.with(AbilitySet::MORPH_BALL);
    }
    if gear & 32 != 0 {
        abilities = abilities.with(AbilitySet::VARIA_SUIT);
    }
    if gear & 64 != 0 {
        abilities = abilities.with(AbilitySet::WAVE_BEAM);
    }
    if gear & 128 != 0 {
        abilities = abilities.with(AbilitySet::ICE_BEAM);
    }
    abilities
}

/// 契约 `player.facing` 字符串值。
pub fn facing_name(facing: Facing) -> &'static str {
    match facing {
        Facing::Right => "right",
        Facing::Left => "left",
    }
}

/// 语义槽行→契约十进制字节行（槽间 `|`、字段 `,`，无前导零/前缀）。
fn encode_slot_rows(rows: &[Vec<u8>]) -> String {
    rows.iter()
        .map(|row| row.iter().map(|value| value.to_string()).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>()
        .join("|")
}

/// 敌人/敌弹 32 字段编码（与 `tools/contract/oracle_adapter.py` 同序）。
pub fn encode_enemy_slot(slot: &EnemySlot) -> Vec<u8> {
    vec![
        slot.status,
        slot.enemy_type,
        slot.x,
        slot.y,
        slot.name_table_page,
        slot.health,
        slot.behavior.into_byte(),
        slot.movement_pattern,
        slot.movement_index,
        slot.movement_instruction(),
        slot.delay,
        slot.state_timer,
        slot.prev_status,
        slot.weapon_action,
        slot.special_attributes,
        slot.is_hit,
        slot.anim_frame,
        slot.anim_index,
        slot.anim_delay,
        slot.reset_anim_index,
        slot.radius_x,
        slot.radius_y,
        slot.speed_x as u8,
        slot.speed_y as u8,
        slot.speed_subpixel_x,
        slot.subpixel_y,
        slot.subpixel_x,
        slot.accel_y as u8,
        slot.accel_x as u8,
        slot.jump_displacement,
        slot.contact_response.into_byte(),
        slot.reserved,
    ]
}

pub fn encode_enemy_slots(slots: &[EnemySlot; 6]) -> String {
    encode_slot_rows(&slots.iter().map(encode_enemy_slot).collect::<Vec<_>>())
}

pub fn encode_enemy_explosions(slots: &[EnemyExplosionSlot; 4]) -> String {
    encode_slot_rows(
        &slots
            .iter()
            .map(|slot| {
                vec![
                    slot.status,
                    slot.y,
                    slot.x,
                    slot.sprite_control,
                    slot.delay,
                    slot.quantity,
                    slot.radius_y,
                    slot.radius_x,
                    slot.anim_frame,
                    slot.anim_delay,
                    slot.reset_anim_index,
                    slot.anim_index,
                    slot.name_table_page,
                ]
            })
            .collect::<Vec<_>>(),
    )
}

pub fn encode_enemy_skree_projectiles(slots: &[SkreeProjectileSlot; 4]) -> String {
    encode_slot_rows(
        &slots
            .iter()
            .map(|slot| vec![slot.die_delay, slot.y, slot.x, slot.name_table_page])
            .collect::<Vec<_>>(),
    )
}

pub fn encode_enemy_mellows(slots: &[MellowSlot; 4]) -> String {
    encode_slot_rows(
        &slots
            .iter()
            .map(|slot| {
                vec![
                    slot.status,
                    slot.y,
                    slot.x,
                    slot.name_table_page,
                    slot.attack_state,
                    slot.attack_timer,
                    slot.is_hit,
                ]
            })
            .collect::<Vec<_>>(),
    )
}

pub fn encode_enemy_pipe_bug_holes(slots: &[PipeBugHoleSlot; 4]) -> String {
    encode_slot_rows(
        &slots
            .iter()
            .map(|slot| vec![slot.status, slot.enemy_slot, slot.y, slot.x, slot.name_table_page])
            .collect::<Vec<_>>(),
    )
}

/// 两个 PowerUp 槽（type,y,x,hi；空槽 type=255）编码。
pub fn encode_power_up_slots(slots: &[PowerUpSlot; 2]) -> String {
    encode_slot_rows(
        &slots
            .iter()
            .map(|slot| vec![slot.kind.map_or(255, ItemKind::as_u8), slot.y, slot.x, slot.name_table])
            .collect::<Vec<_>>(),
    )
}

/// 唯一道具历史→旧 CreateItemID 两字节/lowercase hex 编码。
pub fn encode_item_history(history: &ItemHistory) -> String {
    let mut out = String::new();
    for id in history.entries() {
        let kind = id.kind.as_u8();
        let b0 = ((id.map_x & 7) << 5) | (id.map_y & 31);
        let b1 = ((kind << 2) & 252) | (id.map_x >> 3);
        out.push_str(&format!("{b0:02x}{b1:02x}"));
    }
    out
}

pub fn supported_field(field: &str) -> bool {
    matches!(
        field,
        "flow.mode"
            | "flow.title_routine"
            | "flow.ending_kind"
            | "flow.at_ending"
            | "player.health"
            | "player.position_x"
            | "player.position_y"
            | "player.action"
            | "player.facing"
            | "player.gear"
            | "player.energy_tanks"
            | "player.missiles"
            | "player.max_missiles"
            | "player.missile_mode"
            | "player.invulnerable"
            | "player.projectile_0"
            | "player.projectile_1"
            | "player.projectile_2"
            | "world.area"
            | "world.room"
            | "world.scroll_x"
            | "world.scroll_y"
            | "world.scroll_direction"
            | "world.map_x"
            | "world.map_y"
            | "world.door_entry_status"
            | "world.door_scroll_status"
            | "world.kraid_status"
            | "world.ridley_status"
            | "world.bridge_spawned"
            | "world.mother_brain_status"
            | "world.end_timer"
            | "enemy.slots"
            | "enemy.projectile_slots"
            | "enemy.explosions"
            | "enemy.skree_projectiles"
            | "enemy.mellows"
            | "enemy.pipe_bug_holes"
            | "item.history"
            | "item.power_up_slots"
            | "world.samus_in_lava"
            | "player.jump_displacement"
            | "player.velocity_y"
    )
}

/// 语义滚动方向→契约字符串。
pub fn scroll_direction_name(direction: game_core::ScrollDirection) -> &'static str {
    match direction {
        game_core::ScrollDirection::Up => "up",
        game_core::ScrollDirection::Down => "down",
        game_core::ScrollDirection::Left => "left",
        game_core::ScrollDirection::Right => "right",
    }
}

pub fn supported_event(event: &str) -> bool {
    matches!(
        event,
        "ending_reached"
            | "game_mode_changed"
            | "area_changed"
            | "room_entered"
            | "password_submitted"
            | "player_jumped"
            | "player_shot"
            | "player_beam_fired"
            | "player_missile_fired"
            | "player_bomb_placed"
            | "player_damaged"
            | "player_died"
            | "enemy_killed"
            | "item_collected"
            | "sfx_triggered"
    )
}

/// 现代内核契约观测器（语义投影，规范 JSONL）。
pub struct ModernObserver {
    spec: ScenarioSpec,
    out: BufWriter<File>,
    shots_dir: Option<PathBuf>,
    prev_area: Option<u8>,
    prev_room: Option<u8>,
    prev_sfx_used: Option<[u8; 3]>,
}

impl ModernObserver {
    /// 创建观测输出并写规范 header。仅支持阶段 1 语义投影的字段与事件；
    /// 场景声明其它字段/事件时显式报错（不静默丢观测项）。
    pub fn create(
        spec: ScenarioSpec,
        mapping_version: &str,
        build: &str,
        input_sha256: &str,
        out_path: &Path,
        shots_dir: Option<&Path>,
    ) -> io::Result<Self> {
        for f in &spec.observe_fields {
            if !supported_field(f) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("game-contract 不支持观察字段 {f:?}（manifest 声明了未实现的观测点）"),
                ));
            }
        }
        for e in &spec.observe_events {
            if !supported_event(e) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("game-contract 不支持观察事件 {e:?}（manifest 声明了未实现的观测点）"),
                ));
            }
        }
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut out = BufWriter::new(File::create(out_path)?);
        let header = header_line(&spec, mapping_version, build, input_sha256);
        out.write_all(header.as_bytes())?;
        out.write_all(b"\n")?;
        if let Some(dir) = shots_dir {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            spec,
            out,
            shots_dir: shots_dir.map(Path::to_path_buf),
            prev_area: None,
            prev_room: None,
            prev_sfx_used: None,
        })
    }

    /// 记录一帧：调度帧经 `local_frame` 映射（范围外跳过）；state 只写声明字段并按键排序，
    /// 事件按 `Sim` 产生顺序过滤声明项。
    pub fn needs_shot(&self, sched_frame: u32) -> bool {
        self.shots_dir.is_some()
            && local_frame(&self.spec, sched_frame)
                .map(|frame| self.spec.wants_shot(frame))
                .unwrap_or(false)
    }

    pub fn observe(
        &mut self,
        sim: &Sim,
        events: &[GameEvent],
        sched_frame: u32,
        shot: Option<&[u8]>,
    ) -> io::Result<()> {
        let Some(frame) = local_frame(&self.spec, sched_frame) else {
            return Ok(());
        };
        let state = state_json(&self.spec, sim);
        let area = sim.world().area.raw();
        let room = sim.contract_room_number();
        let mut pairs = event_pairs(&self.spec, events);
        pairs.extend(derived_events(
            &self.spec,
            self.prev_area,
            self.prev_room,
            area,
            room,
            mode_name(sim.mode()),
        ));
        let sfx_used = sim.sfx_used();
        pairs.extend(derived_sfx_events(&self.spec, self.prev_sfx_used, sfx_used));
        pairs.sort_by_key(|(rank, _)| *rank);
        let event_lines: Vec<String> = pairs.into_iter().map(|(_, line)| line).collect();
        writeln!(
            self.out,
            "{{\"events\":[{}],\"frame\":{},\"kind\":\"frame\",\"state\":{}}}",
            event_lines.join(","),
            frame,
            state
        )?;
        self.prev_area = Some(area);
        self.prev_room = Some(room);
        self.prev_sfx_used = Some(sfx_used);
        if let Some(dir) = &self.shots_dir {
            if self.spec.wants_shot(frame) {
                let rgb = shot.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "checkpoint 截图需要调用方提供渲染帧")
                })?;
                let path = dir.join(format!("{}-f{}.rgb", self.spec.id, frame));
                std::fs::write(&path, rgb)?;
            }
        }
        Ok(())
    }

    /// 收尾（flush）。
    pub fn finish(mut self) -> io::Result<()> {
        self.out.flush()
    }
}

fn state_json(spec: &ScenarioSpec, sim: &Sim) -> String {
    let player = sim.player();
    let projectiles = sim.projectiles();
    let projectile_value = |slot: usize| {
        json_string(
            projectiles
                .get(slot)
                .map(|p| p.state.contract_name())
                .unwrap_or("empty"),
        )
    };
    let mut pairs: Vec<(String, String)> = Vec::with_capacity(spec.observe_fields.len());
    for field in &spec.observe_fields {
        let value = match field.as_str() {
            "flow.mode" => json_string(mode_name(sim.mode())),
            "flow.title_routine" => sim.title_routine().to_string(),
            "flow.ending_kind" => sim.ending_kind().to_string(),
            "flow.at_ending" => (sim.at_ending() != 0).to_string(),
            "player.health" => {
                let raw = player.map(|p| health_raw(p.health.energy)).unwrap_or(0);
                raw.to_string()
            }
            "player.position_x" => player.map(|p| (p.position.x & 255) as u8).unwrap_or(0).to_string(),
            "player.position_y" => player.map(|p| (p.position.y & 255) as u8).unwrap_or(0).to_string(),
            "player.action" => json_string(player.map(|p| p.action.contract_name()).unwrap_or("standing")),
            "player.facing" => json_string(player.map(|p| facing_name(p.facing)).unwrap_or("right")),
            "player.gear" => player.map(|p| p.gear_from_abilities()).unwrap_or(0).to_string(),
            "player.energy_tanks" => sim.energy_tank_count().to_string(),
            "player.missiles" => player.map(|p| p.missiles).unwrap_or(0).to_string(),
            "player.max_missiles" => player.map(|p| p.max_missiles).unwrap_or(0).to_string(),
            "player.missile_mode" => player.map(|p| p.missile_mode).unwrap_or(false).to_string(),
            "player.invulnerable" => player.map(|p| p.invulnerable_frames > 0).unwrap_or(false).to_string(),
            "player.jump_displacement" => player.map(|p| p.jump_displacement()).unwrap_or(0).to_string(),
            "player.velocity_y" => player.map(|p| p.velocity_y_int()).unwrap_or(0).to_string(),
            "player.projectile_0" => projectile_value(0),
            "player.projectile_1" => projectile_value(1),
            "player.projectile_2" => projectile_value(2),
            "world.area" => sim.world().area.raw().to_string(),
            "world.room" => sim.contract_room_number().to_string(),
            "world.scroll_x" => sim.scroll_x().to_string(),
            "world.scroll_y" => sim.scroll_y().to_string(),
            "world.scroll_direction" => json_string(scroll_direction_name(sim.scroll_direction())),
            "world.map_x" => sim.map_x().to_string(),
            "world.map_y" => sim.map_y().to_string(),
            "world.door_entry_status" => sim.door_entry_status().to_string(),
            "world.door_scroll_status" => sim.door_scroll_status().to_string(),
            "world.samus_in_lava" => player.map(|p| p.in_lava()).unwrap_or(false).to_string(),
            "world.kraid_status" => sim.kraid_status().to_string(),
            "world.ridley_status" => sim.ridley_status().to_string(),
            "world.bridge_spawned" => sim.bridge_spawned().to_string(),
            "world.mother_brain_status" => sim.mother_brain_status().to_string(),
            "world.end_timer" => sim.end_timer().to_string(),
            "enemy.slots" => json_string(&encode_enemy_slots(sim.enemy_slots())),
            "enemy.projectile_slots" => json_string(&encode_enemy_slots(sim.enemy_projectile_slots())),
            "enemy.explosions" => json_string(&encode_enemy_explosions(sim.enemy_explosions())),
            "enemy.skree_projectiles" => json_string(&encode_enemy_skree_projectiles(sim.enemy_skree_projectiles())),
            "enemy.mellows" => json_string(&encode_enemy_mellows(sim.enemy_mellows())),
            "enemy.pipe_bug_holes" => json_string(&encode_enemy_pipe_bug_holes(sim.enemy_pipe_bug_holes())),
            "item.history" => json_string(&encode_item_history(sim.item_history())),
            "item.power_up_slots" => json_string(&encode_power_up_slots(sim.power_up_slots())),
            _ => unreachable!("ModernObserver::create 已校验观察字段"),
        };
        pairs.push((field.clone(), value));
    }
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let body: Vec<String> = pairs
        .into_iter()
        .map(|(k, v)| format!("{}:{}", json_string(&k), v))
        .collect();
    format!("{{{}}}", body.join(","))
}

fn event_rank(id: &str) -> usize {
    EVENT_ORDER
        .iter()
        .position(|e| *e == id)
        .expect("modern 事件 id 必须在契约 EVENT_ORDER 中")
}

fn event_pairs(spec: &ScenarioSpec, events: &[GameEvent]) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    for ev in events {
        let (id, data) = match ev {
            GameEvent::GameModeChanged { mode } => (
                "game_mode_changed",
                format!("{{\"mode\":{}}}", json_string(mode_name(*mode))),
            ),
            GameEvent::PlayerJumped => ("player_jumped", "{\"player_status\":2}".to_string()),
            GameEvent::PlayerShot => ("player_shot", "{}".to_string()),
            GameEvent::PlayerBeamFired => ("player_beam_fired", "{}".to_string()),
            GameEvent::PlayerMissileFired => ("player_missile_fired", "{}".to_string()),
            GameEvent::PlayerBombPlaced => ("player_bomb_placed", "{}".to_string()),
            GameEvent::PlayerDamaged { health } => (
                "player_damaged",
                format!("{{\"health\":{}}}", health_raw(health.energy)),
            ),
            GameEvent::PlayerDied => ("player_died", "{}".to_string()),
            GameEvent::EnemyKilled { enemy_type } => ("enemy_killed", format!("{{\"enemy_type\":{}}}", enemy_type)),
            GameEvent::ItemCollected { total } => ("item_collected", format!("{{\"total\":{total}}}")),
            GameEvent::EndingReached { ending_kind } => {
                ("ending_reached", format!("{{\"ending_kind\":{ending_kind}}}"))
            }
            GameEvent::PasswordSubmitted { accepted } => ("password_submitted", format!("{{\"accepted\":{accepted}}}")),
        };
        if !spec.observe_events.iter().any(|e| e == id) {
            continue;
        }
        out.push((
            event_rank(id),
            format!("{{\"data\":{},\"type\":{}}}", data, json_string(id)),
        ));
    }
    out
}

fn events_json(spec: &ScenarioSpec, events: &[GameEvent]) -> Vec<String> {
    let mut out = event_pairs(spec, events);
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, line)| line).collect()
}

/// legacy `detect_events` 的 area_changed/room_entered 语义（由上一观测帧的状态推导）。
fn derived_events(
    spec: &ScenarioSpec,
    prev_area: Option<u8>,
    prev_room: Option<u8>,
    area: u8,
    room: u8,
    mode: &str,
) -> Vec<(usize, String)> {
    let declared = |eid: &str| spec.observe_events.iter().any(|e| e == eid);
    let mut out = Vec::new();
    if let Some(prev) = prev_area {
        if prev != area && declared("area_changed") {
            out.push((
                event_rank("area_changed"),
                format!("{{\"data\":{{\"area\":{area}}},\"type\":\"area_changed\"}}"),
            ));
        }
    }
    if let Some(prev) = prev_room {
        if prev != room && mode == "game" && declared("room_entered") {
            out.push((
                event_rank("room_entered"),
                format!("{{\"data\":{{\"area\":{area},\"room\":{room}}},\"type\":\"room_entered\"}}"),
            ));
        }
    }
    out
}

/// `sfx_used[0..3]` 的 0→非 0 差分（与 legacy 检测器同条件；channel 1..3）。
fn derived_sfx_events(spec: &ScenarioSpec, prev: Option<[u8; 3]>, cur: [u8; 3]) -> Vec<(usize, String)> {
    let declared = spec.observe_events.iter().any(|e| e == "sfx_triggered");
    if !declared {
        return Vec::new();
    }
    let Some(prev) = prev else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for channel in 0..3 {
        if prev[channel] == 0 && cur[channel] != 0 {
            out.push((
                event_rank("sfx_triggered"),
                format!(
                    "{{\"data\":{{\"channel\":{}}},\"type\":\"sfx_triggered\"}}",
                    channel + 1
                ),
            ));
        }
    }
    out
}

/// 在本地帧 `local_frame` 的 `tick` 之前应用该帧的 `provisions`（声明顺序；
/// 同帧多条互不干扰；`player` 尚未创建时显式报错）。
///
/// 分段验证放置组：同帧的 `room`/`map_x`/`map_y`（必填）与 `area`/`player_x`/
/// `player_y`/`direction`（可选；`area` 缺省当前区）合成一次 [`Sim::place_room`]
/// （复刻原版夹具注入：写四字节触发门滚屏 pan，目标房装进另一页、旧房留活动页；
/// 跨区时先做 `switch_area_placement` 数据切换，详见 `Sim::place_room`）；
/// pan 启动/载房的 1 拍相位与其余已知差见
/// `docs/findings/placement-provision-known-gaps.md`。
/// 其余 provision 按原语义调用玩家 setter。
///
/// 放置组的 `direction` 与 `tools/contract/oracle_driver.py` 的夹具约定一致：
/// pan 结束 `ToggleScroll` 把 `ScrollDir` 翻成 Up，夹具在 `frame+140` 写回横向
/// 方向（组内 `direction`，缺省 Left=2）——这里在 `local_frame == frame+140`
/// 时对 modern 做同一写回（`Sim::set_scroll_direction`）。
pub fn apply_provisions(sim: &mut Sim, provisions: &[Provision], local_frame: u32) -> io::Result<()> {
    // 夹具 +140 帧方向写回（即使该帧没有别的 provisions 也要执行）。
    if let Some(place_frame) = local_frame.checked_sub(140) {
        if provisions.iter().any(|p| p.frame == place_frame && p.name == "room") {
            let direction = match provisions
                .iter()
                .find(|p| p.frame == place_frame && p.name == "direction")
            {
                None => game_core::ScrollDirection::Left,
                Some(p) => game_core::ScrollDirection::from_code(p.value as u8).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("provision direction 越界: {}", p.value),
                    )
                })?,
            };
            sim.set_scroll_direction(direction);
        }
    }
    let frame_provisions: Vec<&Provision> = provisions.iter().filter(|p| p.frame == local_frame).collect();
    if frame_provisions.is_empty() {
        return Ok(());
    }
    // 防御性检查：manifest/schema 已在解析期拒绝同帧 room+door_entry_status；
    // 这里再拒绝一次，避免直接调用方绕过解析器时被静默覆盖（room 组写 $0056=1）。
    if frame_provisions.iter().any(|p| p.name == "room")
        && frame_provisions.iter().any(|p| p.name == "door_entry_status")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "provision 同帧不得同时含 room 与 door_entry_status（room 组写 $0056=1）",
        ));
    }
    const PLACEMENT_NAMES: [&str; 7] = ["area", "room", "map_x", "map_y", "player_x", "player_y", "direction"];
    let find = |name: &str| frame_provisions.iter().find(|p| p.name == name).map(|p| p.value);
    if find("room").is_some() {
        let room = find("room").expect("room 存在");
        let map_x = find("map_x").ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("provision 放置组（本地帧 {local_frame}）缺 map_x"),
            )
        })?;
        let map_y = find("map_y").ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("provision 放置组（本地帧 {local_frame}）缺 map_y"),
            )
        })?;
        let direction = match find("direction") {
            None => game_core::ScrollDirection::Left,
            Some(value) => game_core::ScrollDirection::from_code(value as u8).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision direction 越界: {value}"),
                )
            })?,
        };
        let (current_x, current_y) = sim
            .player()
            .map(|p| (i64::from(p.position.x), i64::from(p.position.y)))
            .unwrap_or((0, 0));
        let mut x = current_x;
        let mut y = current_y;
        if let Some(value) = find("player_x") {
            if !(0..=255).contains(&value) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision player_x 越界: {value}"),
                ));
            }
            x = value;
        }
        if let Some(value) = find("player_y") {
            if !(0..=255).contains(&value) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision player_y 越界: {value}"),
                ));
            }
            y = value;
        }
        for (name, value, range) in [
            ("room", room, 0..=255),
            ("map_x", map_x, 0..=31),
            ("map_y", map_y, 0..=31),
        ] {
            if !range.contains(&value) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision {name} 越界: {value}"),
                ));
            }
        }
        // 方向不进 place_room：夹具写 `$0049=3`（Right）起 pan，结束翻 Up，
        // `direction` 只在 +140 帧写回（见函数文档与上方 restore 逻辑）。
        let _ = direction;
        let area = match find("area") {
            None => sim.world().area.raw(),
            Some(value) if (0..=4).contains(&value) => value as u8,
            Some(value) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision area 越界: {value}"),
                ))
            }
        };
        if !sim.place_room(area, room as u8, map_x as u8, map_y as u8, x as i32, y as i32) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("provision room 目标房间数据不可用: area={area} room={room} map=({map_x},{map_y})"),
            ));
        }
    }
    for provision in &frame_provisions {
        if PLACEMENT_NAMES.contains(&provision.name.as_str()) {
            continue;
        }
        // 门过渡状态不依赖玩家：必须在 player 借用前处理。
        if provision.name == "door_entry_status" {
            if !(0..=5).contains(&provision.value) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision door_entry_status 越界: {}", provision.value),
                ));
            }
            sim.set_door_entry_status(provision.value as u8);
            continue;
        }
        // 雕像/进度状态（$687B/$687C）同样不依赖玩家。
        if provision.name == "kraid_status" || provision.name == "ridley_status" {
            if !(0..=255).contains(&provision.value) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("provision {} 越界: {}", provision.name, provision.value),
                ));
            }
            let kind = if provision.name == "kraid_status" {
                game_core::StatueKind::Kraid
            } else {
                game_core::StatueKind::Ridley
            };
            sim.set_statue_status(kind, provision.value as u8);
            continue;
        }
        let Some(player) = sim.player_mut() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("provisions 指定于本地帧 {local_frame}，但该帧 player 尚未创建（需在玩家就绪后应用）"),
            ));
        };
        match provision.name.as_str() {
            "gear" => {
                if !(0..=255).contains(&provision.value) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("provision gear 越界: {}", provision.value),
                    ));
                }
                player.set_abilities(abilities_from_gear(provision.value as u8));
            }
            "missiles" => {
                if !(0..=255).contains(&provision.value) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("provision missiles 越界: {}", provision.value),
                    ));
                }
                player.set_missiles(provision.value as u8);
            }
            "max_missiles" => {
                if !(0..=255).contains(&provision.value) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("provision max_missiles 越界: {}", provision.value),
                    ));
                }
                player.set_max_missiles(provision.value as u8);
            }
            "missile_mode" => {
                if !(0..=1).contains(&provision.value) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("provision missile_mode 越界: {}", provision.value),
                    ));
                }
                player.set_missile_mode(provision.value != 0);
            }
            "health" => {
                if !(0..=999).contains(&provision.value) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("provision health 越界: {}", provision.value),
                    ));
                }
                player.set_energy(provision.value as u16);
            }
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("未知 provision 名称: {other:?}"),
                ))
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    use super::*;
    fn test_sim() -> Option<game_core::sim::Sim> {
        crate::runner::ensure_content_pack().expect("内容包初始化失败");
        game_core::sim::Sim::new()
    }
    use crate::runner::{run_scripted_modern, run_scripted_modern_with_audio};
    use game_app::script::Script;
    use game_core::input::{Buttons, InputFrame};
    use game_core::mode::Mode;
    use std::path::PathBuf;

    fn spec_for_s1_title() -> ScenarioSpec {
        ScenarioSpec {
            id: "s1-title-start".to_string(),
            file: "cases/s1-title-start.txt".to_string(),
            kind: "scenario_case".to_string(),
            start_frame: 1,
            end_frame: 400,
            frames: 400,
            pre_roll_frames: 0,
            build: "test".to_string(),
            observe_fields: vec![
                "flow.mode".to_string(),
                "player.position_x".to_string(),
                "player.position_y".to_string(),
            ],
            observe_events: vec!["game_mode_changed".to_string()],
            checkpoints: vec![362, 400],
            shot_range: None,
            provisions: vec![],
        }
    }

    fn spec_for_s2_probe(fields: &[&str], events: &[&str], provisions: Vec<Provision>) -> ScenarioSpec {
        ScenarioSpec {
            id: "s2-probe".to_string(),
            file: "cases/s1-title-start.txt".to_string(),
            kind: "scenario_case".to_string(),
            start_frame: 1,
            end_frame: 400,
            frames: 400,
            pre_roll_frames: 0,
            build: "test".to_string(),
            observe_fields: fields.iter().map(|s| s.to_string()).collect(),
            observe_events: events.iter().map(|s| s.to_string()).collect(),
            checkpoints: vec![],
            shot_range: None,
            provisions,
        }
    }

    #[test]
    fn health_raw_encodes_bcd_contract_value() {
        assert_eq!(health_raw(0), 0);
        assert_eq!(health_raw(99), 153);
        assert_eq!(health_raw(300), 768);
        assert_eq!(health_raw(256), 598);
        assert_eq!(health_raw(1500), 0x1500);
        assert_eq!(health_raw(6999), 27033);
        assert_eq!(health_raw(9999), 39321);
    }

    #[test]
    fn mode_name_maps_contract_values() {
        assert_eq!(mode_name(Mode::Title), "title");
        assert_eq!(mode_name(Mode::Game), "game");
        assert_eq!(mode_name(Mode::Ending), "ending");
    }

    #[test]
    fn modern_observer_projects_title_start_timeline() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let out: PathBuf = std::env::temp_dir().join(format!("modern-observer-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let obs = ModernObserver::create(
            spec_for_s1_title(),
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "test",
            "0000000000000000000000000000000000000000000000000000000000000000",
            &out,
            None,
        )
        .unwrap();
        let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
        let mut observer = obs;
        let mut events_at_351 = Vec::new();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
            if frame == 351 {
                events_at_351 = events.clone();
            }
            observer.observe(&sim, &events, frame, None).unwrap();
        }
        observer.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 401);
        assert!(lines[0].contains("\"kind\":\"header\""));
        assert!(lines[0].contains("\"emitter\":{\"build\":\"test\",\"kind\":\"impl\",\"tool\":\"game-shell-pc\"}"));
        assert!(
            lines[100].contains("\"state\":{\"flow.mode\":\"title\",\"player.position_x\":0,\"player.position_y\":0}")
        );
        assert!(lines[350].contains("\"frame\":350,"));
        assert_eq!(lines[351].contains("\"type\":\"game_mode_changed\""), true);
        assert!(lines[351].contains("\"mode\":\"game\""));
        assert!(lines[362].contains("\"player.position_x\":128,\"player.position_y\":176"));
        assert_eq!(events_at_351, vec![GameEvent::GameModeChanged { mode: Mode::Game }]);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn observer_writes_checkpoint_shots_only_when_requested() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "modern-shots-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let shots = dir.join("shots");
        let out = dir.join("impl.jsonl");
        std::fs::create_dir_all(&dir).unwrap();
        let spec = spec_for_s1_title();
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let mut obs = ModernObserver::create(spec.clone(), mapping, "test", &sha, &out, Some(&shots)).unwrap();
        let mut sim = test_sim().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
            obs.observe(&sim, &events, frame, Some(&vec![frame as u8; 256 * 240 * 3]))
                .unwrap();
        }
        obs.finish().unwrap();
        let first = std::fs::read(shots.join("s1-title-start-f362.rgb")).unwrap();
        assert_eq!(first.len(), 256 * 240 * 3);
        assert!(shots.join("s1-title-start-f400.rgb").exists());
        assert!(!shots.join("s1-title-start-f100.rgb").exists());
        // 确定性：再跑一次同帧截图字节一致。
        let out2 = dir.join("impl2.jsonl");
        let shots2 = dir.join("shots2");
        let mut obs = ModernObserver::create(spec, mapping, "test", &sha, &out2, Some(&shots2)).unwrap();
        let mut sim = test_sim().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
            obs.observe(&sim, &events, frame, Some(&vec![frame as u8; 256 * 240 * 3]))
                .unwrap();
        }
        obs.finish().unwrap();
        assert_eq!(first, std::fs::read(shots2.join("s1-title-start-f362.rgb")).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn abilities_from_gear_maps_all_bits_and_excludes_missiles() {
        assert_eq!(abilities_from_gear(0), AbilitySet::empty());
        assert_eq!(abilities_from_gear(1), AbilitySet::empty().with(AbilitySet::BOMBS));
        assert_eq!(abilities_from_gear(2), AbilitySet::empty().with(AbilitySet::HIGH_JUMP));
        assert_eq!(abilities_from_gear(4), AbilitySet::empty().with(AbilitySet::LONG_BEAM));
        assert_eq!(
            abilities_from_gear(8),
            AbilitySet::empty().with(AbilitySet::SCREW_ATTACK)
        );
        assert_eq!(
            abilities_from_gear(16),
            AbilitySet::empty().with(AbilitySet::MORPH_BALL)
        );
        assert_eq!(
            abilities_from_gear(32),
            AbilitySet::empty().with(AbilitySet::VARIA_SUIT)
        );
        assert_eq!(abilities_from_gear(64), AbilitySet::empty().with(AbilitySet::WAVE_BEAM));
        assert_eq!(abilities_from_gear(128), AbilitySet::empty().with(AbilitySet::ICE_BEAM));
        let all = abilities_from_gear(255);
        for ability in [
            AbilitySet::MORPH_BALL,
            AbilitySet::BOMBS,
            AbilitySet::ICE_BEAM,
            AbilitySet::WAVE_BEAM,
            AbilitySet::LONG_BEAM,
            AbilitySet::HIGH_JUMP,
            AbilitySet::VARIA_SUIT,
            AbilitySet::SCREW_ATTACK,
        ] {
            assert!(all.has(ability), "gear 255 应含 {ability:?}");
        }
        assert!(!all.has(AbilitySet::MISSILES));
        let mut player = game_core::player::Player::new_ready();
        for gear in 0..=255u8 {
            player.set_abilities(abilities_from_gear(gear));
            assert_eq!(player.gear_from_abilities(), gear);
        }
        assert_eq!(facing_name(Facing::Right), "right");
        assert_eq!(facing_name(Facing::Left), "left");
    }

    #[test]
    fn observer_projects_s2_fields_and_events_json_sorts_contract_order() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let fields = [
            "flow.mode",
            "player.action",
            "player.facing",
            "player.gear",
            "player.health",
            "player.invulnerable",
            "player.max_missiles",
            "player.missile_mode",
            "player.missiles",
            "player.position_x",
            "player.position_y",
            "player.projectile_0",
            "player.projectile_1",
            "player.projectile_2",
        ];
        let events = [
            "game_mode_changed",
            "player_jumped",
            "player_shot",
            "player_beam_fired",
            "player_missile_fired",
            "player_bomb_placed",
            "player_damaged",
            "player_died",
        ];
        let spec = spec_for_s2_probe(&fields, &events, vec![]);
        let out: PathBuf = std::env::temp_dir().join(format!("modern-s2-fields-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let mut obs = ModernObserver::create(spec.clone(), mapping, "test", &sha, &out, None).unwrap();
        let mut sim = test_sim().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
            obs.observe(&sim, &events, frame, Some(&vec![frame as u8; 256 * 240 * 3]))
                .unwrap();
        }
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[300].contains("\"player.action\":\"standing\""), "{}", lines[300]);
        let f362 = lines[362];
        for frag in [
            "\"player.action\":\"standing\"",
            "\"player.facing\":\"right\"",
            "\"player.gear\":0",
            "\"player.health\":768",
            "\"player.invulnerable\":false",
            "\"player.max_missiles\":0",
            "\"player.missile_mode\":false",
            "\"player.missiles\":0",
            "\"player.position_x\":128",
            "\"player.position_y\":176",
            "\"player.projectile_0\":\"empty\"",
            "\"player.projectile_1\":\"empty\"",
            "\"player.projectile_2\":\"empty\"",
        ] {
            assert!(f362.contains(frag), "f362 缺 {frag}: {f362}");
        }
        let raw = vec![
            GameEvent::PlayerDamaged {
                health: game_core::player::Health { energy: 300 },
            },
            GameEvent::PlayerBeamFired,
            GameEvent::PlayerShot,
            GameEvent::GameModeChanged { mode: Mode::Game },
            GameEvent::PlayerMissileFired,
            GameEvent::PlayerBombPlaced,
            GameEvent::PlayerDied,
            GameEvent::PlayerJumped,
        ];
        let evs = events_json(&spec, &raw);
        let types: Vec<&str> = evs
            .iter()
            .map(|line| {
                if line.contains("\"player_damaged\"") {
                    "player_damaged"
                } else if line.contains("\"player_jumped\"") {
                    "player_jumped"
                } else if line.contains("\"player_shot\"") {
                    "player_shot"
                } else if line.contains("\"player_beam_fired\"") {
                    "player_beam_fired"
                } else if line.contains("\"player_missile_fired\"") {
                    "player_missile_fired"
                } else if line.contains("\"player_bomb_placed\"") {
                    "player_bomb_placed"
                } else if line.contains("\"player_died\"") {
                    "player_died"
                } else {
                    "game_mode_changed"
                }
            })
            .collect();
        assert_eq!(
            types,
            vec![
                "game_mode_changed",
                "player_jumped",
                "player_shot",
                "player_beam_fired",
                "player_missile_fired",
                "player_bomb_placed",
                "player_damaged",
                "player_died",
            ]
        );
        assert!(evs.iter().any(|l| l.contains("\"health\":768")), "{:?}", evs);
        // observe_events 过滤：未声明的事件不得写出。
        let mut filtered = spec.clone();
        filtered.observe_events = vec!["player_shot".into(), "game_mode_changed".into()];
        let f = events_json(&filtered, &raw);
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f.iter().any(|l| l.contains("\"player_shot\"")), "{f:?}");
        assert!(f.iter().any(|l| l.contains("\"game_mode_changed\"")), "{f:?}");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn provisions_apply_before_tick_and_error_before_player_exists() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = test_sim().unwrap();
        let early = vec![Provision {
            frame: 100,
            name: "health".into(),
            value: 150,
        }];
        let err = apply_provisions(&mut sim, &early, 100).unwrap_err();
        assert!(err.to_string().contains("player 尚未创建"), "{err}");
        for frame in 1..=362u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        // f362 末玩家已经创建；f363 tick 前应用。
        let p = vec![
            Provision {
                frame: 363,
                name: "gear".into(),
                value: 255,
            },
            Provision {
                frame: 363,
                name: "missiles".into(),
                value: 2,
            },
            Provision {
                frame: 363,
                name: "max_missiles".into(),
                value: 3,
            },
            Provision {
                frame: 363,
                name: "missile_mode".into(),
                value: 1,
            },
            Provision {
                frame: 363,
                name: "health".into(),
                value: 150,
            },
        ];
        apply_provisions(&mut sim, &p, 363).unwrap();
        {
            let player = sim.player().unwrap();
            assert_eq!(player.gear_from_abilities(), 255);
            assert_eq!(player.missiles, 2);
            assert_eq!(player.max_missiles, 3);
            assert!(player.missile_mode);
            assert_eq!(player.health.energy, 150);
            assert!(player.low_health_beep);
        }

        // 经 run_scripted_modern：f363 tick 后观测到应用值；f362 末仍为初始值。
        let spec = spec_for_s2_probe(
            &[
                "player.gear",
                "player.missiles",
                "player.max_missiles",
                "player.missile_mode",
                "player.health",
            ],
            &[],
            p.clone(),
        );
        let out: PathBuf = std::env::temp_dir().join(format!("modern-provisions-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let obs = ModernObserver::create(spec, mapping, "test", &sha, &out, None).unwrap();
        let script = Script::parse("310-310 START\n350-350 START").unwrap();
        run_scripted_modern(&script, 365, &p, Some(obs)).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[362].contains("\"player.health\":768"), "{}", lines[362]);
        assert!(lines[362].contains("\"player.gear\":0"), "{}", lines[362]);
        assert!(lines[363].contains("\"player.health\":336"), "{}", lines[363]);
        assert!(lines[363].contains("\"player.gear\":255"), "{}", lines[363]);
        assert!(lines[363].contains("\"player.missiles\":2"), "{}", lines[363]);
        assert!(lines[363].contains("\"player.max_missiles\":3"), "{}", lines[363]);
        assert!(lines[363].contains("\"player.missile_mode\":true"), "{}", lines[363]);
        let _ = std::fs::remove_file(&out);

        // tick 前错帧（早于玩家创建）让 run_scripted_modern 报错。
        let bad = vec![Provision {
            frame: 100,
            name: "health".into(),
            value: 1,
        }];
        let err = run_scripted_modern(&script, 120, &bad, None).unwrap_err();
        assert!(err.to_string().contains("player 尚未创建"), "{err}");
    }

    #[test]
    fn provisions_apply_before_tick_and_only_on_exact_frame() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        // f802 是 intro lock 结束、玩家开始 tick 的首帧。
        // 若 provisions 在 tick 之后应用，f802 的 SELECT 因 missiles=0 不会切换模式；
        // 若 provisions 每帧重复应用（<=），f803 会把切换后的模式重新压回 false。
        let p = vec![
            Provision {
                frame: 802,
                name: "missiles".into(),
                value: 1,
            },
            Provision {
                frame: 802,
                name: "missile_mode".into(),
                value: 0,
            },
        ];
        let mut spec = spec_for_s2_probe(&["player.missiles", "player.missile_mode"], &[], p.clone());
        spec.end_frame = 810;
        spec.frames = 810;
        let out: PathBuf = std::env::temp_dir().join(format!("modern-prov-same-frame-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let obs = ModernObserver::create(spec, mapping, "test", &sha, &out, None).unwrap();
        let script = Script::parse("310-310 START\n350-350 START\n802-802 SELECT").unwrap();
        run_scripted_modern(&script, 810, &p, Some(obs)).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[802].contains("\"player.missiles\":1"), "{}", lines[802]);
        assert!(lines[802].contains("\"player.missile_mode\":true"), "{}", lines[802]);
        assert!(lines[803].contains("\"player.missile_mode\":true"), "{}", lines[803]);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn projectile_slots_project_to_matching_contract_fields() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        // f802 发第一发（槽 0），f805 发第二发（槽 1，槽 0 仍在屏内）；槽 2 为空。
        let mut spec = spec_for_s2_probe(
            &["player.projectile_0", "player.projectile_1", "player.projectile_2"],
            &[],
            vec![],
        );
        spec.end_frame = 810;
        spec.frames = 810;
        let out: PathBuf = std::env::temp_dir().join(format!("modern-projectiles-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let obs = ModernObserver::create(spec, mapping, "test", &sha, &out, None).unwrap();
        let script = Script::parse("310-310 START\n350-350 START\n802-802 B\n805-805 B").unwrap();
        run_scripted_modern(&script, 810, &vec![], Some(obs)).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[805].contains("\"player.projectile_0\":\"normal_beam\""),
            "{}",
            lines[805]
        );
        assert!(
            lines[805].contains("\"player.projectile_1\":\"normal_beam\""),
            "{}",
            lines[805]
        );
        assert!(
            lines[805].contains("\"player.projectile_2\":\"empty\""),
            "{}",
            lines[805]
        );
        let _ = std::fs::remove_file(&out);
    }
    fn zero_enemy_slot() -> EnemySlot {
        EnemySlot::default()
    }

    #[test]
    fn s3_contract_encoding_vectors_match_python_contract() {
        let mut slots = [zero_enemy_slot(); 6];
        let mut filled = zero_enemy_slot();
        filled.status = 2;
        filled.enemy_type = 13;
        filled.x = 7;
        filled.y = 9;
        filled.name_table_page = 1;
        filled.health = 5;
        filled.behavior = game_core::enemies::EnemyBehavior::from_byte(182);
        filled.movement_pattern = 5;
        filled.movement_index = 3;
        filled.set_movement_instruction(51);
        filled.delay = 10;
        filled.state_timer = 64;
        filled.prev_status = 2;
        filled.weapon_action = 11;
        filled.special_attributes = 64;
        filled.is_hit = 40;
        filled.anim_frame = 7;
        filled.anim_index = 34;
        filled.anim_delay = 9;
        filled.reset_anim_index = 17;
        filled.radius_x = 12;
        filled.radius_y = 8;
        filled.speed_x = -2;
        filled.speed_y = -1;
        filled.speed_subpixel_x = 18;
        filled.subpixel_y = 52;
        filled.subpixel_x = 86;
        filled.accel_y = -2;
        filled.accel_x = -5;
        filled.jump_displacement = 68;
        filled.contact_response = game_core::enemies::ContactResponse::from_byte(192);
        filled.reserved = 90;
        slots[1] = filled;
        slots[2].x = 99;
        slots[2].y = 77;
        slots[2].speed_x = 37;
        slots[2].health = 9;
        let embedded = encode_enemy_slots(&slots);
        let rows: Vec<&str> = embedded.split('|').collect();
        let zero_row = "0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0";
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0], zero_row);
        assert_eq!(
            rows[1],
            "2,13,7,9,1,5,182,5,3,51,10,64,2,11,64,40,7,34,9,17,12,8,254,255,18,52,86,254,251,68,192,90"
        );
        assert_eq!(
            rows[2],
            "0,0,99,77,0,9,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,37,0,0,0,0,0,0,0,0,0"
        );
        assert_eq!(rows[3], zero_row);
        assert_eq!(rows[4], zero_row);
        assert_eq!(rows[5], zero_row);

        let mut projectiles = [zero_enemy_slot(); 6];
        let mut p = zero_enemy_slot();
        p.status = 2;
        p.enemy_type = 7;
        p.x = 21;
        p.y = 31;
        p.name_table_page = 1;
        p.health = 3;
        p.behavior = game_core::enemies::EnemyBehavior::from_byte(2);
        p.movement_pattern = 4;
        p.movement_index = 1;
        p.set_movement_instruction(0);
        p.delay = 2;
        p.state_timer = 0;
        p.prev_status = 0;
        p.weapon_action = 0;
        p.special_attributes = 0;
        p.is_hit = 0;
        p.anim_frame = 5;
        p.anim_index = 6;
        p.anim_delay = 1;
        p.reset_anim_index = 0;
        p.radius_x = 2;
        p.radius_y = 2;
        p.speed_x = 2;
        p.speed_y = 0;
        p.speed_subpixel_x = 0;
        p.subpixel_y = 0;
        p.subpixel_x = 0;
        p.accel_y = 0;
        p.accel_x = 0;
        p.jump_displacement = 0;
        p.contact_response = game_core::enemies::ContactResponse::from_byte(0);
        p.reserved = 0;
        projectiles[0] = p;
        let embedded = encode_enemy_slots(&projectiles);
        let p_rows: Vec<&str> = embedded.split('|').collect();
        assert_eq!(
            p_rows[0],
            "2,7,21,31,1,3,2,4,1,0,2,0,0,0,0,0,5,6,1,0,2,2,2,0,0,0,0,0,0,0,0,0"
        );
        assert!(p_rows[1..].iter().all(|row| *row == zero_row));

        let mut explosions = [EnemyExplosionSlot::default(); 4];
        explosions[0] = EnemyExplosionSlot {
            status: 1,
            y: 10,
            x: 20,
            sprite_control: 2,
            delay: 12,
            quantity: 3,
            radius_y: 4,
            radius_x: 6,
            anim_frame: 8,
            anim_delay: 9,
            reset_anim_index: 11,
            anim_index: 12,
            name_table_page: 1,
        };
        assert_eq!(
            encode_enemy_explosions(&explosions),
            "1,10,20,2,12,3,4,6,8,9,11,12,1|0,0,0,0,0,0,0,0,0,0,0,0,0|0,0,0,0,0,0,0,0,0,0,0,0,0|0,0,0,0,0,0,0,0,0,0,0,0,0"
        );

        let mut skree = [SkreeProjectileSlot::default(); 4];
        skree[2] = SkreeProjectileSlot {
            die_delay: 5,
            y: 6,
            x: 7,
            name_table_page: 1,
        };
        assert_eq!(
            encode_enemy_skree_projectiles(&skree),
            "0,0,0,0|0,0,0,0|5,6,7,1|0,0,0,0"
        );

        let mut mellows = [MellowSlot::default(); 4];
        mellows[0] = MellowSlot {
            status: 2,
            y: 3,
            x: 4,
            name_table_page: 1,
            attack_state: 2,
            attack_timer: 80,
            is_hit: 4,
        };
        assert_eq!(
            encode_enemy_mellows(&mellows),
            "2,3,4,1,2,80,4|0,0,0,0,0,0,0|0,0,0,0,0,0,0|0,0,0,0,0,0,0"
        );

        let mut holes = [PipeBugHoleSlot::default(); 4];
        holes[3] = PipeBugHoleSlot {
            status: 255,
            enemy_slot: 16,
            y: 5,
            x: 6,
            name_table_page: 1,
        };
        assert_eq!(
            encode_enemy_pipe_bug_holes(&holes),
            "0,0,0,0,0|0,0,0,0,0|0,0,0,0,0|255,16,5,6,1"
        );
    }

    #[test]
    fn modern_supports_s3_fields_and_enemy_killed_event() {
        for field in [
            "enemy.slots",
            "enemy.projectile_slots",
            "enemy.explosions",
            "enemy.skree_projectiles",
            "enemy.mellows",
            "enemy.pipe_bug_holes",
        ] {
            assert!(supported_field(field), "{field}");
        }
        assert!(supported_event("enemy_killed"));
        let spec = spec_for_s2_probe(&[], &["enemy_killed"], vec![]);
        let data = events_json(&spec, &[GameEvent::EnemyKilled { enemy_type: 9 }]);
        assert_eq!(data.len(), 1);
        assert_eq!(data[0], "{\"data\":{\"enemy_type\":9},\"type\":\"enemy_killed\"}");
    }

    #[test]
    fn modern_supports_s4_fields_and_item_collected_event() {
        for field in ["player.energy_tanks", "item.power_up_slots", "item.history"] {
            assert!(supported_field(field), "{field}");
        }
        assert!(supported_event("item_collected"));
        let spec = spec_for_s2_probe(
            &["player.energy_tanks", "item.power_up_slots", "item.history"],
            &["item_collected"],
            vec![],
        );
        let data = events_json(&spec, &[GameEvent::ItemCollected { total: 2 }]);
        assert_eq!(data.len(), 1);
        assert_eq!(data[0], "{\"data\":{\"total\":2},\"type\":\"item_collected\"}");

        let slots = [
            PowerUpSlot {
                kind: Some(ItemKind::Bombs),
                y: 24,
                x: 40,
                name_table: 1,
            },
            PowerUpSlot::empty(),
        ];
        assert_eq!(encode_power_up_slots(&slots), "0,24,40,1|255,0,0,0");

        let mut history = ItemHistory::new();
        assert_eq!(encode_item_history(&history), "");
        history.push(game_core::ItemId::new(ItemKind::Bombs, 3, 5));
        history.push(game_core::ItemId::new(ItemKind::WaveBeam, 10, 17));
        assert_eq!(encode_item_history(&history), "65005119");
    }

    #[test]
    fn modern_supports_s5_fields_and_flow_events() {
        for field in [
            "flow.title_routine",
            "flow.ending_kind",
            "flow.at_ending",
            "world.kraid_status",
            "world.ridley_status",
            "world.bridge_spawned",
            "world.mother_brain_status",
            "world.end_timer",
        ] {
            assert!(supported_field(field), "{field}");
        }
        for event in ["ending_reached", "password_submitted", "area_changed", "room_entered"] {
            assert!(supported_event(event), "{event}");
        }
        assert!(!supported_event("unknown_event"));
        let spec = spec_for_s2_probe(&[], &["ending_reached", "password_submitted"], vec![]);
        let data = events_json(
            &spec,
            &[
                GameEvent::PasswordSubmitted { accepted: false },
                GameEvent::PasswordSubmitted { accepted: true },
                GameEvent::EndingReached { ending_kind: 3 },
            ],
        );
        assert_eq!(
            data,
            vec![
                "{\"data\":{\"ending_kind\":3},\"type\":\"ending_reached\"}".to_string(),
                "{\"data\":{\"accepted\":false},\"type\":\"password_submitted\"}".to_string(),
                "{\"data\":{\"accepted\":true},\"type\":\"password_submitted\"}".to_string(),
            ]
        );
        assert!(events_json(&spec, &[]).is_empty());
        // 首次/不重复边界：首次观测帧带 ending_reached，下一帧无事件则保持空。
        assert_eq!(
            events_json(&spec, &[GameEvent::EndingReached { ending_kind: 0 }]),
            vec!["{\"data\":{\"ending_kind\":0},\"type\":\"ending_reached\"}".to_string()]
        );
        assert!(events_json(&spec, &[]).is_empty());
        let flow_spec = spec_for_s2_probe(&[], &["room_entered", "area_changed"], vec![]);
        let derived = derived_events(&flow_spec, Some(0), Some(1), 1, 2, "game");
        assert_eq!(
            derived,
            vec![
                (
                    event_rank("area_changed"),
                    "{\"data\":{\"area\":1},\"type\":\"area_changed\"}".to_string(),
                ),
                (
                    event_rank("room_entered"),
                    "{\"data\":{\"area\":1,\"room\":2},\"type\":\"room_entered\"}".to_string(),
                ),
            ]
        );
        assert!(derived_events(&flow_spec, Some(1), Some(2), 1, 3, "title").is_empty());
    }

    #[test]
    fn modern_observer_projects_s5_fields() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let out: PathBuf = std::env::temp_dir().join(format!("modern-s5-fields-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let fields = [
            "flow.title_routine",
            "flow.ending_kind",
            "flow.at_ending",
            "world.kraid_status",
            "world.ridley_status",
            "world.bridge_spawned",
            "world.mother_brain_status",
            "world.end_timer",
        ];
        let spec = spec_for_s2_probe(&fields, &[], vec![]);
        let mut obs = ModernObserver::create(
            spec,
            "16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d",
            "test",
            &"0".repeat(64),
            &out,
            None,
        )
        .expect("S5 字段应被接受");
        let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
        let _ = sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        obs.observe(&sim, &[], 1, None).unwrap();
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let line = text.lines().nth(1).unwrap();
        // 独立固定期望值（不由 Sim 访问器自证）。
        let pairs = [
            ("flow.title_routine", "255".to_string()),
            ("flow.ending_kind", "0".to_string()),
            ("flow.at_ending", "false".to_string()),
            ("world.kraid_status", "0".to_string()),
            ("world.ridley_status", "0".to_string()),
            ("world.bridge_spawned", "false".to_string()),
            ("world.mother_brain_status", "0".to_string()),
            ("world.end_timer", "65280".to_string()),
        ];
        for (key, value) in pairs {
            assert!(
                line.contains(&format!("\"{key}\":{value}")),
                "{key} 应投影为 {value}: {line}"
            );
        }
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn modern_observer_projects_task12_lava_fields() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let out: PathBuf = std::env::temp_dir().join(format!("modern-task12-fields-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let fields = ["world.samus_in_lava", "player.jump_displacement", "player.velocity_y"];
        let spec = spec_for_s2_probe(&fields, &[], vec![]);
        let mut obs = ModernObserver::create(
            spec,
            "02dff616102bccb162c1e35c7c46fd8f77899b5e49cf491d6879ecbfd8eaa006",
            "test",
            &"0".repeat(64),
            &out,
            None,
        )
        .expect("Task 12 字段应被接受");
        let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
        let _ = sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        obs.observe(&sim, &[], 1, None).unwrap();
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let line = text.lines().nth(1).unwrap();
        assert!(line.contains("\"world.samus_in_lava\":false"), "{line}");
        assert!(line.contains("\"player.jump_displacement\":0"), "{line}");
        assert!(line.contains("\"player.velocity_y\":0"), "{line}");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn modern_observer_accepts_s3_fields_and_rejects_unknown_fields() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let out: PathBuf = std::env::temp_dir().join(format!("modern-enemy-s3-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let spec = spec_for_s2_probe(
            &[
                "enemy.slots",
                "enemy.projectile_slots",
                "enemy.explosions",
                "enemy.skree_projectiles",
                "enemy.mellows",
                "enemy.pipe_bug_holes",
            ],
            &[],
            vec![],
        );
        let obs = ModernObserver::create(
            spec,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "test",
            &"0".repeat(64),
            &out,
            None,
        )
        .unwrap();
        let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
        let _ = sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        let mut obs = obs;
        obs.observe(&sim, &[], 1, None).unwrap();
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let line = text.lines().nth(1).unwrap();
        for key in [
            "enemy.slots",
            "enemy.projectile_slots",
            "enemy.explosions",
            "enemy.skree_projectiles",
            "enemy.mellows",
            "enemy.pipe_bug_holes",
        ] {
            assert!(line.contains(&format!("\"{key}\":\"")), "{key}: {line}");
        }
        let _ = std::fs::remove_file(&out);
        let bad = ModernObserver::create(
            spec_for_s2_probe(&["enemy.nope"], &[], vec![]),
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "test",
            &"0".repeat(64),
            &out,
            None,
        );
        assert!(bad.is_err());
    }

    #[test]
    fn modern_supports_sfx_triggered_event() {
        assert!(supported_event("sfx_triggered"));
        let spec = spec_for_s2_probe(&[], &["sfx_triggered"], vec![]);
        let derived = derived_sfx_events(&spec, Some([0, 0, 0]), [1, 0, 2]);
        assert_eq!(derived.len(), 2);
        assert!(derived[0].1.contains("\"channel\":1"), "{}", derived[0].1);
        assert!(derived[1].1.contains("\"channel\":3"), "{}", derived[1].1);
        assert!(derived_sfx_events(&spec, Some([1, 0, 0]), [1, 0, 0]).is_empty());
        let hidden = spec_for_s2_probe(&[], &[], vec![]);
        assert!(derived_sfx_events(&hidden, Some([0; 3]), [1, 0, 0]).is_empty());
    }

    #[test]
    fn tone_write_mapping_covers_semantic_writes() {
        use game_core::sound::ToneWrite as W;
        assert_eq!(game_audio_apu::tone_write_register(W::Lead1Control(5)), (16384, 5));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead1Sweep(6)), (16385, 6));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead1TimerLow(7)), (16386, 7));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead1TimerHigh(8)), (16387, 8));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead2Control(9)), (16388, 9));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead2Sweep(10)), (16389, 10));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead2TimerLow(11)), (16390, 11));
        assert_eq!(game_audio_apu::tone_write_register(W::Lead2TimerHigh(12)), (16391, 12));
        assert_eq!(game_audio_apu::tone_write_register(W::WaveLinear(13)), (16392, 13));
        assert_eq!(game_audio_apu::tone_write_register(W::WaveAux(14)), (16393, 14));
        assert_eq!(game_audio_apu::tone_write_register(W::WaveTimerLow(15)), (16394, 15));
        assert_eq!(game_audio_apu::tone_write_register(W::WaveTimerHigh(16)), (16395, 16));
        assert_eq!(
            game_audio_apu::tone_write_register(W::PercussionControl(17)),
            (16396, 17)
        );
        assert_eq!(game_audio_apu::tone_write_register(W::PercussionAux(18)), (16397, 18));
        assert_eq!(
            game_audio_apu::tone_write_register(W::PercussionPeriod(19)),
            (16398, 19)
        );
        assert_eq!(
            game_audio_apu::tone_write_register(W::PercussionLength(20)),
            (16399, 20)
        );
        assert_eq!(game_audio_apu::tone_write_register(W::DirectLoad(21)), (16401, 21));
        assert_eq!(game_audio_apu::tone_write_register(W::EnableVoices(22)), (16405, 22));
        assert_eq!(game_audio_apu::tone_write_register(W::FrameCounter(192)), (16407, 192));
    }

    #[test]
    fn modern_audio_export_writes_wav_and_log() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let stem = format!("modern-audio-{}", std::process::id());
        let wav = std::env::temp_dir().join(format!("{stem}.wav"));
        let log = std::env::temp_dir().join(format!("{stem}.jsonl"));
        let _ = std::fs::remove_file(&wav);
        let _ = std::fs::remove_file(&log);
        let script = Script::parse("310-310 START\n350-350 START").unwrap();
        crate::runner::run_scripted_modern_with_audio(&script, 400, &[], None, Some(&wav), Some(&log)).unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 400);
        assert_eq!(lines[0], "{\"frame\":1,\"writes\":[[\"0x4017\",192]],\"events\":[]}");
        let wav_bytes = std::fs::read(&wav).unwrap();
        assert!(wav_bytes.len() > 44);
        let nonzero_samples = wav_bytes[44..]
            .chunks_exact(2)
            .filter(|pair| pair[0] != 0 || pair[1] != 0)
            .count();
        assert!(
            nonzero_samples > 1000,
            "开机 $4015=$0F 后 400 帧应产生持续非静默 PCM（实际非零样本 {nonzero_samples}）"
        );
        let _ = std::fs::remove_file(&wav);
        let _ = std::fs::remove_file(&log);
    }

    #[test]
    fn manifest_event_order_has_fifteen_entries() {
        let expected = [
            "ending_reached",
            "game_mode_changed",
            "area_changed",
            "room_entered",
            "player_jumped",
            "player_shot",
            "player_beam_fired",
            "player_missile_fired",
            "player_bomb_placed",
            "player_damaged",
            "player_died",
            "enemy_killed",
            "item_collected",
            "sfx_triggered",
            "password_submitted",
        ];
        assert_eq!(crate::manifest::EVENT_ORDER, expected);
        assert_eq!(crate::manifest::EVENT_ORDER.len(), 15);
    }

    #[test]
    fn manifest_observed_fields_has_forty_three_unique_supported_ids() {
        let fields = crate::manifest::OBSERVED_FIELDS;
        assert_eq!(fields.len(), 43);
        for (i, field) in fields.iter().enumerate() {
            assert!(supported_field(field), "{field}");
            assert!(!fields[..i].contains(field), "duplicate {field}");
        }
        assert!(!supported_field("player.unknown"));
    }

    #[test]
    fn manifest_constants_match_contract_profile() {
        assert_eq!(crate::manifest::SCHEMA_VERSION, "presentation-contract-v1");
        assert_eq!(crate::manifest::PROFILE, "fidelity");
        assert_eq!(crate::manifest::DEFAULT_SCENARIOS_PATH, "data/contract/scenarios.json");
    }

    #[test]
    fn json_string_escapes_control_characters() {
        let escaped = crate::manifest::json_string("a\"b\nc");
        assert_eq!(escaped, "\"a\\\"b\\nc\"");
    }

    #[test]
    fn header_line_keeps_compat_emitter_tool_name() {
        let spec = spec_for_s1_title();
        let line = crate::manifest::header_line(&spec, &"a".repeat(64), "bld", &"0".repeat(64));
        assert!(line.contains("\"tool\":\"game-shell-pc\""));
        assert!(line.contains("\"kind\":\"impl\""));
        assert!(line.contains("\"schema_version\":\"presentation-contract-v1\""));
        assert!(crate::manifest::parse_json(&line).is_ok());
    }

    #[test]
    fn local_frame_maps_movie_and_scenario_case() {
        let mut movie = spec_for_s1_title();
        movie.kind = "movie_slice".to_string();
        movie.start_frame = 2;
        movie.end_frame = 4;
        movie.pre_roll_frames = 1;
        assert_eq!(crate::manifest::local_frame(&movie, 2), Some(1));
        assert_eq!(crate::manifest::local_frame(&movie, 3), Some(2));
        assert_eq!(crate::manifest::local_frame(&movie, 5), None);
        assert_eq!(crate::manifest::local_frame(&movie, 1), None);
    }

    #[test]
    fn statue_status_provision_applies_without_player() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = test_sim().unwrap();
        assert!(sim.player().is_none(), "开场尚无玩家");
        apply_provisions(
            &mut sim,
            &[
                Provision {
                    frame: 1,
                    name: "kraid_status".into(),
                    value: 1,
                },
                Provision {
                    frame: 1,
                    name: "ridley_status".into(),
                    value: 2,
                },
            ],
            1,
        )
        .unwrap();
        assert_eq!(sim.progress().kraid_status(), 1);
        assert_eq!(sim.progress().ridley_status(), 2);
        let err = apply_provisions(
            &mut sim,
            &[Provision {
                frame: 1,
                name: "kraid_status".into(),
                value: 256,
            }],
            1,
        )
        .unwrap_err();
        assert!(err.to_string().contains("越界"), "{err}");
    }

    #[test]
    fn door_entry_status_provision_applies_without_player() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = test_sim().unwrap();
        assert!(sim.player().is_none(), "开场尚无玩家");
        for value in 0..=5u8 {
            let provisions = vec![Provision {
                frame: 1,
                name: "door_entry_status".into(),
                value: i64::from(value),
            }];
            apply_provisions(&mut sim, &provisions, 1).unwrap();
            assert_eq!(sim.door_entry_status(), value);
        }
        let err = apply_provisions(
            &mut sim,
            &[Provision {
                frame: 1,
                name: "door_entry_status".into(),
                value: 6,
            }],
            1,
        )
        .unwrap_err();
        assert!(err.to_string().contains("越界"), "{err}");
        // local_frame 不匹配该 provision 帧时不得应用。
        sim.set_door_entry_status(5);
        let future = vec![Provision {
            frame: 2,
            name: "door_entry_status".into(),
            value: 0,
        }];
        apply_provisions(&mut sim, &future, 1).unwrap();
        assert_eq!(sim.door_entry_status(), 5);
        // 同帧 room + door_entry_status 直调也被拒绝（不依赖 manifest 校验）。
        let conflict = vec![
            Provision {
                frame: 1,
                name: "room".into(),
                value: 21,
            },
            Provision {
                frame: 1,
                name: "map_x".into(),
                value: 16,
            },
            Provision {
                frame: 1,
                name: "map_y".into(),
                value: 11,
            },
            Provision {
                frame: 1,
                name: "door_entry_status".into(),
                value: 0,
            },
        ];
        let err = apply_provisions(&mut sim, &conflict, 1).unwrap_err();
        assert!(err.to_string().contains("room"), "{err}");
        assert_eq!(sim.door_entry_status(), 5);
    }

    #[test]
    fn area_provision_places_room_in_other_area() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = test_sim().unwrap();
        for frame in 1..=801u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        let provisions = vec![
            Provision {
                frame: 802,
                name: "area".into(),
                value: 1,
            },
            Provision {
                frame: 802,
                name: "room".into(),
                value: 21,
            },
            Provision {
                frame: 802,
                name: "map_x".into(),
                value: 20,
            },
            Provision {
                frame: 802,
                name: "map_y".into(),
                value: 11,
            },
            Provision {
                frame: 802,
                name: "player_x".into(),
                value: 64,
            },
            Provision {
                frame: 802,
                name: "player_y".into(),
                value: 176,
            },
        ];
        apply_provisions(&mut sim, &provisions, 802).unwrap();
        assert_eq!(sim.world().area, game_core::AreaId::from_raw(1));
        // pan 前不立即载入同号房/目标房：旧活动房仍 area 0。
        assert_eq!(sim.room_state().area, game_core::AreaId::from_raw(0));
        assert!(sim.room_state().other_layout.is_none());
        sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        assert_eq!(sim.scroll_x(), 3);
        for _ in 0..8 {
            if sim.room_state().other_layout.is_some() {
                break;
            }
            sim.tick(&InputFrame {
                held: Buttons::none(),
                player2: Buttons::none(),
            });
        }
        assert!(sim.room_state().other_layout.is_some());
        assert_eq!(sim.room_state().area, game_core::AreaId::from_raw(1));
        assert_eq!(
            sim.world().room,
            Some(game_core::RoomKey::new(game_core::AreaId::from_raw(1), 21))
        );
        // 越界 area（放置组内）拒绝且不改状态。
        let before = sim.world().area;
        let err = apply_provisions(
            &mut sim,
            &[
                Provision {
                    frame: 803,
                    name: "area".into(),
                    value: 5,
                },
                Provision {
                    frame: 803,
                    name: "room".into(),
                    value: 21,
                },
                Provision {
                    frame: 803,
                    name: "map_x".into(),
                    value: 20,
                },
                Provision {
                    frame: 803,
                    name: "map_y".into(),
                    value: 11,
                },
            ],
            803,
        )
        .unwrap_err();
        assert!(err.to_string().contains("越界"), "{err}");
        assert_eq!(sim.world().area, before);
    }

    #[test]
    fn apply_provisions_rejects_unknown_name() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = test_sim().unwrap();
        for frame in 1..=362u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        let err = apply_provisions(
            &mut sim,
            &[Provision {
                frame: 363,
                name: "bogus".into(),
                value: 1,
            }],
            363,
        )
        .unwrap_err();
        assert!(err.to_string().contains("未知 provision"));
    }

    #[test]
    fn apply_provisions_rejects_out_of_range_values() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = test_sim().unwrap();
        for frame in 1..=362u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        for (name, value) in [("gear", 256), ("missiles", 256), ("health", 1000)] {
            let err = apply_provisions(
                &mut sim,
                &[Provision {
                    frame: 363,
                    name: name.into(),
                    value,
                }],
                363,
            )
            .unwrap_err();
            assert!(err.to_string().contains("越界"), "{name}: {err}");
        }
    }

    #[test]
    fn observer_protocol_helpers_accept_declared_fields_and_events() {
        let spec = spec_for_s2_probe(&["flow.mode", "player.health"], &["player_shot"], vec![]);
        assert!(supported_field("flow.mode"));
        assert!(supported_event("sfx_triggered"));
        assert!(!supported_event("music_started"));
        let derived = derived_events(&spec, Some(0), Some(0), 0, 0, "game");
        assert!(derived.is_empty());
        assert_eq!(event_rank("player_shot"), 5);
        let _ = spec;
    }

    #[test]
    fn observer_create_writes_header_without_any_frame() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "game-contract-header-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("impl.jsonl");
        let obs = ModernObserver::create(
            spec_for_s1_title(),
            &"0".repeat(64),
            "test",
            &"0".repeat(64),
            &out,
            None,
        )
        .unwrap();
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1);
        let header = crate::manifest::parse_json(lines[0]).unwrap();
        assert_eq!(header.get("kind").and_then(|v| v.as_str()), Some("header"));
        assert_eq!(header.get("scenario").and_then(|v| v.as_str()), Some("s1-title-start"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runner_one_frame_emits_frame_counter_and_audio_log_row() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "game-contract-runner-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("audio.jsonl");
        let script = Script::default();
        run_scripted_modern_with_audio(&script, 1, &[], None, None, Some(&log)).unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert_eq!(
            text.lines().next().unwrap(),
            "{\"frame\":1,\"writes\":[[\"0x4017\",192]],\"events\":[]}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
