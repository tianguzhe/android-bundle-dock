#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Synchronize BundleDock versions, tag the release, and push it to origin."""

import argparse
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
VERSION_PATTERN = re.compile(
    r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
    r"(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
)
BUMP_PARTS = ("major", "minor", "patch")
PACKAGE = Path("package.json")
NPM_LOCK = Path("package-lock.json")
TAURI_CONFIG = Path("src-tauri/tauri.conf.json")
CARGO = Path("src-tauri/Cargo.toml")
CARGO_LOCK = Path("src-tauri/Cargo.lock")
VERSION_FILES = (PACKAGE, NPM_LOCK, TAURI_CONFIG, CARGO, CARGO_LOCK)


def version_key(version):
    match = VERSION_PATTERN.fullmatch(version)
    if not match:
        raise ValueError(f"版本号无效：{version}。请输入 0.2.0 或 0.2.0-beta.1 这样的版本。")
    prerelease = match[4]
    identifiers = []
    for part in prerelease.split(".") if prerelease else []:
        if part.isdigit():
            if len(part) > 1 and part.startswith("0"):
                raise ValueError(f"预发布版本的数字标识不能含前导零：{version}")
            identifiers.append((0, int(part)))
        else:
            identifiers.append((1, part))
    return tuple(map(int, match.groups()[:3])), prerelease is None, tuple(identifiers)


def next_version(current, requested):
    if requested not in BUMP_PARTS:
        return requested.removeprefix("v")

    parts, stable, _ = version_key(current)
    index = BUMP_PARTS.index(requested)
    if not stable and all(part == 0 for part in parts[index + 1:]):
        return ".".join(map(str, parts))
    bumped = (*parts[:index], parts[index] + 1, *(0,) * (2 - index))
    return ".".join(map(str, bumped))


def git(*args, allowed=(0,)):
    result = subprocess.run(
        ["git", *args], cwd=ROOT, text=True, capture_output=True,
    )
    if result.returncode not in allowed:
        detail = result.stderr.strip() or result.stdout.strip()
        raise RuntimeError(f"git {' '.join(args)} 失败。\n{detail}")
    return result


def read_version_files():
    sources = {path: (ROOT / path).read_text(encoding="utf-8") for path in VERSION_FILES}
    documents = {path: json.loads(sources[path]) for path in (PACKAGE, NPM_LOCK, TAURI_CONFIG)}
    crate = tomllib.loads(sources[CARGO])["package"]
    lock_entries = tomllib.loads(sources[CARGO_LOCK])["package"]
    local_crate, = (
        package for package in lock_entries
        if package["name"] == crate["name"] and "source" not in package
    )
    versions = {
        **{str(path): document["version"] for path, document in documents.items()},
        "package-lock.json 根包": documents[NPM_LOCK]["packages"][""]["version"],
        str(CARGO): crate["version"],
        str(CARGO_LOCK): local_crate["version"],
    }
    current = versions[str(PACKAGE)]
    if any(version != current for version in versions.values()):
        details = ", ".join(f"{path}={version}" for path, version in versions.items())
        raise ValueError(f"版本文件不一致：{details}")
    version_key(current)
    return current, sources, documents, crate["name"]


def update_version_files(target, sources, documents, crate_name):
    for document in documents.values():
        document["version"] = target
    documents[NPM_LOCK]["packages"][""]["version"] = target
    updated = {
        path: json.dumps(document, ensure_ascii=False, indent=2) + "\n"
        for path, document in documents.items()
    }
    patterns = {
        CARGO: r'(?m)(^\[package\][ \t]*\n[^\[]*?^version[ \t]*=[ \t]*")[^"\n]+(")',
        CARGO_LOCK: rf'(?m)(^\[\[package\]\]\nname = "{re.escape(crate_name)}"\nversion = ")[^"\n]+(")(?!\nsource = )',
    }
    for path, pattern in patterns.items():
        updated[path], count = re.subn(pattern, rf"\g<1>{target}\g<2>", sources[path])
        if count != 1:
            raise ValueError(f"无法唯一定位 {path} 中的应用版本。")

    written = []
    try:
        for path, content in updated.items():
            written.append(path)
            (ROOT / path).write_text(content, encoding="utf-8")
        git("add", "--", *map(str, VERSION_FILES))
        git("commit", "-m", f"chore(release): v{target}", "--", *map(str, VERSION_FILES))
    except (OSError, RuntimeError):
        if written:
            git("restore", "--staged", "--worktree", "--", *map(str, written))
        raise


def prepare_release(requested, dry_run):
    if git("status", "--porcelain", "--untracked-files=normal").stdout:
        raise ValueError("工作区有未提交的改动，请先提交或暂存到 stash。")
    branch = git("branch", "--show-current").stdout.strip()
    if not branch:
        raise ValueError("请切换到分支后再发布。")

    current, sources, documents, crate_name = read_version_files()
    target = next_version(current, requested)
    if version_key(target) < version_key(current):
        raise ValueError(f"目标版本 {target} 低于当前版本 {current}。")
    tag = f"v{target}"
    tag_ref = f"refs/tags/{tag}"
    local_tag = git("show-ref", "--verify", "--quiet", tag_ref, allowed=(0, 1)).returncode == 0
    if local_tag:
        tagged_commit = git("rev-parse", f"{tag_ref}^{{commit}}").stdout
        if target != current or tagged_commit != git("rev-parse", "HEAD").stdout:
            raise ValueError(f"本地 tag {tag} 已指向另一个版本或提交。")

    print(f"{current} → {target}，发布 tag {tag}", flush=True)
    if dry_run:
        print(f"预览完成。推送目标为 origin 的 {branch} 分支和 {tag}。")
        return

    remote_tag = git("ls-remote", "--refs", "origin", tag_ref).stdout.strip()
    if remote_tag:
        if local_tag and remote_tag.split()[0] == git("rev-parse", tag_ref).stdout.strip():
            print(f"{tag} 已推送。")
            return
        raise ValueError(f"远程 tag {tag} 已存在。")

    if target != current:
        update_version_files(target, sources, documents, crate_name)
    if not local_tag:
        git("tag", "--annotate", tag, "--message", f"Release {tag}")
    try:
        git("push", "--atomic", "origin", f"HEAD:refs/heads/{branch}", f"{tag_ref}:{tag_ref}")
    except RuntimeError as error:
        raise RuntimeError(
            f"{error}\n本地 tag 已创建。解决 Git 错误后，请用同一个完整版本号 {target} 重试。"
        ) from error
    print(f"已推送 {tag}，GitHub Actions 将构建并发布安装包。")


def main():
    parser = argparse.ArgumentParser(description="同步版本号并推送发布 tag")
    parser.add_argument("version", nargs="?", help="目标版本号，或 major、minor、patch")
    parser.add_argument("--dry-run", action="store_true", help="预览本地版本和 tag")
    parser.add_argument("--verify-tag", metavar="TAG", help="验证发布 tag 与项目版本一致")
    args = parser.parse_args()

    try:
        if args.verify_tag is not None:
            if args.version or args.dry_run:
                parser.error("--verify-tag 必须单独使用")
            current, *_ = read_version_files()
            if args.verify_tag != f"v{current}":
                raise ValueError(f"tag {args.verify_tag} 与项目版本 {current} 不一致。")
        else:
            if args.version is None:
                parser.error("请指定版本号或递增类型")
            prepare_release(args.version, args.dry_run)
    except (OSError, ValueError, KeyError, RuntimeError) as error:
        print(f"发布失败：{error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
