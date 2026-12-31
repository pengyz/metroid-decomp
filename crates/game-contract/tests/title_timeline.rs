//! 标题/菜单/开场/进入黑屏的时间线断言（FCEUX 实测口径，见 findings/title-intro-baseline.md）。
//!
//! 关键约定：像素帧 `f` 显示的是 tick `f-1` 结束后的状态（NMI 在帧起始刷缓冲），
//! 因此应用层的 `screen_view` 用 `frame = tick_count + 1` 计算可见性/淡入档。

use game_app::view::screen_view;
use game_core::input::{Buttons, InputFrame};
use game_core::sim::Sim;
use game_render::{MenuSelection, ScreenKind, ScreenView};

fn ensure_test_content_pack() {
    static INIT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INIT.get_or_init(|| {
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
        game_app::install_content_pack_from_path(&bundle).expect("安装测试内容包失败");
    });
    game_contract::runner::ensure_content_pack().expect("内容包初始化失败");
}

fn test_sim() -> Option<Sim> {
    ensure_test_content_pack();
    Sim::new()
}

fn press(start: bool) -> InputFrame {
    InputFrame {
        held: Buttons {
            start,
            ..Buttons::none()
        },
        player2: Buttons::none(),
    }
}

#[test]
fn title_standard_route_timeline_matches_fceux() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包");
    let mut first_title = None;
    let mut fade_steps = Vec::new();
    let mut star_overrides = Vec::new();
    let mut previous_fade = 0u8;
    for frame in 1..=310u32 {
        let _ = sim.tick(&press(false));
        let tick = sim.tick_count();
        let view = screen_view(&sim, false);
        let ScreenView::Title(title) = view else {
            panic!("tick {tick} 应为 Title 视图");
        };
        if title.visible && first_title.is_none() {
            first_title = Some(tick + 1);
        }
        if title.fade_step != previous_fade {
            fade_steps.push((tick + 1, title.fade_step));
            previous_fade = title.fade_step;
        }
        if matches!(tick + 1, 19 | 35 | 99 | 100 | 115 | 131 | 196 | 227) {
            star_overrides.push((tick + 1, title.star_override));
        }
    }
    assert_eq!(first_title, Some(19), "标题首可见帧=f19");
    assert_eq!(
        fade_steps,
        vec![(100, 1), (116, 2), (132, 3), (148, 4), (164, 5), (180, 6), (196, 7)],
        "淡入可见变化帧 100/116/132/148/164/180/196"
    );
    assert_eq!(
        star_overrides,
        vec![
            (19, None),
            (35, Some(2)),
            (99, Some(6)),
            (100, None),
            (115, Some(7)),
            (131, Some(0)),
            (196, None),
            (227, Some(6)),
        ]
    );
}

#[test]
fn title_start_standard_route_enters_game_after_confirm() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包");
    let mut menu_frames = Vec::new();
    let mut cursor_frames = Vec::new();
    let mut entering_ticks = 0usize;
    let mut entering_room_frames = Vec::new();
    let mut intro_first_samus = None;
    let mut game_first_tick = None;
    let mut seen_intro = false;
    for frame in 1..=810u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
        let tick = sim.tick_count();
        let face = tick + 1;
        match screen_view(&sim, false) {
            ScreenView::Menu(menu) => {
                menu_frames.push((face, menu.selection, menu.show_cursor));
                if menu.show_cursor {
                    cursor_frames.push(face);
                }
            }
            ScreenView::Entering(entering) => {
                entering_ticks += 1;
                if entering.room_visible {
                    entering_room_frames.push(face);
                }
            }
            ScreenView::Intro(intro) => {
                seen_intro = true;
                if intro.samus.is_some() && intro_first_samus.is_none() {
                    intro_first_samus = Some(face);
                }
            }
            ScreenView::Game(_) => {
                game_first_tick.get_or_insert(face);
            }
            ScreenView::Title(_) => {}
        }
    }
    // 菜单可见帧：f313=f314 文本无游标；f315 起带游标；f352 起为黑屏。
    let first_menu = menu_frames.first().copied();
    assert_eq!(first_menu, Some((313, MenuSelection::Start, false)));
    assert_eq!(cursor_frames.first(), Some(&315), "游标首现 f315");
    assert!(!menu_frames.iter().any(|(f, _, cursor)| *f == 313 && *cursor));
    assert!(cursor_frames.contains(&350));
    assert!(cursor_frames.contains(&351), "确认帧 f350 后 f351 仍带游标");
    assert!(!menu_frames.iter().any(|(f, _, _)| *f >= 352), "f352 起应为进入黑屏");
    // 进入窗：f352..f360 黑屏（9 帧）；f362 完整房间（Intro 背景）；f363 起开场。
    assert!(entering_ticks >= 9, "进入窗至少 9 个黑屏 tick");
    assert_eq!(
        entering_room_frames.first(),
        Some(&361),
        "f361 进入窗末拍（半写房间近似）"
    );
    assert_eq!(intro_first_samus, Some(502), "标准路线首 Samus 可见帧 f502");
    assert_eq!(game_first_tick, Some(803), "首 HUD/gameplay 帧 f803");
    assert!(seen_intro);
    let _ = ScreenKind::Title;
}

fn describe(view: &ScreenView, face: u32) -> String {
    match view {
        ScreenView::Title(title) => format!(
            "face{face}: Title visible={} fade={} star={:?}",
            title.visible, title.fade_step, title.star_override
        ),
        ScreenView::Menu(menu) => format!("face{face}: Menu cursor={}", menu.show_cursor),
        ScreenView::Intro(intro) => format!(
            "face{face}: Intro stage={} samus={}",
            intro.samus_palette_stage,
            intro.samus.is_some()
        ),
        ScreenView::Entering(entering) => {
            format!("face{face}: Entering room={}", entering.room_visible)
        }
        ScreenView::Game(_) => format!("face{face}: Game"),
    }
}

#[test]
fn intro_tas_route_timeline_matches_fceux() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包");
    sim.reset_soft();
    let anchors: [u32; 15] = [19, 20, 28, 29, 30, 31, 167, 168, 268, 358, 428, 467, 468, 469, 470];
    let mut seen = Vec::new();
    for frame in 1..=470u32 {
        let input = if frame == 9 || frame == 18 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
        let face = sim.tick_count() + 1;
        if anchors.contains(&face) {
            seen.push(describe(&screen_view(&sim, false), face));
        }
    }
    assert_eq!(
        seen,
        vec![
            // f19 为 A10（TAS 标题输入时序偏移）已知差异：sim 此帧已带游标；FCEUX 为无游标菜单帧。
            "face19: Menu cursor=true".to_string(),
            "face20: Entering room=false".to_string(),
            "face28: Entering room=false".to_string(),
            "face29: Entering room=true".to_string(),
            // f30 ← tick 29：进入窗末拍（remaining=0，玩家尚未创建）→ 房间背景（与开场背景同图）。
            "face30: Entering room=true".to_string(),
            "face31: Intro stage=0 samus=false".to_string(),
            "face167: Intro stage=0 samus=false".to_string(),
            "face168: Intro stage=1 samus=true".to_string(),
            "face268: Intro stage=2 samus=true".to_string(),
            "face358: Intro stage=3 samus=true".to_string(),
            "face428: Intro stage=4 samus=true".to_string(),
            "face467: Intro stage=4 samus=false".to_string(),
            "face468: Intro stage=4 samus=true".to_string(),
            "face469: Game".to_string(),
            "face470: Game".to_string(),
        ]
    );
}
