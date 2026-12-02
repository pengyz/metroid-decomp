#!/usr/bin/env python3
"""FCEUX 2.2.3 + Wine 真实影片 + -lua 启动器（#299）。

为什么需要它：FCEUX 的 Lua 脚本如果没有 `os.exit(0)`，跑完会停在 Lua 控制台/模态，
进程不退出，`timeout` 只能杀掉 → 表现为 rc=124「脚本没起来」。另外全片 120,540 帧
约 200 s，默认 150 s 超时会先杀；两者都不能用「rc=124」当「能力不可用」。

本工具做三件事：
  1. run：拼好 Z: 路径、按帧数给足超时、用 xpcall 包装脚本后调用 wine；
  2. check-lua：静态检查脚本是否含 `os.exit`（缺失提示 2，但包装器会兜住）；
  3. Lua 错误可见性：FCEUX 的 `print`/错误只进它的 Lua 控制台窗口，stdout/stderr
     都看不到；所以包装器把 `xpcall` 结果写 `lua-status.txt`，run 读到
     `ERROR:` 时打印 traceback 并返回 3（不再表现为 rc=124 假象）。

用法：
  python3 tools/fceux_real_movie.py run --lua PATH --frames 2400 --out DIR [--movie PATH]
  python3 tools/fceux_real_movie.py check-lua PATH
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FCEUX = os.path.join(ROOT, "analysis/traces/fceux-poc/fceux223.exe")
ROM = os.path.join(ROOT, "rom/Metroid (USA).nes")
DEFAULT_MOVIE = os.path.join(ROOT, "movies/lordtom-metroid-100p.fm2")
LUA_DUMP = os.path.join(ROOT, "analysis/traces/fceux-real/audit299.lua")

# 最近一次 run 的墙钟秒数（dump 子命令写进 JSON 用）
LAST_WALL = 0.0


def zpath(p):
    return "Z:" + os.path.abspath(p).replace("/", "\\")


def check_lua(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        text = f.read()
    for m in re.finditer(r"readbyterange\s*\(([^()]*)\)", text):
        if m.group(1).count(",") < 2:
            print(f"WARN: {path}: readbyterange 需要三个参数 (addr,size,unpack)；"
                  "两参会报 bad argument（FCEUX 2.2.3 实测）", file=sys.stderr)
    if not re.search(r"os\.exit\s*\(", text):
        print(f"ERROR: {path} 没有 os.exit(...)；跑完会停在 Lua 控制台/模态，"
              "表现为 rc=124（见 docs/findings/fceux-real-movie-lua.md）", file=sys.stderr)
        return False
    return True


def write_wrapper(lua_path, out_dir):
    """生成哨兵包装器：RUNNING→用户脚本→OK。

    不能用 xpcall/pcall 包：FCEUX 的 emu.frameadvance() 会 yield，跨 pcall 的
    C 边界会报「attempt to yield across metamethod/C-call boundary」。所以
    错误检测靠哨兵：脚本抛错时 FCEUX 弹 Lua 错误模态、进程不退出，跑完不会
    写 OK —— 工具据此报「Lua 运行期抛错」并给出日志尾（具体文本在 FCEUX
    Lua 窗口，见 --no-wrap 说明）。
    """
    out_dir = os.path.abspath(out_dir)
    os.makedirs(out_dir, exist_ok=True)
    status = os.path.join(out_dir, "lua-status.txt")
    wrap = os.path.join(out_dir, "wrap.lua")
    src = zpath(lua_path).replace("\\", "\\\\")
    st = zpath(status).replace("\\", "\\\\")
    body = (
        'local fh = io.open("%s", "rb")\n'
        'if not fh then local w=io.open("%s","w"); w:write("ERROR: 打不开脚本: %s"); w:close(); os.exit(2) end\n'
        'local code = fh:read("*a"); fh:close()\n'
        'local s0 = io.open("%s","w"); s0:write("RUNNING"); s0:close()\n'
        'local f = assert(loadstring(code, "@user.lua"))\n'
        'f()\n'
        'local w = io.open("%s","w")\n'
        'if w then w:write("OK"); w:close() end\n'
        'os.exit(0)\n'
    ) % (src, st, src, st, st)
    open(wrap, "w", encoding="utf-8").write(body)
    return wrap, status


def cmd_run(args):
    for req in (FCEUX, ROM, args.lua, args.movie):
        if not os.path.isfile(req):
            print(f"ERROR: 缺少文件 {req}", file=sys.stderr)
            return 2
    if not check_lua(args.lua) and not getattr(args, "no_wrap", False):
        print("NOTE: 已用包装器兜住（无 os.exit 也能正常退出）", file=sys.stderr)
    os.makedirs(args.out, exist_ok=True)
    # 实测约 600 帧/秒（含启动）；给 1 秒/600 帧 + 60 秒余量。
    timeout = max(60, int(args.frames / 100) + 60)
    lua_path = args.lua
    status_path = None
    if not getattr(args, "no_wrap", False):
        lua_path, status_path = write_wrapper(args.lua, args.out)
    env = dict(os.environ, WINEDEBUG="-all")
    argv = ["xvfb-run", "-a", "wine", FCEUX,
            "-nothrottle", "-pause", "0", "-readonly", "1",
            "-playmovie", zpath(args.movie),
            "-lua", zpath(lua_path),
            zpath(ROM)]
    if args.env:
        for kv in args.env:
            k, _, v = kv.partition("=")
            env[k] = v
    env.setdefault("OUT", zpath(os.path.join(args.out, "fceux.log")))
    log = os.path.join(args.out, "fceux.log")
    t0 = time.time()
    try:
        p = subprocess.run(argv, env=env, timeout=timeout,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        rc = p.returncode
        out, err = p.stdout, p.stderr
    except subprocess.TimeoutExpired as e:
        rc = 124
        out, err = e.stdout or b"", e.stderr or b""
        print(f"TIMEOUT after {timeout}s（frames={args.frames}）", file=sys.stderr)
    wall = time.time() - t0
    global LAST_WALL
    LAST_WALL = wall
    (open(os.path.join(args.out, "stdout.bin"), "wb").write(out or b""))
    (open(os.path.join(args.out, "stderr.bin"), "wb").write(err or b""))
    if status_path:
        status = ""
        if os.path.exists(status_path):
            status = open(status_path, encoding="utf-8", errors="replace").read()
        if status.startswith("ERROR:"):
            print("LUA ERROR:", file=sys.stderr); print(status, file=sys.stderr); return 3
        if status == "OK" and rc == 0:
            print("LUA-OK")
        elif status == "RUNNING" and rc == 0:
            print("LUA-OK（脚本自行 os.exit）")
        elif rc != 0:
            print("LUA ERROR 检测：哨兵未到 OK（脚本在 RUNNING 后抛错或未跑完）。"
                  "FCEUX 的 Lua 窗口里有具体错误（本工具只看到进程被超时杀）。"
                  "要直接看文本：去掉包装用 `--no-wrap` 在桌面环境运行，或把可疑调用先"
                  "单独跑最小脚本。", file=sys.stderr)
            logp = env.get("OUT") or log
            if os.path.exists(logp):
                lines = open(logp, encoding="utf-8", errors="replace").read().splitlines()[-8:]
                print("日志尾：\n" + "\n".join(lines), file=sys.stderr)
            return 4
    log = os.path.join(args.out, "fceux.log")
    tail = ""
    if os.path.exists(log):
        with open(log, encoding="utf-8", errors="replace") as f:
            lines = [ln for ln in f.read().splitlines() if ln.strip()]
            tail = lines[-1] if lines else ""
    print(f"rc={rc} wall={wall:.1f}s timeout={timeout}s movie={args.movie}")
    if os.path.exists(log):
        print(f"log={log} last={tail}")
    return 0 if rc == 0 else 1


def cmd_dump(args):
    """#315：一次跑出 ramsN.bin（无头、每帧 2048B）+ 运行 JSON。"""
    import hashlib
    import json
    os.makedirs(args.out, exist_ok=True)
    dest = os.path.join(args.out, f"rams{args.frames}.bin")
    if os.path.exists(dest):
        os.unlink(dest)  # 不追加：每次从零写，帧 1 在 (1-1)*2048
    run_args = argparse.Namespace(
        lua=args.lua, frames=args.frames, out=args.out, movie=args.movie,
        env=[f"MODE=dump", f"FRAMES={args.frames}", f"DUMP={zpath(dest)}"],
        no_wrap=False)
    rc = cmd_run(run_args)
    if rc != 0:
        return rc
    size = os.path.getsize(dest) if os.path.exists(dest) else -1
    want = args.frames * 2048
    if size != want:
        print(f"ERROR: dump 大小 {size} != {want}（frames*2048）", file=sys.stderr)
        return 5
    h = hashlib.sha256()
    with open(dest, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    meta = {"frames": args.frames, "bytes": size, "frame_bytes": 2048,
            "sha256": h.hexdigest(), "wall_s": round(LAST_WALL, 1),
            "movie": args.movie, "lua": args.lua,
            "layout": "frame n at (n-1)*2048, no header"}
    jpath = os.path.join(args.out, f"rams{args.frames}.json")
    with open(jpath, "w", encoding="utf-8") as f:
        json.dump(meta, f, ensure_ascii=False, indent=1)
    print(f"DUMP frames={args.frames} bytes={size} sha256={meta['sha256']} wall={meta['wall_s']}s")
    print(f"json={jpath}")
    return 0


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--lua", required=True)
    r.add_argument("--frames", type=int, default=2400)
    r.add_argument("--out", required=True)
    r.add_argument("--movie", default=DEFAULT_MOVIE)
    r.add_argument("--env", action="append", default=[], metavar="K=V")
    d = sub.add_parser("dump", help="#315 一次跑出 ramsN.bin + JSON（无头、每帧 2048B）")
    d.add_argument("--frames", type=int, default=2400)
    d.add_argument("--out", required=True)
    d.add_argument("--movie", default=DEFAULT_MOVIE)
    d.add_argument("--lua", default=LUA_DUMP)
    c = sub.add_parser("check-lua")
    c.add_argument("lua")
    args = ap.parse_args()
    if args.cmd == "check-lua":
        return 0 if check_lua(args.lua) else 2
    if args.cmd == "dump":
        return cmd_dump(args)
    return cmd_run(args)


if __name__ == "__main__":
    sys.exit(main())
