import base64
import binascii
import struct
import zlib


def parse_key(text, kind):
    text = text.strip()
    if kind == "hex":
        cleaned = text.replace("0x", "").replace(" ", "").replace(",", "").replace(":", "").replace("\\x", "")
        if len(cleaned) % 2:
            raise ValueError("hex key has an odd number of digits")
        return binascii.unhexlify(cleaned)
    return text.encode("latin-1", "replace")


def xor_bytes(data, key):
    if not key:
        raise ValueError("a key is needed")
    return bytes(b ^ key[i % len(key)] for i, b in enumerate(data))


def add_bytes(data, key):
    if not key:
        raise ValueError("a key is needed")
    return bytes((b - key[i % len(key)]) & 255 for i, b in enumerate(data))


def sub_bytes(data, key):
    if not key:
        raise ValueError("a key is needed")
    return bytes((b + key[i % len(key)]) & 255 for i, b in enumerate(data))


def rol_bytes(data, key):
    n = (key[0] if key else 1) % 8
    return bytes(((b >> n) | (b << (8 - n))) & 255 for b in data)


def rc4(data, key):
    if not key:
        raise ValueError("a key is needed")
    s = list(range(256))
    j = 0
    for i in range(256):
        j = (j + s[i] + key[i % len(key)]) & 255
        s[i], s[j] = s[j], s[i]
    i = j = 0
    out = bytearray()
    for b in data:
        i = (i + 1) & 255
        j = (j + s[i]) & 255
        s[i], s[j] = s[j], s[i]
        out.append(b ^ s[(s[i] + s[j]) & 255])
    return bytes(out)


def _build_sboxes():
    sbox = [0] * 256
    p = q = 1
    while True:
        p = p ^ ((p << 1) & 255) ^ (0x1B if p & 0x80 else 0)
        q ^= (q << 1) & 255
        q ^= (q << 2) & 255
        q ^= (q << 4) & 255
        if q & 0x80:
            q ^= 0x09
        rot = lambda x, n: ((x << n) | (x >> (8 - n))) & 255
        sbox[p] = q ^ rot(q, 1) ^ rot(q, 2) ^ rot(q, 3) ^ rot(q, 4) ^ 0x63
        if p == 1:
            break
    sbox[0] = 0x63
    inverse = [0] * 256
    for i, v in enumerate(sbox):
        inverse[v] = i
    return sbox, inverse


SBOX, INV_SBOX = _build_sboxes()


def _xtime(a):
    return ((a << 1) ^ 0x1B) & 255 if a & 0x80 else a << 1


def _gmul(a, b):
    r = 0
    while b:
        if b & 1:
            r ^= a
        a = _xtime(a)
        b >>= 1
    return r


def aes_schedule(key):
    if len(key) not in (16, 24, 32):
        raise ValueError("an AES key is 16, 24 or 32 bytes, this one is %d" % len(key))
    nk = len(key) // 4
    rounds = nk + 6
    w = [list(key[4 * i : 4 * i + 4]) for i in range(nk)]
    rcon = 1
    for i in range(nk, 4 * (rounds + 1)):
        t = list(w[i - 1])
        if i % nk == 0:
            t = t[1:] + t[:1]
            t = [SBOX[b] for b in t]
            t[0] ^= rcon
            rcon = _xtime(rcon)
        elif nk > 6 and i % nk == 4:
            t = [SBOX[b] for b in t]
        w.append([a ^ b for a, b in zip(w[i - nk], t)])
    return [sum(w[4 * r : 4 * r + 4], []) for r in range(rounds + 1)], rounds


def aes_encrypt_block(block, schedule):
    keys, rounds = schedule
    s = [b ^ k for b, k in zip(block, keys[0])]
    for r in range(1, rounds + 1):
        s = [SBOX[b] for b in s]
        s = [s[((c + rr) % 4) * 4 + rr] for c in range(4) for rr in range(4)]
        if r < rounds:
            out = []
            for c in range(4):
                a = s[4 * c : 4 * c + 4]
                out += [
                    _xtime(a[0]) ^ (_xtime(a[1]) ^ a[1]) ^ a[2] ^ a[3],
                    a[0] ^ _xtime(a[1]) ^ (_xtime(a[2]) ^ a[2]) ^ a[3],
                    a[0] ^ a[1] ^ _xtime(a[2]) ^ (_xtime(a[3]) ^ a[3]),
                    (_xtime(a[0]) ^ a[0]) ^ a[1] ^ a[2] ^ _xtime(a[3]),
                ]
            s = out
        s = [b ^ k for b, k in zip(s, keys[r])]
    return bytes(s)


def aes_decrypt_block(block, schedule):
    keys, rounds = schedule
    s = [b ^ k for b, k in zip(block, keys[rounds])]
    for r in range(rounds - 1, -1, -1):
        s = [s[((c - rr) % 4) * 4 + rr] for c in range(4) for rr in range(4)]
        s = [INV_SBOX[b] for b in s]
        s = [b ^ k for b, k in zip(s, keys[r])]
        if r > 0:
            out = []
            for c in range(4):
                a = s[4 * c : 4 * c + 4]
                out += [
                    _gmul(a[0], 14) ^ _gmul(a[1], 11) ^ _gmul(a[2], 13) ^ _gmul(a[3], 9),
                    _gmul(a[0], 9) ^ _gmul(a[1], 14) ^ _gmul(a[2], 11) ^ _gmul(a[3], 13),
                    _gmul(a[0], 13) ^ _gmul(a[1], 9) ^ _gmul(a[2], 14) ^ _gmul(a[3], 11),
                    _gmul(a[0], 11) ^ _gmul(a[1], 13) ^ _gmul(a[2], 9) ^ _gmul(a[3], 14),
                ]
            s = out
    return bytes(s)


def _unpad(data):
    if data and 1 <= data[-1] <= 16 and data.endswith(bytes([data[-1]]) * data[-1]):
        return data[: -data[-1]]
    return data


def aes_ecb(data, key, unpad=True):
    sched = aes_schedule(key)
    usable = len(data) - len(data) % 16
    out = b"".join(aes_decrypt_block(data[i : i + 16], sched) for i in range(0, usable, 16))
    return _unpad(out) if unpad else out


def aes_cbc(data, key, iv, unpad=True):
    sched = aes_schedule(key)
    iv = (iv or b"\0" * 16).ljust(16, b"\0")[:16]
    usable = len(data) - len(data) % 16
    out, prev = bytearray(), iv
    for i in range(0, usable, 16):
        block = data[i : i + 16]
        out += bytes(a ^ b for a, b in zip(aes_decrypt_block(block, sched), prev))
        prev = block
    return _unpad(bytes(out)) if unpad else bytes(out)


def aes_ctr(data, key, iv):
    sched = aes_schedule(key)
    counter = int.from_bytes((iv or b"\0" * 16).ljust(16, b"\0")[:16], "big")
    out = bytearray()
    for i in range(0, len(data), 16):
        stream = aes_encrypt_block(counter.to_bytes(16, "big"), sched)
        out += bytes(a ^ b for a, b in zip(data[i : i + 16], stream))
        counter = (counter + 1) % (1 << 128)
    return bytes(out)


def _rotl32(v, n):
    return ((v << n) | (v >> (32 - n))) & 0xFFFFFFFF


def chacha20(data, key, nonce, counter=0):
    if len(key) != 32:
        raise ValueError("a ChaCha20 key is 32 bytes")
    nonce = (nonce or b"").ljust(12, b"\0")[:12]
    base = list(struct.unpack("<4I", b"expand 32-byte k")) + list(struct.unpack("<8I", key)) + [counter] + list(struct.unpack("<3I", nonce))
    out = bytearray()
    for block in range(0, len(data), 64):
        x = list(base)
        x[12] = (counter + block // 64) & 0xFFFFFFFF
        start = list(x)

        def quarter(a, b, c, d):
            x[a] = (x[a] + x[b]) & 0xFFFFFFFF
            x[d] = _rotl32(x[d] ^ x[a], 16)
            x[c] = (x[c] + x[d]) & 0xFFFFFFFF
            x[b] = _rotl32(x[b] ^ x[c], 12)
            x[a] = (x[a] + x[b]) & 0xFFFFFFFF
            x[d] = _rotl32(x[d] ^ x[a], 8)
            x[c] = (x[c] + x[d]) & 0xFFFFFFFF
            x[b] = _rotl32(x[b] ^ x[c], 7)

        for _ in range(10):
            quarter(0, 4, 8, 12)
            quarter(1, 5, 9, 13)
            quarter(2, 6, 10, 14)
            quarter(3, 7, 11, 15)
            quarter(0, 5, 10, 15)
            quarter(1, 6, 11, 12)
            quarter(2, 7, 8, 13)
            quarter(3, 4, 9, 14)
        stream = struct.pack("<16I", *[(a + b) & 0xFFFFFFFF for a, b in zip(x, start)])
        out += bytes(a ^ b for a, b in zip(data[block : block + 64], stream))
    return bytes(out)


DELTA = 0x9E3779B9


def tea(data, key, decrypt=True, rounds=32):
    if len(key) != 16:
        raise ValueError("a TEA key is 16 bytes")
    k = struct.unpack("<4I", key)
    usable = len(data) - len(data) % 8
    out = bytearray()
    for i in range(0, usable, 8):
        v0, v1 = struct.unpack("<2I", data[i : i + 8])
        if decrypt:
            total = (DELTA * rounds) & 0xFFFFFFFF
            for _ in range(rounds):
                v1 = (v1 - (((v0 << 4) + k[2]) ^ (v0 + total) ^ ((v0 >> 5) + k[3]))) & 0xFFFFFFFF
                v0 = (v0 - (((v1 << 4) + k[0]) ^ (v1 + total) ^ ((v1 >> 5) + k[1]))) & 0xFFFFFFFF
                total = (total - DELTA) & 0xFFFFFFFF
        else:
            total = 0
            for _ in range(rounds):
                total = (total + DELTA) & 0xFFFFFFFF
                v0 = (v0 + (((v1 << 4) + k[0]) ^ (v1 + total) ^ ((v1 >> 5) + k[1]))) & 0xFFFFFFFF
                v1 = (v1 + (((v0 << 4) + k[2]) ^ (v0 + total) ^ ((v0 >> 5) + k[3]))) & 0xFFFFFFFF
        out += struct.pack("<2I", v0, v1)
    return bytes(out)


def xtea(data, key, decrypt=True, rounds=32):
    if len(key) != 16:
        raise ValueError("an XTEA key is 16 bytes")
    k = struct.unpack("<4I", key)
    usable = len(data) - len(data) % 8
    out = bytearray()
    for i in range(0, usable, 8):
        v0, v1 = struct.unpack("<2I", data[i : i + 8])
        if decrypt:
            total = (DELTA * rounds) & 0xFFFFFFFF
            for _ in range(rounds):
                v1 = (v1 - ((((v0 << 4) ^ (v0 >> 5)) + v0) ^ (total + k[(total >> 11) & 3]))) & 0xFFFFFFFF
                total = (total - DELTA) & 0xFFFFFFFF
                v0 = (v0 - ((((v1 << 4) ^ (v1 >> 5)) + v1) ^ (total + k[total & 3]))) & 0xFFFFFFFF
        else:
            total = 0
            for _ in range(rounds):
                v0 = (v0 + ((((v1 << 4) ^ (v1 >> 5)) + v1) ^ (total + k[total & 3]))) & 0xFFFFFFFF
                total = (total + DELTA) & 0xFFFFFFFF
                v1 = (v1 + ((((v0 << 4) ^ (v0 >> 5)) + v0) ^ (total + k[(total >> 11) & 3]))) & 0xFFFFFFFF
        out += struct.pack("<2I", v0, v1)
    return bytes(out)


def from_base64(data):
    text = bytes(b for b in data if b not in b" \t\r\n\0")
    text = text.replace(b"-", b"+").replace(b"_", b"/")
    text += b"=" * (-len(text) % 4)
    return base64.b64decode(text)


def from_hex(data):
    text = bytes(b for b in data if b in b"0123456789abcdefABCDEF")
    if len(text) % 2:
        text = text[:-1]
    return binascii.unhexlify(text)


def inflate(data):
    for wbits in (15, -15, 31):
        try:
            return zlib.decompressobj(wbits).decompress(data)
        except zlib.error:
            continue
    raise ValueError("this is not zlib or deflate data")


ALGORITHMS = [
    ("xor", "XOR", "key"),
    ("add", "Bytes added to the key", "key"),
    ("sub", "Bytes subtracted from the key", "key"),
    ("rol", "Rotate each byte right", "key"),
    ("rc4", "RC4", "key"),
    ("aes-ecb", "AES, ECB", "key"),
    ("aes-cbc", "AES, CBC", "key+iv"),
    ("aes-ctr", "AES, CTR", "key+iv"),
    ("chacha20", "ChaCha20", "key+iv"),
    ("tea", "TEA", "key"),
    ("xtea", "XTEA", "key"),
    ("base64", "Base64", ""),
    ("hex", "Hex", ""),
    ("zlib", "zlib or deflate", ""),
]


def run(algorithm, data, key=b"", iv=b"", unpad=True):
    if algorithm == "xor":
        return xor_bytes(data, key)
    if algorithm == "add":
        return add_bytes(data, key)
    if algorithm == "sub":
        return sub_bytes(data, key)
    if algorithm == "rol":
        return rol_bytes(data, key)
    if algorithm == "rc4":
        return rc4(data, key)
    if algorithm == "aes-ecb":
        return aes_ecb(data, key, unpad)
    if algorithm == "aes-cbc":
        return aes_cbc(data, key, iv, unpad)
    if algorithm == "aes-ctr":
        return aes_ctr(data, key, iv)
    if algorithm == "chacha20":
        return chacha20(data, key, iv)
    if algorithm == "tea":
        return tea(data, key)
    if algorithm == "xtea":
        return xtea(data, key)
    if algorithm == "base64":
        return from_base64(data)
    if algorithm == "hex":
        return from_hex(data)
    if algorithm == "zlib":
        return inflate(data)
    raise ValueError("unknown algorithm %s" % algorithm)


MAGIC = (b"MZ", b"PK\x03\x04", b"\x7fELF", b"%PDF", b"\x1f\x8b", b"Rar!", b"7z\xbc\xaf", b"{\\rtf", b"<?xml", b"#!")


def looks_right(data):
    if not data:
        return 0.0
    if data.startswith(MAGIC):
        return 2.0
    if len(data) >= 4 and data[1::2].count(0) >= len(data[1::2]) * 0.9:
        data = data[0::2]
    good = sum(1 for b in data if 0x20 <= b < 0x7F or b in (9, 10, 13))
    return good / len(data)


def auto(data, keys):
    results = []
    sample = data[:4096]
    for key in keys:
        attempts = [("xor", key, b""), ("rc4", key, b"")]
        if len(key) in (16, 24, 32):
            attempts += [("aes-ecb", key, b""), ("aes-cbc", key, b""), ("aes-cbc", key, "first"), ("aes-ctr", key, b"")]
        if len(key) == 16:
            attempts += [("tea", key, b""), ("xtea", key, b"")]
        if len(key) == 32:
            attempts += [("chacha20", key, b"")]
        for name, k, iv in attempts:
            try:
                if iv == "first":
                    if len(data) < 32:
                        continue
                    out = run(name, sample[16:], k, sample[:16], False)
                    label = name + " (iv is the first 16 bytes)"
                else:
                    out = run(name, sample, k, iv, False)
                    label = name
            except Exception:
                continue
            score = looks_right(out)
            if score >= 0.7:
                results.append((score, label, key))
    results.sort(key=lambda r: -r[0])
    return results[:10]
