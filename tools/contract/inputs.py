"""契约测试台输入转换（实现规格：docs/spec/presentation-contract.md §4.6、§6.2）。

职责：把 `data/contract/scenarios.json` 的场景输入转成 `.sched` 与 legacy `--poke` 参数
（现代 `game-contract` 读取 `.sched` 并用 manifest provisions，不使用 `--poke`）。
所有 DSL 解析/展开/序列化都复用既有唯一实现：
`tools/scenario_run.py`、`tools/l4_diff_run.py`、`tools/movie_ref/movie_sched.py`。
"""
from __future__ import annotations

import copy
import hashlib
import json
import subprocess
import sys
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parents[1]
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from contract import schema  # noqa: E402


def _input_file(scenario: dict, repo_root: Path) -> Path:
    inp = scenario.get("input") or {}
    path = repo_root / str(inp.get("file", ""))
    if not path.is_file():
        raise FileNotFoundError(f"输入文件不存在: {path}")
    return path


def _fixture_pokes(plan: dict) -> list[str]:
    pokes: list[str] = []
    for fx in plan.get("fixtures") or []:
        frame = int(fx["frame"])
        if frame < 1:
            raise ValueError(f"fixture 帧号必须 >= 1: {frame}")
        addr = int(str(fx["addr"]), 16)
        value = int(str(fx["value"]), 16)
        pokes.append(f"{frame}:0x{addr:04x}={value}")
    return pokes


def write_case_sched(
    scenario: dict, *, repo_root: Path, data_dir: Path, out_dir: Path
) -> tuple[Path, list[str], int]:
    """scenario_case → (sched 路径, --poke 参数列表, PLAN 帧数)。"""
    del data_dir
    import l4_diff_run
    import scenario_run

    path = _input_file(scenario, repo_root)
    plan = scenario_run.parse_scenario(path)
    frames = int(plan["frames"])
    joy, joy2 = scenario_run.expand_pads(plan)
    commands = scenario_run.expand_commands(plan)
    text = l4_diff_run.schedule_text(
        scenario["id"], frames, joy, [], snapshot=None, fixtures=None, joy2=joy2,
        commands=commands,
    )
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    sched = out_dir / "case.sched"
    sched.write_text(text, encoding="utf-8")
    return sched, _fixture_pokes(plan), frames


def _convert_fm2(src: Path, repo_root: Path, out_dir: Path) -> tuple[Path, list[dict]]:
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    dest = out_dir / f"{src.stem}.inputlog"
    argv = [
        sys.executable,
        str(repo_root / "tools" / "movie_import.py"),
        "convert",
        str(src),
        "-o",
        str(dest),
    ]
    res = subprocess.run(argv, cwd=repo_root, capture_output=True, text=True)
    if res.returncode != 0:
        raise ValueError(
            f"movie_import.py convert 失败 rc={res.returncode}: {res.stderr[-500:]}"
        )
    conversions = [
        {
            "tool": "tools/movie_import.py",
            "command": " ".join(
                ["python3", "tools/movie_import.py", "convert", str(src), "-o", str(dest)]
            ),
            "input_sha256": hashlib.sha256(src.read_bytes()).hexdigest(),
            "output_sha256": hashlib.sha256(dest.read_bytes()).hexdigest(),
        }
    ]
    return dest, conversions


def write_movie_sched(
    scenario: dict, *, repo_root: Path, data_dir: Path, out_dir: Path
) -> tuple[Path, str, int, list[dict]]:
    """movie_slice → (sched 路径, 输入原文件 sha, 总帧数, 转换链记录)。

    `.sched` 覆盖源帧 1..end_frame（含 start_frame 之前的输入前缀），
    joy/joy2 过滤掉整表输入里 end_frame 之后的条目（不补零）。
    """
    del data_dir
    import scenario_run
    from movie_ref import movie_sched

    path = _input_file(scenario, repo_root)
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    original_sha = hashlib.sha256(path.read_bytes()).hexdigest()
    inp = scenario.get("input") or {}
    end = inp.get("end_frame")
    if not isinstance(end, int) or isinstance(end, bool) or end < 1:
        raise ValueError(f"movie_slice end_frame 必须为正整数: {end!r}")
    conversions: list[dict] = []
    inputlog = path
    if path.suffix.lower() == ".fm2":
        inputlog, conversions = _convert_fm2(path, repo_root, out_dir)

    plan = movie_sched.build_plan(inputlog, end, scenario["id"])
    joy, joy2 = scenario_run.expand_pads(plan)
    commands = scenario_run.expand_commands(plan)
    joy = {f: b for f, b in joy.items() if 1 <= f <= end}
    joy2 = {f: b for f, b in joy2.items() if 1 <= f <= end}
    commands = {f: b for f, b in commands.items() if 1 <= f <= end}
    import l4_diff_run

    text = l4_diff_run.schedule_text(
        scenario["id"], end, joy, [], snapshot=None, fixtures=None, joy2=joy2,
        commands=commands,
    )
    sched = out_dir / "movie.sched"
    sched.write_text(text, encoding="utf-8")
    return sched, original_sha, end, conversions


def check_kernel_provisions(scenario: dict, kernel: str) -> None:
    """legacy 内核不支持 provisions；modern 由 --contract-scenarios 透传场景。"""
    provisions = scenario.get("provisions")
    if kernel != "modern" and isinstance(provisions, list) and provisions:
        raise ValueError(
            f"场景 {scenario.get('id')} 含 provisions，--kernel legacy 不支持，"
            "需使用 --kernel modern"
        )


def normalize_scenario_for_impl(
    scenario: dict, *, repo_root: Path, scenarios_path: Path, out_dir: Path
) -> Path:
    """写出 Rust 侧可读的最小规范化清单（scenario_case 补齐显式 1..N）。

    目标清单 `scenarios_path` 中同 id 场景被替换（不存在则追加）；只写
    `{"scenarios":[...]}`，路径为 `out_dir/scenarios.normalized.json`。
    """
    import scenario_run

    data = json.loads(Path(scenarios_path).read_text(encoding="utf-8"))
    items = list(data.get("scenarios") or [])
    entry = copy.deepcopy(scenario)
    inp = entry.setdefault("input", {})
    if inp.get("kind") == "scenario_case":
        if "start_frame" not in inp or "end_frame" not in inp:
            path = repo_root / str(inp.get("file", ""))
            frames = int(scenario_run.parse_scenario(path)["frames"])
            inp["start_frame"] = 1
            inp["end_frame"] = frames
    replaced = False
    for idx, item in enumerate(items):
        if isinstance(item, dict) and item.get("id") == entry.get("id"):
            items[idx] = entry
            replaced = True
            break
    if not replaced:
        items.append(entry)
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    dest = out_dir / "scenarios.normalized.json"
    dest.write_text(
        schema.canonical_json({"scenarios": items}) + "\n", encoding="utf-8"
    )
    return dest
