#!/usr/bin/env -S uv run --script
"""Create and publish a BundleDock release.

Examples:

    uv run scripts/release.py 0.2.0
    uv run scripts/release.py patch
    uv run scripts/release.py 0.2.0 --dry-run
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path


VERSION_PATTERN = re.compile(
    r"^(?P<major>0|[1-9]\d*)\."
    r"(?P<minor>0|[1-9]\d*)\."
    r"(?P<patch>0|[1-9]\d*)"
    r"(?P<prerelease>-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
    r"(?P<build>\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
)

VERSION_FILES = (
    Path("package.json"),
    Path("package-lock.json"),
    Path("src-tauri/Cargo.toml"),
    Path("src-tauri/Cargo.lock"),
    Path("src-tauri/tauri.conf.json"),
)


@dataclass(frozen=True, order=True)
class Version:
    major: int
    minor: int
    patch: int
    prerelease: str = ""
    build: str = ""

    @classmethod
    def parse(cls, value: str) -> "Version":
        normalized = value.strip()
        if normalized.startswith("v"):
            normalized = normalized[1:]
        match = VERSION_PATTERN.fullmatch(normalized)
        if match is None:
            raise ValueError(f"版本号格式无效：{value}。需要类似 0.2.0 或 0.2.0-beta.1")
        return cls(
            major=int(match.group("major")),
            minor=int(match.group("minor")),
            patch=int(match.group("patch")),
            prerelease=match.group("prerelease") or "",
            build=match.group("build") or "",
        )

    def __str__(self) -> str:
        return f"{self.major}.{self.minor}.{self.patch}{self.prerelease}{self.build}"

    def bump(self, part: str) -> "Version":
        if part == "major":
            return Version(self.major + 1, 0, 0)
        if part == "minor":
            return Version(self.major, self.minor + 1, 0)
        if part == "patch":
            return Version(self.major, self.minor, self.patch + 1)
        raise ValueError(f"不支持的递增类型：{part}")


def repository_root() -> Path:
    root = Path(__file__).resolve().parent.parent
    if not (root / ".git").exists():
        raise RuntimeError(f"找不到 Git 仓库：{root}")
    return root


def run_git(root: Path, *args: str, capture: bool = True) -> str:
    result = subprocess.run(
        ["git", *args],
        cwd=root,
        check=False,
        text=True,
        capture_output=capture,
    )
    if result.returncode != 0:
        output = result.stderr or result.stdout or ""
        detail = output.strip() or f"退出码 {result.returncode}"
        raise RuntimeError(f"Git 命令失败：git {' '.join(args)}\n{detail}")
    return result.stdout.strip() if capture else ""


def read_version(root: Path, path: Path) -> str:
    text = (root / path).read_text(encoding="utf-8")
    if path.name == "Cargo.toml":
        match = re.search(r"(?m)^\[package\]\s*$[\s\S]*?^version\s*=\s*\"([^\"]+)\"", text)
    elif path.name == "Cargo.lock":
        match = re.search(
            r'(?ms)^\[\[package\]\]\nname = "bundledock"\nversion = "([^"]+)"',
            text,
        )
    elif path.name == "package-lock.json":
        match = re.search(
            r'"name"\s*:\s*"bundledock"\s*,\s*"version"\s*:\s*"([^"]+)"',
            text,
        )
    else:
        match = re.search(r'"version"\s*:\s*"([^"]+)"', text)
    if match is None:
        raise RuntimeError(f"无法从 {path} 读取版本号")
    return match.group(1)


def verify_versions(root: Path) -> Version:
    versions = {path: read_version(root, path) for path in VERSION_FILES}
    if len(set(versions.values())) != 1:
        details = ", ".join(f"{path}={value}" for path, value in versions.items())
        raise RuntimeError(f"版本文件不一致：{details}")
    try:
        return Version.parse(next(iter(versions.values())))
    except ValueError as error:
        raise RuntimeError(str(error)) from error


def replace_once(text: str, pattern: str, version: str, path: Path) -> str:
    updated, count = re.subn(pattern, lambda match: f"{match.group(1)}{version}{match.group(2)}", text, count=1)
    if count != 1:
        raise RuntimeError(f"无法更新 {path} 中的版本号")
    return updated


def update_version_files(root: Path, version: str) -> None:
    replacements = {
        Path("package.json"): r'("version"\s*:\s*")[^"]+(\")',
        Path("package-lock.json"): r'("name"\s*:\s*"bundledock"\s*,\s*"version"\s*:\s*")[^"]+(\")',
        Path("src-tauri/Cargo.toml"): r'(?ms)(^\[package\]\s*$[\s\S]*?^version\s*=\s*")[^"]+(\")',
        Path("src-tauri/Cargo.lock"): r'(?ms)(^\[\[package\]\]\nname = "bundledock"\nversion = ")[^"]+(\")',
        Path("src-tauri/tauri.conf.json"): r'("version"\s*:\s*")[^"]+(\")',
    }
    for path, pattern in replacements.items():
        file_path = root / path
        text = file_path.read_text(encoding="utf-8")
        updated = replace_once(text, pattern, version, path)
        if updated != text:
            file_path.write_text(updated, encoding="utf-8")


def ensure_clean_worktree(root: Path) -> None:
    status = run_git(root, "status", "--porcelain")
    if status:
        raise RuntimeError("工作区存在未提交修改，请先提交或暂存后再发布。")
    branch = run_git(root, "branch", "--show-current")
    if not branch:
        raise RuntimeError("当前处于 detached HEAD，无法安全发布。")


def ensure_tag_available(root: Path, tag: str, dry_run: bool) -> None:
    local = subprocess.run(
        ["git", "rev-parse", "--verify", f"refs/tags/{tag}"],
        cwd=root,
        check=False,
        capture_output=True,
        text=True,
    )
    if local.returncode == 0:
        raise RuntimeError(f"本地 tag 已存在：{tag}")
    if dry_run:
        return
    remote = subprocess.run(
        ["git", "ls-remote", "--exit-code", "--tags", "origin", f"refs/tags/{tag}"],
        cwd=root,
        check=False,
        capture_output=True,
        text=True,
    )
    if remote.returncode == 0:
        raise RuntimeError(f"远程 tag 已存在：{tag}")
    if remote.returncode != 2:
        detail = (remote.stderr or remote.stdout).strip()
        raise RuntimeError(f"无法检查远程 tag {tag}，请确认网络和 origin 配置。\n{detail}")


def parse_target(current: Version, value: str) -> Version:
    if value in {"major", "minor", "patch"}:
        return current.bump(value)
    try:
        return Version.parse(value)
    except ValueError as error:
        raise RuntimeError(str(error)) from error


def commit_version_change(root: Path, version: Version) -> bool:
    changed = subprocess.run(
        ["git", "diff", "--quiet", "--", *map(str, VERSION_FILES)],
        cwd=root,
        check=False,
    ).returncode != 0
    if not changed:
        return False
    run_git(root, "add", "--", *map(str, VERSION_FILES))
    run_git(root, "commit", "-m", f"chore(release): v{version}")
    return True


def publish(root: Path, tag: str, branch: str) -> None:
    run_git(root, "tag", "--annotate", tag, "--message", f"Release {tag}")
    run_git(root, "push", "origin", f"HEAD:{branch}", capture=False)
    run_git(root, "push", "origin", tag, capture=False)


def main() -> int:
    parser = argparse.ArgumentParser(description="更新版本、创建 tag 并推送 GitHub")
    parser.add_argument("version", help="目标版本，例如 0.2.0，或 major、minor、patch")
    parser.add_argument("--dry-run", action="store_true", help="只检查并显示动作，不修改文件或 Git")
    args = parser.parse_args()

    try:
        root = repository_root()
        ensure_clean_worktree(root)
        current = verify_versions(root)
        target = parse_target(current, args.version)
        if target < current:
            raise RuntimeError(f"目标版本 {target} 不能低于当前版本 {current}")
        tag = f"v{target}"
        ensure_tag_available(root, tag, args.dry_run)

        print(f"当前版本：{current}")
        print(f"目标版本：{target}")
        print(f"发布 tag：{tag}")
        if args.dry_run:
            print("预览完成，未修改文件或 Git。")
            return 0

        branch = run_git(root, "branch", "--show-current")
        committed = False
        if target > current:
            update_version_files(root, str(target))
            committed = commit_version_change(root, target)
            if not committed:
                raise RuntimeError("版本文件没有变化，无法创建版本提交。")
        publish(root, tag, branch)
        if committed:
            print(f"已提交版本变更并发布 {tag}。")
        else:
            print(f"当前版本已经是 {target}，已将当前提交发布为 {tag}。")
        return 0
    except (OSError, RuntimeError) as error:
        print(f"发布失败：{error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
