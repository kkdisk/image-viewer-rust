"""產生 0.10.0 濾鏡黃金樣本（規格 docs/SPEC_FILTER_PRESETS.md 第 6 節）。

以 PyQt6 版 v2.9.0 的 NumPy 實作（force_python 路徑）計算，只讀取該專案、不寫入。
組合案例依 D6：風格／快速修復段落由 PyQt6 版計算並四捨五入，之後白平衡與細部調整
改用本專案 0.9.1 的截斷語意（以 NumPy 重現 `crates/core-image/src/ops.rs`）。

用法（以 PyQt6 專案的 Python 環境執行）：
    <pyqt-root>/env/Scripts/python.exe scripts/gen_filter_golden.py --pyqt-root <pyqt-root>
"""

from __future__ import annotations

import argparse
import base64
import datetime as dt
import json
import subprocess
import sys
from pathlib import Path

import numpy as np

WIDTH, HEIGHT = 48, 36
STRENGTHS = (0, 40, 80, 100)
# Rust `StyleId` 名稱 → PyQt6 preset_id
STYLE_IDS = {
    "JapaneseAir": "japanese_air",
    "FujiFilm": "fuji_film",
    "CreamyCool": "creamy_cool",
    "WarmVintage": "warm_vintage",
    "CinematicTealOrange": "cinematic_teal_orange",
    "ChicBw": "chic_bw",
}
QUICK_CASES = {
    "auto_contrast": ("auto_contrast",),
    "auto_wb": ("auto_wb",),
    "auto_wb_contrast": ("auto_wb", "auto_contrast"),
    "auto_enhance": ("auto_enhance",),
}
COMBO_CASES = (
    dict(name="combo_teal_orange_wb_fine", style="CinematicTealOrange", strength=80, quick=(),
         temperature=30, tint=-20, brightness=1.1, contrast=1.2, saturation=0.9),
    dict(name="combo_enhance_vintage_cool_contrast", style="WarmVintage", strength=60,
         quick=("auto_enhance",), temperature=-40, tint=0, brightness=1.0, contrast=0.8,
         saturation=1.0),
    dict(name="combo_fuji_single_pass", style="FujiFilm", strength=100, quick=(),
         temperature=0, tint=15, brightness=0.9, contrast=1.0, saturation=1.3),
)


def test_image() -> np.ndarray:
    """與 Rust 測試 `golden_image()` 相同公式的 48×36 漸層 RGBA。"""
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    r = (x * 255) // 47
    g = (y * 255) // 35
    b = (((47 - x) * 3 + y * 5) * 255) // 316
    a = np.where((x + y) % 11 == 0, 0, 255 - (x * y) % 128)
    return np.stack([r, g, b, a], axis=-1).astype(np.uint8)


def legacy_white_balance(arr: np.ndarray, temp: int, tint: int, fp) -> None:
    if temp == 0 and tint == 0:
        return
    mult = fp._wb_multipliers(temp, tint)
    for ch in range(3):
        arr[:, :, ch] = np.clip(arr[:, :, ch].astype(np.float32) * mult[ch], 0, 255).astype(np.uint8)


def legacy_fine_tune(arr: np.ndarray, brightness: float, contrast: float, saturation: float) -> None:
    b32, c32, s32 = np.float32(brightness), np.float32(contrast), np.float32(saturation)
    if abs(b32 - 1) < 1e-4 and abs(c32 - 1) < 1e-4 and abs(s32 - 1) < 1e-4:
        return
    rgb = arr[:, :, :3].astype(np.float32)
    mean = np.float32(127.5)
    if abs(c32 - 1) >= 1e-4:
        p = arr[:, :, :3].astype(np.float64) * np.float64(b32)
        total = (0.299 * p[:, :, 0] + 0.587 * p[:, :, 1] + 0.114 * p[:, :, 2]).sum()
        mean = np.float32(total / float(WIDTH * HEIGHT))
    if abs(b32 - 1) >= 1e-4:
        rgb = rgb * b32
    if abs(c32 - 1) >= 1e-4:
        rgb = mean + (rgb - mean) * c32
    if abs(s32 - 1) >= 1e-4:
        l = np.float32(0.299) * rgb[:, :, 0] + np.float32(0.587) * rgb[:, :, 1] + np.float32(0.114) * rgb[:, :, 2]
        rgb = l[:, :, None] + (rgb - l[:, :, None]) * s32
    arr[:, :, :3] = np.clip(rgb, 0, 255).astype(np.uint8)


def b64(data: bytes) -> str:
    return base64.b64encode(data).decode("ascii")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--pyqt-root", required=True, type=Path, help="PyQt6 版 image-viewer 專案根目錄")
    parser.add_argument("--out", type=Path,
                        default=Path(__file__).resolve().parents[1] / "crates/core-image/tests/data/filter_golden_v1.json")
    args = parser.parse_args()

    sys.dont_write_bytecode = True  # 不在 PyQt6 專案留下 __pycache__
    sys.path.insert(0, str(args.pyqt_root.resolve()))
    from PIL import Image
    from image_viewer.core import filter_presets as fp

    commit = subprocess.run(["git", "-C", str(args.pyqt_root), "rev-parse", "HEAD"],
                            capture_output=True, text=True, check=True).stdout.strip()

    src = test_image()
    pil = Image.frombytes("RGBA", (WIDTH, HEIGHT), src.tobytes())

    def stage(quick: tuple[str, ...]):
        params = fp.AdjustmentParams(**{k: True for k in quick})
        return fp.compute_quick_fix_stage(pil, params)

    def pre_stage(quick_lut: bytes, quick_sat: float, style: str | None, strength: int) -> bytes:
        kwargs = {}
        if style is not None and strength > 0:
            preset = fp.STYLE_PRESET_MAP[STYLE_IDS[style]]
            kwargs = dict(style_lut=preset.lut_bytes, style_sat=preset.saturation,
                          shadow_tint=preset.shadow_tint, highlight_tint=preset.highlight_tint,
                          strength=strength / 100.0)
        return fp.apply_color_pipeline(pil, quick_lut=quick_lut, quick_sat=quick_sat,
                                       force_python=True, **kwargs).tobytes()

    cases = []
    for style in STYLE_IDS:
        for strength in STRENGTHS:
            cases.append(dict(name=f"style_{style}_{strength}", style=style, strength=strength, quick=[],
                              temperature=0, tint=0, brightness=1.0, contrast=1.0, saturation=1.0,
                              pixels=b64(pre_stage(fp.IDENTITY_RGB_LUT, 1.0, style, strength))))
    for name, quick in QUICK_CASES.items():
        lut, sat = stage(quick)
        cases.append(dict(name=f"quick_{name}", style=None, strength=0, quick=list(quick),
                          temperature=0, tint=0, brightness=1.0, contrast=1.0, saturation=1.0,
                          quick_lut=b64(lut), quick_saturation=sat,
                          pixels=b64(pre_stage(lut, sat, None, 0))))
    for combo in COMBO_CASES:
        lut, sat = stage(combo["quick"])
        arr = np.frombuffer(pre_stage(lut, sat, combo["style"], combo["strength"]),
                            dtype=np.uint8).reshape(HEIGHT, WIDTH, 4).copy()
        legacy_white_balance(arr, combo["temperature"], combo["tint"], fp)
        legacy_fine_tune(arr, combo["brightness"], combo["contrast"], combo["saturation"])
        cases.append({**combo, "quick": list(combo["quick"]), "pixels": b64(arr.tobytes())})

    doc = dict(
        version=1,
        generated=dt.date.today().isoformat(),
        source="image-viewer PyQt6 v2.9.0 image_viewer/core/filter_presets.py（NumPy 路徑）",
        source_commit=commit,
        note="組合案例的白平衡與細部調整採本專案 0.9.1 截斷語意（D6）",
        width=WIDTH,
        height=HEIGHT,
        cases=cases,
    )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"寫入 {len(cases)} 個案例 → {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
