//! 测试装配辅助：经外部 `pack-tool` 把 NES 资产转换为 dev 内容包并缓存。
//!
//! 这里不统计规则/门禁判定权，只做测试夹具准备。依赖方向保持
//! `game-data` ← `pack-tool`：`game-core`/`game-app`/`game-contract`/`game-pc`
//! 不依赖 `pack-tool`，只通过 `test-support` feature 取缓存产物的路径。
//!
//! 产物缓存在 `<workspace>/target/test-content/dev/`（不入库），由目录锁串行
//! 构建，避免多个测试进程重复 5s 转换。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const LOCK_TIMEOUT: Duration = Duration::from_secs(180);

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/<pkg> 应有 workspace 根两级")
        .to_path_buf()
}

fn run(mut cmd: Command, what: &str) -> Result<(), String> {
    let output = cmd.output().map_err(|e| format!("{what} 启动失败：{e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{what} 失败（{:?}）\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

struct DirLock(PathBuf);

impl Drop for DirLock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn acquire_lock(path: &Path) -> Result<DirLock, String> {
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match fs::create_dir(path) {
            Ok(()) => return Ok(DirLock(path.to_path_buf())),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if Instant::now() >= deadline {
                    return Err(format!("等待测试内容包缓存锁超时：{}", path.display()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("创建测试内容包缓存锁失败 {}：{e}", path.display())),
        }
    }
}

fn pack_tool_cmd(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root)
        .arg("run")
        .arg("-q")
        .arg("--locked")
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .args(["-p", "pack-tool", "--"])
        .args(args);
    cmd
}

/// 返回缓存中的 dev 内容包目录（含 `content.json`），必要时现场生成。
///
/// 需要 `rom/Metroid (USA).nes`。同一 workspace 的测试进程共享缓存与目录锁。
pub fn ensure_test_content_bundle() -> Result<PathBuf, String> {
    let root = workspace_root();
    let cache = root.join("target").join("test-content");
    let bundle = cache.join("dev");
    if bundle.join("content.json").is_file() {
        return Ok(bundle);
    }

    fs::create_dir_all(&cache).map_err(|e| format!("创建测试内容包缓存目录失败 {}：{e}", cache.display()))?;
    let _lock = acquire_lock(&cache.join(".lock"))?;
    if bundle.join("content.json").is_file() {
        return Ok(bundle);
    }

    let rom = root.join("rom").join("Metroid (USA).nes");
    if !rom.is_file() {
        return Err(format!(
            "缺少测试用 ROM：{}（请按 AGENTS.md 放置 BYO-ROM 后重跑）",
            rom.display()
        ));
    }
    let tmp = cache.join(format!(".build-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("创建测试内容包临时目录失败 {}：{e}", tmp.display()))?;

    let result = (|| {
        let seed_dir = tmp.join("seed");
        let out_root = tmp.join("build");
        let out = out_root.join("dev");
        let rom_str = rom.to_str().ok_or("ROM 路径不是 UTF-8")?;
        let seed_dir_str = seed_dir.to_str().ok_or("seed 目录路径不是 UTF-8")?;
        let seed_file = seed_dir.join("content.json");
        let seed_file_str = seed_file.to_str().ok_or("seed 文件路径不是 UTF-8")?;
        let out_str = out_root.to_str().ok_or("输出路径不是 UTF-8")?;
        let content_str = root.join("data").join("content");
        let content_str = content_str.to_str().ok_or("data/content 路径不是 UTF-8")?;

        let imp = pack_tool_cmd(
            &root,
            &["import-nes", "--out", seed_dir_str, "--rom", rom_str, "--force"],
        );
        run(imp, "pack-tool import-nes")?;

        let mut build = pack_tool_cmd(
            &root,
            &[
                "build",
                "--profile",
                "dev",
                "--content",
                content_str,
                "--seed",
                seed_file_str,
                "--rom",
                rom_str,
                "--out",
                out_str,
                "--force",
            ],
        );
        run(build, "pack-tool build")?;
        if !out.join("content.json").is_file() {
            return Err(format!("pack-tool build 未生成内容包：{}", out.display()));
        }
        if bundle.exists() {
            fs::remove_dir_all(&bundle).map_err(|e| format!("清理旧内容包缓存失败 {}：{e}", bundle.display()))?;
        }
        fs::rename(&out, &bundle).map_err(|e| format!("发布测试内容包缓存失败 {}：{e}", bundle.display()))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    result?;
    Ok(bundle)
}
