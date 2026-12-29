# ROM 数据外置审计：pack 段清单、代码内嵌表与迁移分批

> 状态：审计记录（#466）。本卡只写本文档；`crates/`、`assets/` 零改动。
> 生成日期：2026-12-09。仓库 HEAD：`d4aa6a49`。

## 0. 结论速览

- `assets/metroid.pack` 当前 **201 段**（含 `meta.json`；`meta.json` 记 200 个数据段，合计 83,540 B），按名称首段分 12 族。读取入口是 `crates/game-data/src/pack.rs` 的 `PackKey`/`PackView::get`，业务侧统一经 `crates/game-data/src/assets.rs`（121 个 `pub fn`，158 处 `PackKey::`）。
- 机械扫描 `crates/` 的 `const/static [T; N]` 与 `&[T]`（≥16 B）：**37 个（脚本）/ 1941 B + 3 个（人工补扫嵌套表）/ 142 B = 40 个 / 2083 B**（生产 39、测试文件内 1（另 2 处生产路径内测试夹具））。三个人工补扫见 §2.2 编号 #38–#40。
- 与 pack 段逐字节比对：**只有 2 个候选能在某段内找到连续同源子区间**：`OBJECT_ANIM_INDEX_TBL`（153 B = `sprite.data` 偏移 0）与 `ROOM00`（19 B = `area.br.room_streams` 偏移 0，测试夹具）。其余候选**未 dump**（不能因为“整段不相等”就判成非 ROM）。
- **A 类（必须进 pack）8 个数据面、9 处常量，合计 580 B**（去重后 564 B）：`INTRO_STARS_DATA` 160、`ITEM_DATA` 118、`DATA_DISPLAY_TBL` 40、`PASS_WORD_VRAM` 21、`BANK_TABLE` 16（2 处：`title/bridge.rs:727`、`frame/tick.rs:1060`）、`NAR_PASSWORD_TBL` 16、`OBJECT_ANIM_INDEX_TBL` 153（已 dump 但代码仍内嵌）、`TILE_BLAST_ANIM` 40。目标 ROM 面已逐字节验证，见 §3.2。
- **B 类（运行时常量/代码分发表）24 处**；**C 类（派生/算法数据）7 处**。40 = A 9 + B 24 + C 7；测试文件内 1 处（`T`），另 `JB_CHARS`/`ROOM00` 是生产路径内的测试夹具（归 B）。分类理由见 §3.3/§3.4。
- 迁移建议 **5 批**：先 A 类一次性加 7 个 pack 段并删代码常量（写面 `crates/game-data/src/{pack,extract,assets}.rs` + 6 个 legacy-core 文件），再分派发/元数据/音频派生/测试夹具清理。判据全部是“取 pack 后的逐帧门禁数字不降”，不是只看编译。

## 1. 现有 pack 段清单与代码取用

### 1.1 段数、字节数、族分布

| 族 | 段数 | 字节数 | 典型段 |
|---|---:|---:|---|
| `area` | 141 | 41,576 | area.br.en_sprites, area.no.en_sprites, area.kr.en_sprites… |
| `title` | 27 | 2,921 | title.vram_intro, title.vram_start, title.vram_pass… |
| `sound` | 13 | 7,896 | sound.notes, sound.note_len4, sound.note_len6… |
| `enemy` | 4 | 79 | enemy.kr.proj_offset_x, enemy.metroid.latch_offset_y, enemy.cannon.instr_lists… |
| `rom` | 3 | 1,044 | rom.tbl968b, rom.vec95ce, rom.nt_hi |
| `pal` | 3 | 3,449 | pal.ptrs, pal.data, pal.offs |
| `samus` | 3 | 9 | samus.actions, samus.pnt_up, samus.accel |
| `gfx` | 2 | 23,915 | gfx.info, gfx.data |
| `world` | 1 | 1,024 | world.map |
| `sprite` | 1 | 1,457 | sprite.data |
| `song` | 1 | 156 | song.headers |
| `tourian` | 1 | 14 | tourian.metroid_data |
| **合计** | **200** | **83,540** | 另 `meta.json` 1 段 |

### 1.2 完整段表（`pack-tool list` 的机械转写）

列 `pack_off` 是段在 `assets/metroid.pack` 文件中的绝对偏移；`rom` 来自 `meta.json` 的 `rom` 字段（由 extractor 写入）。

| key | name | bytes | pack_off | ROM 来源 |
|---:|---|---:|---:|---|
| 1 | `gfx.info` | 203 | 43138 | `bank07:$C6E0` |
| 2 | `gfx.data` | 23712 | 43341 | `bank00-07:按描述子` |
| 160 | `area.br.en_sprites` | 3698 | 67053 | `bank01:$9D6A+` |
| 161 | `area.no.en_sprites` | 3249 | 70751 | `bank02:$9BDA+` |
| 162 | `area.kr.en_sprites` | 3694 | 77305 | `bank04:$9C86+` |
| 163 | `area.to.en_sprites` | 3305 | 74000 | `bank03:$A406+` |
| 164 | `area.ri.en_sprites` | 3287 | 80999 | `bank05:$9B85+` |
| 11 | `world.map` | 1024 | 84286 | `bank00:$A53E` |
| 12 | `area.br.room_ptrs` | 94 | 85310 | `bank01:$A314` |
| 13 | `area.br.struct_ptrs` | 100 | 85404 | `bank01:$A372` |
| 14 | `area.br.metatiles` | 260 | 85504 | `bank01:$AEF0` |
| 15 | `area.br.room_streams` | 2115 | 85764 | `bank01:各指针` |
| 16 | `area.br.room_offs` | 376 | 87879 | `(派生)` |
| 17 | `area.br.structs` | 620 | 88255 | `bank01:各指针` |
| 18 | `area.br.struct_offs` | 400 | 88875 | `(派生)` |
| 19 | `area.no.room_ptrs` | 92 | 89275 | `bank02:$A21B` |
| 20 | `area.no.struct_ptrs` | 98 | 89367 | `bank02:$A277` |
| 21 | `area.no.metatiles` | 248 | 89465 | `bank02:$AEEC` |
| 22 | `area.no.room_streams` | 2318 | 89713 | `bank02:各指针` |
| 23 | `area.no.room_offs` | 368 | 92031 | `(派生)` |
| 24 | `area.no.structs` | 563 | 92399 | `bank02:各指针` |
| 155 | `area.br.en_death_anim` | 32 | 102976 | `bank01:960B` |
| 156 | `area.no.en_death_anim` | 32 | 103968 | `bank02:960B` |
| 157 | `area.kr.en_death_anim` | 32 | 104958 | `bank04:960B` |
| 158 | `area.to.en_death_anim` | 32 | 105968 | `bank03:960B` |
| 159 | `area.ri.en_death_anim` | 32 | 106954 | `bank05:960B` |
| 207 | `area.br.crawler_anim` | 8 | 106986 | `bank01:9AA0` |
| 208 | `area.no.crawler_anim` | 8 | 106994 | `bank02:99ED` |
| 209 | `area.kr.crawler_anim` | 8 | 107002 | `bank04:99EF` |
| 210 | `area.ri.crawler_anim` | 8 | 107010 | `bank05:99BE` |
| 26 | `area.br.en_health` | 64 | 102024 | `bank01:962B` |
| 27 | `area.br.en_rest_anim` | 32 | 102088 | `bank01:963B` |
| 28 | `area.br.en_act_anim` | 32 | 102120 | `bank01:965B` |
| 29 | `area.br.en_act_init` | 16 | 102152 | `bank01:967B` |
| 30 | `area.br.en_force_attr` | 16 | 102168 | `bank01:968B` |
| 31 | `area.br.en_force_speed` | 64 | 102184 | `bank01:969B` |
| 32 | `area.br.en_dist_thr` | 16 | 102248 | `bank01:96AB` |
| 33 | `area.br.en_init_delay` | 64 | 102264 | `bank01:96BB` |
| 34 | `area.br.en_facing` | 64 | 102328 | `bank01:977B` |
| 86 | `area.br.enemy_mov_ptrs` | 72 | 102392 | `bank01:96DB` |
| 87 | `area.br.enemy_mov_str` | 512 | 102464 | `bank01:97EF` |
| 88 | `area.kr.room_ptrs` | 74 | 93354 | `bank04:A1D5` |
| 89 | `area.kr.struct_ptrs` | 78 | 93428 | `bank04:A21F` |
| 90 | `area.kr.metatiles` | 164 | 93506 | `bank04:AC32` |
| 91 | `area.kr.room_streams` | 1985 | 93670 | `bank04:各指针` |
| 92 | `area.kr.room_offs` | 296 | 95655 | `(派生)` |
| 93 | `area.kr.structs` | 455 | 95951 | `bank04:各指针` |
| 94 | `area.kr.struct_offs` | 312 | 96406 | `(派生)` |
| 109 | `area.kr.en_health` | 64 | 104000 | `bank04:962B` |
| 110 | `area.kr.en_rest_anim` | 32 | 104064 | `bank04:963B` |
| 111 | `area.kr.en_act_anim` | 32 | 104096 | `bank04:965B` |
| 112 | `area.kr.en_act_init` | 16 | 104128 | `bank04:967B` |
| 113 | `area.kr.en_force_attr` | 16 | 104144 | `bank04:968B` |
| 114 | `area.kr.en_force_speed` | 64 | 104160 | `bank04:969B` |
| 115 | `area.kr.en_dist_thr` | 16 | 104224 | `bank04:96AB` |
| 116 | `area.kr.en_init_delay` | 64 | 104240 | `bank04:96BB` |
| 117 | `area.kr.en_facing` | 64 | 104304 | `bank04:977B` |
| 118 | `area.kr.en_mov_ptrs` | 72 | 104368 | `bank04:96DB` |
| 119 | `area.kr.en_mov_str` | 518 | 104440 | `bank04:97E9` |
| 95 | `area.to.room_ptrs` | 42 | 96718 | `bank03:A7D1` |
| 96 | `area.to.struct_ptrs` | 64 | 96760 | `bank03:A7FB` |
| 97 | `area.to.metatiles` | 216 | 96824 | `bank03:AE49` |
| 98 | `area.to.room_streams` | 871 | 97040 | `bank03:各指针` |
| 99 | `area.to.room_offs` | 168 | 97911 | `(派生)` |
| 100 | `area.to.structs` | 563 | 98079 | `bank03:各指针` |
| 101 | `area.to.struct_offs` | 256 | 98642 | `(派生)` |
| 120 | `area.to.en_health` | 64 | 104990 | `bank03:962B` |
| 121 | `area.to.en_rest_anim` | 32 | 105054 | `bank03:963B` |
| 122 | `area.to.en_act_anim` | 32 | 105086 | `bank03:965B` |
| 123 | `area.to.en_act_init` | 16 | 105118 | `bank03:967B` |
| 124 | `area.to.en_force_attr` | 16 | 105134 | `bank03:968B` |
| 125 | `area.to.en_force_speed` | 64 | 105150 | `bank03:969B` |
| 126 | `area.to.en_dist_thr` | 16 | 105214 | `bank03:96AB` |
| 127 | `area.to.en_init_delay` | 64 | 105230 | `bank03:96BB` |
| 128 | `area.to.en_facing` | 64 | 105294 | `bank03:977B` |
| 129 | `area.to.en_mov_ptrs` | 72 | 105358 | `bank03:96DB` |
| 130 | `area.to.en_mov_str` | 538 | 105430 | `bank03:97D5` |
| 102 | `area.ri.room_ptrs` | 84 | 98898 | `bank05:A17F` |
| 103 | `area.ri.struct_ptrs` | 58 | 98982 | `bank05:A1D3` |
| 104 | `area.ri.metatiles` | 132 | 99040 | `bank05:AB23` |
| 105 | `area.ri.room_streams` | 1928 | 99172 | `bank05:各指针` |
| 106 | `area.ri.room_offs` | 336 | 101100 | `(派生)` |
| 107 | `area.ri.structs` | 356 | 101436 | `bank05:各指针` |
| 108 | `area.ri.struct_offs` | 232 | 101792 | `(派生)` |
| 131 | `area.ri.en_health` | 64 | 106000 | `bank05:962B` |
| 132 | `area.ri.en_rest_anim` | 32 | 106064 | `bank05:963B` |
| 133 | `area.ri.en_act_anim` | 32 | 106096 | `bank05:965B` |
| 134 | `area.ri.en_act_init` | 16 | 106128 | `bank05:967B` |
| 135 | `area.ri.en_force_attr` | 16 | 106144 | `bank05:968B` |
| 136 | `area.ri.en_force_speed` | 64 | 106160 | `bank05:969B` |
| 137 | `area.ri.en_dist_thr` | 16 | 106224 | `bank05:96AB` |
| 138 | `area.ri.en_init_delay` | 64 | 106240 | `bank05:96BB` |
| 139 | `area.ri.en_facing` | 64 | 106304 | `bank05:977B` |
| 140 | `area.ri.en_mov_ptrs` | 72 | 106368 | `bank05:96DB` |
| 141 | `area.ri.en_mov_str` | 514 | 106440 | `bank05:97ED` |
| 142 | `area.no.en_health` | 64 | 103008 | `bank02:962B` |
| 143 | `area.no.en_rest_anim` | 32 | 103072 | `bank02:963B` |
| 144 | `area.no.en_act_anim` | 32 | 103104 | `bank02:965B` |
| 145 | `area.no.en_act_anim_init` | 16 | 103136 | `bank02:967B` |
| 146 | `area.no.en_force_attr` | 16 | 103152 | `bank02:968B` |
| 147 | `area.no.en_force_delay` | 64 | 103168 | `bank02:969B` |
| 148 | `area.no.en_dist_thr` | 16 | 103232 | `bank02:96AB` |
| 149 | `area.no.en_init_delay` | 64 | 103248 | `bank02:96BB` |
| 150 | `area.no.en_facing` | 64 | 103312 | `bank02:977B` |
| 151 | `area.no.en_mov_ptrs` | 72 | 103376 | `bank02:96DB` |
| 152 | `area.no.en_mov_str` | 520 | 103448 | `bank02:97E7` |
| 35 | `rom.tbl968b` | 1024 | 107018 | `各 bank $968B` |
| 36 | `rom.vec95ce` | 16 | 108042 | `各 bank $95CE` |
| 37 | `rom.nt_hi` | 4 | 108058 | `bank07:$C19F` |
| 25 | `area.no.struct_offs` | 392 | 92962 | `(派生)` |
| 38 | `sound.notes` | 128 | 108062 | `bank00:$BE77` |
| 39 | `sound.note_len4` | 11 | 108190 | `bank00:$BEF7` |
| 40 | `sound.note_len6` | 12 | 108201 | `bank00:$BF02` |
| 41 | `sound.note_len7` | 12 | 108213 | `bank00:$BF0E` |
| 42 | `sound.streams` | 4256 | 108225 | `bank00:$BD31 SongHeaders` |
| 43 | `sound.stream_offs` | 384 | 112481 | `(派生)` |
| 44 | `sound.stream_bases` | 96 | 112865 | `SongHeaders[5..13]` |
| 45 | `sound.env_ptrs` | 10 | 112961 | `bank00:$BCB0` |
| 46 | `sound.env_body` | 119 | 112971 | `bank00:$BCBA 起` |
| 47 | `sound.env_offs` | 40 | 113090 | `(派生)` |
| 48 | `sound.sfx_data` | 16 | 113130 | `bank00:$B200` |
| 49 | `pal.ptrs` | 318 | 113146 | `各 bank $9560` |
| 50 | `pal.data` | 1859 | 113464 | `各 bank VRAMStruct 记录流` |
| 51 | `pal.offs` | 1272 | 115323 | `(派生)` |
| 52 | `sprite.data` | 1457 | 116595 | `bank01:$8572` |
| 53 | `sound.region` | 2688 | 118052 | `bank00:$B289` |
| 59 | `sound.sfx_tables` | 124 | 121328 | `bank00:$B20D` |
| 60 | `song.headers` | 156 | 121452 | `各曲执行 bank:$BD31（#273）` |
| 54 | `area.br.items` | 90 | 120740 | `bank01:$A3D6` |
| 61 | `title.vram_intro` | 1066 | 121608 | `bank00:$82F4` |
| 62 | `title.vram_start` | 20 | 122674 | `bank00:$9984` |
| 63 | `title.vram_pass` | 36 | 122694 | `bank00:$99E3` |
| 64 | `title.vram_over` | 13 | 122730 | `bank00:$93B9` |
| 65 | `samus.actions` | 4 | 123836 | `bank07:$CC87` |
| 66 | `samus.pnt_up` | 3 | 123840 | `bank07:$D1EB` |
| 67 | `samus.accel` | 2 | 123843 | `bank07:$CCC0` |
| 55 | `area.no.items` | 198 | 120830 | `bank02:$A2D9` |
| 68 | `title.star_pal` | 80 | 123845 | `bank00:$8B0F` |
| 56 | `area.kr.items` | 54 | 121028 | `bank04:$A26D` |
| 69 | `title.fade` | 12 | 123925 | `bank00:$8B6D` |
| 70 | `title.pal_select` | 13 | 123937 | `bank00:$8A9A` |
| 71 | `title.start_cont` | 2 | 123950 | `bank00:$9118` |
| 199 | `title.end_samus` | 350 | 123422 | `bank00:$9D5A->$9D66` |
| 200 | `title.end_wave` | 64 | 123772 | `bank00:$9D1A` |
| 72 | `title.end_star` | 156 | 123952 | `bank00:$9EB8` |
| 196 | `title.end_background` | 360 | 122743 | `bank00:$A052` |
| 197 | `title.end_palettes` | 205 | 123103 | `bank00:$9F9B` |
| 198 | `title.end_credits` | 114 | 123308 | `bank00:$A2E9` |
| 73 | `title.pw_err` | 15 | 124108 | `bank00:$8759` |
| 74 | `title.pw_rows` | 10 | 124123 | `bank00:$9998` |
| 75 | `title.pw_grid` | 65 | 124133 | `bank00:$99A2` |
| 76 | `title.cursor_x` | 12 | 124198 | `bank00:$92C8` |
| 77 | `title.charsel_y` | 5 | 124210 | `bank00:$92B6` |
| 78 | `title.charsel_x` | 13 | 124215 | `bank00:$92BB` |
| 79 | `title.sparkle_top` | 54 | 124228 | `bank00:$89B3` |
| 80 | `title.sparkle_bottom` | 98 | 124282 | `bank00:$89E9` |
| 81 | `title.sparkle_init` | 11 | 124380 | `bank00:$87C4` |
| 82 | `title.flash_pal` | 10 | 124391 | `bank00:$8ABD` |
| 83 | `title.init_cross` | 64 | 124401 | `bank00:$88BE` |
| 84 | `title.cross_len` | 5 | 124465 | `bank00:$89AA` |
| 85 | `title.cross_data` | 68 | 124470 | `bank00:$8A4B` |
| 57 | `area.to.items` | 210 | 121082 | `bank03:$A83B` |
| 58 | `area.ri.items` | 36 | 121292 | `bank05:$A20D` |
| 153 | `tourian.metroid_data` | 14 | 124617 | `bank07:$C5A8` |
| 154 | `area.pal_toggle` | 5 | 124631 | `bank1/2/3/4/5:$95DA` |
| 165 | `area.br.header` | 13 | 125257 | `bank01:$95CD` |
| 166 | `area.no.header` | 13 | 125270 | `bank02:$95CD` |
| 167 | `area.kr.header` | 13 | 125283 | `bank04:$95CD` |
| 168 | `area.to.header` | 13 | 125296 | `bank03:$95CD` |
| 169 | `area.ri.header` | 13 | 125309 | `bank05:$95CD` |
| 170 | `area.br.en_aux` | 182 | 125322 | `bank01:$96CB+$972B` |
| 171 | `area.no.en_aux` | 182 | 125504 | `bank02:$96CB+$972B` |
| 172 | `area.kr.en_aux` | 182 | 125686 | `bank04:$96CB+$972B` |
| 173 | `area.to.en_aux` | 182 | 125868 | `bank03:$96CB+$972B` |
| 174 | `area.ri.en_aux` | 182 | 126050 | `bank05:$96CB+$972B` |
| 175 | `area.br.en_anim_idx` | 12 | 126232 | `bank01:$95DC` |
| 176 | `area.no.en_anim_idx` | 12 | 126244 | `bank02:$95DC` |
| 177 | `area.kr.en_anim_idx` | 12 | 126256 | `bank04:$95DC` |
| 178 | `area.to.en_anim_idx` | 12 | 126268 | `bank03:$95DC` |
| 179 | `area.ri.en_anim_idx` | 12 | 126280 | `bank05:$95DC` |
| 180 | `area.br.en_mov_choices` | 30 | 126292 | `bank01:$97D1` |
| 181 | `area.no.en_mov_choices` | 30 | 126322 | `bank02:$97D1` |
| 182 | `area.kr.en_mov_choices` | 30 | 126352 | `bank04:$97D1` |
| 183 | `area.to.en_mov_choices` | 30 | 126382 | `bank03:$97D1` |
| 184 | `area.ri.en_mov_choices` | 30 | 126412 | `bank05:$97D1` |
| 185 | `area.no.squeept_speed_y` | 4 | 126442 | `bank02:$9AD2` |
| 186 | `area.br.en_proj_move_str` | 60 | 126446 | `bank01:$9965` |
| 187 | `area.no.en_proj_move_str` | 60 | 126506 | `bank02:$97F7` |
| 188 | `area.to.en_proj_move_str` | 7 | 126566 | `bank03:$97D5` |
| 189 | `area.kr.en_proj_move_str` | 60 | 126573 | `bank04:$98C9` |
| 190 | `area.ri.en_proj_move_str` | 45 | 126633 | `bank05:$97FD` |
| 191 | `area.br.vram_strings` | 86 | 124636 | `bank01:$97AF->串体` |
| 192 | `area.no.vram_strings` | 94 | 124722 | `bank02:$97AF->串体` |
| 193 | `area.to.vram_strings` | 94 | 124816 | `bank03:$97AF->串体` |
| 194 | `area.kr.vram_strings` | 253 | 124910 | `bank04:$97AF->串体` |
| 195 | `area.ri.vram_strings` | 94 | 125163 | `bank05:$97AF->串体` |
| 211 | `enemy.kr.proj_offset_x` | 10 | 124538 | `bank04:$9BD1` |
| 212 | `enemy.metroid.latch_offset_y` | 12 | 124548 | `bank03:$99D8` |
| 213 | `enemy.cannon.instr_lists` | 45 | 124560 | `bank03:$9D99` |
| 214 | `enemy.rinka.spawn_pos` | 12 | 124605 | `bank03:$A1DB` |

### 1.3 代码取用路径

- 包解析：`crates/game-data/src/pack.rs`：`PackKey` 枚举（209 个变体，覆盖 200 个数据段；同一段可被多个 key 别名）、`PackView::parse` 校验 32 B 头 + 20 B 条目 + CRC32、`pack::get(key)` 缺段 panic。
- 业务访问：`crates/game-data/src/assets.rs`（121 个 `pub fn`）只暴露语义访问器，例如 `gfx_info()/gfx_data()/enemy_sprites(area)/room_streams(area)/room_ptrs(area)/vram_intro()`；`PackKey::` 在 assets.rs 出现 158 次。
- 生成：`crates/game-data/src/extract.rs` 的 `bank_slice` 是唯一 ROM 字节入口之一；`pack-tool extract/verify` 负责生成与逐段 CRC 校验。当前 `gates/cli.py` 的 `asset-pack` 段校验 PASS。
- `meta.json` 只由 `pack-tool list/verify` 消费，运行时 `pack::get` 不读它（`pack.rs:33-35` 注释）。

### 1.4 已登记的边界（不是本卡改动）

- `gates/cli.py` 现有 `data-boundary` 7 条登记（含两个 fixture 待挪）、`tools-boundary` ROM 字节入口仅 `extract.rs`/`pack-tool` 两处；本卡不重登记，只引用。

## 2. 机械扫描：40 个 ≥16 B 的内嵌常量候选

### 2.1 方法

扫描对象：`crates/**/*.rs` 中的 `const/static NAME: [T; N] = [...]`、`const NAME: &[T] = &[...]`。脚本只覆盖一维数组，输出 **37 个 / 1941 B**；另 **人工补扫 3 个嵌套 `[[T; N]; M]`**（`AREA_POINTERS_BY_AREA` 70 B、`TILE_BLAST_ANIM` 40 B、`DUTY_TABLE` 32 B，共 142 B），表格合计 **40 个 / 2083 B**。按元素类型 `u8/i8=1 B、u16/i16=2 B、u32/i32=4 B` 估长，阈值 16 B。**不从名字猜测**：标量字节数组再与 200 个 pack 段做连续子串比对；函数指针/元组表不做字节比对。

可复跑命令（临时脚本，不入库）：

```bash
python3 /tmp/scan_inline.py  # 仅扫描一维数组：37 个 / 1941 B；不含 3 个人工补扫
```

### 2.2 候选表

| # | 字节 | 文件:行 | 常量 | n | 类别 | 与 pack 同源 |
|---:|---:|---|---|---:|---|---|
| 1 | 428 | `crates/legacy-core/src/frame/lag_oracle_table.rs:15` | `LAG_FRAMES` | 107 | C | 未 dump |
| 2 | 160 | `crates/legacy-core/src/frame/boot.rs:201` | `INTRO_STARS_DATA` | 160 | A | 未 dump |
| 3 | 153 | `crates/legacy-core/src/samus/physics.rs:1064` | `OBJECT_ANIM_INDEX_TBL` | 153 | A | sprite.data@0 |
| 4 | 118 | `crates/legacy-core/src/title/bridge.rs:845` | `ITEM_DATA` | 59 | A | 未 dump |
| 5 | 102 | `crates/legacy-core/tests/common/password_init.rs:17` | `VECTORS` | 102 | B·测试 | 未 dump |
| 6 | 82 | `crates/legacy-core/src/memmap/zero_page_face.rs:55` | `SYMBOLS` | 41 | B | 未 dump |
| 7 | 74 | `crates/legacy-core/src/frame/lag_oracle_table.rs:136` | `LAG_PLANS` | 74 | C | 未 dump |
| 8 | 68 | `crates/legacy-core/src/memmap/zero_page_extra_face.rs:53` | `SYMBOLS` | 34 | B | 未 dump |
| 9 | 62 | `crates/legacy-core/src/title/bridge.rs:15` | `TITLE_ROUTINE_PTR_TABLE` | 31 | B | 未 dump |
| 10 | 54 | `crates/legacy-core/src/sound/hook.rs:49` | `LOADER_MAP` | 27 | B | 未 dump |
| 11 | 46 | `crates/legacy-core/src/samus/state.rs:346` | `TYPED_ADDRS` | 23 | B | gfx.info@0; gfx.data@0; area.br.en_sprites@0; area.no.en_sprites@0; area.kr.en_sprites@0; area.to.en_sprites@0; area.ri.en_sprites@0; world.map@0; area.br.room_ptrs@0; area.br.struct_ptrs@0; area.br.metatiles@0; area.br.room_streams@0; area.br.room_offs@0; area.br.structs@0; area.br.struct_offs@0; area.no.room_ptrs@0; area.no.struct_ptrs@0; area.no.metatiles@0; area.no.room_streams@0; area.no.room_offs@0; area.no.structs@0; area.br.en_death_anim@0; area.no.en_death_anim@0; area.kr.en_death_anim@0; area.to.en_death_anim@0; area.ri.en_death_anim@0; area.br.crawler_anim@0; area.no.crawler_anim@0; area.kr.crawler_anim@0; area.ri.crawler_anim@0; area.br.en_health@0; area.br.en_rest_anim@0; area.br.en_act_anim@0; area.br.en_act_init@0; area.br.en_force_attr@0; area.br.en_force_speed@0; area.br.en_dist_thr@0; area.br.en_init_delay@0; area.br.en_facing@0; area.br.enemy_mov_ptrs@0; area.br.enemy_mov_str@0; area.kr.room_ptrs@0; area.kr.struct_ptrs@0; area.kr.metatiles@0; area.kr.room_streams@0; area.kr.room_offs@0; area.kr.structs@0; area.kr.struct_offs@0; area.kr.en_health@0; area.kr.en_rest_anim@0; area.kr.en_act_anim@0; area.kr.en_act_init@0; area.kr.en_force_attr@0; area.kr.en_force_speed@0; area.kr.en_dist_thr@0; area.kr.en_init_delay@0; area.kr.en_facing@0; area.kr.en_mov_ptrs@0; area.kr.en_mov_str@0; area.to.room_ptrs@0; area.to.struct_ptrs@0; area.to.metatiles@0; area.to.room_streams@0; area.to.room_offs@0; area.to.structs@0; area.to.struct_offs@0; area.to.en_health@0; area.to.en_rest_anim@0; area.to.en_act_anim@0; area.to.en_act_init@0; area.to.en_force_attr@0; area.to.en_force_speed@0; area.to.en_dist_thr@0; area.to.en_init_delay@0; area.to.en_facing@0; area.to.en_mov_ptrs@0; area.to.en_mov_str@0; area.ri.room_ptrs@0; area.ri.struct_ptrs@0; area.ri.metatiles@0; area.ri.room_streams@0; area.ri.room_offs@0; area.ri.structs@0; area.ri.struct_offs@0; area.ri.en_health@0; area.ri.en_rest_anim@0; area.ri.en_act_anim@0; area.ri.en_act_init@0; area.ri.en_force_attr@0; area.ri.en_force_speed@0; area.ri.en_dist_thr@0; area.ri.en_init_delay@0; area.ri.en_facing@0; area.ri.en_mov_ptrs@0; area.ri.en_mov_str@0; area.no.en_health@0; area.no.en_rest_anim@0; area.no.en_act_anim@0; area.no.en_act_anim_init@0; area.no.en_force_attr@0; area.no.en_force_delay@0; area.no.en_dist_thr@0; area.no.en_init_delay@0; area.no.en_facing@0; area.no.en_mov_ptrs@0; area.no.en_mov_str@0; rom.tbl968b@0; rom.vec95ce@0; rom.nt_hi@0; area.no.struct_offs@0; sound.notes@0; sound.note_len4@0; sound.note_len6@0; sound.note_len7@0; sound.streams@0; sound.stream_offs@0; sound.stream_bases@0; sound.env_ptrs@0; sound.env_body@0; sound.env_offs@0; sound.sfx_data@0; pal.ptrs@0; pal.data@0; pal.offs@0; sprite.data@0; sound.region@0; sound.sfx_tables@0; song.headers@0; area.br.items@0; title.vram_intro@0; title.vram_start@0; title.vram_pass@0; title.vram_over@0; samus.actions@0; samus.pnt_up@0; samus.accel@0; area.no.items@0; title.star_pal@0; area.kr.items@0; title.fade@0; title.pal_select@0; title.start_cont@0; title.end_samus@0; title.end_wave@0; title.end_star@0; title.end_background@0; title.end_palettes@0; title.end_credits@0; title.pw_err@0; title.pw_rows@0; title.pw_grid@0; title.cursor_x@0; title.charsel_y@0; title.charsel_x@0; title.sparkle_top@0; title.sparkle_bottom@0; title.sparkle_init@0; title.flash_pal@0; title.init_cross@0; title.cross_len@0; title.cross_data@0; area.to.items@0; area.ri.items@0; tourian.metroid_data@0; area.pal_toggle@0; area.br.header@0; area.no.header@0; area.kr.header@0; area.to.header@0; area.ri.header@0; area.br.en_aux@0; area.no.en_aux@0; area.kr.en_aux@0; area.to.en_aux@0; area.ri.en_aux@0; area.br.en_anim_idx@0; area.no.en_anim_idx@0; area.kr.en_anim_idx@0; area.to.en_anim_idx@0; area.ri.en_anim_idx@0; area.br.en_mov_choices@0; area.no.en_mov_choices@0; area.kr.en_mov_choices@0; area.to.en_mov_choices@0; area.ri.en_mov_choices@0; area.no.squeept_speed_y@0; area.br.en_proj_move_str@0; area.no.en_proj_move_str@0; area.to.en_proj_move_str@0; area.kr.en_proj_move_str@0; area.ri.en_proj_move_str@0; area.br.vram_strings@0; area.no.vram_strings@0; area.to.vram_strings@0; area.kr.vram_strings@0; area.ri.vram_strings@0; enemy.kr.proj_offset_x@0; enemy.metroid.latch_offset_y@0; enemy.cannon.instr_lists@0; enemy.rinka.spawn_pos@0 |
| 12 | 40 | `crates/legacy-core/src/ui/hud.rs:10` | `DATA_DISPLAY_TBL` | 40 | A | 未 dump |
| 13 | 40 | `crates/legacy-core/src/frame/tests.rs:1056` | `T` | 40 | B | 未 dump |
| 14 | 34 | `crates/game-data/src/extract.rs:1160` | `TITLE_TABLES` | 17 | B | 未 dump |
| 15 | 32 | `crates/legacy-core/src/world/room_ram.rs:162` | `EXPECTED` | 16 | B | 未 dump |
| 16 | 32 | `crates/game-platform/src/apu.rs:27` | `LENGTH_TABLE` | 32 | C | 未 dump |
| 17 | 32 | `crates/game-platform/src/apu.rs:243` | `TRI_SEQUENCE` | 32 | C | 未 dump |
| 18 | 32 | `crates/game-platform/src/apu.rs:249` | `NOISE_PERIODS` | 16 | C | 未 dump |
| 19 | 24 | `crates/legacy-core/src/title/bridge.rs:583` | `JB_CHARS` | 24 | B | 未 dump |
| 20 | 24 | `crates/legacy-core/src/world/room_draw.rs:1832` | `POINTS` | 6 | B | 未 dump |
| 21 | 24 | `crates/game-data/src/extract.rs:909` | `ENEMY_TABLE_LAYOUT` | 12 | B | 未 dump |
| 22 | 24 | `crates/game-data/src/extract.rs:1195` | `ENEMY_ROM_TABLES` | 12 | B | 未 dump |
| 23 | 21 | `crates/legacy-core/src/title/bridge.rs:496` | `PASS_WORD_VRAM` | 21 | A | 未 dump |
| 24 | 20 | `crates/legacy-core/src/frame/tick.rs:36` | `MAIN_ROUTINE_PTR_TABLE` | 10 | B | 未 dump |
| 25 | 19 | `crates/game-data/src/lib.rs:453` | `ROOM00` | 19 | B | area.br.room_streams@0 |
| 26 | 18 | `crates/legacy-core/src/memmap/zero_page_extra_face.rs:265` | `SPAN_TABLE` | 9 | B | 未 dump |
| 27 | 18 | `crates/legacy-core/src/enemy/state.rs:904` | `TBL` | 18 | B | 未 dump |
| 28 | 16 | `crates/legacy-core/src/ui/password.rs:105` | `NAR_PASSWORD_TBL` | 16 | A | 未 dump |
| 29 | 16 | `crates/legacy-core/src/title/mod.rs:1117` | `PAL_TBL` | 16 | C | 未 dump |
| 30 | 16 | `crates/legacy-core/src/title/intro.rs:32` | `INTRO_STAR_PALETTE_PTRS` | 8 | B | 未 dump |
| 31 | 16 | `crates/legacy-core/src/title/bridge.rs:727` | `BANK_TABLE` | 16 | A | 未 dump |
| 32 | 16 | `crates/legacy-core/src/frame/tick.rs:1060` | `BANK_TABLE` | 16 | A | 未 dump |
| 33 | 16 | `crates/legacy-core/src/enemy/ai_table.rs:83` | `BRINSTAR` | 16 | B | 未 dump（非字节数组，函数指针表，不做子串比对） |
| 34 | 16 | `crates/legacy-core/src/enemy/ai_table.rs:103` | `NORFAIR` | 16 | B | 未 dump（非字节数组，函数指针表，不做子串比对） |
| 35 | 16 | `crates/legacy-core/src/enemy/ai_table.rs:128` | `TOURIAN` | 16 | B | 未 dump（非字节数组，函数指针表，不做子串比对） |
| 36 | 16 | `crates/legacy-core/src/enemy/ai_table.rs:148` | `KRAID` | 16 | B | 未 dump（非字节数组，函数指针表，不做子串比对） |
| 37 | 16 | `crates/legacy-core/src/enemy/ai_table.rs:168` | `RIDLEY` | 16 | B | 未 dump（非字节数组，函数指针表，不做子串比对） |
| 38 | 70 | `crates/legacy-core/src/frame/tick.rs:1062` | `AREA_POINTERS_BY_AREA` | 70 | B | 未 dump；ROM `01-05:959A` 70 B 逐字节验证 |
| 39 | 40 | `crates/legacy-core/src/world/tile_blast.rs:43` | `TILE_BLAST_ANIM` | 40 | A | 未 dump；ROM `07:FF86` 40 B 逐字节验证 |
| 40 | 32 | `crates/game-platform/src/apu.rs:33` | `DUTY_TABLE` | 32 | C | 不适用（非 ROM 推导表；未 dump） |

> 说明：`n` 是元素数，`字节` 是元素数×元素宽度。`未 dump` 只表示“当前 pack 没有连续同源段”，**不是**“非 ROM 数据”。

## 3. 分类与处理

### 3.1 A 类：必须进 pack（硬编码 ROM 字节面）

| 常量 | 字节 | 位置 | ROM 来源 | 当前取用 | pack 状态 |
|---|---:|---|---|---|---|
| `INTRO_STARS_DATA` | 160 | `frame/boot.rs:201` | `00:98C0` | `boot.rs:270` 逐字节写 WRAM `$6E00-$6E9F` | 未 dump |
| `ITEM_DATA` | 118 | `title/bridge.rs:845` | `00:9029` 59×u16 | `UniqueItemSearch` 读 59 项 | 未 dump |
| `DATA_DISPLAY_TBL` | 40 | `ui/hud.rs:10` | `07:E1B9` | `hud.rs:36` 拷 OAM 40 B | 未 dump |
| `PASS_WORD_VRAM` | 21 | `title/bridge.rs:496` | `00:937F` | `prepare_vram(0x937F)` | 未 dump |
| `BANK_TABLE` | 16 | `title/bridge.rs:727` | `07:CA30` | `LoadPasswordData` 选 bank | 未 dump |
| `NAR_PASSWORD_TBL` | 16 | `ui/password.rs:105` | `00:8E07` | NARPASSWORD 识别/回填 | 未 dump |
| `OBJECT_ANIM_INDEX_TBL` | 153 | `samus/physics.rs:1064` | `01:8572`（bank1-5 镜面） | `update_obj_anim` 取帧 | `sprite.data@0`（1457 B 段的前 153 B） |
| `TILE_BLAST_ANIM` | 40 | `world/tile_blast.rs:43` | `07:FF86` 10×4 | `UpdateTileBlast` 选 VRAM 串 | 未 dump |

**A 类合计 580 B（8 个数据面，`BANK_TABLE` 出现 2 处；去重 564 B）。`OBJECT_ANIM` 是“已 dump 未消费”的真冗余；其余 7 个数据面当前未 dump。**

### 3.2 A 类的逐字节验证（不是只看注释）

```bash
python3 - <<'PY'
rom=open("rom/Metroid (USA).nes","rb").read()[16:]
def rb(bank,addr,n):
    base=bank*0x4000+(addr-(0xC000 if bank==7 else 0x8000))
    return rom[base:base+n]
# 再按源码常量名正则抽出数组，与 rb(...) 比较：输出 True/False
PY
```

实测结果（2026-12-09，本文件生成时）：

| 常量 | ROM 区间 | 长度 | 逐字节相等 |
|---|---|---:|---|
| `INTRO_STARS_DATA` | `00:98C0` | 160 | ✅ |
| `PASS_WORD_VRAM` | `00:937F` | 21 | ✅ |
| `BANK_TABLE` | `07:CA30` | 16 | ✅ |
| `ITEM_DATA` | `00:9029` | 118 | ✅ |
| `DATA_DISPLAY_TBL` | `07:E1B9` | 40 | ✅ |
| `NAR_PASSWORD_TBL` | `00:8E07` | 16 | ✅ |
| `OBJECT_ANIM_INDEX_TBL` | `01:8572` | 153 | ✅（且 = `sprite.data` 偏移 0） |
| `TILE_BLAST_ANIM` | `07:FF86` | 40 | ✅ |

### 3.3 B 类：运行时常量/代码分发表（非 ROM 数据 payload，留代码但补来源注释）

B 类 24 处：`TITLE_ROUTINE_PTR_TABLE`（31×u16，ROM `00:802A` 是代码地址表）、`MAIN_ROUTINE_PTR_TABLE`（10×u16，ROM `07:C141`）、`INTRO_STAR_PALETTE_PTRS`（8×u16 指针）、`LOADER_MAP`（27 项 sound API 地址）、`TYPED_ADDRS`（23 RAM 地址）、`SYMBOLS`（2 个 zero-page 语义元数据表）、`ENEMY_TABLE_LAYOUT`/`ENEMY_ROM_TABLES`/`TITLE_TABLES`（extractor 自身描述）、`BRINSTAR/NORFAIR/TOURIAN/KRAID/RIDLEY`（AI 函数指针表）、`AREA_POINTERS_BY_AREA`（5×14 地址表，ROM `01-05:959A` 已逐字节验证但属代码分发表）、`T`/`EXPECTED`/`POINTS`/`TBL`/`VECTORS`/`SPAN_TABLE`（测试夹具或地址跨度元数据）。

理由：它们要么是**代码地址/函数指针/内存地址**（不是被 dump 的资产字节），要么是 extractor 的元数据；放进 pack 不会让运行时少读 ROM，反而把可执行布局烘成资产。

### 3.4 C 类：派生/标定数据（留代码，但必须能由 pack 输入验证）

C 类 7 项：`LAG_FRAMES`/`LAG_PLANS`（对拍标定，非 ROM）、`LENGTH_TABLE`/`TRI_SEQUENCE`/`NOISE_PERIODS`（APU 音频推导表；当前 game-platform 无 pack 依赖）、`PAL_TBL`（标题调色板动画序列，可由 palette 数据推导）、`DUTY_TABLE`（2A03 占空比硬件序列表）。

处理：保留，注释写“非 ROM 数据/推导来源”；其中 APU 表若未来要单测 pack 输入，优先用 `gates` 固定输入，不把表搬进 pack。

### 3.5 测试夹具

`legacy-core/tests/common/password_init.rs:17 VECTORS` 102 B、`legacy-core/src/title/bridge.rs:583 JB_CHARS` 24 B 是测试输入，不是生产 ROM 读取；**不入 pack、不删**，只在注释标明“测试输入，不是资产”。`ROOM00` 是 `#[cfg(test)]`，同理。

**分类优先级**：A=P0（违反 Human 的 ROM 数据外置规则）；B=P2（注释/来源可追溯即可）；C=P3（标定/推导数据，随测试固定输入）。

## 4. 迁移顺序与分批（5 批）

| 批次 | 写面 | 内容 | 判据 | 回滚 |
|---|---|---|---|---|
| A1 | `crates/game-data/src/{pack,extract,assets}.rs`；`legacy-core/src/frame/boot.rs` | 加 7 个 PackKey（215–221）+ 段、提取器、访问器；`INTRO_STARS_DATA` 改读 `assets.intro_stars()` | `pack-tool verify`；boot 首 300 帧 L1 不变；`check` PASS25 | 删除新 PackKey 分支，恢复 `INTRO_STARS_DATA` const（单 commit） |
| A2 | `legacy-core/src/title/bridge.rs`、`ui/hud.rs`、`ui/password.rs` | 4 个 B 段接访问器：`ITEM_DATA`/`PASS_WORD_VRAM`/`DATA_DISPLAY_TBL`/`NAR_PASSWORD_TBL` | 密码页 f700/f1100 像素不差于 gen4；HUD 全帧逐字节；`tas` 首差仍 f467 5B | 同上，按段回退 |
| A3 | `legacy-core/src/samus/physics.rs`、`world/tile_blast.rs` | 删除 `OBJECT_ANIM_INDEX_TBL`（读 `sprite.data@0`）与 `TILE_BLAST_ANIM`（读新段） | 动画 walk/run/jump 帧序与 OAM 逐帧相同；`check` | 恢复 const（证据已在 pack） |
| B1 | `frame/tick.rs`、`title/bridge.rs`、`sound/hook.rs`、`memmap/*_face.rs` | 给 11 个 B 类表补“代码地址/运行时元数据/函数指针”来源注释，并把可派生的 `BANK_TABLE` 说明改指向 A 类 | 纯注释/无行为；`rg` 能逐条对上 | 文档回退 |
| C1 | `game-platform/src/apu.rs`、`frame/lag_oracle_table.rs`、`title/mod.rs` | 给 C 类补“非 ROM/标定/派生”注释；测试夹具加 `#[cfg(test)]` 说明 | `check`；音频/标题测试不差 | 纯注释回退 |

> 首版按 PMO 缩范围：A 类清单 + 5 行分批；C 类只点到。

## 5. 风险与边界

- **多处读**：`ITEM_DATA` 在 `password` 与雕像/物品链都读；`DATA_DISPLAY_TBL` 每帧 HUD；`BANK_TABLE` 在密码提交路径。迁移必须逐段 commit，不能一起换。
- **A 类中含代码路径表**：`TITLE/MAIN` 指针表若误搬 pack，会让 dispatch 依赖资产包，且 pack 内容无法执行——本卡明确归 B。
- **未 dump 不等于非 ROM**：40 候选里 38 个没有 pack 同源段，其中 7 个已被 ROM 字节验证为 A；其余按 B/C 处理，避免把“扫描器没扫到”当成“不是数据”。
- **未覆盖**：`&str` 常量、`include_bytes!`、宏展开后的数组、运行时 `Vec`/`Box` 数据；本卡只覆盖 `const/static [T;N]`。这些留后续审计。

## 6. 复跑命令

```bash
target/debug/pack-tool list --pack assets/metroid.pack | head -40   # 201 段 + meta
python3 /tmp/scan_inline.py > /tmp/inline.json                     # 37 候选/1941 B（脚本）；+3 人工补扫=40/2083
python3 /tmp/compare_pack.py                                       # 子区间比对（本卡临时脚本）
python3 gates/cli.py check                                         # PASS25/0/3/1
```

## 7. 证据索引

| 项 | 值 |
|---|---|
| pack 段数 | 201（meta + 200 数据段） |
| pack 数据字节 | 83,540 B |
| 候选数/字节 | 40 / 2,083 B = 37（脚本）/1,941 B + 3（人工补扫嵌套表）/142 B |
| A 类 | 8 数据面 / 9 处常量 / 580 B（去重 564 B） |
| A 类 ROM 逐字节验证 | 7/7 True（另 OBJECT_ANIM 1 项已 dump） |
| pack 同源候选 | 2（sprite.data@0 生产冗余；room_streams@0 测试） |

**复现欠账**：`/tmp/scan_inline.py` 与 `/tmp/compare_pack.py` 是本次分析临时文件，未入库（本卡写面只有 doc）；clean clone 需按 §2.1 算法重写。三个人工补扫行（#38–#40）已在 §2.2 给出 `文件:行` 与字节数，不依赖脚本。下张实现卡应把嵌套分支并进脚本并落到 `analysis/rom-data-audit/`。
