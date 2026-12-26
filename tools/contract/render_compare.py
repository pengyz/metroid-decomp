"""逐帧渲染对比：FCEUX 256×224 截图 vs modern 256×240 RGB 落盘。

用法：
    python3 tools/contract/render_compare.py <shots_dir> <scenario_id> \
        [--from-frame 960] [--to-frame 1080] [--out <json>] [--images <dir>]

两侧截图由 `tools/contract/run.py run <scenario> --contract-shots <shots_dir>` 生成：
FCEUX 侧为 `<id>-f<n>.png`（`gui.savescreenshotas`，256×224），modern 侧为
`<id>-f<n>.rgb`（`256×240×3` 原始 RGB，`NesRenderer` 输出）。

对齐口径（与原版显示一致）：
- 现代 RGB 裁掉顶部 8 行（`rows 8..232`）→ 256×224，与 FCEUX 默认裁剪一致；
- FCEUX 默认 NES 调色板与 modern 调色板的 RGB 值不同，按 `PALETTE_MAP` 映射后比较；
- 只做逐像素相等比较（不设阈值、不白名单）；差异按帧计数并给出 bbox，
  供人看对照图/归因。
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

try:
    import numpy as np
    from PIL import Image
except ImportError as exc:  # pragma: no cover - 运行环境缺依赖时给出明确提示
    raise SystemExit(f"render_compare 需要 Pillow 与 numpy: {exc}") from exc

ROOM_WIDTH = 256
ROOM_HEIGHT = 240
ORACLE_HEIGHT = 224
# NES 显示 256×240；FCEUX 默认输出 256×224，裁掉顶部 8 行与底部 8 行。
CROP_TOP = 8
VISIBLE_ROWS = 224

# FCEUX 默认 NES 调色板（`palettes/FCEUX.pal`，64 项）与 modern `NES_PALETTE`（同一 PPU 颜色索引）一一对应；
# 两表逐索引转换后得到下列 54 个去重 RGB 映射（同一 RGB 只对应一个目标色，无冲突）。
PALETTE_MAP: dict[tuple[int, int, int], tuple[int, int, int]] = {
    (0, 0, 0): (0, 0, 0),
    (0, 0, 168): (20, 18, 167),
    (0, 60, 20): (0, 79, 8),
    (0, 68, 0): (11, 72, 0),
    (0, 80, 0): (0, 82, 0),
    (0, 112, 236): (21, 95, 217),
    (0, 128, 136): (0, 124, 141),
    (0, 144, 56): (0, 143, 50),
    (0, 148, 0): (56, 135, 0),
    (0, 168, 0): (12, 147, 0),
    (0, 232, 216): (72, 205, 222),
    (24, 60, 92): (0, 64, 77),
    (32, 56, 236): (66, 64, 255),
    (36, 24, 140): (0, 42, 136),
    (60, 188, 252): (100, 176, 255),
    (64, 44, 0): (51, 53, 0),
    (68, 0, 156): (59, 0, 164),
    (76, 220, 72): (92, 228, 48),
    (88, 248, 152): (69, 224, 130),
    (92, 148, 252): (146, 144, 255),
    (116, 116, 116): (102, 102, 102),
    (120, 120, 120): (79, 79, 79),
    (124, 8, 0): (86, 29, 0),
    (128, 0, 240): (117, 39, 254),
    (128, 208, 16): (136, 216, 0),
    (136, 112, 0): (107, 109, 0),
    (140, 0, 116): (92, 0, 126),
    (156, 252, 240): (181, 235, 242),
    (164, 0, 0): (108, 6, 0),
    (168, 0, 16): (110, 0, 64),
    (168, 228, 252): (192, 223, 255),
    (168, 240, 188): (189, 244, 171),
    (176, 252, 204): (179, 243, 204),
    (188, 0, 188): (160, 26, 204),
    (188, 188, 188): (173, 173, 173),
    (196, 196, 196): (184, 184, 184),
    (196, 212, 252): (211, 210, 255),
    (200, 76, 12): (153, 78, 0),
    (204, 136, 252): (198, 118, 255),
    (212, 200, 252): (232, 200, 255),
    (216, 40, 0): (181, 49, 32),
    (224, 252, 160): (207, 239, 150),
    (228, 0, 88): (183, 30, 123),
    (240, 188, 60): (188, 190, 0),
    (244, 120, 252): (243, 106, 255),
    (252, 116, 96): (254, 129, 112),
    (252, 116, 180): (254, 110, 204),
    (252, 152, 56): (234, 158, 34),
    (252, 188, 176): (254, 204, 197),
    (252, 196, 216): (254, 196, 234),
    (252, 196, 252): (251, 194, 255),
    (252, 216, 168): (247, 216, 165),
    (252, 228, 160): (228, 229, 148),
    (252, 252, 252): (255, 254, 255),
}


def oracle_frame_path(shots_dir: Path, scenario_id: str, frame: int) -> Path:
    return shots_dir / f"{scenario_id}-f{frame}.png"


def impl_frame_path(shots_dir: Path, scenario_id: str, frame: int) -> Path:
    return shots_dir / f"{scenario_id}-f{frame}.rgb"


def load_oracle_rgb(path: Path) -> np.ndarray:
    """读 FCEUX 截图 → 映射到 modern 调色板 → uint8 (224,256,3)。"""
    image = np.asarray(Image.open(path).convert("RGB"), dtype=np.uint8)
    if image.shape != (ORACLE_HEIGHT, ROOM_WIDTH, 3):
        raise ValueError(f"{path.name}: 期望 {ORACLE_HEIGHT}x{ROOM_WIDTH} RGB，实际 {image.shape}")
    mapped = np.zeros_like(image)
    unknown: dict[tuple[int, int, int], int] = {}
    packed = image.reshape(-1, 3)
    out = mapped.reshape(-1, 3)
    for index, (r, g, b) in enumerate(packed):
        key = (int(r), int(g), int(b))
        target = PALETTE_MAP.get(key)
        if target is None:
            unknown[key] = unknown.get(key, 0) + 1
            target = key
        out[index] = target
    if unknown:
        # 未登记颜色直接报错：颜色映射不完整时不能把原始色当成可比较值，
        # 否则会静默掩盖调色板映射缺口。
        top = sorted(unknown.items(), key=lambda kv: -kv[1])[:5]
        raise ValueError(f"{path.name}: 未登记的 FCEUX 调色板颜色（前 5）: {top}")
    return mapped


def load_impl_rgb(path: Path) -> np.ndarray:
    """读 modern RGB 落盘（256×240×3）→ 裁顶部 8 行 → uint8 (224,256,3)。"""
    raw = path.read_bytes()
    expected = ROOM_WIDTH * ROOM_HEIGHT * 3
    if len(raw) != expected:
        raise ValueError(f"{path.name}: 期望 {expected} 字节，实际 {len(raw)}")
    image = np.frombuffer(raw, dtype=np.uint8).reshape(ROOM_HEIGHT, ROOM_WIDTH, 3)
    return image[CROP_TOP:CROP_TOP + VISIBLE_ROWS].copy()


def diff_frame(oracle: np.ndarray, impl: np.ndarray) -> dict:
    """逐像素相等 diff；返回 count/bbox（无差异时 bbox=None）。"""
    mask = (oracle != impl).any(axis=2)
    count = int(mask.sum())
    if count == 0:
        return {"diff_pixels": 0, "bbox": None}
    ys, xs = np.nonzero(mask)
    return {
        "diff_pixels": count,
        "bbox": [int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())],
    }


def compare_range(
    shots_dir: Path,
    scenario_id: str,
    from_frame: int,
    to_frame: int,
    images_dir: Path | None = None,
) -> dict:
    if from_frame < 1 or to_frame < from_frame:
        raise ValueError(
            f"帧范围非法: {from_frame}..{to_frame}（须满足 1 <= from_frame <= to_frame）"
        )
    frames: list[dict] = []
    identical = 0
    for frame in range(from_frame, to_frame + 1):
        oracle_path = oracle_frame_path(shots_dir, scenario_id, frame)
        impl_path = impl_frame_path(shots_dir, scenario_id, frame)
        entry: dict = {"frame": frame}
        if not oracle_path.exists() or not impl_path.exists():
            entry["missing"] = [
                name
                for name, path in (("oracle", oracle_path), ("impl", impl_path))
                if not path.exists()
            ]
            frames.append(entry)
            continue
        oracle = load_oracle_rgb(oracle_path)
        impl = load_impl_rgb(impl_path)
        diff = diff_frame(oracle, impl)
        entry.update(diff)
        if diff["diff_pixels"] == 0:
            identical += 1
        elif images_dir is not None:
            images_dir.mkdir(parents=True, exist_ok=True)
            mask = (oracle != impl).any(axis=2)
            overlay = oracle.copy()
            overlay[mask] = (255, 0, 255)
            Image.fromarray(overlay).save(images_dir / f"diff-f{frame}.png")
            side = np.concatenate([oracle, impl], axis=1)
            Image.fromarray(side).save(images_dir / f"cmp-f{frame}.png")
        frames.append(entry)
    return {
        "scenario": scenario_id,
        "shots_dir": str(shots_dir),
        "from_frame": from_frame,
        "to_frame": to_frame,
        "frames_compared": sum(1 for f in frames if "diff_pixels" in f),
        "identical_frames": identical,
        "differing_frames": sum(
            1 for f in frames if f.get("diff_pixels", 0) > 0
        ),
        "missing_frames": [f["frame"] for f in frames if "missing" in f],
        "frames": frames,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="逐帧渲染对比（FCEUX PNG vs modern RGB）")
    parser.add_argument("shots_dir", type=Path)
    parser.add_argument("scenario_id")
    parser.add_argument("--from-frame", type=int, required=True)
    parser.add_argument("--to-frame", type=int, required=True)
    parser.add_argument("--out", type=Path, default=None, help="差异 JSON 输出路径")
    parser.add_argument("--images", type=Path, default=None, help="差异帧对照图输出目录")
    parser.add_argument(
        "--report",
        action="store_true",
        help="把结果并进 analysis 报告用的一行 JSON（默认只打印摘要）",
    )
    parser.add_argument(
        "--fail-on-diff",
        action="store_true",
        help="有差异帧或缺失帧时退出码 1（默认仅报告，供人看对照图/归因）",
    )
    args = parser.parse_args(argv)
    result = compare_range(
        args.shots_dir,
        args.scenario_id,
        args.from_frame,
        args.to_frame,
        images_dir=args.images,
    )
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(result, ensure_ascii=False, indent=1) + "\n")
    if args.report:
        print(json.dumps(result, ensure_ascii=False))
    else:
        print(
            f"{result['scenario']}: {result['from_frame']}..{result['to_frame']} "
            f"比较 {result['frames_compared']} 帧，逐像素一致 {result['identical_frames']} 帧，"
            f"有差异 {result['differing_frames']} 帧，缺失 {len(result['missing_frames'])} 帧"
        )
        for entry in result["frames"]:
            if entry.get("diff_pixels"):
                print(
                    f"  f{entry['frame']}: {entry['diff_pixels']} px "
                    f"bbox={entry['bbox']}"
                )
    has_diff = result["differing_frames"] > 0 or result["missing_frames"]
    if args.fail_on_diff and has_diff:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
