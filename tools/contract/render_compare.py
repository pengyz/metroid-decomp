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

# FCEUX 默认 NES 调色板 → modern 调色板（来自实际截图对照；仅本工具比较用）。
PALETTE_MAP: dict[tuple[int, int, int], tuple[int, int, int]] = {
    (0, 0, 0): (0, 0, 0),
    (0, 128, 136): (0, 124, 141),
    (92, 148, 252): (146, 144, 255),
    (32, 56, 236): (66, 64, 255),
    (252, 152, 56): (234, 158, 34),
    (60, 188, 252): (100, 176, 255),
    (156, 252, 240): (181, 235, 242),
    (76, 220, 72): (92, 228, 48),
    (228, 0, 88): (183, 30, 123),
    (252, 252, 252): (255, 254, 255),
    (252, 228, 160): (228, 229, 148),
    (216, 40, 0): (181, 49, 32),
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
        # 未知颜色不是致命错：保留原色参与比较，并在调用侧报告。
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
