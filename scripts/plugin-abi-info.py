#!/usr/bin/env python3
import argparse
import json
import pathlib
import re
import tomllib


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    parser.add_argument("--target-dir", default="target")
    args = parser.parse_args()

    root = pathlib.Path(__file__).resolve().parent.parent
    app = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8-sig"))
    target_dir = pathlib.Path(args.target_dir)
    if not target_dir.is_absolute():
        target_dir = root / target_dir
    target_build_dir = target_dir / args.target / "release" / "build" / "wiremann-plugin-api"
    build_dir = (
        target_build_dir
        if target_build_dir.is_dir()
        else target_dir / "release" / "build" / "wiremann-plugin-api"
    )
    records = []
    for path in build_dir.glob("*/out/plugin_build_info.rs"):
        source = path.read_text()
        fields = {}
        for field in ("API_VERSION", "ABI_REVISION", "BUILD_HASH", "TARGET_TRIPLE", "RUSTC_VERSION", "GPUI_BUILD_ID"):
            match = re.search(rf"pub const {field}: [^=]+ = (.+);", source)
            if not match:
                raise SystemExit(f"missing {field} in {path}")
            value = match.group(1)
            fields[field] = int(value, 0) if field in ("API_VERSION", "ABI_REVISION") else value
        if fields["GPUI_BUILD_ID"].endswith("features=default\""):
            records.append((path.stat().st_mtime_ns, fields))

    if not records:
        raise SystemExit(f"no plugin ABI build metadata found under {build_dir}")
    record = max(records, key=lambda item: item[0])[1]
    target = record["TARGET_TRIPLE"].strip('"')
    if target != args.target:
        raise SystemExit(f"requested target {args.target}, build metadata reports {target}")
    version = app["package"]["version"]
    major = int(version.split(".", 1)[0])
    print(json.dumps({
        "wiremann_version": version,
        "wiremann_major": major,
        "api_version": record["API_VERSION"],
        "abi_revision": record["ABI_REVISION"],
        "build_hash": record["BUILD_HASH"],
        "target": target,
        "rustc_version": record["RUSTC_VERSION"].strip('"'),
        "rust_toolchain": record["RUSTC_VERSION"].strip('"').split()[1],
        "gpui_build_id": record["GPUI_BUILD_ID"].strip('"'),
    }, indent=2))


if __name__ == "__main__":
    main()
