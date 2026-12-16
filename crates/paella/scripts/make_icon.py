"""Write Paella's original 512x512 fixture icon (a pan of saffron rice with
a red pepper stripe) as an RGB PNG, using only the standard library."""
import struct, sys, zlib, math

W = H = 512
rows = []
for y in range(H):
    row = bytearray([0])
    for x in range(W):
        dx, dy = x - 256, y - 256
        r = math.hypot(dx, dy)
        if r > 236:
            px = (24, 28, 40)            # background
        elif r > 214:
            px = (40, 40, 44)            # pan rim
        else:
            px = (232, 170, 36)          # saffron rice
            if abs(dy + dx * 0.35) < 22:
                px = (196, 40, 32)       # pepper stripe
            elif (x // 37 + y // 41) % 9 == 0 and r < 190:
                px = (92, 142, 60)       # peas
        row += bytes(px)
    rows.append(bytes(row))
raw = b"".join(rows)

def chunk(kind, data):
    c = struct.pack(">I", len(data)) + kind + data
    return c + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) \
    + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
