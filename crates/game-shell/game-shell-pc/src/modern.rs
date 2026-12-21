//! 阶段 1 新内核（`--kernel modern`）的壳层适配与契约观测（WP1.2/WP1.3）。
//!
//! 语义来源：`docs/spec/modern-kernel-foundation.md` §4、§7.2；本模块只消费
//! `game-sim::Sim` 的语义状态与事件，不直接读旧 `game-core` 运行态，也不出现
//! NES 地址/寄存器。输入位形（`PadState`）→ 领域 `Buttons` 的位映射与契约
//! `BUTTON_BITS` 一致：right=bit0、left=bit1、down=bit2、up=bit3、start=bit4、
//! select=bit5、shoot=bit6、jump=bit7。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use game_present::{Rgb, Scene, Sprite, TileGrid, TileRef};

use game_domain::ability::AbilitySet;
use game_domain::event::GameEvent;
use game_domain::input::{Buttons, InputFrame};
use game_domain::item::{ItemHistory, ItemKind, PowerUpSlot};
use game_domain::mode::Mode;
use game_domain::player::Facing;
use game_platform::{AudioSink, PadState};
use game_sim::enemies::{
    EnemyExplosionSlot, EnemySlot, MellowSlot, PipeBugHoleSlot, SkreeProjectileSlot,
};
use game_sim::sim::Sim;

use crate::contract::Provision;
use crate::contract::{header_line, json_string, local_frame, ScenarioSpec, EVENT_ORDER};
use crate::script::Script;

/// 壳层位形→领域意图按键（与契约 `BUTTON_BITS` 同一位序）。
pub fn buttons_from_pad(pad: PadState) -> Buttons {
    Buttons {
        right: pad.bits & PadState::RIGHT != 0,
        left: pad.bits & PadState::LEFT != 0,
        down: pad.bits & PadState::DOWN != 0,
        up: pad.bits & PadState::UP != 0,
        start: pad.bits & PadState::START != 0,
        select: pad.bits & PadState::SELECT != 0,
        shoot: pad.bits & PadState::B != 0,
        jump: pad.bits & PadState::A != 0,
    }
}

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
        .map(|row| {
            row.iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(",")
        })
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
            .map(|slot| {
                vec![
                    slot.status,
                    slot.enemy_slot,
                    slot.y,
                    slot.x,
                    slot.name_table_page,
                ]
            })
            .collect::<Vec<_>>(),
    )
}

/// 两个 PowerUp 槽（type,y,x,hi；空槽 type=255）编码。
pub fn encode_power_up_slots(slots: &[PowerUpSlot; 2]) -> String {
    encode_slot_rows(
        &slots
            .iter()
            .map(|slot| {
                vec![
                    slot.kind.map_or(255, ItemKind::as_u8),
                    slot.y,
                    slot.x,
                    slot.name_table,
                ]
            })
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

pub(super) fn supported_field(field: &str) -> bool {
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
    )
}

/// 语义滚动方向→契约字符串。
pub fn scroll_direction_name(direction: game_domain::ScrollDirection) -> &'static str {
    match direction {
        game_domain::ScrollDirection::Up => "up",
        game_domain::ScrollDirection::Down => "down",
        game_domain::ScrollDirection::Left => "left",
        game_domain::ScrollDirection::Right => "right",
    }
}

pub(super) fn supported_event(event: &str) -> bool {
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
    palette: Option<game_present_nes::present::RoomPalette>,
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
                    format!("--kernel modern 不支持观察字段 {f:?}"),
                ));
            }
        }
        for e in &spec.observe_events {
            if !supported_event(e) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("--kernel modern 不支持观察事件 {e:?}"),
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
            palette: None,
            prev_area: None,
            prev_room: None,
            prev_sfx_used: None,
        })
    }

    /// 记录一帧：调度帧经 `local_frame` 映射（范围外跳过）；state 只写声明字段并按键排序，
    /// 事件按 `Sim` 产生顺序过滤声明项。
    pub fn observe(&mut self, sim: &Sim, events: &[GameEvent], sched_frame: u32) -> io::Result<()> {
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
            if self.spec.checkpoints.contains(&frame) {
                use game_present::Renderer;
                let area = sim.world().area.raw();
                let renderer = game_present_nes::present::NesRenderer::for_area(area)
                    .or_else(game_present_nes::present::NesRenderer::new)
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            "截图渲染器初始化失败（game-data 资产未就绪）",
                        )
                    })?;
                let (scene, offset_x, offset_y) =
                    build_scene_scrolled_with_palette(sim, &mut self.palette);
                let shot = renderer.render_scrolled(&scene, offset_x, offset_y);
                let path = dir.join(format!("{}-f{}.rgb", self.spec.id, frame));
                std::fs::write(&path, &shot.rgb)?;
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
            "player.position_x" => player
                .map(|p| (p.position.x & 255) as u8)
                .unwrap_or(0)
                .to_string(),
            "player.position_y" => player
                .map(|p| (p.position.y & 255) as u8)
                .unwrap_or(0)
                .to_string(),
            "player.action" => json_string(
                player
                    .map(|p| p.action.contract_name())
                    .unwrap_or("standing"),
            ),
            "player.facing" => {
                json_string(player.map(|p| facing_name(p.facing)).unwrap_or("right"))
            }
            "player.gear" => player
                .map(|p| p.gear_from_abilities())
                .unwrap_or(0)
                .to_string(),
            "player.energy_tanks" => sim.energy_tank_count().to_string(),
            "player.missiles" => player.map(|p| p.missiles).unwrap_or(0).to_string(),
            "player.max_missiles" => player.map(|p| p.max_missiles).unwrap_or(0).to_string(),
            "player.missile_mode" => player.map(|p| p.missile_mode).unwrap_or(false).to_string(),
            "player.invulnerable" => player
                .map(|p| p.invulnerable_frames > 0)
                .unwrap_or(false)
                .to_string(),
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
            "world.kraid_status" => sim.kraid_status().to_string(),
            "world.ridley_status" => sim.ridley_status().to_string(),
            "world.bridge_spawned" => sim.bridge_spawned().to_string(),
            "world.mother_brain_status" => sim.mother_brain_status().to_string(),
            "world.end_timer" => sim.end_timer().to_string(),
            "enemy.slots" => json_string(&encode_enemy_slots(sim.enemy_slots())),
            "enemy.projectile_slots" => {
                json_string(&encode_enemy_slots(sim.enemy_projectile_slots()))
            }
            "enemy.explosions" => json_string(&encode_enemy_explosions(sim.enemy_explosions())),
            "enemy.skree_projectiles" => json_string(&encode_enemy_skree_projectiles(
                sim.enemy_skree_projectiles(),
            )),
            "enemy.mellows" => json_string(&encode_enemy_mellows(sim.enemy_mellows())),
            "enemy.pipe_bug_holes" => {
                json_string(&encode_enemy_pipe_bug_holes(sim.enemy_pipe_bug_holes()))
            }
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
            GameEvent::EnemyKilled { enemy_type } => {
                ("enemy_killed", format!("{{\"enemy_type\":{}}}", enemy_type))
            }
            GameEvent::ItemCollected { total } => {
                ("item_collected", format!("{{\"total\":{total}}}"))
            }
            GameEvent::EndingReached { ending_kind } => (
                "ending_reached",
                format!("{{\"ending_kind\":{ending_kind}}}"),
            ),
            GameEvent::PasswordSubmitted { accepted } => (
                "password_submitted",
                format!("{{\"accepted\":{accepted}}}"),
            ),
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
                format!(
                    "{{\"data\":{{\"area\":{area}}},\"type\":\"area_changed\"}}"
                ),
            ));
        }
    }
    if let Some(prev) = prev_room {
        if prev != room && mode == "game" && declared("room_entered") {
            out.push((
                event_rank("room_entered"),
                format!(
                    "{{\"data\":{{\"area\":{area},\"room\":{room}}},\"type\":\"room_entered\"}}"
                ),
            ));
        }
    }
    out
}

/// `sfx_used[0..3]` 的 0→非 0 差分（与 legacy 检测器同条件；channel 1..3）。
fn derived_sfx_events(
    spec: &ScenarioSpec,
    prev: Option<[u8; 3]>,
    cur: [u8; 3],
) -> Vec<(usize, String)> {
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
pub fn apply_provisions(
    sim: &mut Sim,
    provisions: &[Provision],
    local_frame: u32,
) -> io::Result<()> {
    let mut frame_provisions = provisions
        .iter()
        .filter(|p| p.frame == local_frame)
        .peekable();
    if frame_provisions.peek().is_none() {
        return Ok(());
    }
    let Some(player) = sim.player_mut() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "provisions 指定于本地帧 {local_frame}，但该帧 player 尚未创建（需在玩家就绪后应用）"
            ),
        ));
    };
    for provision in frame_provisions {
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

/// 用现有 `Script`（`--script`/`--tas-sched` 解析结果）驱动 `Sim`，逐帧回调观测器；
/// `Sim::new()` 内容/资产未就绪时返回 Err（调用方退 2）。
pub fn run_scripted_modern(
    script: &Script,
    frames: u64,
    provisions: &[Provision],
    observer: Option<ModernObserver>,
) -> io::Result<u64> {
    run_scripted_modern_with_audio(script, frames, provisions, observer, None, None)
}

/// 带离线音频导出的 modern 脚本运行：每帧把 `SoundFrame` 写流映射到平台寄存器，
/// 走同一 `PcAudio` 合成路径，并按 legacy 同格式写 `--audio-log` 逐帧写流。
pub fn run_scripted_modern_with_audio(
    script: &Script,
    frames: u64,
    provisions: &[Provision],
    mut observer: Option<ModernObserver>,
    audio_out: Option<&Path>,
    audio_log: Option<&Path>,
) -> io::Result<u64> {
    let mut sim = Sim::new().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "modern Sim 初始化失败（起始房间内容/资产包未就绪）",
        )
    })?;
    let mut audio = if audio_out.is_some() || audio_log.is_some() {
        Some(crate::PcAudio::default())
    } else {
        None
    };
    let mut audio_log_sink: Option<BufWriter<File>> = match audio_log {
        Some(path) => Some(BufWriter::new(File::create(path)?)),
        None => None,
    };
    if let Some(audio) = audio.as_mut() {
        // 旧 boot：prg7_engine.asm:175-177 只写一次 $4011=0、$4015=$0F；
        // 现代 APU 默认四通道关闭，必须在帧循环前显式开机，否则写流有声但 PCM 全零。
        audio.write_reg(16385, 0);
        audio.write_reg(16405, 15);
    }
    for frame in 1..=frames {
        let sched_frame = u32::try_from(frame)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "帧号超出 u32 范围"))?;
        let pad = script.pad_at(frame);
        let held = buttons_from_pad(pad);
        apply_provisions(&mut sim, provisions, sched_frame)?;
        let events = sim.tick(&InputFrame { held, player2: Buttons::none() });
        if let Some(obs) = observer.as_mut() {
            obs.observe(&sim, &events, sched_frame)?;
        }
        let sound = sim.take_sound_frame().unwrap_or_default();
        if let Some(audio) = audio.as_mut() {
            let mut pairs = Vec::with_capacity(sound.writes.len());
            for write in &sound.writes {
                pairs.push(crate::tone_write_register(*write));
            }
            for (addr, value) in &pairs {
                audio.write_reg(*addr, *value);
            }
            audio.frame_boundary();
            if let Some(sink) = audio_log_sink.as_mut() {
                let writes: Vec<String> = pairs
                    .iter()
                    .map(|(addr, value)| format!("[\"{addr:#06X}\",{value}]"))
                    .collect();
                writeln!(
                    sink,
                    "{{\"frame\":{frame},\"writes\":[{}]}}",
                    writes.join(",")
                )?;
            }
        }
    }
    if let Some(obs) = observer {
        obs.finish()?;
    }
    if let Some(mut sink) = audio_log_sink {
        sink.flush()?;
    }
    if let (Some(path), Some(mut audio)) = (audio_out, audio) {
        let pcm = audio.take_pcm();
        crate::PcAudio::write_wav(path, &pcm)?;
    }
    Ok(frames)
}

/// 精灵数据笔块基址（`game_data::assets::sprite_data` 的首地址；帧/位件指针均为绝对地址）。
const SPRITE_DATA_BASE: u16 = 34162;

fn sprite_blob(addr: u16) -> u8 {
    let off = usize::from(addr.wrapping_sub(SPRITE_DATA_BASE));
    game_data::assets::sprite_data()
        .get(off)
        .copied()
        .unwrap_or(255)
}

fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let lo = *data.get(off)?;
    let hi = *data.get(off + 1)?;
    Some(u16::from(lo) | (u16::from(hi) << 8))
}

/// 按旧对象精灵帧流（`ObjDrawFrame`）解码指定动画首帧的精灵元组。
/// `screen_x`/`screen_y` 为旧周 `u8` 屏幕坐标，`$FC` 偏移按旧语义做字节回绕。
fn frame_sprites(frame_id: usize, screen_x: u8, screen_y: u8) -> Vec<Sprite> {
    frame_sprites_with_override(frame_id, screen_x, screen_y, None)
}

/// 旧 `DrawDoor` 的 `ObjectCntrl` 覆盖形：类型调色板（红 0/蓝 1/导弹 2）|
/// MSB 标记 | 优先级（BG 后）| 槽位镜像位（`(slot&0x10)^0x10`：槽 0/32 镜像）。
fn door_object_control(door: &game_sim::door::DoorRuntime) -> u8 {
    let palette = match door.kind {
        game_domain::DoorKind::Red => 0,
        game_domain::DoorKind::Blue | game_domain::DoorKind::BlueWithMusicSwap => 1,
        game_domain::DoorKind::Missile => 2,
    };
    let mirror = ((door.slot & 16) ^ 16) & 16;
    palette | 128 | 32 | mirror
}

/// 按旧 `ObjDrawFrame` 解码帧流，`obj_cntrl` 为 `Some` 且 MSB=1 时应用
/// `ObjectCntrl` 属性覆盖（`attr=(ctrl&0xC0)|(obj_cntrl&0x7F)`、bit4 追加水平镜像）。
fn frame_sprites_with_override(
    frame_id: usize,
    screen_x: u8,
    screen_y: u8,
    obj_cntrl: Option<u8>,
) -> Vec<Sprite> {
    let data = game_data::assets::sprite_data();
    if frame_id >= 252 {
        return Vec::new();
    }
    let Some(fptr) = read_u16_le(
        data,
        usize::from(game_data::assets::OBJ_FRAME_PTR_TABLE) + frame_id * 2,
    ) else {
        return Vec::new();
    };
    let ctrl = sprite_blob(fptr);
    let mut attr = if let Some(obj) = obj_cntrl.filter(|o| o & 128 != 0) {
        (ctrl & 192) | (obj & 127)
    } else {
        ((ctrl >> 4) & 3) | (ctrl & 192) | 32
    };
    let mirror = if obj_cntrl.is_some_and(|o| o & 16 != 0) {
        64u8
    } else {
        0
    };
    let mut frame_i: u16 = 3;
    let mut place_i: u16 = 0;
    let Some(place_ptr) = read_u16_le(
        data,
        usize::from(game_data::assets::OBJ_PLACE_PTR_TABLE) + usize::from(ctrl & 15) * 2,
    ) else {
        return Vec::new();
    };
    let mut sx = screen_x;
    let mut sy = screen_y;
    let mut out = Vec::new();
    loop {
        let b = sprite_blob(fptr.wrapping_add(frame_i));
        if b < 252 {
            let dy = game_present_nes::present::sprite_placement_delta(
                sprite_blob(place_ptr.wrapping_add(place_i)),
                ctrl,
                true,
            );
            let dx = game_present_nes::present::sprite_placement_delta(
                sprite_blob(place_ptr.wrapping_add(place_i + 1)),
                ctrl,
                false,
            );
            let final_attr = attr ^ mirror;
            out.push(Sprite {
                x: i32::from(sx.wrapping_add(dx as u8)),
                y: i32::from(sy.wrapping_add(dy as u8)),
                tile: u16::from(b),
                palette: final_attr & 3,
                flip_horizontal: final_attr & 64 != 0,
                flip_vertical: final_attr & 128 != 0,
                priority: final_attr & 32 == 0,
            });
            place_i += 2;
            frame_i += 1;
        } else if b == 252 {
            // OffsetObjectPosition：旧 `clc adc` 无符号字节回绕。
            sy = sy.wrapping_add(sprite_blob(fptr.wrapping_add(frame_i + 1)));
            sx = sx.wrapping_add(sprite_blob(fptr.wrapping_add(frame_i + 2)));
            frame_i += 3;
        } else if b == 253 {
            let raw = sprite_blob(fptr.wrapping_add(frame_i + 1));
            attr = game_present_nes::present::new_ctrl_byte(raw, obj_cntrl.unwrap_or(0));
            frame_i += 2;
        } else if b == 254 {
            place_i += 2;
            frame_i += 1;
        } else {
            break;
        }
        if frame_i > 64 {
            break;
        }
    }
    out
}

/// 旧 Samus 屏幕坐标：位置低字节与 ScrollX 做 `u8` 回绕减法；横向滚动房
/// 不减 ScrollY（与旧 `ObjDrawFrame` 的横/竖轴分支一致）。
fn samus_screen_coords(
    position_x: i32,
    position_y: i32,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
) -> (u8, u8) {
    let sx = (position_x as u8).wrapping_sub(scroll_x);
    let py = position_y as u8;
    let sy = if horizontal {
        py
    } else {
        py.wrapping_sub(scroll_y)
    };
    (sx, sy)
}

fn samus_frame_sprites(
    player: &game_sim::player::Player,
    screen_x: u8,
    screen_y: u8,
) -> Vec<Sprite> {
    let data = game_data::assets::sprite_data();
    let anim_reset = usize::from(player.animation_reset_index());
    let Some(frame_id) = data.get(anim_reset).copied() else {
        return Vec::new();
    };
    frame_sprites(usize::from(frame_id), screen_x, screen_y)
}

/// 对象屏幕坐标：按门/电梯所在名表页（`page`）与当前显示页关系换算成
/// 屏幕坐标（横滚用 256、竖滚用 240 为页距），返回有符号坐标供可见性过滤。
fn object_screen_coords(
    local_x: u8,
    local_y: u8,
    page: u8,
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
) -> (i32, i32) {
    let rel = (page ^ display_page) & 1;
    if horizontal {
        let x = i32::from(local_x) - i32::from(scroll_x) + i32::from(rel) * 256;
        (x, i32::from(local_y))
    } else {
        let y = i32::from(local_y) - i32::from(scroll_y) + i32::from(rel) * 240;
        (i32::from(local_x), y)
    }
}

fn on_screen(screen_x: i32, screen_y: i32) -> bool {
    (-64..272).contains(&screen_x) && (-64..256).contains(&screen_y)
}

/// 门精灵：旧 `DrawDoor` 在门对象位置按 `animIndex` 查 `ObjectAnimIndexTbl`
/// 得到帧号；门位于左/右边界 x=16/240、y=104，按门所在页投影。
fn door_sprites(
    sim: &Sim,
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let data = game_data::assets::sprite_data();
    let mut out = Vec::new();
    for door in sim.door_system().pages().iter().flatten() {
        if door.phase == 0 {
            continue;
        }
        let local_x: u8 = if matches!(door.side, game_domain::DoorSide::Left) {
            16
        } else {
            240
        };
        let (sx, sy) = object_screen_coords(
            local_x,
            104,
            door.page,
            display_page,
            scroll_x,
            scroll_y,
            horizontal,
        );
        if !on_screen(sx, sy) {
            continue;
        }
        let Some(frame_id) = data.get(usize::from(door.anim_base)).copied() else {
            continue;
        };
        let obj_cntrl = Some(door_object_control(door));
        for mut sprite in
            frame_sprites_with_override(usize::from(frame_id), sx as u8, sy as u8, obj_cntrl)
        {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

/// 旧 `DrawElevator` 隔帧判定：`FrameCount` 为奇数才显示。
fn elevator_visible_on_frame(frame_count: u32) -> bool {
    frame_count & 1 == 1
}

/// 电梯精灵：旧 `Elevator` 对象固定 `animFrame=$23`（电梯图案帧），位置为
/// 电梯槽中心坐标、按当前页/滚动方向投影。
fn elevator_sprites(
    sim: &Sim,
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let Some(elevator) = sim.elevator_system().elevator.as_ref() else {
        return Vec::new();
    };
    // 旧 `DrawElevator`（$D806）：`lda FrameCount / lsr / bcc RTS`——隔帧显示
    // （FrameCount bit0=1 才画）。
    if !elevator_visible_on_frame(sim.tick_count()) {
        return Vec::new();
    }
    let (sx, sy) = object_screen_coords(
        elevator.position_x,
        elevator.position_y,
        elevator.page,
        display_page,
        scroll_x,
        scroll_y,
        horizontal,
    );
    if !on_screen(sx, sy) {
        return Vec::new();
    }
    frame_sprites(usize::from(elevator.anim_frame), sx as u8, sy as u8)
        .into_iter()
        .map(|mut sprite| {
            sprite.x += fine_x;
            sprite.y += fine_y;
            sprite
        })
        .collect()
}

/// 语义场景核心：按滚动视口采样名表页（`scroll.display_page` + 行/列进位切页）。
/// `smooth=true` 时输出比屏幕多出的尾列/行，并返回视口细偏移（0..7），由
/// `NesRenderer::render_scrolled` 平移背景与大精灵；HUD 8×8 小精灵固定屏幕坐标。
fn build_scene_parts(
    sim: &Sim,
    smooth: bool,
    palette: &mut Option<game_present_nes::present::RoomPalette>,
) -> (Scene, i32, i32) {
    let scroll_x_u8 = sim.scroll_x();
    let scroll_y_u8 = sim.scroll_y();
    let scroll_x = i32::from(scroll_x_u8);
    let scroll_y = i32::from(scroll_y_u8);
    let (fine_x, fine_y) = if smooth {
        (scroll_x.rem_euclid(8), scroll_y.rem_euclid(8))
    } else {
        (0, 0)
    };
    let base_x = scroll_x - fine_x;
    let base_y = scroll_y - fine_y;
    let columns = if fine_x == 0 { 32 } else { 33 };
    let rows = if fine_y == 0 { 30 } else { 31 };
    let room = sim.room_state();
    let display_page = sim.world().scroll.display_page & 1;
    let mut cells = Vec::with_capacity(columns * rows);
    for ty in 0..rows {
        for tx in 0..columns {
            let wx_full = base_x + i32::try_from(tx * 8).unwrap_or(0);
            let wy_full = base_y + i32::try_from(ty * 8).unwrap_or(0);
            let carry_x = ((wx_full / 256) & 1) as u8;
            let carry_y = ((wy_full / 240) & 1) as u8;
            let page = (display_page ^ carry_x ^ carry_y) & 1;
            let layout = if page == (room.active_page & 1) {
                &room.layout
            } else {
                room.other_layout.as_ref().unwrap_or(&room.layout)
            };
            let col = usize::try_from((wx_full.rem_euclid(256)) / 8).unwrap_or(0);
            let row = usize::try_from((wy_full.rem_euclid(240)) / 8).unwrap_or(0);
            let tile = layout
                .cells
                .get(row * usize::from(layout.columns) + col)
                .map(|cell| TileRef {
                    tile: cell.tile.tile,
                    palette: cell.tile.palette,
                })
                .unwrap_or(TileRef {
                    tile: 0,
                    palette: 0,
                });
            cells.push(tile);
        }
    }
    let background = TileGrid {
        columns: u16::try_from(columns).unwrap_or(32),
        rows: u16::try_from(rows).unwrap_or(30),
        cells,
    };
    let area = sim.world().area.raw();
    // 房间显示调色板同步请求（旧 `PaletteDataPending` 的 `PaletteToggle`/Palette00
    // 写入），不是帧末被 `SelectSamusPalette` 覆写的精灵调色板选择值 `palette_pending`。
    let palette_request = sim.elevator_system().palette_request;
    if palette.is_none() {
        *palette = game_present_nes::present::RoomPalette::for_area(area);
    }
    let palette_applied = palette
        .as_mut()
        .map(|state| state.apply_request(area, palette_request))
        .unwrap_or(false);
    let (palette_background, palette_sprite, backdrop) = if palette_applied {
        palette
            .as_ref()
            .map(game_present_nes::present::RoomPalette::colors)
            .unwrap_or_default()
    } else {
        game_present_nes::present::room_palette_for_area(area, palette_request).unwrap_or((
            [[Rgb::default(); 4]; 4],
            [[Rgb::default(); 4]; 4],
            Rgb::default(),
        ))
    };
    let mut sprites = Vec::new();
    let horizontal = sim.scroll_direction().code() & 2 != 0;
    let display_page = sim.world().scroll.display_page & 1;
    if let Some(player) = sim.player() {
        let (sx, sy) = samus_screen_coords(
            player.position.x,
            player.position.y,
            scroll_x_u8,
            scroll_y_u8,
            horizontal,
        );
        for mut sprite in samus_frame_sprites(player, sx, sy) {
            sprite.x += fine_x;
            sprite.y += fine_y;
            sprites.push(sprite);
        }
        sprites.extend(door_sprites(
            sim,
            display_page,
            scroll_x_u8,
            scroll_y_u8,
            horizontal,
            fine_x,
            fine_y,
        ));
        sprites.extend(elevator_sprites(
            sim,
            display_page,
            scroll_x_u8,
            scroll_y_u8,
            horizontal,
            fine_x,
            fine_y,
        ));
        for hud in game_sim::hud::project_hud(&sim.hud()).sprites {
            sprites.push(Sprite {
                x: hud.x,
                y: hud.y,
                tile: hud.tile | game_present_nes::present::SMALL_SPRITE_FLAG,
                palette: hud.palette,
                flip_horizontal: hud.flip_horizontal,
                flip_vertical: hud.flip_vertical,
                priority: hud.priority,
            });
        }
    }
    (
        Scene {
            background,
            sprites,
            palette_background,
            palette_sprite,
            backdrop,
        },
        fine_x,
        fine_y,
    )
}

/// 语义场景：当前房间/视口（32×30 语义格）+ 当前区域调色板 + 玩家/门/电梯帧流精灵 + HUD 语义精灵。
pub fn build_scene(sim: &Sim) -> Scene {
    let mut palette = None;
    build_scene_parts(sim, false, &mut palette).0
}

/// 检查点截图用场景：含视口细偏移的尾列/行，返回渲染器需平移的细偏移。
fn build_scene_scrolled(sim: &Sim) -> (Scene, i32, i32) {
    let mut palette = None;
    build_scene_parts(sim, true, &mut palette)
}

fn build_scene_scrolled_with_palette(
    sim: &Sim,
    palette: &mut Option<game_present_nes::present::RoomPalette>,
) -> (Scene, i32, i32) {
    build_scene_parts(sim, true, palette)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::mode::Mode;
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
            provisions: vec![],
        }
    }

    fn spec_for_s2_probe(
        fields: &[&str],
        events: &[&str],
        provisions: Vec<Provision>,
    ) -> ScenarioSpec {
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
            provisions,
        }
    }

    #[test]
    fn buttons_from_pad_maps_all_bits() {
        let mut p = PadState { bits: 0 };
        p.bits = PadState::RIGHT
            | PadState::LEFT
            | PadState::DOWN
            | PadState::UP
            | PadState::START
            | PadState::SELECT
            | PadState::B
            | PadState::A;
        let b = buttons_from_pad(p);
        assert!(b.right && b.left && b.down && b.up && b.start && b.select && b.shoot && b.jump);
        assert_eq!(buttons_from_pad(PadState { bits: 0 }), Buttons::none());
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
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-observer-{}.jsonl", std::process::id()));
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
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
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
            let events = sim.tick(&InputFrame { held, player2: Buttons::none() });
            if frame == 351 {
                events_at_351 = events.clone();
            }
            observer.observe(&sim, &events, frame).unwrap();
        }
        observer.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 401);
        assert!(lines[0].contains("\"kind\":\"header\""));
        assert!(lines[0].contains(
            "\"emitter\":{\"build\":\"test\",\"kind\":\"impl\",\"tool\":\"game-shell-pc\"}"
        ));
        assert!(lines[100].contains(
            "\"state\":{\"flow.mode\":\"title\",\"player.position_x\":0,\"player.position_y\":0}"
        ));
        assert!(lines[350].contains("\"frame\":350,"));
        assert_eq!(lines[351].contains("\"type\":\"game_mode_changed\""), true);
        assert!(lines[351].contains("\"mode\":\"game\""));
        assert!(lines[362].contains("\"player.position_x\":128,\"player.position_y\":176"));
        assert_eq!(
            events_at_351,
            vec![GameEvent::GameModeChanged { mode: Mode::Game }]
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn build_scene_uses_room_grid_and_player_sprite() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        let title = build_scene(&sim);
        assert_eq!(title.background.columns, 32);
        assert_eq!(title.background.rows, 30);
        assert_eq!(title.background.cells.len(), 960);
        assert!(title.sprites.is_empty());
        let mut player = None;
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame { held, player2: Buttons::none() });
            if frame == 362 {
                player = Some(build_scene(&sim));
            }
        }
        let scene = player.expect("f362 后应有玩家");
        assert!(scene.sprites.len() > 1);
        let hud_count = scene
            .sprites
            .iter()
            .filter(|s| s.tile & game_present_nes::present::SMALL_SPRITE_FLAG != 0)
            .count();
        assert_eq!(hud_count, 10, "DisplayBar 基础 10 个 8×8 HUD 精灵应可见");
        assert!(
            scene
                .sprites
                .iter()
                .any(|s| s.tile & game_present_nes::present::SMALL_SPRITE_FLAG == 0),
            "玩家应由真实 Samus 帧流精灵绘制，而非占位/纯 HUD"
        );
        assert_eq!(
            scene.palette_background,
            build_scene(&sim).palette_background
        );
    }

    #[test]
    fn scene_projects_door_sprites_at_fixed_door_positions() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        // 标题期按 Start 进入游戏（与既有 S1 场景一致），随后持续向右走，
        // 直到进入带可见门的房间：此时场景必须投影真实门关闭帧精灵。
        let mut door_tiles = 0usize;
        let mut frames = 0u32;
        for frame in 1..=2000u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else if frame > 400 {
                Buttons {
                    right: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame { held, player2: Buttons::none() });
            frames = frame;
            if frame > 400 {
                let scene = build_scene(&sim);
                door_tiles = scene
                    .sprites
                    .iter()
                    .filter(|s| s.tile & game_present_nes::present::SMALL_SPRITE_FLAG == 0)
                    .filter(|s| matches!(s.tile, 15 | 31 | 47))
                    .count();
                if door_tiles >= 6 {
                    break;
                }
            }
        }
        // 旧 DoorClosed 帧（ObjFrame_DoorClosed）六个 8×16 精灵图案为
        // $0F/$1F/$2F 及其垂直翻转重复；场景应出现这些真实门精灵。
        assert!(
            door_tiles >= 6,
            "第 {frames} 帧仍未投影到门关闭帧 6 个精灵，实际 {door_tiles}"
        );

        // 门外观属性：按旧 DrawDoor ObjectCntrl 覆盖类型调色板与槽位镜像。
        let scene = build_scene(&sim);
        let visible_doors: Vec<_> = sim
            .door_system()
            .pages()
            .iter()
            .flatten()
            .filter(|door| door.phase != 0)
            .filter(|door| {
                let local_x = if matches!(door.side, game_domain::DoorSide::Left) {
                    16
                } else {
                    240
                };
                let horizontal = sim.scroll_direction().code() & 2 != 0;
                let display_page = sim.world().scroll.display_page & 1;
                let (sx, sy) = object_screen_coords(
                    local_x,
                    104,
                    door.page,
                    display_page,
                    sim.scroll_x(),
                    sim.scroll_y(),
                    horizontal,
                );
                on_screen(sx, sy)
            })
            .collect();
        assert!(!visible_doors.is_empty());
        let expected: std::collections::BTreeSet<(u8, bool)> = visible_doors
            .iter()
            .map(|door| {
                let palette = match door.kind {
                    game_domain::DoorKind::Red => 0,
                    game_domain::DoorKind::Blue | game_domain::DoorKind::BlueWithMusicSwap => 1,
                    game_domain::DoorKind::Missile => 2,
                };
                (palette, ((door.slot & 16) ^ 16) & 16 != 0)
            })
            .collect();
        let observed: std::collections::BTreeSet<(u8, bool)> = scene
            .sprites
            .iter()
            .filter(|s| s.tile & game_present_nes::present::SMALL_SPRITE_FLAG == 0)
            .filter(|s| matches!(s.tile, 15 | 31 | 47))
            .map(|s| (s.palette, s.flip_horizontal))
            .collect();
        assert!(!observed.is_empty());
        assert!(
            observed.is_subset(&expected),
            "门精灵 palette/flip 应为 {expected:?}，实际 {observed:?}"
        );
    }

    #[test]
    fn door_object_control_applies_palette_and_mirror() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let plain = frame_sprites(48, 100, 100);
        assert!(!plain.is_empty());
        for (obj_cntrl, palette) in [(129, 1), (128, 0), (130, 2)] {
            // MSB 覆盖 + 优先级（BG 后），无镜像位。
            let sprites = frame_sprites_with_override(48, 100, 100, Some(obj_cntrl | 32));
            assert!(!sprites.is_empty());
            assert!(
                sprites.iter().all(|s| s.palette == palette && !s.priority),
                "ObjectCntrl={obj_cntrl:#x} 应全部使用类型调色板与 BG 后优先级"
            );
        }
        // ObjectCntrl bit4 追加水平镜像（attr ^= 0x40）。
        let base = frame_sprites_with_override(48, 100, 100, Some(129 | 32));
        let mirrored = frame_sprites_with_override(48, 100, 100, Some(129 | 32 | 16));
        assert_eq!(base.len(), mirrored.len());
        for (b, m) in base.iter().zip(&mirrored) {
            assert_eq!(m.flip_horizontal, !b.flip_horizontal);
        }
    }

    #[test]
    fn samus_screen_coordinates_wrap_low_byte_and_page_scroll() {
        // 旧 NES 位置为 u8：x=399 低字节=143；scroll_x=0 时屏幕 x=143。
        assert_eq!(samus_screen_coords(399, 176, 0, 0, true), (143, 176));
        let (sx, _) = samus_screen_coords(399, 176, 0, 0, true);
        // 横向滚动房不减 ScrollY；竖向滚动房按 u8 回绕减 ScrollY。
        assert_eq!(samus_screen_coords(128, 176, 0, 100, true), (128, 176));
        assert_eq!(
            samus_screen_coords(128, 50, 0, 100, false),
            (128, 50u8.wrapping_sub(100))
        );
        // 对象页投影：下一页门（页 1，局部 x=16）在 scroll_x=200 时屏幕 x=72。
        assert_eq!(object_screen_coords(16, 104, 1, 0, 200, 0, true), (72, 104));
        // 当前页门在 scroll_x=200 后落到屏幕外（负 x）。
        assert_eq!(
            object_screen_coords(16, 104, 0, 0, 200, 0, true),
            (-184, 104)
        );
    }

    #[test]
    fn frame_decoder_projects_elevator_sprite_stream() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        // 旧 Elevator.animFrame = $23（35）对应 ObjFrame_Elevator 帧。
        let sprites = frame_sprites(35, 128, 131);
        assert!(!sprites.is_empty());
        assert!(
            sprites
                .iter()
                .all(|s| s.x >= 0 && s.x < 256 && s.y >= 0 && s.y < 256),
            "电梯帧精灵应落在 u8 屏幕坐标域"
        );
        assert!(
            sprites
                .iter()
                .any(|s| s.tile == 4 || s.tile == 16 || s.tile == 40 || s.tile == 56),
            "应解码出 ObjFrame_Elevator 的图案"
        );
    }

    #[test]
    fn scene_palette_tracks_room_request_over_persistent_state() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut palette = None;
        let mut sim = Sim::new().unwrap();
        for frame in 1..=362u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame { held, player2: Buttons::none() });
        }
        let (scene, _, _) = build_scene_parts(&sim, false, &mut palette);
        let state = palette.as_ref().expect("调色板持久状态已初始化");
        assert_eq!(
            state.bytes(),
            &game_present_nes::present::RoomPalette::for_area(0)
                .unwrap()
                .bytes()[..]
        );
        let request = sim.elevator_system().palette_request;
        assert_eq!(
            scene.palette_background,
            game_present_nes::present::room_palette_for_area(0, request)
                .unwrap()
                .0
        );
    }

    #[test]
    fn scene_palette_uses_request_not_pending_and_persists() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().unwrap();
        for frame in 1..=362u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame { held, player2: Buttons::none() });
        }
        sim.elevator_system_mut().palette_request = 6;
        sim.elevator_system_mut().palette_pending = 2;
        let mut expected = game_present_nes::present::RoomPalette::for_area(0).unwrap();
        assert!(expected.apply_request(0, 6));
        let mut pending_only = game_present_nes::present::RoomPalette::for_area(0).unwrap();
        assert!(pending_only.apply_request(0, 2));
        assert_ne!(
            expected, pending_only,
            "测试须区分 request 与 pending 调色板"
        );

        let mut palette = None;
        let (scene1, _, _) = build_scene_parts(&sim, false, &mut palette);
        assert_eq!(palette.as_ref(), Some(&expected));
        assert_eq!(scene1.palette_background, expected.colors().0);
        assert_eq!(scene1.palette_sprite, expected.colors().1);
        assert_eq!(scene1.backdrop, expected.colors().2);

        let (scene2, _, _) = build_scene_parts(&sim, false, &mut palette);
        assert_eq!(palette.as_ref(), Some(&expected));
        assert_eq!(scene2.palette_background, scene1.palette_background);
        assert_eq!(scene2.palette_sprite, scene1.palette_sprite);
    }

    #[test]
    fn elevator_sprites_respect_page_visibility_and_frame_parity() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().unwrap();
        for frame in 1..=363u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            sim.tick(&InputFrame { held, player2: Buttons::none() });
        }
        assert_eq!(sim.tick_count() & 1, 1);
        sim.elevator_system_mut().elevator = Some(game_sim::elevator::ElevatorRuntime::new(132, 0));
        assert!(
            !elevator_sprites(&sim, 0, 0, 0, true, 0, 0).is_empty(),
            "奇帧当前页电梯应可见"
        );
        // 偶帧旧 DrawElevator 不画。
        sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        assert_eq!(sim.tick_count() & 1, 0);
        assert!(elevator_sprites(&sim, 0, 0, 0, true, 0, 0).is_empty());
        // 再走一帧回到奇帧；页 1 电梯在 scroll_x=0 时 x=128+256=384 不可见，
        // scroll_x=200 时 x=184 可见。
        sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        assert_eq!(sim.tick_count() & 1, 1);
        if let Some(elevator) = sim.elevator_system_mut().elevator.as_mut() {
            elevator.page = 1;
        } else {
            panic!("注入电梯丢失");
        }
        assert!(elevator_sprites(&sim, 0, 0, 0, true, 0, 0).is_empty());
        let visited = elevator_sprites(&sim, 0, 200, 0, true, 0, 0);
        assert!(!visited.is_empty(), "页 1 电梯在 scroll_x=200 应可见");
        assert!(visited.iter().all(|s| s.x >= 0 && s.x < 256));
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
        let mut obs =
            ModernObserver::create(spec.clone(), mapping, "test", &sha, &out, Some(&shots))
                .unwrap();
        let mut sim = Sim::new().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame { held, player2: Buttons::none() });
            obs.observe(&sim, &events, frame).unwrap();
        }
        obs.finish().unwrap();
        let first = std::fs::read(shots.join("s1-title-start-f362.rgb")).unwrap();
        assert_eq!(first.len(), 256 * 240 * 3);
        assert!(shots.join("s1-title-start-f400.rgb").exists());
        assert!(!shots.join("s1-title-start-f100.rgb").exists());
        // 确定性：再跑一次同帧截图字节一致。
        let out2 = dir.join("impl2.jsonl");
        let shots2 = dir.join("shots2");
        let mut obs =
            ModernObserver::create(spec, mapping, "test", &sha, &out2, Some(&shots2)).unwrap();
        let mut sim = Sim::new().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame { held, player2: Buttons::none() });
            obs.observe(&sim, &events, frame).unwrap();
        }
        obs.finish().unwrap();
        assert_eq!(
            first,
            std::fs::read(shots2.join("s1-title-start-f362.rgb")).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn abilities_from_gear_maps_all_bits_and_excludes_missiles() {
        assert_eq!(abilities_from_gear(0), AbilitySet::empty());
        assert_eq!(
            abilities_from_gear(1),
            AbilitySet::empty().with(AbilitySet::BOMBS)
        );
        assert_eq!(
            abilities_from_gear(2),
            AbilitySet::empty().with(AbilitySet::HIGH_JUMP)
        );
        assert_eq!(
            abilities_from_gear(4),
            AbilitySet::empty().with(AbilitySet::LONG_BEAM)
        );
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
        assert_eq!(
            abilities_from_gear(64),
            AbilitySet::empty().with(AbilitySet::WAVE_BEAM)
        );
        assert_eq!(
            abilities_from_gear(128),
            AbilitySet::empty().with(AbilitySet::ICE_BEAM)
        );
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
        let mut player = game_sim::player::Player::new_ready();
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
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-s2-fields-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let mut obs =
            ModernObserver::create(spec.clone(), mapping, "test", &sha, &out, None).unwrap();
        let mut sim = Sim::new().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame { held, player2: Buttons::none() });
            obs.observe(&sim, &events, frame).unwrap();
        }
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[300].contains("\"player.action\":\"standing\""),
            "{}",
            lines[300]
        );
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
                health: game_domain::player::Health { energy: 300 },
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
        assert!(
            evs.iter().any(|l| l.contains("\"health\":768")),
            "{:?}",
            evs
        );
        // observe_events 过滤：未声明的事件不得写出。
        let mut filtered = spec.clone();
        filtered.observe_events = vec!["player_shot".into(), "game_mode_changed".into()];
        let f = events_json(&filtered, &raw);
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f.iter().any(|l| l.contains("\"player_shot\"")), "{f:?}");
        assert!(
            f.iter().any(|l| l.contains("\"game_mode_changed\"")),
            "{f:?}"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn provisions_apply_before_tick_and_error_before_player_exists() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().unwrap();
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
            sim.tick(&InputFrame { held, player2: Buttons::none() });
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
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-provisions-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let obs = ModernObserver::create(spec, mapping, "test", &sha, &out, None).unwrap();
        let script = Script::parse("310-310 START\n350-350 START").unwrap();
        run_scripted_modern(&script, 365, &p, Some(obs)).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[362].contains("\"player.health\":768"),
            "{}",
            lines[362]
        );
        assert!(lines[362].contains("\"player.gear\":0"), "{}", lines[362]);
        assert!(
            lines[363].contains("\"player.health\":336"),
            "{}",
            lines[363]
        );
        assert!(lines[363].contains("\"player.gear\":255"), "{}", lines[363]);
        assert!(
            lines[363].contains("\"player.missiles\":2"),
            "{}",
            lines[363]
        );
        assert!(
            lines[363].contains("\"player.max_missiles\":3"),
            "{}",
            lines[363]
        );
        assert!(
            lines[363].contains("\"player.missile_mode\":true"),
            "{}",
            lines[363]
        );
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
        let mut spec =
            spec_for_s2_probe(&["player.missiles", "player.missile_mode"], &[], p.clone());
        spec.end_frame = 810;
        spec.frames = 810;
        let out: PathBuf = std::env::temp_dir().join(format!(
            "modern-prov-same-frame-{}.jsonl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&out);
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let obs = ModernObserver::create(spec, mapping, "test", &sha, &out, None).unwrap();
        let script = Script::parse("310-310 START\n350-350 START\n802-802 SELECT").unwrap();
        run_scripted_modern(&script, 810, &p, Some(obs)).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[802].contains("\"player.missiles\":1"),
            "{}",
            lines[802]
        );
        assert!(
            lines[802].contains("\"player.missile_mode\":true"),
            "{}",
            lines[802]
        );
        assert!(
            lines[803].contains("\"player.missile_mode\":true"),
            "{}",
            lines[803]
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn projectile_slots_project_to_matching_contract_fields() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        // f802 发第一发（槽 0），f805 发第二发（槽 1，槽 0 仍在屏内）；槽 2 为空。
        let mut spec = spec_for_s2_probe(
            &[
                "player.projectile_0",
                "player.projectile_1",
                "player.projectile_2",
            ],
            &[],
            vec![],
        );
        spec.end_frame = 810;
        spec.frames = 810;
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-projectiles-{}.jsonl", std::process::id()));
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
        filled.behavior = game_sim::enemies::EnemyBehavior::from_byte(182);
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
        filled.contact_response = game_sim::enemies::ContactResponse::from_byte(192);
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
        assert_eq!(rows[1], "2,13,7,9,1,5,182,5,3,51,10,64,2,11,64,40,7,34,9,17,12,8,254,255,18,52,86,254,251,68,192,90");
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
        p.behavior = game_sim::enemies::EnemyBehavior::from_byte(2);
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
        p.contact_response = game_sim::enemies::ContactResponse::from_byte(0);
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
        assert_eq!(
            data[0],
            "{\"data\":{\"enemy_type\":9},\"type\":\"enemy_killed\"}"
        );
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
        assert_eq!(
            data[0],
            "{\"data\":{\"total\":2},\"type\":\"item_collected\"}"
        );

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
        history.push(game_domain::ItemId::new(ItemKind::Bombs, 3, 5));
        history.push(game_domain::ItemId::new(ItemKind::WaveBeam, 10, 17));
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
        for event in [
            "ending_reached",
            "password_submitted",
            "area_changed",
            "room_entered",
        ] {
            assert!(supported_event(event), "{event}");
        }
        assert!(!supported_event("unknown_event"));
        let spec = spec_for_s2_probe(
            &[],
            &["ending_reached", "password_submitted"],
            vec![],
        );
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
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-s5-fields-{}.jsonl", std::process::id()));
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
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        let _ = sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        obs.observe(&sim, &[], 1).unwrap();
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
    fn modern_observer_accepts_s3_fields_and_rejects_unknown_fields() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-enemy-s3-{}.jsonl", std::process::id()));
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
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        let _ = sim.tick(&InputFrame {
            held: Buttons::none(),
            player2: Buttons::none(),
        });
        let mut obs = obs;
        obs.observe(&sim, &[], 1).unwrap();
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
    fn build_scene_uses_hud_projection_and_scrolled_view() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame { held, player2: Buttons::none() });
        }
        let (scene, fine_x, fine_y) = build_scene_scrolled(&sim);
        assert_eq!(scene.background.columns, 32 + u16::from(fine_x != 0));
        assert_eq!(scene.background.rows, 30 + u16::from(fine_y != 0));
        let hud = game_sim::hud::project_hud(&sim.hud());
        let hud_sprites: Vec<_> = scene
            .sprites
            .iter()
            .filter(|s| s.tile & game_present_nes::present::SMALL_SPRITE_FLAG != 0)
            .collect();
        assert_eq!(hud_sprites.len(), hud.sprites.len());
        for (scene_sprite, expected) in hud_sprites.iter().zip(hud.sprites.iter()) {
            assert_eq!(
                scene_sprite.tile & !game_present_nes::present::SMALL_SPRITE_FLAG,
                expected.tile
            );
            assert_eq!((scene_sprite.x, scene_sprite.y), (expected.x, expected.y));
        }
    }
    #[test]
    fn game_app_view_matches_legacy_scene_builder() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons { start: true, ..Buttons::none() }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame { held, player2: Buttons::none() });
        }
        let mut old_palette = None;
        let (old_scene, old_fx, old_fy) = build_scene_scrolled_with_palette(&sim, &mut old_palette);
        let mut projection = game_present_nes::NesSceneProjection::new();
        let view = game_app::view::scene_view(&sim, true);
        let (new_scene, new_fx, new_fy) = game_present::SceneProjection::project(&mut projection, &view);
        assert_eq!((old_fx, old_fy), (new_fx, new_fy));
        assert_eq!(old_scene, new_scene);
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
        use game_domain::sound::ToneWrite as W;
        assert_eq!(crate::tone_write_register(W::Lead1Control(5)), (16384, 5));
        assert_eq!(crate::tone_write_register(W::Lead1Sweep(6)), (16385, 6));
        assert_eq!(crate::tone_write_register(W::Lead1TimerLow(7)), (16386, 7));
        assert_eq!(crate::tone_write_register(W::Lead1TimerHigh(8)), (16387, 8));
        assert_eq!(crate::tone_write_register(W::Lead2Control(9)), (16388, 9));
        assert_eq!(crate::tone_write_register(W::Lead2Sweep(10)), (16389, 10));
        assert_eq!(crate::tone_write_register(W::Lead2TimerLow(11)), (16390, 11));
        assert_eq!(crate::tone_write_register(W::Lead2TimerHigh(12)), (16391, 12));
        assert_eq!(crate::tone_write_register(W::WaveLinear(13)), (16392, 13));
        assert_eq!(crate::tone_write_register(W::WaveAux(14)), (16393, 14));
        assert_eq!(crate::tone_write_register(W::WaveTimerLow(15)), (16394, 15));
        assert_eq!(crate::tone_write_register(W::WaveTimerHigh(16)), (16395, 16));
        assert_eq!(crate::tone_write_register(W::PercussionControl(17)), (16396, 17));
        assert_eq!(crate::tone_write_register(W::PercussionAux(18)), (16397, 18));
        assert_eq!(crate::tone_write_register(W::PercussionPeriod(19)), (16398, 19));
        assert_eq!(crate::tone_write_register(W::PercussionLength(20)), (16399, 20));
        assert_eq!(crate::tone_write_register(W::DirectLoad(21)), (16401, 21));
        assert_eq!(crate::tone_write_register(W::EnableVoices(22)), (16405, 22));
        assert_eq!(crate::tone_write_register(W::FrameCounter(192)), (16407, 192));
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
        run_scripted_modern_with_audio(
            &script,
            400,
            &[],
            None,
            Some(&wav),
            Some(&log),
        )
        .unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 400);
        assert_eq!(lines[0], "{\"frame\":1,\"writes\":[[\"0x4017\",192]]}");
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

}
