"""Estimate SQLite B-tree and overflow pages when the dbstat extension is unavailable.

Reads the main file only. An active database may change during inspection.
"""
import struct

def page_usage(path, roots, page_size):
    counts = {}
    with open(path, "rb") as f:
        header = f.read(100)
        usable = page_size - header[20]
        max_page = path.stat().st_size // page_size
        def page(n):
            if not 0 < n <= max_page:
                raise ValueError("Page outside database")
            f.seek((n-1)*page_size)
            return f.read(page_size)
        def u16(data, pos):
            return struct.unpack_from(">H", data, pos)[0]
        def u32(data, pos):
            return struct.unpack_from(">I", data, pos)[0]
        def varint(data, pos):
            value = 0
            for i in range(9):
                b = data[pos]; pos += 1
                if i == 8:
                    return (value << 8) | b, pos
                value = (value << 7) | (b & 127)
                if b < 128:
                    return value, pos
            raise ValueError("Invalid varint")
        for name, root in roots:
            seen = set()
            todo = [root]
            while todo:
                n = todo.pop()
                if n in seen:
                    continue
                seen.add(n)
                data = page(n)
                off = 100 if n == 1 else 0
                kind = data[off]
                if kind not in (2, 5, 10, 13):
                    raise ValueError("Unexpected B-tree page type")
                cells = u16(data, off+3)
                interior = kind in (2, 5)
                if interior:
                    todo.append(u32(data, off+8))
                ptr = off + (12 if interior else 8)
                for i in range(cells):
                    pos = u16(data, ptr+2*i)
                    if interior:
                        todo.append(u32(data, pos)); pos += 4
                    if kind == 5:
                        continue
                    payload, pos = varint(data, pos)
                    if kind == 13:
                        _, pos = varint(data, pos)
                    max_local = usable-35 if kind == 13 else (usable-12)*64//255-23
                    min_local = (usable-12)*32//255-23
                    if payload > max_local:
                        local = min_local + (payload-min_local) % (usable-4)
                        if local > max_local:
                            local = min_local
                        overflow = u32(data, pos+local)
                        while overflow and overflow not in seen:
                            seen.add(overflow)
                            overflow = u32(page(overflow), 0)
            counts[name] = len(seen)*page_size
    return dict(sorted(counts.items(), key=lambda pair:pair[1], reverse=True))
