//! NES 呈现后端使用的全局资产视图：优先读取已安装的 `ContentPack` 全局资产。
//!
//! 迁移期保留 `game-data::assets` 回退（仅当内容资产未安装时），以便单测与
//! 过渡期调用方继续工作。产品/契约组合根在安装内容包后调用
//! [`install_content_assets`] 把内容资产注入 NES 后端，并必须检查其返回值：
//! 组合根检查失败会拒绝启动，因此产品路径不会回退 legacy 资产；未检查返回值的
//! 调用方（测试/其他过渡调用）在安装返回 false 后仍会走 `game-data` 回退。
//! 首次安装生效；运行时不支持切换内容包（进程内只安装一次）；`install_content_assets`
//! 只支持启动时单线程调用，不支持并发安装。

use std::collections::BTreeMap;
use std::sync::OnceLock;

use game_data::assets::{EnemySprites, PALETTE_ENTRIES};
use game_render::{
    NES_ENEMY_SPRITES_ASSET_ID_BASE, NES_GFX_INFO_ASSET_ID, NES_INTRO_SCREEN_ASSET_ID, NES_INTRO_STARS_DATA_ASSET_ID,
    NES_INTRO_STAR_PALETTES_ASSET_ID, NES_PAL_DATA_ASSET_ID, NES_PAL_OFFS_ASSET_ID, NES_SPRITES_ASSET_ID,
    NES_START_SCREEN_ASSET_ID, NES_TILESET_ASSET_ID,
};

const GFX_INFO_LEN: usize = 29 * 7;
const PALETTE_ENTRY_COUNT: usize = 159;
const INTRO_STARS_LEN: usize = 160;
const INTRO_STAR_PALETTES_LEN: usize = 80;
const SPRITE_DATA_MIN_LEN: usize = 0x016D + 32;
const EMPTY_ENEMY: EnemySprites = EnemySprites {
    anim: &[],
    fptr: &[],
    pptr: &[],
    frames: &[],
    places: &[],
    foffs: &[],
    poffs: &[],
};

/// 内容包中的 NES 后端资产（校验全部通过后一次性泄漏以提供 `'static` 切片，
/// 供既有切片 API 使用；安装成功后不可卸载）。
pub struct NesContentAssets {
    gfx_data: Vec<u8>,
    gfx_info: Vec<u8>,
    enemy_sprites: [EnemySprites; 5],
    pal_data: Vec<u8>,
    pal_offs: Vec<u8>,
    sprite_data: Vec<u8>,
    vram_intro: Vec<u8>,
    vram_start_continue: Vec<u8>,
    intro_stars_data: Vec<u8>,
    intro_star_palettes: Vec<u8>,
}

impl NesContentAssets {
    /// 从 `ContentPack` 全局资产表构建并校验 NES 后端所需资产。
    pub fn from_content_assets(assets: &BTreeMap<u16, Vec<u8>>) -> Option<Self> {
        let gfx_data = assets.get(&NES_TILESET_ASSET_ID)?.clone();
        let gfx_info = assets.get(&NES_GFX_INFO_ASSET_ID)?.clone();
        if gfx_info.len() != GFX_INFO_LEN {
            return None;
        }
        let mut total_gfx = 0usize;
        for i in 0..29 {
            let rec = gfx_info.get(i * 7..i * 7 + 7)?;
            total_gfx = total_gfx.checked_add(usize::from(u16::from_le_bytes([rec[5], rec[6]])))?;
        }
        if total_gfx != gfx_data.len() {
            return None;
        }
        let sprite_data = assets.get(&NES_SPRITES_ASSET_ID)?.clone();
        if sprite_data.len() < SPRITE_DATA_MIN_LEN {
            return None;
        }
        let mut enemy_blobs: Vec<&[u8]> = Vec::with_capacity(5);
        let mut enemy_sections = Vec::with_capacity(5);
        for area in 0..5usize {
            let id = NES_ENEMY_SPRITES_ASSET_ID_BASE + area as u16;
            let blob = assets.get(&id)?.as_slice();
            let sections = game_data::pack::en_spr_sections(blob)?;
            enemy_blobs.push(blob);
            enemy_sections.push(sections);
        }
        let pal_data = assets.get(&NES_PAL_DATA_ASSET_ID)?.clone();
        let pal_offs = assets.get(&NES_PAL_OFFS_ASSET_ID)?.clone();
        if pal_offs.len() != PALETTE_ENTRY_COUNT * 8 {
            return None;
        }
        for i in 0..PALETTE_ENTRY_COUNT {
            let rec = pal_offs.get(i * 8..i * 8 + 8)?;
            let off = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]) as usize;
            let len = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]) as usize;
            off.checked_add(len)?;
            if off + len > pal_data.len() {
                return None;
            }
        }
        let vram_intro = assets.get(&NES_INTRO_SCREEN_ASSET_ID)?.clone();
        let vram_start_continue = assets.get(&NES_START_SCREEN_ASSET_ID)?.clone();
        let intro_stars_data = assets.get(&NES_INTRO_STARS_DATA_ASSET_ID)?.clone();
        let intro_star_palettes = assets.get(&NES_INTRO_STAR_PALETTES_ASSET_ID)?.clone();
        if vram_intro.is_empty()
            || vram_start_continue.is_empty()
            || intro_stars_data.len() != INTRO_STARS_LEN
            || intro_star_palettes.len() != INTRO_STAR_PALETTES_LEN
        {
            return None;
        }
        // 全部校验通过后才泄漏敌精灵 blob，失败路径不泄漏内存。
        let mut enemy = [EMPTY_ENEMY; 5];
        for area in 0..5usize {
            let blob: &'static [u8] = Box::leak(enemy_blobs[area].to_vec().into_boxed_slice());
            let sections = enemy_sections[area];
            let cut = |i: usize| -> &'static [u8] { &blob[sections[i].0..sections[i].0 + sections[i].1] };
            enemy[area] = EnemySprites {
                anim: cut(0),
                fptr: cut(1),
                pptr: cut(2),
                frames: cut(3),
                places: cut(4),
                foffs: cut(5),
                poffs: cut(6),
            };
        }
        Some(Self {
            gfx_data,
            gfx_info,
            enemy_sprites: enemy,
            pal_data,
            pal_offs,
            sprite_data,
            vram_intro,
            vram_start_continue,
            intro_stars_data,
            intro_star_palettes,
        })
    }
}

static CONTENT_ASSETS: OnceLock<&'static NesContentAssets> = OnceLock::new();

/// 安装内容包全局资产供 NES 后端使用；首次成功安装后生效。
///
/// 重复调用在已安装后直接返回 `true` 且不重建/不泄漏；资产缺失或校验失败返回
/// `false` 且不改动已有安装。安装失败时本模块不自行回退 legacy，但若调用方忽略
/// 返回值，后续资产读取仍会按「未安装」走 `game-data` 回退；组合根必须检查返回值
/// 并拒绝启动。只支持启动时单线程调用（并发安装不受支持）。
///
/// 调用方必须先经 `game-app` 内容包加载器校验资产表（长度/sha256/checksum）；
/// 本函数只校验 NES 结构，不验证 checksum/sha256 与 ContentPack 的绑定。
pub fn install_content_assets(assets: &BTreeMap<u16, Vec<u8>>) -> bool {
    if CONTENT_ASSETS.get().is_some() {
        return true;
    }
    let Some(built) = NesContentAssets::from_content_assets(assets) else {
        return false;
    };
    match CONTENT_ASSETS.set(Box::leak(Box::new(built))) {
        Ok(()) => true,
        Err(_) => true,
    }
}

fn content() -> Option<&'static NesContentAssets> {
    CONTENT_ASSETS.get().copied()
}

pub fn ensure_ready() -> bool {
    content().is_some() || game_data::assets::ensure_ready()
}

pub fn gfx_info() -> &'static [u8] {
    content()
        .map(|c| c.gfx_info.as_slice())
        .unwrap_or_else(game_data::assets::gfx_info)
}

pub fn gfx_data() -> &'static [u8] {
    content()
        .map(|c| c.gfx_data.as_slice())
        .unwrap_or_else(game_data::assets::gfx_data)
}

pub fn gfx_offs(id: usize) -> Option<(usize, usize)> {
    let info = gfx_info();
    if id >= info.len() / 7 {
        return None;
    }
    let mut off = 0usize;
    for i in 0..=id {
        let rec = info.get(i * 7..i * 7 + 7)?;
        let size = usize::from(u16::from_le_bytes([rec[5], rec[6]]));
        if i == id {
            return Some((off, size));
        }
        off += size;
    }
    None
}

pub fn gfx_block(id: usize) -> Option<&'static [u8]> {
    let (off, size) = gfx_offs(id)?;
    gfx_data().get(off..off + size)
}

pub fn palette_stream(bank: usize, idx: usize) -> Option<&'static [u8]> {
    if bank >= PALETTE_ENTRIES.len() {
        return None;
    }
    let before: usize = PALETTE_ENTRIES[..bank].iter().sum();
    let n = PALETTE_ENTRIES[bank];
    if idx >= n {
        return None;
    }
    let i = before + idx;
    if let Some(c) = content() {
        let rec = c.pal_offs.get(i * 8..i * 8 + 8)?;
        let off = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]) as usize;
        let len = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]) as usize;
        return c.pal_data.get(off..off + len);
    }
    game_data::assets::palette_stream(bank, idx)
}

pub fn sprite_data() -> &'static [u8] {
    content()
        .map(|c| c.sprite_data.as_slice())
        .unwrap_or_else(game_data::assets::sprite_data)
}

pub fn enemy_sprites(area: u8) -> EnemySprites {
    if let Some(c) = content() {
        let a = usize::from(area & 0x0F);
        return if a < 5 { c.enemy_sprites[a] } else { EMPTY_ENEMY };
    }
    game_data::assets::enemy_sprites(area)
}

pub fn enemy_frames(area: u8) -> &'static [u8] {
    enemy_sprites(area).frames
}

pub fn enemy_places(area: u8) -> &'static [u8] {
    enemy_sprites(area).places
}

pub fn enemy_frame_off(area: u8, idx: usize) -> Option<(u32, u32)> {
    let t = enemy_sprites(area).foffs;
    let e = t.get(idx * 8..idx * 8 + 8)?;
    Some((
        u32::from_le_bytes([e[0], e[1], e[2], e[3]]),
        u32::from_le_bytes([e[4], e[5], e[6], e[7]]),
    ))
}

pub fn enemy_place_off(area: u8, idx: usize) -> Option<(u32, u32)> {
    let t = enemy_sprites(area).poffs;
    let e = t.get(idx * 8..idx * 8 + 8)?;
    Some((
        u32::from_le_bytes([e[0], e[1], e[2], e[3]]),
        u32::from_le_bytes([e[4], e[5], e[6], e[7]]),
    ))
}

pub fn vram_intro() -> &'static [u8] {
    content()
        .map(|c| c.vram_intro.as_slice())
        .unwrap_or_else(game_data::assets::vram_intro)
}

pub fn vram_start_continue() -> &'static [u8] {
    content()
        .map(|c| c.vram_start_continue.as_slice())
        .unwrap_or_else(game_data::assets::vram_start_continue)
}

pub fn intro_stars_data() -> &'static [u8] {
    content()
        .map(|c| c.intro_stars_data.as_slice())
        .unwrap_or_else(game_data::assets::intro_stars_data)
}

pub fn intro_star_palettes() -> &'static [u8] {
    content()
        .map(|c| c.intro_star_palettes.as_slice())
        .unwrap_or_else(game_data::assets::intro_star_palettes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy_assets() -> Option<BTreeMap<u16, Vec<u8>>> {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP: 需要本机 NES 资产包 assets/metroid.pack");
            return None;
        }
        let mut m = BTreeMap::new();
        m.insert(NES_TILESET_ASSET_ID, game_data::assets::gfx_data().to_vec());
        m.insert(NES_SPRITES_ASSET_ID, game_data::assets::sprite_data().to_vec());
        m.insert(NES_GFX_INFO_ASSET_ID, game_data::assets::gfx_info().to_vec());
        for area in 0..5u8 {
            m.insert(
                NES_ENEMY_SPRITES_ASSET_ID_BASE + area as u16,
                game_data::assets::enemy_sprites_blob(area).to_vec(),
            );
        }
        m.insert(NES_PAL_DATA_ASSET_ID, game_data::assets::pal_data().to_vec());
        m.insert(NES_PAL_OFFS_ASSET_ID, game_data::assets::pal_offs().to_vec());
        m.insert(NES_INTRO_SCREEN_ASSET_ID, game_data::assets::vram_intro().to_vec());
        m.insert(
            NES_START_SCREEN_ASSET_ID,
            game_data::assets::vram_start_continue().to_vec(),
        );
        m.insert(
            NES_INTRO_STARS_DATA_ASSET_ID,
            game_data::assets::intro_stars_data().to_vec(),
        );
        m.insert(
            NES_INTRO_STAR_PALETTES_ASSET_ID,
            game_data::assets::intro_star_palettes().to_vec(),
        );
        Some(m)
    }

    #[test]
    fn content_assets_validate_and_match_legacy_views() {
        let Some(assets) = legacy_assets() else {
            return;
        };
        let built = NesContentAssets::from_content_assets(&assets).expect("valid content assets");
        assert_eq!(built.gfx_info.len(), GFX_INFO_LEN);
        assert_eq!(built.pal_offs.len(), PALETTE_ENTRY_COUNT * 8);
        assert_eq!(built.intro_stars_data.len(), INTRO_STARS_LEN);
        assert_eq!(built.intro_star_palettes.len(), INTRO_STAR_PALETTES_LEN);
        for area in 0..5 {
            let legacy = game_data::assets::enemy_sprites(area as u8);
            let content = built.enemy_sprites[area];
            assert_eq!(content.anim, legacy.anim);
            assert_eq!(content.fptr, legacy.fptr);
            assert_eq!(content.pptr, legacy.pptr);
            assert_eq!(content.frames, legacy.frames);
            assert_eq!(content.places, legacy.places);
            assert_eq!(content.foffs, legacy.foffs);
            assert_eq!(content.poffs, legacy.poffs);
        }
        assert!(install_content_assets(&assets));
        assert!(ensure_ready());
        assert_eq!(gfx_info(), game_data::assets::gfx_info());
        assert_eq!(gfx_data(), game_data::assets::gfx_data());
        assert_eq!(palette_stream(0, 0), game_data::assets::palette_stream(0, 0));
        assert_eq!(palette_stream(1, 27), game_data::assets::palette_stream(1, 27));
        assert_eq!(sprite_data(), game_data::assets::sprite_data());
        assert_eq!(enemy_frame_off(0, 0), game_data::assets::enemy_frame_off(0, 0));
        assert_eq!(vram_intro(), game_data::assets::vram_intro());
        assert_eq!(intro_stars_data(), game_data::assets::intro_stars_data());
    }

    #[test]
    fn content_assets_reject_missing_or_corrupt_assets() {
        let Some(assets) = legacy_assets() else {
            return;
        };
        let mut missing = assets.clone();
        missing.remove(&NES_PAL_DATA_ASSET_ID);
        assert!(NesContentAssets::from_content_assets(&missing).is_none());
        let mut bad_info = assets.clone();
        bad_info.insert(NES_GFX_INFO_ASSET_ID, vec![0u8; 10]);
        assert!(NesContentAssets::from_content_assets(&bad_info).is_none());
        let mut bad_offs = assets.clone();
        bad_offs.insert(NES_PAL_OFFS_ASSET_ID, vec![0u8; 16]);
        assert!(NesContentAssets::from_content_assets(&bad_offs).is_none());
        let mut bad_stars = assets.clone();
        bad_stars.insert(NES_INTRO_STARS_DATA_ASSET_ID, vec![0u8; 8]);
        assert!(NesContentAssets::from_content_assets(&bad_stars).is_none());
        let mut bad_sprites = assets;
        bad_sprites.insert(NES_SPRITES_ASSET_ID, vec![0u8; SPRITE_DATA_MIN_LEN - 1]);
        assert!(NesContentAssets::from_content_assets(&bad_sprites).is_none());
    }
}
