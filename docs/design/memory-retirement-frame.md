# frame 域裸读写站点与非等价项（Memory 退役第四刀前置）

日期：2026-12-04  
统计树：`git archive HEAD`，HEAD=`329120a7`（干净提交快照；不含工作树中他人未提交的 frame typed 改动）。  
扫描口径：`frame/*.rs` 生产代码，排除 `tests.rs` 与所有 `#[cfg(test)] mod` 块。  
写面：只写本文件；`crates/` 零改动；复跑见 §7。

## 0 结论

- `frame/` 生产代码裸 `mem.*` 站点 **130 处**：`NMI` 69、`boot` 57、`FC/tick` 4。
- 三层分组：**可机械换 typed 37 处 / 需补端口或先解析动态地址 73 处（dyn 35）/ 必须保留字节副作用 20 处**。
- 跨域残留 **24 处**：game_mode 8、ppuctrl_zp 6、in_area_raw 3、main_routine 3、scroll_x 2、frame_count 2。**生产代码里 samus/enemy 域裸读写为 0**（#394/#396 已换主）；残留全部是 world/frame 的控制字段，且都有现成 typed 访问器，属于可直接收口的对象。
- “非等价”只有 IO 写一类：20 处 `write_io` 直写 PPU/APU/OAM-DMA/手柄/MMC1 寄存器；必须保留写序、写次与字节值，不能换 RAM typed 访问器。
- 推荐顺序：A（37 处点对点 typed）→ B（73 处补端口/解析动态）→ C（20 处硬件写保留，最后仅做审计不改）；跨域24处优先走已有访问器，避免新造面。

## 1 口径

- 站点：一行出现 `mem.read_ram/read_ram16/write_ram/write_ram16/read_wram/write_wram/read_io/write_io/oam/ram` 之一；同一行多个调用只取首个。
- 地址：字面量 `0xNNNN` 直接取值；`crate::ram_map::X`/`X` 按 `ram_map.rs` 常量解析；表达式/指针/动态基址记 `dyn`。
- typed 覆盖：当前 `frame/memory.rs` 的点对点访问器（`game_mode/main_routine/frame_count/scroll_dir/in_area_raw/scroll_x/ppuctrl_zp/ppumask_shadow` 等）与 `samus.view`/`enemy(slot)` 视图。`—` 只表示当前没有点对点访问器。
- 级别：站点/地址/计数=A（可复跑）；“该组应换主/保留”=B（代码语境，尚非等价证明）。

## 2 全表（130 处）

| file:line | addr | R/W | 机制 | typed 覆盖 | 分组 |
|---|---|---|---|---|---|
| `crates/legacy-core/src/frame/mod.rs:49` | `0074` | R | FC/tick | in_area_raw | mechanical |
| `crates/legacy-core/src/frame/mod.rs:55` | `0081` | W | FC/tick | — | needs-port |
| `crates/legacy-core/src/frame/mod.rs:59` | `0074` | W | FC/tick | in_area_raw | mechanical |
| `crates/legacy-core/src/frame/mod.rs:63` | `0074` | R | FC/tick | in_area_raw | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:23` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:24` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:41` | `001A` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:43` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:66` | `001F` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:84` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:87` | `001C` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:94` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:107` | `001B` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:110` | `0000` | W | NMI | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:111` | `0001` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:115` | `07A0` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:116` | `07A1` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:117` | `001B` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:139` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:144` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:145` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:146` | `2006` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:147` | `2006` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:149` | `00FF` | R | NMI | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:151` | `00FF` | W | NMI | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:152` | `2000` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:158` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:159` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:162` | `2007` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:193` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:214` | `0602` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:215` | `0603` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:223` | `0603` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:227` | `0602` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:230` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:232` | `0603` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:248` | `4017` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:261` | `0680` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:264` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:267` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:274` | `001E` | R | NMI | main_routine | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:278` | `0602` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:309` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:310` | `0001` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:311` | `0000` | W | NMI | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:312` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:320` | `0012` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:321` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:322` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:325` | `0012` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:326` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:330` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:331` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:336` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:337` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:353` | `00FF` | R | NMI | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:354` | `2000` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:355` | `00FE` | R | NMI | ppumask_shadow | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:356` | `2001` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:357` | `00FA` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:371` | `00FD` | R | NMI | scroll_x | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:372` | `00FC` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:373` | `2005` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:374` | `2005` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:386` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:389` | `001E` | R | NMI | main_routine | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:392` | `002D` | R | NMI | frame_count | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:397` | `687D` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:398` | `687D` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:400` | `687D` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:406` | `dyn` | R | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:407` | `dyn` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/nmi.rs:418` | `001A` | W | NMI | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:63` | `dyn` | R | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:72` | `0025` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:73` | `0028` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:74` | `00FD` | W | boot | scroll_x | mechanical |
| `crates/legacy-core/src/frame/boot.rs:75` | `00FC` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:76` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:77` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:78` | `001D` | W | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:86` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:87` | `00FF` | W | boot | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/boot.rs:88` | `00FE` | W | boot | ppumask_shadow | mechanical |
| `crates/legacy-core/src/frame/boot.rs:89` | `00FA` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:94` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:95` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:96` | `001F` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:97` | `001E` | W | boot | main_routine | mechanical |
| `crates/legacy-core/src/frame/boot.rs:98` | `002E` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:99` | `002F` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:100` | `0024` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:118` | `0001` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:119` | `0000` | W | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:121` | `001D` | R | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:122` | `0001` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:123` | `0000` | W | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:125` | `00FF` | R | boot | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/boot.rs:126` | `00FF` | W | boot | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/boot.rs:149` | `dyn` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:151` | `0000` | W | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:152` | `0001` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:153` | `001D` | R | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:155` | `001F` | R | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:156` | `00C8` | R | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:157` | `002D` | R | boot | frame_count | mechanical |
| `crates/legacy-core/src/frame/boot.rs:195` | `2000` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:220` | `0000` | W | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:239` | `000A` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:240` | `000B` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:245` | `dyn` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:259` | `0023` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:260` | `0000` | W | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:261` | `0028` | R | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:262` | `0028` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:265` | `0000` | R | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:321` | `dyn` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:404` | `0031` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:405` | `001D` | W | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:430` | `dyn` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:432` | `0000` | W | boot | set_ptr00_lo_hi | mechanical |
| `crates/legacy-core/src/frame/boot.rs:433` | `0001` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:434` | `0002` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:435` | `0003` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:454` | `00FE` | R | boot | ppumask_shadow | mechanical |
| `crates/legacy-core/src/frame/boot.rs:455` | `00FE` | W | boot | ppumask_shadow | mechanical |
| `crates/legacy-core/src/frame/boot.rs:456` | `001A` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:464` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:486` | `dyn` | W | boot | — | needs-port |
| `crates/legacy-core/src/frame/boot.rs:501` | `dyn` | W | boot | — | needs-port |

## 3 非等价写点（必须保留字节副作用，20 处）

全部是 `write_io`；写的是硬件寄存器，不是普通 RAM。`write_io` 的副作用在 `Manager::write_io` 内按地址分派（PPU/APU/OAM/手柄/MMC1），换 typed 会丢掉时序与写次。

| file:line | addr | R/W | 机制 | typed 覆盖 | 分组 |
|---|---|---|---|---|---|
| `crates/legacy-core/src/frame/nmi.rs:23` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:24` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:146` | `2006` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:147` | `2006` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:152` | `2000` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:162` | `2007` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:230` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:248` | `4017` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:267` | `dyn` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:354` | `2000` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:356` | `2001` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:373` | `2005` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/nmi.rs:374` | `2005` | W | NMI | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:76` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:77` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:86` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:94` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:95` | `dyn` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:195` | `2000` | W | boot | — | keep-byte |
| `crates/legacy-core/src/frame/boot.rs:464` | `dyn` | W | boot | — | keep-byte |

## 4 跨域残留（24 处）

| file:line | addr | R/W | 机制 | typed 覆盖 | 分组 |
|---|---|---|---|---|---|
| `crates/legacy-core/src/frame/mod.rs:49` | `0074` | R | FC/tick | in_area_raw | mechanical |
| `crates/legacy-core/src/frame/mod.rs:59` | `0074` | W | FC/tick | in_area_raw | mechanical |
| `crates/legacy-core/src/frame/mod.rs:63` | `0074` | R | FC/tick | in_area_raw | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:43` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:84` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:94` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:149` | `00FF` | R | NMI | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:151` | `00FF` | W | NMI | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:274` | `001E` | R | NMI | main_routine | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:353` | `00FF` | R | NMI | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:371` | `00FD` | R | NMI | scroll_x | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:386` | `001D` | R | NMI | game_mode | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:389` | `001E` | R | NMI | main_routine | mechanical |
| `crates/legacy-core/src/frame/nmi.rs:392` | `002D` | R | NMI | frame_count | mechanical |
| `crates/legacy-core/src/frame/boot.rs:74` | `00FD` | W | boot | scroll_x | mechanical |
| `crates/legacy-core/src/frame/boot.rs:78` | `001D` | W | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:87` | `00FF` | W | boot | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/boot.rs:97` | `001E` | W | boot | main_routine | mechanical |
| `crates/legacy-core/src/frame/boot.rs:121` | `001D` | R | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:125` | `00FF` | R | boot | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/boot.rs:126` | `00FF` | W | boot | ppuctrl_zp | mechanical |
| `crates/legacy-core/src/frame/boot.rs:153` | `001D` | R | boot | game_mode | mechanical |
| `crates/legacy-core/src/frame/boot.rs:157` | `002D` | R | boot | frame_count | mechanical |
| `crates/legacy-core/src/frame/boot.rs:405` | `001D` | W | boot | game_mode | mechanical |

## 5 实现建议（三层）

### A 可机械替换（37 处）

地址已解析、已有同字段访问器、非 `write_io`。按 `frame/mod.rs`、`frame/memory.rs`、`frame/nmi.rs`、`frame/boot.rs`、`frame/tick.rs` 小批提交；每批后跑 `parity_guard.py` + `cargo test -p legacy-core --lib`。

### B 需补端口/先解析（73 处，dyn 35）

三类：动态基址（`base + off`、`addr`、`status_addr`）；尚无访问器的零页/控制字节；`read_ram16/write_ram16` 成对字段。先补最小 typed 面，再替换；禁止按帧号/地址特判。

### C 必须保留（20 处）

全部 `write_io`：PPU `$2000-$2007`、APU `$4011/$4015/$4017`、OAMADDR/OAMDMA、手柄 strobe、MMC1 控制。保留原调用，不进入 typed 迁移。

## 6 风险与验证

- `write_io` 误换：丢 PPU/APU 时序，TAS 可能未变而 L4 先变；禁止。
- `read_ram16/write_ram16` 只换单字节：改变端序/进位；先建 16 位访问器。
- 动态基址不能按当前值拆常量；保留“基址+偏移”语义。
- 验证（本卡不实施）：`parity_guard.py` rc0（TAS f467/$0405/5B、L4 172/22/150/0）、`cargo test -p legacy-core --lib`、`semantic-purity`/`dependency-direction`/`core-shape`。

## 7 复跑

```bash
cd /home/peng/workspace/metroid-decomp
rm -rf /tmp/g400src && mkdir -p /tmp/g400src/crates/legacy-core/src
git archive HEAD crates/legacy-core/src/frame crates/legacy-core/src/ram_map.rs | tar -x -C /tmp/g400src
python3 /tmp/gen400clean.py   # 输出 total/group 计数与 /tmp/frame_sites400.csv
head -1 /tmp/frame_sites400.csv
```

> 工作树当前有他人未提交的 frame typed 改动，直接扫工作树会得到不同数（例如 244 处）；本表按提交树 `329120a7` 固定，便于复核。

## 8 边界

只写 `docs/design/memory-retirement-frame.md`；`crates/`、`data/status/`、`gates/` 零改动；`check` 目标 PASS25/0/3/1。未声称任何站点“已验证等价”；A/B/C 是站点分组，不是行为等价证明。

## 9 扫描脚本（可直接粘贴，复跑 §7）

```python
from pathlib import Path
import re,csv
root=Path('/tmp/g400src/crates/legacy-core/src/frame')
prod=[p for p in root.glob('*.rs') if p.name!='tests.rs']
const={}
for m in re.finditer(r'pub const (\w+)\s*:\s*u16\s*=\s*(0x[0-9A-Fa-f]+|\d+)',Path('/tmp/g400src/crates/legacy-core/src/ram_map.rs').read_text()):
 const[m.group(1)]=int(m.group(2),0)
acc={0x1d:'game_mode',0x1e:'main_routine',0x2d:'frame_count',0x49:'scroll_dir',0x74:'in_area_raw',0xfd:'scroll_x',0xff:'ppuctrl_zp',0xfe:'ppumask_shadow'}
mem_src=Path('/tmp/g400src/crates/legacy-core/src/frame/memory.rs').read_text()
for m in re.finditer(r'pub(?:\(crate\))? fn (\w+)[^{]*\{(.*?)(?=\n    pub|\n\}\n)',mem_src,re.S):
 a=re.search(r'(?:read|write)_ram(?:16)?\(0x([0-9A-Fa-f]{2,4})',m.group(2))
 if a: acc.setdefault(int(a.group(1),16),m.group(1))
pat=re.compile(r'mem\.(read_ram16|read_ram|write_ram16|write_ram|read_wram|write_wram|read_io|write_io|oam|read_oam|write_oam|ram)\s*\(([^)]*)\)')
rows=[]
for p in prod:
 lines=p.read_text().splitlines()
 skip_depth=0; in_test=False; depth=0
 for i,l in enumerate(lines,1):
  # enter cfg(test) module (same line or previous line)
  if '#[cfg(test)]' in l:
   in_test=True; skip_depth=0
  if in_test:
   # count braces on this line
   opens=l.count('{'); closes=l.count('}')
   if opens:
    skip_depth += opens-closes
    if skip_depth>0: continue
   # if braces balanced and module started/closed, exit after this line
   if skip_depth<=0 and ('}' in l or '{' in l):
    in_test=False; continue
   continue
  m=pat.search(l)
  if not m: continue
  meth=m.group(1); args=m.group(2); a=args.split(',')[0].strip().strip('()')
  val=None; sym=''
  if re.fullmatch(r'0x[0-9A-Fa-f]+',a): val=int(a,16)
  else:
   cand=a.split('::')[-1].split(' ')[0]
   if cand in const: sym=cand; val=const[cand]
  addr=f'{val:04X}' if val is not None else ''
  fn=''
  for j in range(i-1,max(0,i-160),-1):
   mm=re.search(r'\bfn\s+(\w+)',lines[j-1])
   if mm: fn=mm.group(1); break
  kind='W' if 'write' in meth else ('R' if 'read' in meth else 'RW')
  side=meth.endswith('_io') or (val is not None and (0x2000<=val<=0x2007 or val in (0x4014,0x4015,0x4016,0x4017)))
  mech='NMI' if p.name=='nmi.rs' else ('boot' if p.name=='boot.rs' else ('Pending' if 'pending' in fn.lower() else 'FC/tick'))
  typed=''
  if val in acc: typed=acc[val]
  elif val is not None and 0x300<=val<=0x3FF: typed='samus.view'
  elif val is not None and 0x400<=val<=0x4FF: typed='enemy(slot)'
  group='keep-byte' if side else ('mechanical' if typed else 'needs-port')
  rows.append(dict(file=f'crates/legacy-core/src/frame/{p.name}',line=i,fn=fn,method=meth,arg=a,sym=sym,addr=addr,kind=kind,mech=mech,typed=typed,group=group))
from collections import Counter
print('total',len(rows),Counter(r['group'] for r in rows),Counter(r['mech'] for r in rows))
with open('/tmp/frame_sites400.csv','w',newline='') as f:
 w=csv.DictWriter(f,fieldnames=rows[0].keys());w.writeheader();w.writerows(rows)
```

保存为任意路径（示例 `/tmp/gen400clean.py`），在仓库根执行即可重生成 `/tmp/frame_sites400.csv`；计数打印 `total/group/mech`。
