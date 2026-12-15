"""試験用の合成STL（plugin/routecraft/tests/stl/）を作る。

断面は「30×30の正方形から中心の10×10を抜いた角パイプ」で、断面積は800 mm²。
各辺の中点にも頂点を置き、一直線上の余分な頂点を除く処理（手順8）も試す。市販品の形状は使わない。

使い方（plugin フォルダで）:  python tools/make_stl.py
"""
import pathlib
import struct

OUT = pathlib.Path(__file__).resolve().parent.parent / "routecraft" / "tests" / "stl"


def square(half):
    """反時計回り、角と辺の中点の8点。"""
    h = half
    return [(-h, -h), (0, -h), (h, -h), (h, 0), (h, h), (0, h), (-h, h), (-h, 0)]


def ring_mesh(length=50.0, dx=0.0, dy=0.0, split_walls=False, drop_wall=False):
    outer = [(x + dx, y + dy) for x, y in square(15)]
    inner = [(x + dx, y + dy) for x, y in square(5)]
    z0, z1 = -length, 0.0
    tris = []
    n = len(outer)
    for i in range(n):
        o0, o1, h0, h1 = outer[i], outer[(i + 1) % n], inner[i], inner[(i + 1) % n]
        # 上端（法線+Z、反時計回り）と下端（法線−Z）
        tris += [((*o0, z1), (*o1, z1), (*h1, z1)), ((*o0, z1), (*h1, z1), (*h0, z1))]
        tris += [((*o0, z0), (*h1, z0), (*o1, z0)), ((*o0, z0), (*h0, z0), (*h1, z0))]

    def wall(a, b):
        levels = [z0, (z0 + z1) / 2, z1] if split_walls else [z0, z1]
        out = []
        for lo, hi in zip(levels, levels[1:]):
            out += [((*a, lo), (*b, lo), (*b, hi)), ((*a, lo), (*b, hi), (*a, hi))]
        return out

    for i in range(n):
        if drop_wall and i == 0:
            continue
        tris += wall(outer[i], outer[(i + 1) % n])
        # 穴の側面は逆向きにたどって、外向き（穴の側）を法線にする
        tris += wall(inner[(i + 1) % n], inner[i])
    return tris


def write_binary(path, tris):
    with open(path, "wb") as f:
        f.write(b"RouteCraft synthetic test".ljust(80, b" "))
        f.write(struct.pack("<I", len(tris)))
        for t in tris:
            f.write(struct.pack("<3f", 0, 0, 0))
            for p in t:
                f.write(struct.pack("<3f", *p))
            f.write(b"\0\0")


def write_ascii(path, tris):
    lines = ["solid routecraft_test"]
    for t in tris:
        lines += ["  facet normal 0 0 0", "    outer loop"]
        lines += [f"      vertex {p[0]:.6f} {p[1]:.6f} {p[2]:.6f}" for p in t]
        lines += ["    endloop", "  endfacet"]
    lines.append("endsolid routecraft_test")
    path.write_text("\n".join(lines) + "\n", encoding="ascii")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    write_binary(OUT / "ring.stl", ring_mesh())
    write_binary(OUT / "ring-offset.stl", ring_mesh(dx=12.5, dy=-7.0))
    # 押出し方向をX軸にしたASCII版（座標を巡回させて向きを保つ）
    write_ascii(OUT / "ring-ascii-x.stl", [tuple((p[2], p[0], p[1]) for p in t) for t in ring_mesh(length=60.0)])
    write_binary(OUT / "ring-end-machined.stl", ring_mesh(split_walls=True))
    write_binary(OUT / "ring-open.stl", ring_mesh(drop_wall=True))
    (OUT / "not-stl.stl").write_text("this is not an STL file\n", encoding="ascii")
    for f in sorted(OUT.iterdir()):
        print("作成:", f.name, f.stat().st_size, "bytes")


if __name__ == "__main__":
    main()
