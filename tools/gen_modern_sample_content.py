#!/usr/bin/env python3
"""Generate the original example project content used by data/content slices 27/28/36/37.

The tileset PNG, its tile passability metadata, the example room, and the
HUD icons are all original project content. Samus artwork comes from the NES
sprite page only; no project-original Samus placeholder sheets are generated.
No ROM/seed bytes are read or copied here.
The output is deterministic: no timestamps or random data are written.
"""
from __future__ import annotations

import hashlib
import json
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "data" / "content"
ASSET_REL = "assets/tilesets/modern_tileset_1000.png"
TILESET_ID = 1000
SPRITE_MISSILE_REL = "assets/sprites/modern_missile_icon_1004.png"
SPRITE_MISSILE_ID = 1004
SPRITE_ENERGY_REL = "assets/sprites/modern_energy_icon_1005.png"
SPRITE_ENERGY_ID = 1005


def write_png(path: Path, width: int, height: int, rgba: bytes) -> None:
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # filter none
        start = y * width * 4
        raw.extend(rgba[start:start + width * 4])

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))


def tile_pixel(tile: int, px: int, py: int) -> tuple[int, int, int, int]:
    if tile == 0:
        return (0, 0, 0, 0)
    if 1 <= tile <= 8:  # solid rock wall variants
        v = tile - 1
        if px == 0 or py == 0 or px == 7 or py == 7:
            return (28 + v, 34 + v, 52 + v, 255)
        if px == 1 or py == 1:
            return (86 + v * 3, 100 + v * 2, 132 + v, 255)
        if (px + py + v) % 5 == 0:
            return (64 + v, 74 + v, 96 + v, 255)
        return (48 + v, 56 + v, 76 + v, 255)
    if 9 <= tile <= 24:  # solid metal/brick floor variants
        v = tile - 9
        if px == 0 or py == 0:
            return (72 + v, 36 + v, 24 + v, 255)
        if px == 1 or py == 1:
            return (188 + v * 2, 126 + v, 74 + v, 255)
        if (px + py) % 4 == 0:
            return (132 + v, 78 + v, 44 + v, 255)
        return (158 + v, 96 + v, 56 + v, 255)
    return (0, 0, 0, 0)  # unused tiles are transparent air


def tileset_png() -> bytes:
    width = height = 128
    pixels = bytearray()
    for y in range(height):
        for x in range(width):
            tile = (y // 8) * 16 + (x // 8)
            pixels.extend(tile_pixel(tile, x % 8, y % 8))
    return bytes(pixels)


def build_tileset() -> dict:
    tiles = {}
    for tile in range(256):
        passable = tile == 0 or tile >= 25
        tiles[str(tile)] = {
            "passable": passable,
            "collision_type": None,
            "behavior_type": None,
        }
    return {
        "id": TILESET_ID,
        "name": "modern.tileset.1000",
        "source": {"kind": "project", "path": ASSET_REL},
        "tiles": tiles,
    }


def build_room(index: int = 40) -> dict:
    wall, air, floor = "1:0", "0:0", "9:0"
    if index == 40:
        platforms = ((22, 5, 10), (26, 18, 25))
    elif index == 41:
        platforms = ((24, 4, 12), (19, 18, 27), (14, 6, 14), (9, 17, 25))
    else:
        raise ValueError(f"unsupported authored room index {index}")
    rows = []
    for y in range(30):
        row = []
        for x in range(32):
            if y == 0 or y == 29:
                row.append(wall if y == 0 else floor)
            elif x == 0 or x == 31:
                row.append(wall)
            elif any(y == py and lo <= x <= hi for py, lo, hi in platforms):
                row.append(floor)
            else:
                row.append(air)
        rows.append(" ".join(row))
    return {
        "key": {"area": 4, "index": index},
        "width_tiles": 32,
        "height_tiles": 30,
        "base_palette": 0,
        "tileset": TILESET_ID,
        "room_type": "Normal",
        "music": None,
        "effect": None,
        "layout": {"rows": rows, "cell_overrides": []},
        "objects": [],
        "modern_objects": [],
    }


def sprite_missile_pixel(x: int, y: int) -> tuple[int, int, int, int]:
    """Original 8x8 HUD missile icon (pointing up, transparent elsewhere)."""
    if y == 1 and x in (4, 5):
        return (255, 80, 80, 255)
    if y == 2 and 3 <= x <= 6:
        return (255, 80, 80, 255)
    if 3 <= y <= 5 and 3 <= x <= 6:
        if x in (3, 6):
            return (160, 200, 255, 255)
        return (220, 240, 255, 255)
    if y == 6 and 3 <= x <= 6:
        return (64, 128, 255, 255)
    if y == 7 and x in (4, 5):
        return (255, 220, 64, 255)
    return (0, 0, 0, 0)


def sprite_missile_png() -> bytes:
    pixels = bytearray()
    for y in range(8):
        for x in range(8):
            pixels.extend(sprite_missile_pixel(x, y))
    return bytes(pixels)


def sprite_energy_pixel(x: int, y: int) -> tuple[int, int, int, int]:
    """Original 8x8 HUD energy icon (canister with yellow bolt, transparent elsewhere)."""
    if y == 0 and x in (3, 4):
        return (200, 220, 255, 255)
    if y == 1 and x in (3, 4):
        return (160, 200, 255, 255)
    if 2 <= y <= 6:
        if x in (2, 5):
            return (160, 200, 255, 255)
        if x in (3, 4):
            if (x, y) == (3, 3) or (x, y) == (4, 4) or (x, y) == (4, 5) or (x, y) == (3, 4):
                return (255, 220, 64, 255)
            if y == 2:
                return (40, 120, 200, 255)
            if y == 3 and x == 4:
                return (40, 120, 200, 255)
            if y == 4 and x == 4:
                return (40, 120, 200, 255)
            if y == 5 and x == 3:
                return (40, 120, 200, 255)
            if y == 6:
                return (40, 120, 200, 255)
    if y == 7 and 2 <= x <= 5:
        return (64, 128, 255, 255)
    return (0, 0, 0, 0)


def sprite_energy_png() -> bytes:
    pixels = bytearray()
    for y in range(8):
        for x in range(8):
            pixels.extend(sprite_energy_pixel(x, y))
    return bytes(pixels)


def crouch_base_elements() -> list[dict]:
    """NES frame 16 recomposed for a folded crouch: 7 tiles, feet fixed."""
    specs = (
        (0, 0, -13, True, False),
        (1, -8, -13, True, False),
        (65, 0, -5, False, False),
        (64, -8, -5, False, False),
        (34, 0, 1, True, False),
        (7, -8, 1, True, False),
        (50, 0, 3, True, True),
    )
    elements = []
    for index, x, y, flip_h, flip_v in specs:
        elements.append({
            "asset": 6,
            "index": index,
            "palette": 0,
            "x": x,
            "y": y,
            "flip_h": flip_h,
            "flip_v": flip_v,
            "layer": 0,
        })
    return elements


def elements_bbox(elements: list[dict]) -> dict:
    xs = [e["x"] for e in elements] + [e["x"] + 8 for e in elements]
    ys = [e["y"] for e in elements] + [e["y"] + 8 for e in elements]
    return {"x": min(xs), "y": min(ys), "width": max(xs) - min(xs), "height": max(ys) - min(ys)}


def build_crouch_frame() -> dict:
    return {"name": "crouch_idle", "elements": crouch_base_elements(), "bbox": None}


def build_crouch_aim_frame(name: str, arm_x: int, arm_y: int, arm_flip_v: bool) -> dict:
    """NES frame 16 recomposed crouch with the NES aim arm overlaid."""
    elements = crouch_base_elements()
    elements.append({
        "asset": 6,
        "index": 105,
        "palette": 0,
        "x": arm_x,
        "y": arm_y,
        "flip_h": True,
        "flip_v": arm_flip_v,
        "layer": 1,
    })
    return {
        "name": name,
        "elements": elements,
        "bbox": elements_bbox(elements),
    }


def write_json(path: Path, data: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def main() -> None:
    png = CONTENT / ASSET_REL
    write_png(png, 128, 128, tileset_png())
    write_json(CONTENT / "tilesets/1000.json", build_tileset())
    write_json(CONTENT / "rooms/4/40.json", build_room(40))
    write_json(CONTENT / "rooms/4/41.json", build_room(41))

    sprite_missile_png_path = CONTENT / SPRITE_MISSILE_REL
    write_png(sprite_missile_png_path, 8, 8, sprite_missile_png())
    sprite_energy_png_path = CONTENT / SPRITE_ENERGY_REL
    write_png(sprite_energy_png_path, 8, 8, sprite_energy_png())

    frames_path = CONTENT / "frames/samus_modern.json"
    frames = json.loads(frames_path.read_text(encoding="utf-8"))
    for replacement in (
        build_crouch_frame(),
        build_crouch_aim_frame("crouch_aim_diag_up", 4, -13, False),
        build_crouch_aim_frame("crouch_aim_diag_down", 4, 3, True),
        build_crouch_aim_frame("crouch_aim_down", -4, 3, True),
    ):
        for i, frame in enumerate(frames["frames"]):
            if frame.get("name") == replacement["name"]:
                frames["frames"][i] = replacement
                break
        else:
            frames.setdefault("frames", []).insert(0, replacement)
    write_json(frames_path, frames)

    manifest_path = CONTENT / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    found = False
    for asset in manifest.get("assets", []):
        if asset.get("id") == TILESET_ID:
            found = True
            asset.update({
                "name": "modern.tileset.1000",
                "kind": "tileset",
                "path": ASSET_REL,
                "source": "project original art (deterministic cave tileset generated by tools/gen_modern_sample_content.py)",
                "license": "CC0-1.0",
                "attribution": "metroid-decomp project",
            })
    if not found:
        manifest.setdefault("assets", []).append({
            "id": TILESET_ID,
            "name": "modern.tileset.1000",
            "kind": "tileset",
            "path": ASSET_REL,
            "source": "project original art (deterministic cave tileset generated by tools/gen_modern_sample_content.py)",
            "license": "CC0-1.0",
            "attribution": "metroid-decomp project",
        })
    missile_found = False
    for asset in manifest.get("assets", []):
        if asset.get("id") == SPRITE_MISSILE_ID:
            missile_found = True
            asset.update({
                "name": "modern.sprite.missile_icon",
                "kind": "sprite_page",
                "path": SPRITE_MISSILE_REL,
                "source": "project original art (deterministic 8x8 HUD missile icon generated by tools/gen_modern_sample_content.py)",
                "license": "CC0-1.0",
                "attribution": "metroid-decomp project",
            })
    if not missile_found:
        manifest.setdefault("assets", []).append({
            "id": SPRITE_MISSILE_ID,
            "name": "modern.sprite.missile_icon",
            "kind": "sprite_page",
            "path": SPRITE_MISSILE_REL,
            "source": "project original art (deterministic 8x8 HUD missile icon generated by tools/gen_modern_sample_content.py)",
            "license": "CC0-1.0",
            "attribution": "metroid-decomp project",
        })
    energy_found = False
    for asset in manifest.get("assets", []):
        if asset.get("id") == SPRITE_ENERGY_ID:
            energy_found = True
            asset.update({
                "name": "modern.sprite.energy_icon",
                "kind": "sprite_page",
                "path": SPRITE_ENERGY_REL,
                "source": "project original art (deterministic 8x8 HUD energy icon generated by tools/gen_modern_sample_content.py)",
                "license": "CC0-1.0",
                "attribution": "metroid-decomp project",
            })
    if not energy_found:
        manifest.setdefault("assets", []).append({
            "id": SPRITE_ENERGY_ID,
            "name": "modern.sprite.energy_icon",
            "kind": "sprite_page",
            "path": SPRITE_ENERGY_REL,
            "source": "project original art (deterministic 8x8 HUD energy icon generated by tools/gen_modern_sample_content.py)",
            "license": "CC0-1.0",
            "attribution": "metroid-decomp project",
        })
    write_json(manifest_path, manifest)

    digest = hashlib.sha256(png.read_bytes()).hexdigest()
    print(f"wrote {png.relative_to(ROOT)} sha256={digest}")
    missile_digest = hashlib.sha256(sprite_missile_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_missile_png_path.relative_to(ROOT)} sha256={missile_digest}")
    energy_digest = hashlib.sha256(sprite_energy_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_energy_png_path.relative_to(ROOT)} sha256={energy_digest}")
    print("wrote data/content/tilesets/1000.json")
    print("wrote data/content/rooms/4/40.json")
    print("wrote data/content/rooms/4/41.json")


if __name__ == "__main__":
    main()
