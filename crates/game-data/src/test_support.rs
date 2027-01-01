//! 测试装配辅助：经外部 `pack-tool` 把 NES 资产转换为 dev 内容包并缓存。
//!
//! 这里不统计规则/门禁判定权，只做测试夹具准备。依赖方向保持
//! `game-data` ← `pack-tool`：`game-core`/`game-app`/`game-contract`/`game-pc`
//! 不依赖 `pack-tool`，只通过 `test-support` feature 取缓存产物的路径。
//!
//! 产物缓存在 `<workspace>/target/test-content/dev/`（不入库），由目录锁串行
//! 构建，避免多个测试进程重复 5s 转换。

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const LOCK_TIMEOUT: Duration = Duration::from_secs(180);
const FINGERPRINT_FILE: &str = ".fingerprint";

fn workspace_root() -> PathBuf {
    // `cargo test` runs test binaries with the package directory as cwd. Prefer the
    // checkout that is actually being executed over the compile-time manifest path:
    // build artifacts can be reused across checkout paths, and then the embedded
    // `CARGO_MANIFEST_DIR` would point at another checkout's (stale) test content.
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("Cargo.toml").is_file()
                && ancestor.join("crates").is_dir()
                && ancestor.join("data").join("content").is_dir()
            {
                return ancestor.to_path_buf();
            }
        }
    }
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
        let _ = fs::remove_file(self.0.join("owner"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(target_os = "linux")]
fn owner_exited(pid: u32) -> bool {
    !Path::new("/proc").join(pid.to_string()).exists()
}

#[cfg(not(target_os = "linux"))]
fn owner_exited(_pid: u32) -> bool {
    false
}

fn acquire_lock(path: &Path) -> Result<DirLock, String> {
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match fs::create_dir(path) {
            Ok(()) => {
                let _ = fs::write(path.join("owner"), std::process::id().to_string());
                return Ok(DirLock(path.to_path_buf()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // 锁目录残留且持有进程已退出时回收，避免异常退出后固定等待到超时。
                // 无 owner（acquire 写入前崩溃）时仅在目录超过锁超时后回收；
                // 非 Linux 平台无法用 /proc 判断存活，只能等待超时。
                let owner = fs::read_to_string(path.join("owner"))
                    .ok()
                    .and_then(|pid| pid.trim().parse::<u32>().ok());
                let stale = match owner {
                    Some(pid) => owner_exited(pid),
                    None => fs::metadata(path)
                        .ok()
                        .and_then(|metadata| metadata.modified().ok())
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|age| age > LOCK_TIMEOUT),
                };
                if stale {
                    let _ = fs::remove_dir_all(path);
                    continue;
                }
                if Instant::now() >= deadline {
                    let owner_text = owner.map(|pid| pid.to_string()).unwrap_or_else(|| "未知".to_string());
                    return Err(format!(
                        "等待测试内容包缓存锁超时：{}（owner={owner_text}）",
                        path.display()
                    ));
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
        .arg("--offline")
        .arg("--locked")
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .args(["-p", "pack-tool", "--"])
        .args(args);
    cmd
}

fn hash_file(hasher: &mut DefaultHasher, root: &Path, path: &Path) -> Result<(), String> {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy().hash(hasher);
    let bytes = fs::read(path).map_err(|e| format!("读取测试内容包输入失败 {}：{e}", path.display()))?;
    bytes.hash(hasher);
    Ok(())
}

fn hash_tree(hasher: &mut DefaultHasher, root: &Path, dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).map_err(|e| format!("遍历测试内容包输入失败 {}：{e}", current.display()))?
        {
            let entry = entry.map_err(|e| format!("遍历测试内容包输入失败 {}：{e}", current.display()))?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                entries.push(path);
            }
        }
    }
    entries.sort();
    for path in entries {
        hash_file(hasher, root, &path)?;
    }
    Ok(())
}

/// 对影响测试内容包产物的输入做内容指纹（源内容、转换器/数据源/内容格式源码、ROM、锁定依赖）。
fn cache_fingerprint(root: &Path) -> Result<String, String> {
    let mut hasher = DefaultHasher::new();
    let mut files = vec![
        root.join("Cargo.toml"),
        root.join("Cargo.lock"),
        root.join("crates/game-data/Cargo.toml"),
        root.join("crates/game-core/Cargo.toml"),
        root.join("crates/pack-tool/Cargo.toml"),
        root.join("rom/Metroid (USA).nes"),
    ];
    files.sort();
    for path in &files {
        if path.is_file() {
            hash_file(&mut hasher, root, path)?;
        }
    }
    for dir in [
        "data/content",
        "crates/pack-tool/src",
        "crates/game-data/src",
        "crates/game-core/src",
    ] {
        hash_tree(&mut hasher, root, &root.join(dir))?;
    }
    Ok(format!("{:016x}", hasher.finish()))
}

/// 返回缓存中的 dev 内容包目录（含 `content.json`），必要时现场生成。
///
/// 需要 `rom/Metroid (USA).nes`。同一 workspace 的测试进程共享缓存与目录锁；
/// 内容源/转换器/ROM/锁定依赖变化会使缓存指纹失效并自动重建。
pub fn ensure_test_content_bundle() -> Result<PathBuf, String> {
    let root = workspace_root();
    let cache = root.join("target").join("test-content");
    let bundle = cache.join("dev");
    let fingerprint = cache_fingerprint(&root)?;
    let fingerprint_path = cache.join(FINGERPRINT_FILE);
    let cache_fresh = || {
        bundle.join("content.json").is_file()
            && fs::read_to_string(&fingerprint_path).is_ok_and(|stored| stored == fingerprint)
    };
    if cache_fresh() {
        return Ok(bundle);
    }

    fs::create_dir_all(&cache).map_err(|e| format!("创建测试内容包缓存目录失败 {}：{e}", cache.display()))?;
    let _lock = acquire_lock(&cache.join(".lock"))?;
    if cache_fresh() {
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
        fs::write(&fingerprint_path, &fingerprint)
            .map_err(|e| format!("写入测试内容包缓存指纹失败 {}：{e}", fingerprint_path.display()))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    result?;
    Ok(bundle)
}
