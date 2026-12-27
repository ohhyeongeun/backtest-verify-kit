"""Optional Python-to-Rust accelerator bridge for `btverify-rs`."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

_REPO_ROOT = Path(__file__).resolve().parents[2]


def find_rust_binary() -> Path | None:
    """Locate the compiled `btverify-rs` binary if available."""
    for rel in ("rust/target/release/btverify-rs", "rust/target/debug/btverify-rs"):
        cand = _REPO_ROOT / rel
        if cand.is_file():
            return cand
    found = shutil.which("btverify-rs")
    return Path(found) if found else None


def is_rust_available() -> bool:
    return find_rust_binary() is not None


def check_prices_fast(
    csv_path: str | Path,
    max_jump: float = 0.5,
    max_gap_days: int = 10,
) -> str:
    """Run the native Rust CSV price validator when `btverify-rs` is built."""
    binary = find_rust_binary()
    if binary is None:
        raise FileNotFoundError(
            "btverify-rs binary not found; build it with `cargo build --release --manifest-path rust/Cargo.toml`"
        )
    proc = subprocess.run(
        [
            str(binary),
            str(csv_path),
            "--max-jump",
            str(max_jump),
            "--max-gap-days",
            str(max_gap_days),
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    return proc.stdout.strip()
