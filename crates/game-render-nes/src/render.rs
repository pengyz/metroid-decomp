//! NES 渲染纯函数（第一批抽壳）：零 game-core 依赖的名表偏移与帧缓冲别名。
//!
//! 出自 `crates/legacy-core/src/present_nes/render.rs`（#493），行为逐字节不变；
//! legacy-core 该文件改为 re-export。

use crate::ppu::NES_PALETTE;

pub fn nt_offset(nt_plus1: u8) -> usize {
    nt_offset_with(nt_plus1, false)
}

/// 名表逻辑页→物理 2KB 内偏移（`MirrorCntrl($FA)` bit3 决定排布，A 级锚
/// `constants_ram.asm:811-813` + `prg7_engine.asm:1250-1290 SetPPUMirror`）。
///
/// - `mirror=false`（bit3 清 = asm 注释的 "vertical mirroring"，横滚房）：
///   NT0→A、NT1→B、NT2→A、NT3→B（`$2000≡$2800`）——本仓既有行为。
/// - `mirror=true`（bit3 置 = "horizontal mirroring"，竖滚房）：
///   NT0→A、NT1→A、NT2→B、NT3→B（`$2000≡$2400`）——emu 实测
///   `a1_r00` 的 ppu.hex 四页 `p0==p1`、`p2==p3` 即此排布。
pub fn nt_offset_with(nt_plus1: u8, mirror: bool) -> usize {
    let nt = nt_plus1.wrapping_sub(1) as usize;
    if mirror {
        ((nt >> 1) & 1) * 0x400
    } else {
        (nt & 1) * 0x400
    }
}

/// 帧缓冲：256×240×RGB（与旧路径同型）。
pub type FrameBuffer = Vec<u8>;

#[cfg(test)]
mod tests {
    use super::*;

    /// 抽壳前后逐值等价指纹：FNV-1a 64 覆盖 mirror∈{false,true} × nt_plus1∈0..=255。
    /// 期望值由迁移前实现（`legacy-core/src/present_nes/render.rs` @79deed2e^ 的
    /// `nt_offset_with`）离线枚举算出——若两版任一差异，指纹必变。
    #[test]
    fn nt_offset_table_matches_pre_migration_fingerprint() {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for mirror in [false, true] {
            for x in 0u16..=255 {
                let off = nt_offset_with(x as u8, mirror) as u16;
                for b in off.to_le_bytes() {
                    h ^= b as u64;
                    h = h.wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
        }
        assert_eq!(h, 0xa753_c6d2_d290_9b25, "nt_offset_with 表指纹改变");
        assert_eq!(nt_offset(2), 0x400);
        assert_eq!(nt_offset(3), 0);
    }
}

pub trait RenderView {
    fn scroll_x(&self) -> u8;
    fn scroll_y(&self) -> u8;
    fn ppuctrl(&self) -> u8;
    fn ppumask(&self) -> u8;
    fn mirror(&self) -> bool;
    fn nametable(&self) -> &[u8];
    fn nametable_mut(&mut self) -> &mut [u8];
    fn chr(&self) -> &[u8];
    fn chr_mut(&mut self) -> &mut [u8];
    fn clear_boot_state(&mut self);
}

/// ClearNameTable（$C175）：单名表填充环（名表+属性整块 $400B←fill）+
/// RAM 面（$00←fill/$01←NT+1/$FF&=~$04——PPUCTRL INCR_DOWN 清）。
pub fn clear_name_table<V: RenderView + ?Sized>(
    rs: &mut V,
    nt_plus1: u8,
    fill: u8,
    ppuctrl: u8,
) -> (Vec<(u16, u8)>, u8) {
    let off = nt_offset_with(nt_plus1, rs.mirror());
    for b in rs.nametable_mut()[off..off + 0x400].iter_mut() {
        *b = fill;
    }
    let new_ctrl = ppuctrl & !0x04;
    (vec![(0x0000, fill), (0x0001, nt_plus1), (0x00FF, new_ctrl)], new_ctrl)
}

/// ClearNameTables（$C158）：NT0 恒清+模式分路（Play⇒NT1；EndGame(0x1D)⇒NT2 否则 NT1）。
/// 返回 (RAM 写事件, 新 PPUCTRL)。
pub fn clear_name_tables<V: RenderView + ?Sized>(
    rs: &mut V,
    game_mode: u8,
    title_routine: u8,
    ppuctrl: u8,
) -> (Vec<(u16, u8)>, u8) {
    let (mut events, ctrl) = clear_name_table(rs, 1, 0xFF, ppuctrl);
    let nt2 = game_mode != 0 && title_routine == 0x1D;
    let nt_plus1 = if nt2 { 3 } else { 2 };
    let (ev2, ctrl2) = clear_name_table(rs, nt_plus1, 0xFF, ctrl);
    events.extend(ev2);
    (events, ctrl2)
}

/// 【V1 摄像机】屏像素→名表环查点（asm 硬件形）：wx=x+PPUSCROLL_X、wy=y+PPUSCROLL_Y；
/// 双屏环（竖镜 $2000/$2C00——ToggleNameTable^=3；名表选位=PPUCTRL bit0）：
/// ring_x=wx mod 512⇒(nt_off=(nt0+wx/256)&1)*0x400+列；wy mod 240⇒行。
/// 返回 (名表偏移, tile 索引位置, fine x/y)。
pub fn bg_lookup<V: RenderView + ?Sized>(rs: &V, x: usize, y: usize) -> (usize, usize, (usize, usize)) {
    let wx_full = x + rs.scroll_x() as usize;
    let wy_full = y + rs.scroll_y() as usize;
    // 【2026-11-22 修正】页选择分两形（此前只按 X 选页 ⇒ 竖滚房第二竖屏永不可见）：
    // - 横滚房（`mirror=false`）：环宽 512，`wx/256` 翻元表 bit0（`$2000`↔`$2400`）。
    // - 竖滚房（`mirror=true`）：环高 480，`wy/240` 翻元表 bit1（`$2000`↔`$2800`）——
    //   硬件上粗 Y 溢出 240 时 `inc` PPUCTRL bit1 并清零粗 Y（`stream_row_kick`
    //   写 `$2000`/`$2C00` 两页即此形，`world/camera/scroll.rs:142-156`）。
    let mut page = (rs.ppuctrl() & 0x03) as usize;
    if rs.mirror() {
        page ^= ((wy_full / 240) & 1) << 1;
    } else {
        page ^= (wx_full / 256) & 1;
    }
    let nt = nt_offset_with((page as u8).wrapping_add(1), rs.mirror());
    let wx = wx_full & 0xFF;
    let wy = wy_full % 240;
    let col = wx / 8;
    let row = wy / 8;
    let idx = nt + row * 32 + col;
    (nt, idx, ((wx & 7), (wy & 7)))
}

/// BG 像素值网格（0=背景/透明面——**精灵优先级硬件真值**：BG pix≠0 即遮挡精灵，
/// 与调色板渲染出的颜色无关（pix≠0 可渲染成黑——logo 暗瓦实证））。
pub fn bg_pix_grid<V: RenderView + ?Sized>(rs: &V) -> Vec<u8> {
    let pat_base = if rs.ppuctrl() & 0x10 != 0 { 0x1000usize } else { 0 };
    let mut grid = vec![0u8; 256 * 240];
    for y in 0..240usize {
        for x in 0..256usize {
            let (_nt, idx, (fine_x, fine_y)) = bg_lookup(rs, x, y);
            let tile = rs.nametable().get(idx).copied().unwrap_or(0) as usize;
            let lo = rs.chr().get(pat_base + tile * 16 + fine_y).copied().unwrap_or(0);
            let hi = rs.chr().get(pat_base + tile * 16 + fine_y + 8).copied().unwrap_or(0);
            let bit = 7 - fine_x;
            grid[y * 256 + x] = ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1);
        }
    }
    grid
}

/// BG 帧渲染（s6-9 §1 BG-only 面）：名表（nt0 视图 $2000-$23FF+属性 $3C0-$3FF）+
/// CHR 双位面→256×240 RGB。
/// bg_palette=16B（4 组×4 色——组 0 色 0=背景色）；rs.nametable()[0..0x400]=NT0。
/// 【2026-10-24 补】BG 图案表选=PPUCTRL bit4（`$0000/$1000`——boot $FF=0x90 ⇒ $1000；
/// 漏此前 tile $8C 误读 SAMUS 块 $08C0，golden 为 TITLE 块 $18C0 尖刺——f30 对拍根因）。
pub fn render_frame_bg<V: RenderView + ?Sized>(rs: &V, bg_palette: &[u8; 16]) -> FrameBuffer {
    let mut fb = vec![0u8; 256 * 240 * 3];
    // 【PPUMASK 门控（A 级）】bit3=BG 可见：asm `ScreenOff: ; 07:C439`
    // `lda PPUMASK_ZP / and #~(PPUMASK_BG_ON|PPUMASK_OBJ_ON)`，真寄存器由 NMI 里
    // `WritePPUCtrl`（:517 `sta PPUMASK`）落（prg7_engine.asm）。关时整屏只剩背景色
    // `$3F00`（palette 组 0 色 0）——emu 渲染关窗口实测单色帧（case-password-justin
    // f1191-f1197 = 258B/1 色）即此面；未建模时 rust 照画密码屏（旧 2063px 差）。
    if rs.ppumask() & 0x08 == 0 {
        let rgb = NES_PALETTE[(bg_palette[0] & 0x3F) as usize];
        for px in fb.chunks_exact_mut(3) {
            px[0] = rgb[0];
            px[1] = rgb[1];
            px[2] = rgb[2];
        }
        return fb;
    }
    let grid = bg_pix_grid(rs);
    for y in 0..240usize {
        for x in 0..256usize {
            let (nt, idx, _f) = bg_lookup(rs, x, y);
            let tile_y = (idx - nt) / 32;
            let tile_x = (idx - nt) % 32;
            let pix = grid[y * 256 + x];
            // 属性表象限（32×32——$3C0 段——名表环同径）
            let ax = tile_x / 4;
            let ay = tile_y / 4;
            let attr = rs.nametable().get(nt + 0x3C0 + ay * 8 + ax).copied().unwrap_or(0);
            let q = ((tile_y & 2) >> 0) | ((tile_x & 2) >> 1); // 象限位（r16 修：标准序=低位 x、高位 y——位序互换曾致非对称 attr 选错组）
            let pal_group = (attr >> (q * 2)) & 0x03;
            let pal_index = if pix == 0 {
                bg_palette[0] // 背景色（组 0 色 0）
            } else {
                bg_palette[(pal_group as usize) * 4 + pix as usize]
            };
            let rgb = NES_PALETTE[(pal_index & 0x3F) as usize];
            let o = (y * 256 + x) * 3;
            fb[o] = rgb[0];
            fb[o + 1] = rgb[1];
            fb[o + 2] = rgb[2];
        }
    }
    fb
}

pub fn render_frame<V: RenderView + ?Sized>(
    rs: &V,
    bg_palette: &[u8; 16],
    sprite_palette: &[u8; 16],
    oam: &[u8],
) -> FrameBuffer {
    let mut fb = render_frame_bg(rs, bg_palette);
    // 【PPUMASK 门控】bit4=精灵可见（asm `PPUMASK_OBJ_ON`）；关时 BG 面即终稿。
    if rs.ppumask() & 0x10 == 0 {
        return fb;
    }
    let grid = bg_pix_grid(rs); // 优先级真值面（pix≠0 遮挡——非 RGB 近似）
    let pat_base = if rs.ppuctrl() & 0x08 != 0 { 0x1000usize } else { 0 };
    for y in 0..240usize {
        // 8/行限额（OAM 序取前 8 个命中者）——命中判定=硬件 (line-(Y+1)) mod 256 < 8
        // （Y=0xFF ⇒ 顶行 0 环绕可见——mod 语义保真）。
        let mut line: Vec<usize> = Vec::new();
        for s in 0..64usize {
            let sy = (oam[s * 4] as usize + 1) & 0xFF;
            if (y + 256 - sy) % 256 < 8 {
                line.push(s);
                if line.len() == 8 {
                    break;
                }
            }
        }
        for x in 0..256usize {
            for &s in &line {
                let sy = (oam[s * 4] as usize + 1) & 0xFF;
                let tile = oam[s * 4 + 1] as usize;
                let attr = oam[s * 4 + 2];
                let sx = oam[s * 4 + 3] as usize;
                if x < sx || x >= sx + 8 {
                    continue;
                }
                let mut fx = x - sx;
                let mut fy = (y + 256 - sy) % 256;
                if attr & 0x40 != 0 {
                    fx = 7 - fx;
                } // 水平翻转
                if attr & 0x80 != 0 {
                    fy = 7 - fy;
                } // 垂直翻转
                let lo = rs.chr().get(pat_base + tile * 16 + fy).copied().unwrap_or(0);
                let hi = rs.chr().get(pat_base + tile * 16 + fy + 8).copied().unwrap_or(0);
                let bit = 7 - fx;
                let pix = ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1);
                if pix == 0 {
                    continue; // 透明
                }
                let o = (y * 256 + x) * 3;
                if attr & 0x20 != 0 && grid[y * 256 + x] != 0 {
                    continue; // 精灵在 BG 后且 BG pix≠0 ⇒ BG 胜（硬件真值——pix≠0 可为黑）
                }
                let group = (attr & 0x03) as usize;
                let pal_index = sprite_palette[group * 4 + pix as usize];
                let rgb = NES_PALETTE[(pal_index & 0x3F) as usize];
                fb[o] = rgb[0];
                fb[o + 1] = rgb[1];
                fb[o + 2] = rgb[2];
                break; // OAM 序首非透明胜（低索引高优先）
            }
        }
    }
    fb
}

/// load_gfx（图形加载（LoadGFX（行为等价）））。
///
/// refs asm 考证（bank07:C7AB（prg7_engine.asm））——真规则（公式形（零字面特值））。
/// 语义：加载图形数据（CHR）。
pub fn load_gfx<V: RenderView + ?Sized>(rs: &mut V, gfx_data: &[u8; 0x2000]) {
    // 加载图形数据（CHR）
    for i in 0..0x2000 {
        rs.chr_mut()[i] = gfx_data[i];
    }
}
