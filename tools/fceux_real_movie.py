#!/usr/bin/env python3
"""FCEUX 2.2.3 + Wine 真实影片 + -lua 启动器（#299）。

为什么需要它：FCEUX 的 Lua 脚本如果没有 `os.exit(0)`，跑完会停在 Lua 控制台/模态，
进程不退出，`timeout` 只能杀掉 → 表现为 rc=124「脚本没起来」。另外全片 120,540 帧
约 200 s，默认 150 s 超时会先杀；两者都不能用「rc=124」当「能力不可用」。

本工具只做两件事：
  1. run：拼好 Z: 路径、按帧数给足超时、调用 wine；
  2. check-lua：在启动前静态检查脚本是否含 `os.exit`，缺失就报错退出 2。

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


def zpath(p):
    return "Z:" + os.path.abspath(p).replace("/", "\\")


def check_lua(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        text = f.read()
    if not re.search(r"os\.exit\s*\(", text):
        print(f"ERROR: {path} 没有 os.exit(...)；跑完会停在 Lua 控制台/模态，"
              "表现为 rc=124（见 docs/findings/fceux-real-movie-lua.md）", file=sys.stderr)
        return False
    return True


def cmd_run(args):
    for req in (FCEUX, ROM, args.lua, args.movie):
        if not os.path.isfile(req):
            print(f"ERROR: 缺少文件 {req}", file=sys.stderr)
            return 2
    if not check_lua(args.lua):
        return 2
    os.makedirs(args.out, exist_ok=True)
    # 实测约 600 帧/秒（含启动）；给 1 秒/600 帧 + 60 秒余量。
    timeout = max(60, int(args.frames / 100) + 60)
    env = dict(os.environ, WINEDEBUG="-all")
    argv = ["xvfb-run", "-a", "wine", FCEUX,
            "-nothrottle", "-pause", "0", "-readonly", "1",
            "-playmovie", zpath(args.movie),
            "-lua", zpath(args.lua),
            zpath(ROM)]
    if args.env:
        for kv in args.env:
            k, _, v = kv.partition("=")
            env[k] = v
    env.setdefault("OUT", zpath(os.path.join(args.out, "fceux.log")))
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
    (open(os.path.join(args.out, "stdout.bin"), "wb").write(out or b""))
    (open(os.path.join(args.out, "stderr.bin"), "wb").write(err or b""))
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


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--lua", required=True)
    r.add_argument("--frames", type=int, default=2400)
    r.add_argument("--out", required=True)
    r.add_argument("--movie", default=DEFAULT_MOVIE)
    r.add_argument("--env", action="append", default=[], metavar="K=V")
    c = sub.add_parser("check-lua")
    c.add_argument("lua")
    args = ap.parse_args()
    if args.cmd == "check-lua":
        return 0 if check_lua(args.lua) else 2
    return cmd_run(args)


if __name__ == "__main__":
    sys.exit(main())
