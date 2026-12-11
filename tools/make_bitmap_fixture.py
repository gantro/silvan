"""Build the original MIT-licensed Silvan Color Tile test face using only stdlib."""
from pathlib import Path
from struct import pack
import zlib


def png():
    def chunk(tag, payload):
        return pack(">I", len(payload)) + tag + payload + pack(">I", zlib.crc32(tag + payload))

    rows = b"".join(b"\0" + b"\xff\x40\x20\xff" * 8 + b"\x20\x80\xff\xff" * 8 for _ in range(12))
    return (bytes.fromhex("89504e470d0a1a0a") + chunk(b"IHDR", pack(">IIBBBBB", 16, 12, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def make_font():
    # Glyphs 0 and 1 are simple triangles. U+E042 has only a 16-ppem sbix PNG.
    triangle = pack(">hhhhhHHBBBhhhhhh", 1, 0, 0, 600, 700, 2, 0, 1, 1, 1,
                    0, 300, 300, 0, 700, -700) + b"\0"
    bitmap = pack(">hh4s", 1, 0, b"png ") + png()
    strike = pack(">HH4I", 16, 72, 20, 20, 20, 20 + len(bitmap)) + bitmap
    names = {0: "Copyright Silvan contributors", 1: "Silvan Color Tile", 2: "Regular",
             3: "SilvanColorTile-Regular-1", 4: "Silvan Color Tile Regular", 5: "Version 1.0",
             6: "SilvanColorTile-Regular", 13: "MIT License; see the Silvan project LICENSE."}
    records, strings = bytearray(), bytearray()
    for name_id, text in names.items():
        value = text.encode("utf-16-be")
        records += pack(">6H", 3, 1, 0x409, name_id, len(value), len(strings))
        strings += value
    codes = (65, 0xE042, 0xFFFF)
    cmap = (pack(">7H", 4, 40, 0, 6, 4, 1, 2) + pack(">3HH3H", *codes, 0, *codes)
            + pack(">3H3H", (1-65) % 65536, (2-0xE042) % 65536, 1, 0, 0, 0))
    tables = {
        b"cmap": pack(">4HI", 0, 1, 3, 1, 12) + cmap,
        b"glyf": triangle * 2,
        b"head": pack(">IIIIHHQQhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, 1000,
                      0, 0, 0, 0, 1000, 750, 0, 8, 2, 0, 0),
        b"hhea": pack(">IhhhHhhh8hH", 0x10000, 800, -200, 0, 1000, 0, 0, 1000,
                      1, 0, 0, 0, 0, 0, 0, 0, 3),
        b"hmtx": pack(">HhHhHh", 600, 0, 650, 0, 1000, 0),
        b"loca": pack(">4H", 0, len(triangle)//2, len(triangle), len(triangle)),
        b"maxp": pack(">I14H", 0x10000, 3, 3, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": pack(">3H", 0, len(names), 6 + len(records)) + records + strings,
        b"post": pack(">I", 0x30000) + bytes(28),
        b"sbix": pack(">HHII", 1, 1, 1, 12) + strike,
    }
    # OS/2 version 0, Regular, default typographic and Windows line metrics.
    os2 = bytearray(78)
    os2[:10] = pack(">HhHHH", 0, 650, 400, 5, 0)
    os2[58:78] = pack(">4sHHHhhhHH", b"SLVN", 64, 65, 0xE042, 800, -200, 0, 800, 200)
    tables[b"OS/2"] = bytes(os2)

    def checksum(data):
        return sum(int.from_bytes(data[i:i+4], "big") for i in range(0, len(data), 4)) % 2**32

    count = len(tables)
    power = count.bit_length()-1
    header = pack(">I4H", 0x10000, count, 16 << power, power, count * 16 - (16 << power))
    directory, body = bytearray(), bytearray()
    for tag, data in sorted(tables.items()):
        padded = data + bytes((-len(data)) % 4)
        offset = len(header) + count*16 + len(body)
        directory += pack(">4sIII", tag, checksum(padded), offset, len(data))
        if tag == b"head":
            adjustment = offset + 8
        body += padded
    result = bytearray(header + directory + body)
    result[adjustment:adjustment+4] = pack(">I", (0xB1B0AFBA - checksum(result)) % 2**32)
    return result


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[1] / "assets/fonts/SilvanColorTile.ttf"
    path.write_bytes(make_font())
