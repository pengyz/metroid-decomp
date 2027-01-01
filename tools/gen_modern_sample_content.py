#!/usr/bin/env python3
"""Generate the original example project content used by data/content slices 27/28/36/37.

The tileset PNG, its tile passability metadata, the example room, and the
original project sprite sheet referenced by the modern frame table are all
original project content. No ROM/seed bytes are read or copied here.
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
SPRITE_REL = "assets/sprites/modern_samus_crouch_1001.png"
SPRITE_ID = 1001
SPRITE_FIRE_REL = "assets/sprites/modern_samus_crouch_fire_1002.png"
SPRITE_FIRE_ID = 1002
SPRITE_AIM_REL = "assets/sprites/modern_samus_aim_diag_up_1003.png"
SPRITE_AIM_ID = 1003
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


def sprite_pixel(x: int, y: int) -> tuple[int, int, int, int]:
    """Original 16x24 crouching suit block (CC0, generated procedurally)."""
    orange = (224, 96, 32, 255)
    highlight = (255, 176, 64, 255)
    dark = (120, 48, 24, 255)
    visor = (64, 224, 160, 255)
    suit = (48, 64, 96, 255)
    suit_light = (72, 96, 140, 255)
    boot = (36, 44, 64, 255)
    # helmet ellipse + visor
    dx = (x - 7.5) / 5.5
    dy = (y - 5.5) / 5.0
    if dx * dx + dy * dy <= 1.0:
        if 4 <= x <= 11 and 4 <= y <= 6:
            return visor
        if y <= 2 or x <= 2 or x >= 13:
            return dark
        return highlight if y <= 4 and 5 <= x <= 10 else orange
    # torso / shoulders
    if 9 <= y <= 17 and 3 <= x <= 12:
        if x in (3, 12) or y == 17:
            return dark
        if 6 <= x <= 9 and 11 <= y <= 15:
            return highlight
        return orange
    # arms
    if 10 <= y <= 18 and (x <= 2 or x >= 13):
        if y in (10, 18) or (x in (0, 15)):
            return dark
        return suit if x in (1, 14) else suit_light
    # legs
    if 18 <= y <= 23 and 4 <= x <= 11:
        if x in (4, 7, 8, 11):
            return dark
        if y >= 22:
            return boot
        return suit_light if 5 <= x <= 6 or 9 <= x <= 10 else suit
    return (0, 0, 0, 0)


def sprite_png() -> bytes:
    width, height = 16, 24
    pixels = bytearray()
    for y in range(height):
        for x in range(width):
            pixels.extend(sprite_pixel(x, y))
    return bytes(pixels)


def sprite_fire_pixel(x: int, y: int) -> tuple[int, int, int, int]:
    """Original crouching fire pose: same suit block with a bright muzzle flash."""
    base = sprite_pixel(x, y)
    if base[3] == 0:
        return base
    if 12 <= x <= 15 and 9 <= y <= 13:
        return (255, 236, 128, 255)
    return base


def sprite_fire_png() -> bytes:
    width, height = 16, 24
    pixels = bytearray()
    for y in range(height):
        for x in range(width):
            pixels.extend(sprite_fire_pixel(x, y))
    return bytes(pixels)


def sprite_aim_pixel(x: int, y: int) -> tuple[int, int, int, int]:
    """Original 16x32 standing diagonal-aim suit block (CC0, generated procedurally)."""
    orange = (224, 96, 32, 255)
    highlight = (255, 176, 64, 255)
    dark = (120, 48, 24, 255)
    visor = (64, 224, 160, 255)
    suit = (48, 64, 96, 255)
    suit_light = (72, 96, 140, 255)
    boot = (36, 44, 64, 255)
    # helmet ellipse + visor (same visor window as the crouch sheet)
    dx = (x - 7.5) / 5.5
    dy = (y - 6.5) / 5.5
    if dx * dx + dy * dy <= 1.0:
        if 4 <= x <= 11 and 4 <= y <= 6:
            return visor
        if y <= 3 or x <= 2 or x >= 13:
            return dark
        return highlight if y <= 5 and 5 <= x <= 10 else orange
    # torso / shoulders
    if 12 <= y <= 23 and 3 <= x <= 12:
        if x in (3, 12) or y == 23:
            return dark
        if 6 <= x <= 9 and 15 <= y <= 20:
            return highlight
        return orange
    # arms
    if 14 <= y <= 24 and (x <= 2 or x >= 13):
        if y in (14, 24) or x in (0, 15):
            return dark
        return suit if x in (1, 14) else suit_light
    # legs
    if 24 <= y <= 31 and 4 <= x <= 11:
        if x in (4, 7, 8, 11):
            return dark
        if y >= 29:
            return boot
        return suit_light if 5 <= x <= 6 or 9 <= x <= 10 else suit
    return (0, 0, 0, 0)


def sprite_aim_png() -> bytes:
    width, height = 16, 32
    pixels = bytearray()
    for y in range(height):
        for x in range(width):
            pixels.extend(sprite_aim_pixel(x, y))
    return bytes(pixels)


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


def build_crouch_frame() -> dict:
    elements = []
    for i, (x, y) in enumerate(((-8, -12), (0, -12), (-8, -4), (0, -4), (-8, 4), (0, 4))):
        elements.append({
            "asset": SPRITE_ID,
            "index": i,
            "palette": 0,
            "x": x,
            "y": y,
            "flip_h": False,
            "flip_v": False,
            "layer": i,
        })
    return {"name": "crouch_idle", "elements": elements, "bbox": None}


def build_crouch_fire_frame() -> dict:
    elements = []
    for i, (x, y) in enumerate(((-8, -12), (0, -12), (-8, -4), (0, -4), (-8, 4), (0, 4))):
        elements.append({
            "asset": SPRITE_FIRE_ID,
            "index": i,
            "palette": 0,
            "x": x,
            "y": y,
            "flip_h": False,
            "flip_v": False,
            "layer": i,
        })
    elements.append({
        "asset": 6,
        "index": 23,
        "palette": 0,
        "x": 2,
        "y": -4,
        "flip_h": True,
        "flip_v": False,
        "layer": 6,
    })
    return {"name": "crouch_fire", "elements": elements, "bbox": None}


def build_crouch_aim_frame(name: str, arm_x: int, arm_y: int, arm_flip_v: bool) -> dict:
    """Original 2x3 project crouch sheet (1001) with the NES arm tile overlaid."""
    elements = []
    for i, (x, y) in enumerate(((-8, -12), (0, -12), (-8, -4), (0, -4), (-8, 4), (0, 4))):
        elements.append({
            "asset": SPRITE_ID,
            "index": i,
            "palette": 0,
            "x": x,
            "y": y,
            "flip_h": False,
            "flip_v": False,
            "layer": i,
        })
    elements.append({
        "asset": 6,
        "index": 105,
        "palette": 0,
        "x": arm_x,
        "y": arm_y,
        "flip_h": True,
        "flip_v": arm_flip_v,
        "layer": 6,
    })
    return {
        "name": name,
        "elements": elements,
        "bbox": {"x": -8, "y": -12, "width": 20, "height": 24},
    }


def build_aim_frame(name: str, arm_x: int, arm_y: int, arm_flip_v: bool) -> dict:
    """Original 2x4 project body sheet (1003) with the NES arm tile overlaid."""
    elements = []
    for i in range(8):
        elements.append({
            "asset": SPRITE_AIM_ID,
            "index": i,
            "palette": 0,
            "x": -8 if i % 2 == 0 else 0,
            "y": -16 + (i // 2) * 8,
            "flip_h": False,
            "flip_v": False,
            "layer": i,
        })
    elements.append({
        "asset": 6,
        "index": 105,
        "palette": 0,
        "x": arm_x,
        "y": arm_y,
        "flip_h": True,
        "flip_v": arm_flip_v,
        "layer": 8,
    })
    return {
        "name": name,
        "elements": elements,
        "bbox": {"x": -8, "y": -16, "width": 20, "height": 32},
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

    sprite_png_path = CONTENT / SPRITE_REL
    write_png(sprite_png_path, 16, 24, sprite_png())
    sprite_fire_png_path = CONTENT / SPRITE_FIRE_REL
    write_png(sprite_fire_png_path, 16, 24, sprite_fire_png())
    sprite_aim_png_path = CONTENT / SPRITE_AIM_REL
    write_png(sprite_aim_png_path, 16, 32, sprite_aim_png())
    sprite_missile_png_path = CONTENT / SPRITE_MISSILE_REL
    write_png(sprite_missile_png_path, 8, 8, sprite_missile_png())
    sprite_energy_png_path = CONTENT / SPRITE_ENERGY_REL
    write_png(sprite_energy_png_path, 8, 8, sprite_energy_png())

    frames_path = CONTENT / "frames/samus_modern.json"
    frames = json.loads(frames_path.read_text(encoding="utf-8"))
    for replacement in (
        build_crouch_frame(),
        build_crouch_fire_frame(),
        build_crouch_aim_frame("crouch_aim_diag_up", 4, -12, False),
        build_crouch_aim_frame("crouch_aim_diag_down", 4, -4, True),
        build_crouch_aim_frame("crouch_aim_down", -4, -4, True),
        build_aim_frame("aim_diag_up_0", 4, -16, False),
        build_aim_frame("aim_diag_down_0", 4, 0, True),
        build_aim_frame("aim_down_0", -4, 0, True),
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
    sprite_found = False
    for asset in manifest.get("assets", []):
        if asset.get("id") == SPRITE_ID:
            sprite_found = True
            asset.update({
                "name": "modern.sprite.samus_crouch",
                "kind": "sprite_page",
                "path": SPRITE_REL,
                "source": "project original art (deterministic crouching suit sheet generated by tools/gen_modern_sample_content.py)",
                "license": "CC0-1.0",
                "attribution": "metroid-decomp project",
            })
    if not sprite_found:
        manifest.setdefault("assets", []).append({
            "id": SPRITE_ID,
            "name": "modern.sprite.samus_crouch",
            "kind": "sprite_page",
            "path": SPRITE_REL,
            "source": "project original art (deterministic crouching suit sheet generated by tools/gen_modern_sample_content.py)",
            "license": "CC0-1.0",
            "attribution": "metroid-decomp project",
        })
    fire_found = False
    for asset in manifest.get("assets", []):
        if asset.get("id") == SPRITE_FIRE_ID:
            fire_found = True
            asset.update({
                "name": "modern.sprite.samus_crouch_fire",
                "kind": "sprite_page",
                "path": SPRITE_FIRE_REL,
                "source": "project original art (deterministic crouching fire suit sheet generated by tools/gen_modern_sample_content.py)",
                "license": "CC0-1.0",
                "attribution": "metroid-decomp project",
            })
    if not fire_found:
        manifest.setdefault("assets", []).append({
            "id": SPRITE_FIRE_ID,
            "name": "modern.sprite.samus_crouch_fire",
            "kind": "sprite_page",
            "path": SPRITE_FIRE_REL,
            "source": "project original art (deterministic crouching fire suit sheet generated by tools/gen_modern_sample_content.py)",
            "license": "CC0-1.0",
            "attribution": "metroid-decomp project",
        })
    aim_found = False
    for asset in manifest.get("assets", []):
        if asset.get("id") == SPRITE_AIM_ID:
            aim_found = True
            asset.update({
                "name": "modern.sprite.samus_aim_diag_up",
                "kind": "sprite_page",
                "path": SPRITE_AIM_REL,
                "source": "project original art (deterministic standing diagonal-aim suit sheet generated by tools/gen_modern_sample_content.py)",
                "license": "CC0-1.0",
                "attribution": "metroid-decomp project",
            })
    if not aim_found:
        manifest.setdefault("assets", []).append({
            "id": SPRITE_AIM_ID,
            "name": "modern.sprite.samus_aim_diag_up",
            "kind": "sprite_page",
            "path": SPRITE_AIM_REL,
            "source": "project original art (deterministic standing diagonal-aim suit sheet generated by tools/gen_modern_sample_content.py)",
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
    sprite_digest = hashlib.sha256(sprite_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_png_path.relative_to(ROOT)} sha256={sprite_digest}")
    fire_digest = hashlib.sha256(sprite_fire_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_fire_png_path.relative_to(ROOT)} sha256={fire_digest}")
    aim_digest = hashlib.sha256(sprite_aim_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_aim_png_path.relative_to(ROOT)} sha256={aim_digest}")
    missile_digest = hashlib.sha256(sprite_missile_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_missile_png_path.relative_to(ROOT)} sha256={missile_digest}")
    energy_digest = hashlib.sha256(sprite_energy_png_path.read_bytes()).hexdigest()
    print(f"wrote {sprite_energy_png_path.relative_to(ROOT)} sha256={energy_digest}")
    print("wrote data/content/tilesets/1000.json")
    print("wrote data/content/rooms/4/40.json")
    print("wrote data/content/rooms/4/41.json")


if __name__ == "__main__":
    main()
