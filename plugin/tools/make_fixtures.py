"""試験用の文書（plugin/routecraft/tests/*.sc）を作り直す。

ビルド済みの plugin/dist/routecraft.zip を一時フォルダにインストールし、solidcraft-cli で
形状を作ってから試作プラグインの操作を実行し、.sc に保存する。利用者自身の SolidCraft の
プラグインフォルダと承認は使わない。断面は合成した図形（30×30の正方形と、中心に穴を
開けた正方形）で、市販品のデータは含まない。

使い方（plugin フォルダで）:  python tools/make_fixtures.py
"""
import json
import pathlib
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent.parent
TESTS = HERE / "routecraft" / "tests"
ZIP = HERE / "dist" / "routecraft.zip"

GEOMETRY = [
    {"command": "sketch.create", "params": {"plane": "XY", "name": "RC-Sec-S"}},
    {"command": "sketch.rectangle.two_point", "params": {"p0": [-15, -15], "p1": [15, 15]}},
    {"command": "sketch.finish", "params": {}},
    {"command": "sketch.create", "params": {"plane": "XY", "name": "RC-Sec-D"}},
    {"command": "sketch.rectangle.two_point", "params": {"p0": [-15, -15], "p1": [15, 15]}},
    {"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": 3.5}},
    {"command": "sketch.finish", "params": {}},
    {"command": "sketch.create3d", "params": {"name": "Path"}},
    # w1, w2: 留め切りのL字　w3: T字の梁　w4: T字の支柱
    {"command": "sketch.line3d", "params": {"points": [[0, 0, 0], [200, 0, 0], [200, 0, 150]]}},
    {"command": "sketch.line3d", "params": {"points": [[0, 100, 60], [200, 100, 60]]}},
    {"command": "sketch.line3d", "params": {"points": [[100, 100, 0], [100, 100, 45]]}},
    {"command": "sketch.finish", "params": {}},
]


def cli(work, *args):
    cmd = ["solidcraft-cli", "--plugins-dir", str(work / "plugins"), "--keep-plugin-approvals", *args]
    out = subprocess.run(cmd, cwd=work, capture_output=True, text=True, encoding="utf-8")
    if out.returncode != 0:
        sys.exit(f"失敗: {' '.join(args)}\n{out.stderr}")
    return out.stdout


def main():
    if not ZIP.exists():
        sys.exit("先に build.ps1 で dist/routecraft.zip を作ってください")
    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        (work / "plugins").mkdir()
        cli(work, "exec", "plugin.install", json.dumps({"path": str(ZIP), "approve": {"command_groups": []}}))
        folder = work / "plugins" / "routecraft"
        approval = json.loads(cli(work, "exec", "plugin.inspect", json.dumps({"path": str(folder)})))["approval"]

        def plugin(entry, params):
            return {"command": "plugin.run",
                    "params": {"path": str(folder), "approval": approval, "entry": entry, "params": params}}

        register = plugin("register-section",
                          {"name": "30角", "simplified_sketch": "RC-Sec-S", "detailed_sketch": "RC-Sec-D"})
        members = [
            plugin("create-member", {"section": "30角", "path_sketch": "Path", "lines": "w1,w2", "corner": "mitre"}),
            plugin("create-member", {"section": "30角", "path_sketch": "Path", "lines": "w3"}),
            plugin("create-member", {"section": "30角", "path_sketch": "Path", "lines": "w4"}),
        ]
        variants = {
            "t-base": [],
            "t-section": [register],
            "t-members": [register, *members],
            # RouteCraftを通さずに断面スケッチを変えた状態（状態不一致）
            "t-mismatch": [register, *members,
                           {"command": "timeline.edit", "params": {"feature": "RC-g3", "set": {"profile.sketch": 2}}}],
            # 部材のフィーチャーを消した状態（参照切れ）
            "t-deleted": [register, *members, {"command": "timeline.delete", "params": {"feature": "RC-g2"}}],
            # 標準の「メッシュの挿入」で合成STLを2つ入れた状態（メッシュからの取り込み用）
            "t-mesh": [{"command": "file.insert_mesh", "params": {"path": str(TESTS / "stl" / f)}}
                       for f in ("ring-offset.stl", "ring-end-machined.stl")],
        }
        for name, steps in variants.items():
            target = work / f"{name}.sc"
            script = work / f"{name}.json"
            script.write_text(json.dumps({"commands": GEOMETRY + steps + [
                {"command": "file.save_as", "params": {"path": str(target)}}]}), encoding="utf-8")
            cli(work, "run", str(script))
            (TESTS / f"{name}.sc").write_bytes(target.read_bytes())
            print("作成:", TESTS / f"{name}.sc")


if __name__ == "__main__":
    main()
