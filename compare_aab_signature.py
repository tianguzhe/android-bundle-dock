#!/usr/bin/env python3
"""Verify an AAB's signatures and compare the signer certificates with a keystore."""

import argparse
from dataclasses import dataclass
from getpass import getpass
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from typing import Optional


PASSWORD_ENV = "AABTOOLS_STOREPASS"
JAVA_OPTIONS = ("-J-Duser.language=en", "-J-Duser.country=US", "-J-Dfile.encoding=UTF-8")


@dataclass
class Certificate:
    fingerprint: str
    subject: str
    public_key: str


@dataclass
class KeystoreEntry:
    alias: str
    kind: str
    certificate: Optional[Certificate]


def run_jdk_tool(name, *args, env=None):
    java_home = os.environ.get("JAVA_HOME")
    tool = shutil.which(name, path=str(Path(java_home) / "bin")) if java_home else None
    tool = tool or shutil.which(name)
    if not tool:
        raise ValueError(f"找不到 {name}。请安装 JDK，并设置 JAVA_HOME 或 PATH。")

    result = subprocess.run(
        [tool, *JAVA_OPTIONS, *map(str, args)],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        env=env,
    )
    if result.returncode != 0:
        detail = result.stderr.strip() or result.stdout.strip()
        raise ValueError(f"{name} 执行失败（退出码 {result.returncode}）。\n{detail}")
    return result.stdout


def read_certificate(section):
    # Only the leaf identifies the signer. Later certificates belong to its chain.
    leaf = re.split(r"(?m)^Certificate(?: #2:|\[2\]:)", section, maxsplit=1)[0]
    fingerprint = re.search(
        r"(?im)^[ \t]*SHA-?256:[ \t]*((?:[0-9a-f]{2}:){31}[0-9a-f]{2})[ \t]*$", leaf
    )
    if not fingerprint:
        raise ValueError("无法读取证书的 SHA-256 指纹。")
    subject = re.search(r"(?m)^Owner: (.+)$", leaf)
    public_key = re.search(r"(?m)^Subject Public Key Algorithm: (.+)$", leaf)
    return Certificate(
        fingerprint[1].upper(),
        subject[1] if subject else "",
        public_key[1] if public_key else "",
    )


def read_aab_signers(aab):
    verification = run_jdk_tool("jarsigner", "-verify", aab)
    if "jar verified." not in verification.splitlines():
        raise ValueError(f"AAB 签名验证失败。\n{verification.strip()}")
    if "This jar contains unsigned entries" in verification:
        raise ValueError("AAB 含有未签名的条目，无法验证整个文件的签名。")

    output = run_jdk_tool("keytool", "-printcert", "-jarfile", aab)
    sections = re.split(r"(?m)^Signer #\d+:[ \t]*$", output)[1:]
    if not sections:
        raise ValueError("无法读取 AAB 的签名证书。")
    return [read_certificate(section) for section in sections]


def read_keystore(keystore):
    env = os.environ.copy()
    if PASSWORD_ENV not in env:
        env[PASSWORD_ENV] = getpass("密钥库密码：")
    output = run_jdk_tool(
        "keytool", "-list", "-v", "-keystore", keystore,
        "-storepass:env", PASSWORD_ENV, env=env,
    )

    headers = list(re.finditer(r"(?m)^Alias name: (.*)$", output))
    count = re.search(r"(?m)^Your keystore contains (\d+) entr(?:y|ies)$", output)
    if not count or len(headers) != int(count[1]):
        raise ValueError("无法完整读取密钥库的 alias。")

    entries = []
    for index, header in enumerate(headers):
        end = headers[index + 1].start() if index + 1 < len(headers) else len(output)
        section = output[header.end():end]
        kind = re.search(r"(?m)^Entry type: (.+)$", section)
        if not kind:
            raise ValueError(f"无法读取 alias {header[1]!r} 的条目类型。")
        certificate = None if kind[1] == "SecretKeyEntry" else read_certificate(section)
        entries.append(KeystoreEntry(header[1], kind[1], certificate))
    return entries


def print_certificate(certificate):
    print(f"    SHA-256  {certificate.fingerprint}")
    if certificate.subject:
        print(f"    证书主体  {certificate.subject}")
    if certificate.public_key:
        print(f"    公钥算法  {certificate.public_key}")


def compare(keystore, aab):
    signers = read_aab_signers(aab)
    entries = read_keystore(keystore)

    print(f"\n密钥库  {keystore}")
    for entry in entries:
        print(f"  alias {entry.alias!r} ({entry.kind})")
        if entry.certificate:
            print_certificate(entry.certificate)

    print(f"\nAAB  {aab}")
    matched = 0
    for number, signer in enumerate(signers, start=1):
        print(f"  签名者 {number}")
        print_certificate(signer)
        matches = [
            f"{entry.alias!r} ({entry.kind})"
            for entry in entries
            if entry.certificate and entry.certificate.fingerprint == signer.fingerprint
        ]
        if matches:
            matched += 1
            print(f"    匹配  {', '.join(matches)}")
        else:
            print("    无匹配证书")

    print(f"\n结果  {matched}/{len(signers)} 个 AAB 签名者在密钥库中有相同证书。")
    return 0 if matched == len(signers) else 1


def main():
    parser = argparse.ArgumentParser(
        description="验证 AAB 签名，并与 JKS 或 PKCS12 密钥库中的证书比较。",
        epilog=f"默认交互输入密钥库密码，也可通过环境变量 {PASSWORD_ENV} 提供。",
    )
    parser.add_argument("keystore", type=Path, help="密钥库文件路径")
    parser.add_argument("aab", type=Path, help="AAB 文件路径")
    args = parser.parse_args()

    try:
        paths = [path.expanduser().resolve(strict=True) for path in (args.keystore, args.aab)]
        for path in paths:
            if not path.is_file():
                raise ValueError(f"路径必须是文件。\n{path}")
        keystore, aab = paths
        return compare(keystore, aab)
    except (OSError, ValueError) as error:
        print(f"错误  {error}", file=sys.stderr)
        return 2
    except EOFError:
        print(f"无法读取密码。可在终端中重试或设置 {PASSWORD_ENV}。", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        print("\n已取消。", file=sys.stderr)
        return 130


if __name__ == "__main__":
    sys.exit(main())
