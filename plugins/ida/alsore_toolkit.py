import collections
import json
import os
import re
import struct

import alsore_crypto as crypto
import ida_bytes
import ida_funcs
import ida_gdl
import ida_ida
import ida_kernwin
import ida_nalt
import ida_name
import ida_segment
import ida_ua
import ida_xref
import idaapi
import idautils
import idc

NAME = "alsoRE Toolkit"
BAD = idaapi.BADADDR
MEMORY = (ida_ua.o_mem, ida_ua.o_phrase, ida_ua.o_displ)
DIRECT = (ida_ua.o_near, ida_ua.o_far)


def is_code(ea):
    return ida_bytes.is_code(ida_bytes.get_flags(ea))


def heads(start, end):
    for ea in idautils.Heads(start, end):
        if is_code(ea):
            yield ea


def mnemonic(ea):
    return (idc.print_insn_mnem(ea) or "").lower()


def op_type(ea, n):
    return idc.get_operand_type(ea, n)


def op_value(ea, n):
    return idc.get_operand_value(ea, n)


def pointer_size():
    return 8 if ida_ida.inf_is_64bit() else 4


def in_data(ea):
    seg = ida_segment.getseg(ea)
    return bool(seg) and ida_bytes.is_loaded(ea) and not is_code(ea)


def function_name(ea):
    return ida_name.get_name(ea) or "sub_%X" % ea


COMMON = (b"http", b"www.", b".exe", b".dll", b"c:\\", b"cmd", b"powershell", b"windows", b"system", b"user", b".com", b"//", b"/c ", b"kernel", b"%s")


def printable_score(data):
    if len(data) >= 4 and data[1::2].count(0) >= len(data[1::2]) * 0.9:
        data = data[0::2]
    if not data:
        return 0.0
    good = sum(1 for b in data if 0x20 <= b < 0x7F or b in (9, 10, 13))
    score = good / len(data)
    low = data.lower()
    score += 0.06 * sum(1 for w in COMMON if w in low)
    return min(score, 1.5)


def _weight(b):
    if 0x61 <= b <= 0x7A or b == 0x20:
        return 3 if b == 0x20 else 2
    if 0x41 <= b <= 0x5A or 0x30 <= b <= 0x39 or b in b"./\\:_-":
        return 1
    if 0x20 < b < 0x7F:
        return 0.3
    return -3


def _xor(d, k):
    return bytes(b ^ k for b in d)


def _add(d, k):
    return bytes((b + k) & 255 for b in d)


def _sub(d, k):
    return bytes((b - k) & 255 for b in d)


def _rol(d, k):
    return bytes(((b << k) | (b >> (8 - k))) & 255 for b in d)


def _xor_index(d, k):
    return bytes(b ^ ((k + i) & 255) for i, b in enumerate(d))


def _xor_chain(d, k):
    out, prev = bytearray(), k
    for b in d:
        out.append(b ^ prev)
        prev = b
    return bytes(out)


def _not(d, k):
    return bytes(b ^ 255 for b in d)


TRANSFORMS = (
    ("xor", range(256), _xor),
    ("add", range(256), _add),
    ("sub", range(256), _sub),
    ("xor + index", range(256), _xor_index),
    ("xor with previous byte", range(256), _xor_chain),
    ("rol", range(1, 8), _rol),
    ("not", range(1), _not),
)


def single_key_candidates(data, top=10):
    found = []
    for name, keys, fn in TRANSFORMS:
        for k in keys:
            out = fn(data, k)
            found.append((printable_score(out), name, bytes([k]), out))
    found.sort(key=lambda r: -r[0])
    return found[:top]


def repeating_key_candidates(data, longest=16):
    found = []
    for length in range(2, longest + 1):
        if len(data) < length * 3:
            break
        key = bytearray()
        for col in range(length):
            column = data[col::length]
            key.append(max(range(256), key=lambda k: sum(_weight(b ^ k) for b in column)))
        out = bytes(b ^ key[i % length] for i, b in enumerate(data))
        found.append((printable_score(out), "xor, key of %d" % length, bytes(key), out))
    if not found:
        return []
    best = max(f[0] for f in found)

    found = [f for f in found if f[0] >= best - 0.02]
    found.sort(key=lambda r: len(r[2]))
    return found[:3]


def crib_candidates(data, crib):
    found, seen = [], set()
    if not crib or len(data) < len(crib):
        return found
    for off in range(len(data) - len(crib) + 1):
        derived = bytes(data[off + i] ^ crib[i] for i in range(len(crib)))
        for length in range(1, min(16, len(crib)) + 1):
            if len(crib) < length * 2 and length > 1:
                continue
            if any(derived[i] != derived[i - length] for i in range(length, len(derived))):
                continue
            key = bytearray(length)
            for i, b in enumerate(derived):
                key[(off + i) % length] = b
            key = bytes(key)
            if key in seen:
                continue
            seen.add(key)
            out = bytes(b ^ key[i % length] for i, b in enumerate(data))
            found.append((printable_score(out), "xor, from known text", key, out))
            break
    found.sort(key=lambda r: -r[0])
    return found[:5]


def analyze_bytes(data, crib=b""):
    rows = crib_candidates(data, crib) + single_key_candidates(data) + repeating_key_candidates(data)
    rows.sort(key=lambda r: -r[0])
    return rows[:14]


def preview(data, limit=160):
    text = "".join(chr(b) if 0x20 <= b < 0x7F else "." for b in data[:limit])
    if len(data) >= 4 and data[1::2].count(0) >= len(data[1::2]) * 0.9:
        text = "".join(chr(b) if 0x20 <= b < 0x7F else "." for b in data[0:limit:2])
    return text


def call_args(call_ea):
    ptrs, length = [], None
    ea = call_ea
    for _ in range(14):
        ea = idc.prev_head(ea, 0)
        if ea == BAD or not is_code(ea):
            break
        m = mnemonic(ea)
        if m in ("call", "ret", "retn", "jmp"):
            break
        if m in ("lea", "mov") and op_type(ea, 0) == ida_ua.o_reg:
            t, v = op_type(ea, 1), op_value(ea, 1)
            if t in (ida_ua.o_mem, ida_ua.o_imm) and v > 0x1000 and in_data(v):
                if v not in ptrs:
                    ptrs.append(v)
            elif t == ida_ua.o_imm and length is None and 2 <= v <= 0x1000:
                length = v
    return ptrs, length


def c_string(ea, longest=32):
    data = ida_bytes.get_bytes(ea, longest) or b""
    end = data.find(b"\0")
    return data[:end] if end > 0 else b""


def find_xor_decoders(cancelled=lambda: False):
    rows = []
    for fea in idautils.Functions():
        if cancelled():
            break
        f = ida_funcs.get_func(fea)
        if not f or f.end_ea - f.start_ea > 0x120 or (f.flags & ida_funcs.FUNC_LIB):
            continue
        keys, loop, xors, byte_store = [], False, 0, False
        for ea in heads(f.start_ea, f.end_ea):
            m = mnemonic(ea)
            if m in ("mov", "xor") and op_type(ea, 0) in MEMORY and idc.get_operand_type(ea, 1) in (ida_ua.o_reg, ida_ua.o_imm):
                insn = ida_ua.insn_t()
                if ida_ua.decode_insn(insn, ea) and insn.ops[0].dtype == ida_ua.dt_byte:
                    byte_store = True
            if m == "xor":
                t0, t1 = op_type(ea, 0), op_type(ea, 1)
                if t0 == t1 == ida_ua.o_reg and op_value(ea, 0) == op_value(ea, 1):
                    continue
                xors += 1
                if t1 == ida_ua.o_imm and 0 < op_value(ea, 1) <= 0xFF:
                    keys.append(op_value(ea, 1))
            elif m.startswith("j") or m.startswith("loop"):
                if op_type(ea, 0) in DIRECT and f.start_ea <= op_value(ea, 0) <= ea:
                    loop = True
        if loop and xors and byte_store:
            key = collections.Counter(keys).most_common(1)[0][0] if keys else None
            rows.append({"decoder": fea, "key": key, "calls": sorted(set(idautils.CodeRefsTo(fea, 0)))})
    return rows


def decode_sites(decoders):
    out = []
    for d in decoders:
        for call in d["calls"]:
            ptrs, length = call_args(call)
            if not ptrs:
                continue
            best = None
            for ptr in ptrs:
                size = length or ida_bytes.get_item_size(ptr)
                if not size or size < 3:
                    continue
                data = ida_bytes.get_bytes(ptr, size) or b""
                if d["key"] is not None:
                    plain, method, key = _xor(data, d["key"]), "xor (key in the decoder)", bytes([d["key"]])
                    found = [(printable_score(plain), method, key, plain)]
                else:
                    found = analyze_bytes(data)
                    for other in ptrs:
                        text = c_string(other) if other != ptr else b""
                        if text:
                            plain = bytes(b ^ text[i % len(text)] for i, b in enumerate(data))
                            found.append((printable_score(plain) + 0.02, "xor, key passed to the decoder", text, plain))
                if found:
                    top = max(found, key=lambda r: r[0])
                    if best is None or top[0] > best[0][0]:
                        best = (top, ptr, size)
            if best is None:
                continue
            (score, method, key, plain), ptr, length = best
            if score < 0.6:
                continue
            out.append({"call": call, "decoder": d["decoder"], "blob": ptr, "length": length, "method": method, "key": key, "score": score, "plain": plain})
    out.sort(key=lambda r: -r["score"])
    return out


def block_map(func):
    chart = ida_gdl.FlowChart(func, flags=ida_gdl.FC_PREDS)
    return chart, sorted(chart, key=lambda b: b.start_ea)


def block_of(blocks, ea):
    for b in blocks:
        if b.start_ea <= ea < b.end_ea:
            return b
    return None


def last_insn(block):
    ea = idc.prev_head(block.end_ea, block.start_ea)
    return ea if ea != BAD and ea >= block.start_ea else None


def jump_targets(jmp_ea):
    pairs = []
    si = ida_nalt.get_switch_info(jmp_ea)
    if si:
        try:
            res = ida_xref.calc_switch_cases(jmp_ea, si)
            if res:
                for cases, target in zip(res.cases, res.targets):
                    pairs.extend((c, target) for c in cases)
        except Exception:
            pairs = []
    if not pairs:
        pairs = list(enumerate(idautils.CodeRefsFrom(jmp_ea, False)))
    if not pairs and op_type(jmp_ea, 0) in (ida_ua.o_mem, ida_ua.o_displ):
        pairs = table_entries(op_value(jmp_ea, 0))
    return sorted(pairs)


def table_entries(table, limit=512):
    size, pairs = pointer_size(), []
    if not in_data(table):
        return pairs
    for i in range(limit):
        ea = table + i * size
        if not ida_bytes.is_loaded(ea):
            break
        target = ida_bytes.get_qword(ea) if size == 8 else ida_bytes.get_dword(ea)
        if not (ida_funcs.get_func(target) and is_code(target)):
            break
        pairs.append((i, target))
    return pairs


def fetches_opcode(block, blocks):
    eas = list(heads(block.start_ea, block.end_ea))
    for b in block.preds():
        eas = list(heads(b.start_ea, b.end_ea)) + eas
    load = bump = False
    for ea in eas[-24:]:
        m = mnemonic(ea)
        if m in ("mov", "movzx", "movsx", "movsxd") and op_type(ea, 1) in (ida_ua.o_phrase, ida_ua.o_displ):
            load = True
        if m == "inc" or (m in ("add", "lea") and op_type(ea, 1) in (ida_ua.o_imm, ida_ua.o_displ, ida_ua.o_phrase)):
            bump = True
    return load and bump


def find_dispatchers(minimum=25, cancelled=lambda: False):
    found = []
    for fea in idautils.Functions():
        if cancelled():
            break
        f = ida_funcs.get_func(fea)
        if not f or f.end_ea - f.start_ea < 0x60:
            continue
        try:
            chart, blocks = block_map(f)
        except Exception:
            continue
        for b in blocks:
            last = last_insn(b)
            if last is None or mnemonic(last) != "jmp" or op_type(last, 0) in DIRECT:
                continue
            pairs = jump_targets(last)
            cases = len({t for _, t in pairs})
            if cases < 4:
                continue
            back = sum(
                1
                for x in blocks
                if x.start_ea > b.start_ea and any(b.start_ea - 0x80 <= s.start_ea <= b.start_ea for s in x.succs())
            )
            fetch = fetches_opcode(b, blocks)
            score = min(cases, 64) / 64 * 45 + min(back, 40) / 40 * 35 + (10 if fetch else 0) + (10 if cases >= 8 else 0)
            if score >= minimum:
                found.append({"func": fea, "block": b.start_ea, "jump": last, "cases": cases, "back": back, "fetch": fetch, "score": round(score, 1)})
    found.sort(key=lambda r: -r["score"])
    return found


def find_vm_stubs(dispatchers, cancelled=lambda: False):
    dispatch_funcs = {d["func"] for d in dispatchers}
    stubs = []
    for fea in idautils.Functions():
        if cancelled():
            break
        f = ida_funcs.get_func(fea)
        if not f or f.end_ea - f.start_ea > 0x100:
            continue
        pushes, imm, target = 0, None, None
        for n, ea in enumerate(heads(f.start_ea, f.end_ea)):
            if n > 40:
                break
            m = mnemonic(ea)
            if m == "push":
                t = op_type(ea, 0)
                if t == ida_ua.o_reg:
                    pushes += 1
                elif t == ida_ua.o_imm and imm is None:
                    imm = op_value(ea, 0)
            elif m in ("pushf", "pushfq", "pushfd", "pusha", "pushad"):
                pushes += 8 if m.startswith("pusha") else 1
            elif m in ("jmp", "call") and op_type(ea, 0) in DIRECT:
                target = op_value(ea, 0)
                break
            elif m in ("ret", "retn"):
                break
        if target is not None and (imm is not None or pushes >= 6):
            tf = ida_funcs.get_func(target)
            stubs.append({"stub": fea, "target": tf.start_ea if tf else target, "pushes": pushes, "id": imm, "into_dispatcher": bool(tf and tf.start_ea in dispatch_funcs)})
    shared = collections.Counter(s["target"] for s in stubs)
    for s in stubs:
        s["shared"] = shared[s["target"]]
        s["score"] = (40 if s["into_dispatcher"] else 0) + min(s["shared"], 10) * 4 + (20 if s["pushes"] >= 6 else 0) + (10 if s["id"] is not None else 0)
    stubs = [s for s in stubs if s["into_dispatcher"] or s["shared"] >= 2]
    stubs.sort(key=lambda s: -s["score"])
    return stubs


ALU = {
    "xor": "xor", "and": "and", "or": "or", "shl": "shl", "sal": "shl", "shr": "shr", "sar": "shr", "rol": "rol", "ror": "ror",
    "imul": "mul", "mul": "mul", "idiv": "div", "div": "div", "not": "not", "neg": "neg", "add": "add", "adc": "add", "sub": "sub", "sbb": "sub",
}


def classify(insns):
    alu, loads, stores, cmp_, jcc, ret = [], 0, 0, False, False, False
    mnems = collections.Counter()
    for ea in insns:
        m = mnemonic(ea)
        mnems[m] += 1
        t0, t1 = op_type(ea, 0), op_type(ea, 1)
        if m in ALU:
            small = m in ("add", "sub") and t1 == ida_ua.o_imm and op_value(ea, 1) <= 16 and t0 == ida_ua.o_reg
            same = m == "xor" and t0 == t1 == ida_ua.o_reg and op_value(ea, 0) == op_value(ea, 1)
            if not small and not same:
                alu.append(ALU[m])
        elif m in ("cmp", "test"):
            cmp_ = True
        elif m.startswith("j") and m != "jmp":
            jcc = True
        elif m in ("ret", "retn"):
            ret = True
        elif m in ("mov", "movzx", "movsx", "movsxd"):
            if t0 in MEMORY:
                stores += 1
            elif t1 in MEMORY:
                loads += 1
    if ret and not alu and len(insns) <= 16:
        kind = "exit"
    elif alu:
        kind = collections.Counter(alu).most_common(1)[0][0]
    elif cmp_ and jcc:
        kind = "conditional jump"
    elif loads and stores:
        kind = "push / load" if loads == 1 else "dup / swap"
    elif stores:
        kind = "store"
    elif loads:
        kind = "load / jump"
    else:
        kind = "drop / adjust"
    summary = " ".join("%s×%d" % (m, n) if n > 1 else m for m, n in mnems.most_common(5))
    return kind, summary


REGISTERS = {}
for _b in "abcd":
    for _n in ("r%sx" % _b, "e%sx" % _b, "%sx" % _b, "%sl" % _b, "%sh" % _b):
        REGISTERS[_n] = "r%sx" % _b
for _b in ("si", "di", "bp", "sp"):
    for _n in ("r" + _b, "e" + _b, _b, _b + "l"):
        REGISTERS[_n] = "r" + _b
for _i in range(8, 16):
    for _s in ("", "d", "w", "b"):
        REGISTERS["r%d%s" % (_i, _s)] = "r%d" % _i


def canon(name):
    return REGISTERS.get((name or "").lower(), (name or "").lower())


def operand_text(ea, n):
    return idc.print_operand(ea, n) or ""


def register_of(ea, n):
    if op_type(ea, n) != ida_ua.o_reg:
        return None
    return canon(operand_text(ea, n))


def memory_base(text):
    m = re.search(r"\[\s*([a-z0-9]+)", text.lower())
    return canon(m.group(1)) if m else None


def operand_width(ea, n):
    insn = ida_ua.insn_t()
    if not ida_ua.decode_insn(insn, ea):
        return 0
    return {ida_ua.dt_byte: 1, ida_ua.dt_word: 2, ida_ua.dt_dword: 4, ida_ua.dt_qword: 8}.get(insn.ops[n].dtype, 0)


def find_fetches(func):
    votes, at = collections.Counter(), collections.defaultdict(list)
    eas = list(heads(func.start_ea, func.end_ea))
    for i, ea in enumerate(eas):
        if mnemonic(ea) not in ("movzx", "mov", "movsx"):
            continue
        m = re.match(r"^byte ptr \[\s*([a-z0-9]+)\s*\]$", operand_text(ea, 1).lower())
        if not m:
            continue
        reg = canon(m.group(1))
        for nxt in eas[i + 1 : i + 4]:
            mm = mnemonic(nxt)
            if register_of(nxt, 0) == reg and (mm == "inc" or (mm == "add" and op_type(nxt, 1) == ida_ua.o_imm and op_value(nxt, 1) == 1)):
                votes[reg] += 1
                at[reg].append(ea)
                break
    if not votes:
        return None, []
    reg = votes.most_common(1)[0][0]
    return reg, at[reg]


def find_stack_register(insns, pc):
    votes = collections.Counter()
    for ea in insns:
        m = mnemonic(ea)
        reg = register_of(ea, 0)
        if reg is None or reg in (pc, "rsp", "rbp"):
            continue
        if m in ("inc", "dec") or (m in ("add", "sub") and op_type(ea, 1) == ida_ua.o_imm and op_value(ea, 1) <= 4):
            votes[reg] += 1
    return votes.most_common(1)[0][0] if votes else None


SEMANTICS = [
    "push", "dup", "drop", "swap", "add", "sub", "mul", "div", "and", "or", "xor", "shl", "shr", "rol", "ror",
    "not", "neg", "eq", "ne", "lt", "le", "gt", "ge", "load", "store", "store (value on top)", "jmp", "jz", "jnz", "halt", "nop", "unknown",
]
SET_CONDITIONS = {"setl": "lt", "setb": "lt", "setle": "le", "setbe": "le", "setg": "gt", "seta": "gt", "setge": "ge", "setae": "ge", "sete": "eq", "setz": "eq", "setne": "ne", "setnz": "ne"}
BINARY = {"add", "sub", "mul", "div", "and", "or", "xor", "shl", "shr", "rol", "ror"}
UNARY = {"not", "neg"}
COMPARE = {"eq", "ne", "lt", "le", "gt", "ge"}


def handler_instructions(func, blocks, first, stop):
    insns, seen, queue, blocks_seen = [], set(), [first] if first else [], []
    while queue and len(seen) < 60:
        b = queue.pop(0)
        if b is None or b.id in seen or b.id in stop:
            continue
        seen.add(b.id)
        blocks_seen.append(b)
        insns.extend(heads(b.start_ea, b.end_ea))
        queue.extend(b.succs())
    return insns, blocks_seen


def describe_handler(insns, blocks_seen, pc, sp):
    delta, operand, writes_pc, absolute, jcc, jcc_ea, ret, memory_read, memory_write, setcc = 0, 0, False, False, None, None, False, False, False, None
    alu, stack_reads, stack_writes = [], 0, 0
    on_stack = {"rsp", "rbp"}
    for ea in insns:
        m = mnemonic(ea)
        t0, t1 = op_type(ea, 0), op_type(ea, 1)
        reg0 = register_of(ea, 0)
        if m == "lea" and reg0 and memory_base(operand_text(ea, 1)) in on_stack:
            on_stack.add(reg0)
        if reg0 == sp and sp:
            if m == "inc":
                delta += 1
            elif m == "dec":
                delta -= 1
            elif m == "add" and t1 == ida_ua.o_imm:
                delta += op_value(ea, 1)
            elif m == "sub" and t1 == ida_ua.o_imm:
                delta -= op_value(ea, 1)
        if m in ("ret", "retn"):
            ret = True
        if m.startswith("set") and m in SET_CONDITIONS:
            setcc = SET_CONDITIONS[m]
        if m.startswith("j") and m != "jmp" and jcc is None:
            jcc, jcc_ea = m, ea
        for n in (0, 1):
            text = operand_text(ea, n).lower()
            if op_type(ea, n) not in MEMORY or "[" not in text:
                continue
            base = memory_base(text)
            if base == pc:
                if m not in ("movzx", "mov", "movsx") or n != 1 or not text.startswith("byte"):
                    operand = max(operand, operand_width(ea, n))
                continue
            if base in on_stack:
                if m == "lea":
                    continue
                if n == 1 or m in ("add", "sub", "xor", "and", "or", "not", "neg", "shl", "sar", "shr", "inc", "dec"):
                    stack_reads += 1
                if n == 0:
                    stack_writes += 1
                continue
            if n == 0:
                memory_write = True
            else:
                memory_read = True
        if reg0 == pc and pc:
            if m == "add" and t1 == ida_ua.o_reg:
                absolute = True
                writes_pc = True
            elif m in ("mov", "movsxd", "movsx", "lea", "sub", "xor"):
                writes_pc = True
        if m in ALU and not (m in ("add", "sub") and reg0 in (pc, sp, "rsp", "rbp")) and reg0 not in (pc,):
            if m == "xor" and t0 == t1 == ida_ua.o_reg and op_value(ea, 0) == op_value(ea, 1):
                continue
            if m in ("add", "sub") and t1 == ida_ua.o_imm and t0 == ida_ua.o_reg:
                continue
            alu.append(ALU[m])
    taken_writes = None
    if jcc_ea is not None and writes_pc:
        target = op_value(jcc_ea, 0)
        for b in blocks_seen:
            if b.start_ea <= target < b.end_ea:
                taken_writes = any(register_of(e, 0) == pc and mnemonic(e) in ("mov", "movsxd", "movsx", "lea", "add", "sub") and not (mnemonic(e) == "add" and op_type(e, 1) == ida_ua.o_imm) for e in heads(b.start_ea, b.end_ea))
                break
    if ret:
        sem = "halt"
    elif writes_pc:
        if jcc is None:
            sem = "jmp"
        else:
            jumps_when_nonzero = jcc in ("jnz", "jne")
            sem = ("jz" if jumps_when_nonzero else "jnz") if taken_writes is False else ("jnz" if jumps_when_nonzero else "jz")
    elif memory_read and delta == 0 and not memory_write:
        sem = "load"
    elif memory_write and delta <= -1:
        sem = "store"
    elif setcc:
        sem = setcc
    elif alu:
        top = collections.Counter(alu).most_common(1)[0][0]
        sem = top if top in BINARY | UNARY else "unknown"
        if sem in BINARY and delta == 0:
            sem = "unknown"
    elif operand > 0 and delta == 1:
        sem = "push"
    elif delta == 1:
        sem = "dup"
    elif delta == -1:
        sem = "drop"
    elif delta == 0 and stack_reads >= 2 and stack_writes >= 2:
        sem = "swap"
    elif not insns or len(insns) <= 2:
        sem = "nop"
    else:
        sem = "unknown"
    return {"semantic": sem, "delta": delta, "operand": operand, "absolute": absolute, "size": len(insns)}


def vm_model(func_ea, jump_ea):
    f = ida_funcs.get_func(func_ea)
    if not f:
        return None
    chart, blocks = block_map(f)
    disp = block_of(blocks, jump_ea)
    pc, fetches = find_fetches(f)
    stop = {b.id for b in blocks if disp and disp.start_ea - 0x80 <= b.start_ea <= disp.start_ea}
    for ea in fetches:
        fb = block_of(blocks, ea)
        if fb:
            stop.add(fb.id)
    all_insns = [ea for b in blocks for ea in heads(b.start_ea, b.end_ea)]
    sp = find_stack_register(all_insns, pc)
    rows, by_target = [], {}
    for case, target in jump_targets(jump_ea):
        if target in by_target:
            by_target[target]["cases"].append(case)
            continue
        first = block_of(blocks, target)
        insns, seen_blocks = handler_instructions(f, blocks, first, stop)
        kind, summary = classify(insns)
        info = describe_handler(insns, seen_blocks, pc, sp)
        row = {"cases": [case], "handler": target, "kind": info["semantic"], "summary": summary, "looks": kind}
        row.update(info)
        by_target[target] = row
        rows.append(row)
    return {"pc": pc, "sp": sp, "rows": rows}


def analyze_handlers(func_ea, jump_ea):
    model = vm_model(func_ea, jump_ea)
    return model["rows"] if model else []


def find_vm_code(dispatcher_func):
    found = []
    for call in sorted(set(idautils.CodeRefsTo(dispatcher_func, 0))):
        ptrs, _ = call_args(call)
        for ptr in ptrs:
            found.append((call, ptr))
    return found


def decode_bytecode(code, table, limit=4096):
    out, pc, farthest = [], 0, 0
    code = code[:limit]
    while pc < len(code):
        op = code[pc]
        entry = table.get(op)
        if entry is None:
            out.append({"pc": pc, "op": op, "sem": "invalid", "operand": None, "size": 1, "target": None})
            break
        sem, width, absolute = entry
        operand = None
        if width and pc + 1 + width <= len(code):
            operand = int.from_bytes(code[pc + 1 : pc + 1 + width], "little", signed=True)
        elif width:
            out.append({"pc": pc, "op": op, "sem": "truncated", "operand": None, "size": len(code) - pc, "target": None})
            break
        size = 1 + width
        target = None
        if sem in ("jmp", "jz", "jnz") and operand is not None:
            target = operand if absolute else pc + size + operand
            farthest = max(farthest, target)
        out.append({"pc": pc, "op": op, "sem": sem, "operand": operand, "size": size, "target": target})
        pc += size
        if sem == "halt" and pc > farthest:
            break
    return out


def operand_text_of(ins):
    if ins["operand"] is None:
        return ""
    return "%d" % ins["operand"] if abs(ins["operand"]) < 10 else "0x%X" % (ins["operand"] & 0xFFFFFFFF)


def listing_line(ins):
    if ins["target"] is not None:
        return "%s L_%04X" % (ins["sem"], ins["target"])
    return ("%s %s" % (ins["sem"], operand_text_of(ins))).strip()


def lift(instructions):
    labels = {i["target"] for i in instructions if i["target"] is not None}
    lines, stack, counter = [], [], [0]

    def fresh():
        counter[0] += 1
        return "t%d" % counter[0]

    def simple(x):
        return re.fullmatch(r"-?\w+", x) is not None

    def pop():
        if stack:
            return stack.pop()
        name = fresh()
        lines.append("    %s = pop();" % name)
        return name

    def flush():
        for expr in stack:
            lines.append("    push(%s);" % expr)
        del stack[:]

    ops = {"add": "+", "sub": "-", "mul": "*", "div": "/", "and": "&", "or": "|", "xor": "^", "shl": "<<", "shr": ">>"}
    cmps = {"eq": "==", "ne": "!=", "lt": "<", "le": "<=", "gt": ">", "ge": ">="}
    for ins in instructions:
        if ins["pc"] in labels:
            flush()
            lines.append("L_%04X:" % ins["pc"])
        sem = ins["sem"]
        if sem == "push":
            stack.append(operand_text_of(ins))
        elif sem in ops:
            b = pop()
            a = pop()
            stack.append("(%s %s %s)" % (a, ops[sem], b))
        elif sem in ("rol", "ror"):
            b = pop()
            a = pop()
            stack.append("%s(%s, %s)" % (sem, a, b))
        elif sem == "not":
            stack.append("(~%s)" % pop())
        elif sem == "neg":
            stack.append("(-%s)" % pop())
        elif sem in cmps:
            b = pop()
            a = pop()
            stack.append("(%s %s %s)" % (a, cmps[sem], b))
        elif sem == "dup":
            a = pop()
            if not simple(a):
                name = fresh()
                lines.append("    %s = %s;" % (name, a))
                a = name
            stack.extend([a, a])
        elif sem == "drop":
            a = pop()
            if not simple(a):
                lines.append("    (void)%s;" % a)
        elif sem == "swap":
            b = pop()
            a = pop()
            stack.extend([b, a])
        elif sem == "load":
            stack.append("mem[%s]" % pop())
        elif sem in ("store", "store (value on top)"):
            first = pop()
            second = pop()
            address, value = (first, second) if sem == "store" else (second, first)
            lines.append("    mem[%s] = %s;" % (address, value))
        elif sem in ("jz", "jnz"):
            cond = pop()
            flush()
            lines.append("    if (%s%s) goto L_%04X;" % ("!" if sem == "jz" else "", cond, ins["target"]))
        elif sem == "jmp":
            flush()
            lines.append("    goto L_%04X;" % ins["target"])
        elif sem == "halt":
            lines.append("    return %s;" % (pop() if stack else "pop()"))
            flush()
        elif sem in ("invalid", "truncated"):
            flush()
            lines.append("    /* %s byte 0x%02X at %04X */" % (sem, ins["op"], ins["pc"]))
        elif sem != "nop":
            lines.append("    /* %s */" % sem)
    flush()
    return "\n".join(lines)


URL_RE = re.compile(rb"(?i)\b(?:https?|ftps?|wss?|tcp|udp|smb|sftp|ldap)://[^\s\x00-\x1f\"'<>\\^`{|}]{3,}")
ONION_RE = re.compile(rb"(?i)\b[a-z2-7]{16,56}\.onion\b")
IP_RE = re.compile(rb"(?<![\d.])(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)(?::\d{2,5})?(?![\d.])")
EMAIL_RE = re.compile(rb"(?i)\b[a-z0-9._%+-]{2,}@[a-z0-9.-]+\.[a-z]{2,}\b")
REG_RE = re.compile(rb"(?i)\b(?:HKEY_[A-Z_]+|HK(?:LM|CU|CR|U|CC))\\[^\x00-\x1f\"<>|]{3,}")
PATH_RE = re.compile(rb"(?i)(?:\b[a-z]:\\|%\w+%\\|\\\\\?\\|\\\\[\w.-]+\\)[^\x00-\x1f\"<>|*?]{3,}")
AGENT_RE = re.compile(rb"Mozilla/\d\.\d[^\x00-\x1f\"]{8,}")
BTC_RE = re.compile(rb"\b(?:bc1[a-z0-9]{25,60}|[13][a-km-zA-HJ-NP-Z1-9]{25,34})\b")
PS_RE = re.compile(rb"(?i)-e(?:nc|ncodedcommand)\s+([A-Za-z0-9+/=]{16,})")
B64_RE = re.compile(rb"(?<![A-Za-z0-9+/])[A-Za-z0-9+/]{24,}={0,2}(?![A-Za-z0-9+/])")
DOMAIN_RE = re.compile(
    rb"(?i)\b(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+(?:com|net|org|info|biz|io|co|ru|cn|su|xyz|top|site|online|club|tk|ml|ga|cf|gq|cc|ws|to|me|tv|pw|ir|us|uk|de|fr|nl|br|in|pl|ua|kz|vip|icu|shop|live|app|dev|cloud|link|click|example)\b"
)
KINDS = ["url", "domain", "ip", "onion", "email", "registry", "path", "user agent", "bitcoin", "powershell", "base64"]


def text_of(raw):
    return raw.decode("utf-8", "replace") if isinstance(raw, (bytes, bytearray)) else str(raw)


def scan_text(raw, source, ea, found, depth=0):
    def add(kind, value, src=source):
        key = (kind, value)
        if key not in found:
            found[key] = {"kind": kind, "value": value, "source": src, "ea": ea}

    urls = []
    for m in URL_RE.finditer(raw):
        value = text_of(m.group(0)).rstrip(".,;)")
        urls.append(value.lower())
        add("url", value)
    for m in ONION_RE.finditer(raw):
        add("onion", text_of(m.group(0)))
    for m in IP_RE.finditer(raw):
        value = text_of(m.group(0))
        parts = value.split(":")[0].split(".")
        if all(len(p) == 1 for p in parts) or parts[0] == "0":
            continue
        if not any(value in u for u in urls):
            add("ip", value)
    for m in EMAIL_RE.finditer(raw):
        add("email", text_of(m.group(0)))
    for m in REG_RE.finditer(raw):
        add("registry", text_of(m.group(0)))
    for m in PATH_RE.finditer(raw):
        add("path", text_of(m.group(0)).rstrip())
    for m in AGENT_RE.finditer(raw):
        add("user agent", text_of(m.group(0)))
    for m in BTC_RE.finditer(raw):
        add("bitcoin", text_of(m.group(0)))
    for m in DOMAIN_RE.finditer(raw):
        value = text_of(m.group(0))
        if not any(value.lower() in u for u in urls) and not any(value.lower() == v[1].lower() for v in found if v[0] == "email"):
            add("domain", value)
    if depth < 2:
        for m in PS_RE.finditer(raw):
            try:
                inner = crypto.from_base64(m.group(1))
            except Exception:
                continue
            text = inner.decode("utf-16-le", "ignore").encode("utf-8") if inner[1::2].count(0) >= len(inner[1::2]) * 0.8 else inner
            add("powershell", text_of(text)[:200], source)
            scan_text(text, "powershell command in " + source, ea, found, depth + 1)
        for m in B64_RE.finditer(raw):
            if PS_RE.search(raw):
                continue
            try:
                inner = crypto.from_base64(m.group(0))
            except Exception:
                continue
            if len(inner) < 8:
                continue
            probe = inner.decode("utf-16-le", "ignore").encode("utf-8") if inner[1::2].count(0) >= len(inner[1::2]) * 0.8 else inner
            if printable_score(probe) >= 0.9 and len(set(probe)) > 6:
                add("base64", text_of(probe)[:200], source)
                scan_text(probe, "base64 in " + source, ea, found, depth + 1)


def stack_strings(func):
    slots = {}
    for ea in heads(func.start_ea, func.end_ea):
        if mnemonic(ea) != "mov" or op_type(ea, 0) not in (ida_ua.o_displ, ida_ua.o_phrase) or op_type(ea, 1) != ida_ua.o_imm:
            continue
        text = operand_text(ea, 0).lower()
        base = memory_base(text)
        if base not in ("rsp", "rbp"):
            continue
        insn = ida_ua.insn_t()
        if not ida_ua.decode_insn(insn, ea):
            continue
        width = operand_width(ea, 0)
        if width not in (1, 2, 4, 8):
            continue
        disp = insn.ops[0].addr
        if disp >= 1 << 63:
            disp -= 1 << 64
        value = op_value(ea, 1) & ((1 << (8 * width)) - 1)
        for i in range(width):
            slots[(base, disp + i)] = (value >> (8 * i)) & 255
    found = []
    for base in ("rsp", "rbp"):
        offsets = sorted(o for b, o in slots if b == base)
        run = []
        for o in offsets + [None]:
            if run and (o is None or o != run[-1] + 1):
                raw = bytes(slots[(base, x)] for x in run).rstrip(b"\0")
                if len(raw) >= 6 and printable_score(raw) >= 0.95:
                    found.append(raw)
                run = []
            if o is not None:
                run.append(o)
    return found


CRIBS = (b"http://", b"https://", b"www.", b".exe", b".dll", b"cmd.exe", b"powershell", b"User-Agent", b"HKEY_", b"C:\\")


def deep_scan(found, cancelled=lambda: False):
    hits = 0
    for seg_ea in idautils.Segments():
        seg = ida_segment.getseg(seg_ea)
        size = seg.end_ea - seg.start_ea
        if size <= 0 or size > 64 << 20:
            continue
        data = ida_bytes.get_bytes(seg.start_ea, size)
        if not data:
            continue
        for key in range(1, 256):
            if cancelled():
                return hits
            for crib in CRIBS:
                needle = bytes(c ^ key for c in crib)
                start = data.find(needle)
                count = 0
                while start != -1 and count < 20:
                    count += 1
                    lo = start
                    while lo > 0 and start - lo < 64 and 0x20 <= data[lo - 1] ^ key < 0x7F:
                        lo -= 1
                    hi = start + len(needle)
                    while hi < len(data) and hi - start < 400 and 0x20 <= data[hi] ^ key < 0x7F:
                        hi += 1
                    plain = bytes(b ^ key for b in data[lo:hi])
                    ea = seg.start_ea + lo
                    before = len(found)
                    scan_text(plain, "xor 0x%02X at %X" % (key, ea), ea, found)
                    if len(found) == before and len(plain) >= 12 and printable_score(plain) >= 0.95 and len(set(plain)) >= 8 and collections.Counter(plain).most_common(1)[0][1] <= len(plain) * 0.3:
                        found.setdefault(("deep", plain.decode("latin-1")), {"kind": "text", "value": plain.decode("latin-1"), "source": "xor 0x%02X" % key, "ea": ea})
                    hits += 1
                    start = data.find(needle, hi)
    return hits


def function_at(ea):
    f = ida_funcs.get_func(ea)
    return function_name(f.start_ea) if f else ""


def collect_links(deep=False, cancelled=lambda: False):
    found = {}
    for s in idautils.Strings():
        if cancelled():
            break
        raw = ida_bytes.get_strlit_contents(s.ea, s.length, s.strtype)
        if raw:
            scan_text(raw, "string", s.ea, found)
    for site in decode_sites(find_xor_decoders(cancelled)):
        scan_text(site["plain"], "decoded by %s" % function_name(site["decoder"]), site["blob"], found)
    for plain, source, ea in DECRYPTED:
        scan_text(plain, source, ea, found)
    for fea in idautils.Functions():
        if cancelled():
            break
        f = ida_funcs.get_func(fea)
        if f and not (f.flags & ida_funcs.FUNC_LIB) and f.end_ea - f.start_ea < 0x2000:
            for raw in stack_strings(f):
                scan_text(raw, "built on the stack in %s" % function_name(fea), fea, found)
                found.setdefault(("stack", raw.decode("latin-1")), {"kind": "text", "value": raw.decode("latin-1"), "source": "stack string", "ea": fea})
    if deep:
        deep_scan(found, cancelled)
    rows = list(found.values())
    for r in rows:
        r["function"] = function_at(r["ea"]) or ""
        xrefs = list(idautils.DataRefsTo(r["ea"]))
        if not r["function"] and xrefs:
            r["function"] = function_at(xrefs[0])
    order = {k: i for i, k in enumerate(KINDS + ["text"])}
    rows.sort(key=lambda r: (order.get(r["kind"], 99), r["value"]))
    return rows


def _dwords(values, big=False):
    return b"".join(struct.pack(">I" if big else "<I", v) for v in values)


CONSTANTS = [
    ("AES S-box", "AES", bytes.fromhex("637c777bf26b6fc53001672bfed7ab76")),
    ("AES inverse S-box", "AES", bytes.fromhex("52096ad53036a538bf40a39e81f3d7fb")),
    ("Base64 alphabet", "Base64", b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"),
    ("ChaCha20 or Salsa20 constant (32-byte key)", "ChaCha20", b"expand 32-byte k"),
    ("ChaCha20 or Salsa20 constant (16-byte key)", "ChaCha20", b"expand 16-byte k"),
]
for _big in (False, True):
    _e = "big-endian" if _big else "little-endian"
    CONSTANTS += [
        ("AES Te0 table (%s)" % _e, "AES", _dwords([0xC66363A5, 0xF87C7C84], _big)),
        ("SHA-256 round constants (%s)" % _e, "SHA-256", _dwords([0x428A2F98, 0x71374491, 0xB5C0FBCF], _big)),
        ("SHA-256 initial values (%s)" % _e, "SHA-256", _dwords([0x6A09E667, 0xBB67AE85, 0x3C6EF372], _big)),
        ("SHA-1 and MD5 initial values (%s)" % _e, "SHA-1 or MD5", _dwords([0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476], _big)),
        ("MD5 table (%s)" % _e, "MD5", _dwords([0xD76AA478, 0xE8C7B756, 0x242070DB], _big)),
        ("CRC-32 table (%s)" % _e, "CRC-32", _dwords([0x00000000, 0x77073096, 0xEE0E612C, 0x990951BA], _big)),
        ("Blowfish P-array (%s)" % _e, "Blowfish", _dwords([0x243F6A88, 0x85A308D3, 0x13198A2E], _big)),
        ("TEA or XTEA delta (%s)" % _e, "TEA", _dwords([0x9E3779B9], _big)),
        ("RC5 or RC6 constants (%s)" % _e, "RC5 or RC6", _dwords([0xB7E15163, 0x9E3779B9], _big)),
    ]


def value_index(cancelled=lambda: False):
    index = collections.defaultdict(set)
    for fea in idautils.Functions():
        if cancelled():
            break
        f = ida_funcs.get_func(fea)
        if not f or (f.flags & ida_funcs.FUNC_LIB) or f.end_ea - f.start_ea > 0x4000:
            continue
        for ea in heads(f.start_ea, f.end_ea):
            for n in (0, 1):
                t = op_type(ea, n)
                if t in (ida_ua.o_displ, ida_ua.o_imm, ida_ua.o_mem):
                    v = op_value(ea, n)
                    if v >= 0x1000:
                        index[v].add(f.start_ea)
    return index


def scan_crypto_constants(cancelled=lambda: False):
    rows = []
    index = None
    base = ida_nalt.get_imagebase()
    for seg_ea in idautils.Segments():
        seg = ida_segment.getseg(seg_ea)
        size = seg.end_ea - seg.start_ea
        if size <= 0 or size > 64 << 20:
            continue
        data = ida_bytes.get_bytes(seg.start_ea, size)
        if not data:
            continue
        for name, family, needle in CONSTANTS:
            if cancelled():
                return rows
            pos, count = data.find(needle), 0
            while pos != -1 and count < 12:
                count += 1
                ea = seg.start_ea + pos
                users = set()
                head = ida_bytes.get_item_head(ea)
                for ref in set(idautils.DataRefsTo(ea)) | set(idautils.DataRefsTo(head)) | set(idautils.CodeRefsTo(ea, 0)):
                    f = ida_funcs.get_func(ref)
                    if f:
                        users.add(f.start_ea)
                f = ida_funcs.get_func(ea)
                if f:
                    users.add(f.start_ea)
                if not users:
                    if index is None:
                        index = value_index(cancelled)
                    for v in (ea, ea - base, head, head - base):
                        users |= index.get(v, set())
                rows.append({"name": name, "family": family, "ea": ea, "functions": sorted(users)})
                pos = data.find(needle, pos + 1)
    return rows


def rc4_like(func):
    if func.end_ea - func.start_ea > 0x400:
        return False
    full, loops, stores = 0, 0, 0
    for ea in heads(func.start_ea, func.end_ea):
        m = mnemonic(ea)
        if m == "cmp" and op_type(ea, 1) == ida_ua.o_imm and op_value(ea, 1) == 0x100:
            full += 1
        if (m.startswith("j") and m != "jmp" or m.startswith("loop")) and op_type(ea, 0) in DIRECT and func.start_ea <= op_value(ea, 0) <= ea:
            loops += 1
        if m == "mov" and op_type(ea, 0) in MEMORY and operand_width(ea, 0) == 1:
            stores += 1
    return full >= 2 and loops >= 2 and stores >= 3


def entropy_distinct(data):
    return len(set(data))


def key_candidates(functions, cancelled=lambda: False):
    rows, seen = [], set()

    def add(ea, raw, text, why, data_ptr, data_len, func):
        if (ea, raw) in seen:
            return
        seen.add((ea, raw))
        rows.append({"ea": ea, "key": raw, "text": text, "why": why, "data": data_ptr, "length": data_len, "function": func})

    for fea, label in functions.items():
        if cancelled():
            break
        for call in sorted(set(idautils.CodeRefsTo(fea, 0))):
            ptrs, length = call_args(call)
            texts = []
            for ptr in ptrs:
                raw = c_string(ptr, 33)
                if raw and 8 <= len(raw) <= 32 and printable_score(raw) >= 0.99 and len(set(raw)) >= 5:
                    texts.append((ptr, raw))
            if texts:
                for ptr, raw in texts:
                    others = [p for p in ptrs if p != ptr]
                    add(ptr, raw, raw.decode("latin-1"), "text passed to %s (%s)" % (function_name(fea), label), others[0] if others else None, length, function_at(call))
                continue
            for ptr in ptrs:
                size = ida_bytes.get_item_size(ptr)
                for width in ((size,) if size in (16, 24, 32) else (16,)):
                    blob = ida_bytes.get_bytes(ptr, width) or b""
                    if len(blob) == width and entropy_distinct(blob) >= width * 0.6:
                        others = [p for p in ptrs if p != ptr]
                        add(ptr, blob, None, "%d bytes passed to %s (%s)" % (width, function_name(fea), label), others[0] if others else None, length, function_at(call))
        f = ida_funcs.get_func(fea)
        if f:
            for ea in heads(f.start_ea, f.end_ea):
                for n in (0, 1):
                    if op_type(ea, n) == ida_ua.o_mem:
                        ptr = op_value(ea, n)
                        if not in_data(ptr):
                            continue
                        raw = c_string(ptr, 33)
                        if raw and 8 <= len(raw) <= 32 and printable_score(raw) >= 0.99 and len(set(raw)) >= 6:
                            add(ptr, raw, raw.decode("latin-1"), "text inside %s (%s)" % (function_name(fea), label), None, None, function_name(fea))
    return rows


DECRYPTED = []


def verify_keys(keys):
    del DECRYPTED[:]
    for row in keys:
        row["verified"] = None
        if not row["data"] or not row["length"]:
            continue
        data = ida_bytes.get_bytes(row["data"], min(row["length"], 0x10000)) or b""
        for score, label, key in crypto.auto(data, [row["key"]]):
            try:
                if label.startswith("aes-cbc (iv"):
                    plain = crypto.aes_cbc(data[16:], key, data[:16])
                else:
                    plain = crypto.run(label, data, key, b"", True)
            except Exception:
                continue
            row["verified"] = (label, plain)
            DECRYPTED.append((plain, "decrypted with %s at %X" % (label, row["ea"]), row["data"]))
            break
    proven = {r["data"] for r in keys if r["verified"]}
    keys[:] = [r for r in keys if r["verified"] or r["ea"] not in proven]
    keys.sort(key=lambda r: (r["verified"] is None, r["text"] is None))
    return keys


def find_crypto(cancelled=lambda: False):
    hits = scan_crypto_constants(cancelled)
    functions = {}
    for h in hits:
        if h["family"] in ("Base64", "CRC-32"):
            continue
        for fea in h["functions"]:
            functions.setdefault(fea, set()).add(h["family"])
    for fea in idautils.Functions():
        if cancelled():
            break
        f = ida_funcs.get_func(fea)
        if f and not (f.flags & ida_funcs.FUNC_LIB) and rc4_like(f):
            functions.setdefault(fea, set()).add("RC4")
    labelled = {fea: ", ".join(sorted(fams)) for fea, fams in functions.items()}
    keys = verify_keys(key_candidates(labelled, cancelled))
    return hits, labelled, keys


def name_crypto(labelled):
    for fea, fams in labelled.items():
        slug = re.sub(r"[^a-z0-9]+", "_", fams.lower()).strip("_")
        ida_name.set_name(fea, "crypto_%s_%X" % (slug, fea), ida_name.SN_NOWARN | ida_name.SN_NOCHECK)


def name_handlers(rows):
    for r in rows:
        slug = re.sub(r"[^a-z0-9]+", "_", r["kind"]).strip("_")
        ida_name.set_name(r["handler"], "vmh_%02X_%s" % (r["cases"][0] if isinstance(r["cases"][0], int) else 0, slug), ida_name.SN_NOWARN | ida_name.SN_NOCHECK)
        idc.set_cmt(r["handler"], "alsoRE: looks like '%s' (%s)" % (r["kind"], r["summary"]), 1)


def name_stubs(rows):
    for s in rows:
        suffix = "%X" % s["id"] if s["id"] is not None else "%X" % s["stub"]
        ida_name.set_name(s["stub"], "vm_stub_%s" % suffix, ida_name.SN_NOWARN | ida_name.SN_NOCHECK)


TEXT = {
    "en": {
        "xor": "XOR decoder", "dispatcher": "VM dispatchers", "stubs": "VM stubs", "handlers": "VM handlers",
        "bytes": "Bytes", "selection": "Selection", "address": "Address", "length": "Length", "crib": "Known text", "analyze": "Analyze",
        "score": "Score", "method": "Method", "key": "Key", "result": "Result", "comment": "Comment", "patch": "Patch bytes", "copy": "Copy",
        "find_decoders": "Find decoder functions", "apply_all": "Add comments", "scan": "Scan", "function": "Function", "block": "Block",
        "cases": "Cases", "back": "Returns", "fetch": "Fetches opcode", "yes": "yes", "no": "no", "to_handlers": "Analyze handlers",
        "name": "Name them", "export": "Export JSON", "stub": "Stub", "target": "Target", "pushes": "Saved", "id": "Id pushed", "shared": "Shared by",
        "into": "Into dispatcher", "opcode": "Opcode", "handler": "Handler", "size": "Instructions", "kind": "Looks like", "summary": "Instructions in it",
        "decoder": "Decoder", "blob": "Data", "need_sel": "Select bytes in the disassembly first, or enter an address and a length.",
        "none": "Nothing found.", "working": "Scanning…", "note": "These are heuristics. Use them to decide where to look.", "dispatcher_pick": "Dispatcher",
        "saved": "Saved", "done": "Done", "decoders": "Decoders", "call": "Call",
        "links": "Links", "keys": "Keys", "decrypt": "Decrypter", "lifter": "VM lifter",
        "find_links": "Find links", "deep": "Also look for XOR-hidden text", "filter": "Filter", "all": "All", "kind_col": "Kind", "value": "Value", "source": "Found in",
        "export_csv": "Export CSV", "comment_sel": "Comment in IDA", "stack_note": "Built from strings, decoded blobs, stack strings and decrypted data.",
        "find_keys": "Find crypto and keys", "constants": "Crypto constants found", "functions_found": "Functions that use them", "candidates": "Key candidates",
        "confidence": "Result", "verified": "decrypts to", "unverified": "not verified", "name_funcs": "Name the functions", "to_decrypter": "Send to decrypter",
        "algorithm": "Algorithm", "key_field": "Key", "iv_field": "IV or nonce", "as_text": "text", "as_hex": "hex", "unpad": "Remove padding", "run": "Decrypt", "auto": "Try every algorithm",
        "save_file": "Save to file", "output": "Output", "data_source": "Data", "tried": "Algorithm and key that gave readable output",
        "code_at": "Bytecode", "find_code": "Find bytecode", "analyze_vm": "Analyze the VM", "decode": "Decode bytecode", "lift": "Lift to pseudo-C", "operand_bytes": "Operand bytes",
        "stack_change": "Stack", "semantic": "Does", "jump_base": "Jump targets count from", "start_of_code": "the start of the code", "after_operand": "the end of the instruction",
        "listing": "Listing", "pseudo": "Pseudo-code", "comment_code": "Comment the bytecode", "no_dispatcher": "Scan for dispatchers first, in the VM dispatchers tab.", "pc_reg": "Program counter", "sp_reg": "Stack pointer",
        "bytes_read": "bytes read", "need_vm": "Analyze the VM first.",
    },
    "tr": {
        "xor": "XOR çözücü", "dispatcher": "VM dispatcher", "stubs": "VM stub", "handlers": "VM handler",
        "bytes": "Baytlar", "selection": "Seçim", "address": "Adres", "length": "Uzunluk", "crib": "Bilinen metin", "analyze": "Çöz",
        "score": "Puan", "method": "Yöntem", "key": "Anahtar", "result": "Sonuç", "comment": "Yorum ekle", "patch": "Baytları yamala", "copy": "Kopyala",
        "find_decoders": "Çözücü fonksiyonları bul", "apply_all": "Yorumları ekle", "scan": "Tara", "function": "Fonksiyon", "block": "Blok",
        "cases": "Durum sayısı", "back": "Geri dönüş", "fetch": "Opcode okuyor", "yes": "evet", "no": "hayır", "to_handlers": "Handler'ları çöz",
        "name": "İsimlendir", "export": "JSON aktar", "stub": "Stub", "target": "Hedef", "pushes": "Kaydedilen", "id": "Push edilen id", "shared": "Ortak kullanım",
        "into": "Dispatcher'a gidiyor", "opcode": "Opcode", "handler": "Handler", "size": "Komut", "kind": "Benziyor", "summary": "İçindeki komutlar",
        "decoder": "Çözücü", "blob": "Veri", "need_sel": "Önce disassembly'de bayt seçin ya da bir adres ve uzunluk girin.",
        "none": "Bir şey bulunamadı.", "working": "Taranıyor…", "note": "Bunlar tahmindir. Nereye bakacağınıza karar vermek için kullanın.", "dispatcher_pick": "Dispatcher",
        "saved": "Kaydedildi", "done": "Bitti", "decoders": "Çözücüler", "call": "Çağrı",
        "links": "Linkler", "keys": "Anahtarlar", "decrypt": "Şifre çözücü", "lifter": "VM lifter",
        "find_links": "Linkleri bul", "deep": "XOR ile gizlenmiş metinleri de ara", "filter": "Filtre", "all": "Hepsi", "kind_col": "Tür", "value": "Değer", "source": "Bulunduğu yer",
        "export_csv": "CSV aktar", "comment_sel": "IDA'ya yorum ekle", "stack_note": "Dizgelerden, çözülmüş verilerden, stack dizgelerinden ve şifresi çözülmüş verilerden derlenir.",
        "find_keys": "Kripto ve anahtarları bul", "constants": "Bulunan kripto sabitleri", "functions_found": "Bunları kullanan fonksiyonlar", "candidates": "Anahtar adayları",
        "confidence": "Sonuç", "verified": "şuna çözülüyor", "unverified": "doğrulanmadı", "name_funcs": "Fonksiyonları isimlendir", "to_decrypter": "Çözücüye gönder",
        "algorithm": "Algoritma", "key_field": "Anahtar", "iv_field": "IV veya nonce", "as_text": "metin", "as_hex": "hex", "unpad": "Dolguyu kaldır", "run": "Çöz", "auto": "Tüm algoritmaları dene",
        "save_file": "Dosyaya kaydet", "output": "Çıktı", "data_source": "Veri", "tried": "Okunur çıktı veren algoritma ve anahtar",
        "code_at": "Bytecode", "find_code": "Bytecode bul", "analyze_vm": "VM'i çöz", "decode": "Bytecode'u çöz", "lift": "Pseudo-C'ye çevir", "operand_bytes": "Operand baytı",
        "stack_change": "Stack", "semantic": "Yaptığı", "jump_base": "Atlama hedefi sayılır", "start_of_code": "kodun başından", "after_operand": "komutun sonundan",
        "listing": "Liste", "pseudo": "Pseudo-kod", "comment_code": "Bytecode'a yorum ekle", "no_dispatcher": "Önce VM dispatcher sekmesinde tarama yapın.", "pc_reg": "Program sayacı", "sp_reg": "Stack işaretçisi",
        "bytes_read": "bayt okundu", "need_vm": "Önce VM'i çözün.",
    },
}


def language():
    try:
        path = os.path.join(os.environ.get("APPDATA", ""), "dev.alsore.app", "settings.json")
        with open(path, encoding="utf-8") as f:
            lang = (json.load(f).get("language") or "").lower()
    except Exception:
        lang = ""
    return "tr" if lang.startswith("tr") else "en"


def tr(key):
    return TEXT[language()].get(key) or TEXT["en"][key]


def hexa(ea):
    return "%X" % ea


def build_window(parent):
    from PySide6 import QtCore, QtGui, QtWidgets

    RED = "#e5090f"
    state = {"dispatchers": [], "stubs": [], "handlers": [], "candidates": [], "sites": []}

    def table(columns):
        t = QtWidgets.QTableWidget(0, len(columns))
        t.setHorizontalHeaderLabels(columns)
        t.setEditTriggers(QtWidgets.QAbstractItemView.NoEditTriggers)
        t.setSelectionBehavior(QtWidgets.QAbstractItemView.SelectRows)
        t.setSelectionMode(QtWidgets.QAbstractItemView.SingleSelection)
        t.verticalHeader().setVisible(False)
        t.horizontalHeader().setStretchLastSection(True)
        t.setAlternatingRowColors(True)
        t.horizontalHeader().setSortIndicator(-1, QtCore.Qt.AscendingOrder)
        return t

    def fill(t, rows, mono=()):
        t.setSortingEnabled(False)
        t.setRowCount(len(rows))
        font = QtGui.QFontDatabase.systemFont(QtGui.QFontDatabase.FixedFont)
        for r, row in enumerate(rows):
            for c, value in enumerate(row):
                item = QtWidgets.QTableWidgetItem()
                if isinstance(value, (int, float)) and not isinstance(value, bool):
                    item.setData(QtCore.Qt.DisplayRole, value)
                else:
                    item.setText(str(value))
                if c in mono:
                    item.setFont(font)
                t.setItem(r, c, item)
        t.resizeColumnsToContents()
        t.setSortingEnabled(True)

    def button(label, slot, primary=False):
        b = QtWidgets.QPushButton(label)
        if primary:
            b.setStyleSheet("QPushButton { background: %s; color: white; border: 0; padding: 5px 14px; font-weight: 600; } QPushButton:hover { background: #ff2a30; }" % RED)
        b.clicked.connect(slot)
        return b

    def wait(text):
        ida_kernwin.show_wait_box(text)

    def cancelled():
        return ida_kernwin.user_cancelled()

    def jump_to(t, column, offset=0):
        row = t.currentRow()
        if row >= 0:
            ida_kernwin.jumpto(int(t.item(row, column).text(), 16))

    root = QtWidgets.QVBoxLayout(parent)
    root.setContentsMargins(8, 8, 8, 8)
    head = QtWidgets.QLabel('<span style="font-size:16px;font-weight:700">also<span style="color:%s">RE</span></span>&nbsp;&nbsp;<span style="color:gray">%s</span>' % (RED, tr("note")))
    root.addWidget(head)
    tabs = QtWidgets.QTabWidget()
    root.addWidget(tabs)


    page = QtWidgets.QWidget()
    lay = QtWidgets.QVBoxLayout(page)
    form = QtWidgets.QHBoxLayout()
    addr = QtWidgets.QLineEdit()
    addr.setPlaceholderText(tr("address") + " (0x…)")
    size = QtWidgets.QLineEdit()
    size.setPlaceholderText(tr("length"))
    size.setMaximumWidth(90)
    crib = QtWidgets.QLineEdit()
    crib.setPlaceholderText(tr("crib") + " (http, C:\\, This program…)")
    form.addWidget(addr)
    form.addWidget(size)
    form.addWidget(crib)
    lay.addLayout(form)
    candidates = table([tr("score"), tr("method"), tr("key"), tr("result")])
    lay.addWidget(candidates, 2)
    shown = QtWidgets.QPlainTextEdit()
    shown.setReadOnly(True)
    shown.setFont(QtGui.QFontDatabase.systemFont(QtGui.QFontDatabase.FixedFont))
    lay.addWidget(shown, 1)

    def selected_bytes():
        ok, start, end = ida_kernwin.read_range_selection(None)
        if ok and end > start:
            addr.setText("0x%X" % start)
            size.setText(str(end - start))
        try:
            a = int(addr.text().strip(), 0)
            n = int(size.text().strip(), 0)
        except ValueError:
            return None, None
        return a, ida_bytes.get_bytes(a, min(n, 0x10000))

    def analyze():
        a, data = selected_bytes()
        if not data:
            ida_kernwin.warning(tr("need_sel"))
            return
        state["candidates"] = analyze_bytes(data, crib.text().encode("latin-1", "ignore"))
        state["at"] = a
        fill(candidates, [(round(s, 2), m, k.hex(" "), preview(o, 60)) for s, m, k, o in state["candidates"]], mono=(2, 3))
        if state["candidates"]:
            candidates.selectRow(0)

    def show_candidate():
        row = candidates.currentRow()
        if 0 <= row < len(state["candidates"]):
            shown.setPlainText(preview(state["candidates"][row][3], 4000))

    def current():
        row = candidates.currentRow()
        return state["candidates"][row] if 0 <= row < len(state["candidates"]) else None

    def add_comment():
        c = current()
        if c:
            idc.set_cmt(state["at"], "alsoRE: " + preview(c[3], 200), 1)

    def patch():
        c = current()
        if c and ida_kernwin.ask_yn(ida_kernwin.ASKBTN_NO, "Overwrite the bytes at 0x%X with the decoded text?" % state["at"]) == ida_kernwin.ASKBTN_YES:
            ida_bytes.patch_bytes(state["at"], c[3])

    candidates.itemSelectionChanged.connect(show_candidate)
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("analyze"), analyze, True))
    row.addWidget(button(tr("comment"), add_comment))
    row.addWidget(button(tr("patch"), patch))
    row.addWidget(button(tr("copy"), lambda: QtWidgets.QApplication.clipboard().setText(shown.toPlainText())))
    row.addStretch()
    lay.addLayout(row)

    lay.addWidget(QtWidgets.QLabel("<b>%s</b>" % tr("decoders")))
    sites = table([tr("score"), tr("call"), tr("decoder"), tr("blob"), tr("key"), tr("result")])
    lay.addWidget(sites, 2)

    def find_decoders():
        wait(tr("working"))
        try:
            state["sites"] = decode_sites(find_xor_decoders(cancelled))
        finally:
            ida_kernwin.hide_wait_box()
        fill(sites, [(round(s["score"], 2), hexa(s["call"]), function_name(s["decoder"]), hexa(s["blob"]), s["key"].hex(" "), preview(s["plain"], 70)) for s in state["sites"]], mono=(1, 3, 4, 5))

    def comment_all():
        for s in state["sites"]:
            if s["score"] >= 0.85:
                idc.set_cmt(s["blob"], "alsoRE: " + preview(s["plain"], 200), 1)
        ida_kernwin.info(tr("done"))

    sites.doubleClicked.connect(lambda: jump_to(sites, 3))
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("find_decoders"), find_decoders, True))
    row.addWidget(button(tr("apply_all"), comment_all))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("xor"))


    page = QtWidgets.QWidget()
    lay = QtWidgets.QVBoxLayout(page)
    disp = table([tr("score"), tr("function"), tr("block"), tr("cases"), tr("back"), tr("fetch")])
    lay.addWidget(disp)

    def scan_dispatchers():
        wait(tr("working"))
        try:
            state["dispatchers"] = find_dispatchers(cancelled=cancelled)
        finally:
            ida_kernwin.hide_wait_box()
        fill(disp, [(d["score"], function_name(d["func"]), hexa(d["block"]), d["cases"], d["back"], tr("yes") if d["fetch"] else tr("no")) for d in state["dispatchers"]], mono=(2,))
        pick.clear()
        pick.addItems(["%s  %s  (%d)" % (function_name(d["func"]), hexa(d["jump"]), d["cases"]) for d in state["dispatchers"]])
        if not state["dispatchers"]:
            ida_kernwin.info(tr("none"))

    disp.doubleClicked.connect(lambda: jump_to(disp, 2))
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("scan"), scan_dispatchers, True))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("dispatcher"))


    page = QtWidgets.QWidget()
    lay = QtWidgets.QVBoxLayout(page)
    stubs = table([tr("score"), tr("stub"), tr("target"), tr("pushes"), tr("id"), tr("shared"), tr("into")])
    lay.addWidget(stubs)

    def scan_stubs():
        wait(tr("working"))
        try:
            if not state["dispatchers"]:
                state["dispatchers"] = find_dispatchers(cancelled=cancelled)
            state["stubs"] = find_vm_stubs(state["dispatchers"], cancelled)
        finally:
            ida_kernwin.hide_wait_box()
        fill(stubs, [(s["score"], hexa(s["stub"]), function_name(s["target"]), s["pushes"], "" if s["id"] is None else "0x%X" % s["id"], s["shared"], tr("yes") if s["into_dispatcher"] else tr("no")) for s in state["stubs"]], mono=(1, 4))
        if not state["stubs"]:
            ida_kernwin.info(tr("none"))

    stubs.doubleClicked.connect(lambda: jump_to(stubs, 1))
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("scan"), scan_stubs, True))
    row.addWidget(button(tr("name"), lambda: name_stubs(state["stubs"])))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("stubs"))


    page = QtWidgets.QWidget()
    lay = QtWidgets.QVBoxLayout(page)
    top = QtWidgets.QHBoxLayout()
    top.addWidget(QtWidgets.QLabel(tr("dispatcher_pick")))
    pick = QtWidgets.QComboBox()
    pick.setMinimumWidth(300)
    top.addWidget(pick, 1)
    lay.addLayout(top)
    handlers = table([tr("opcode"), tr("handler"), tr("size"), tr("kind"), tr("summary")])
    lay.addWidget(handlers)

    def analyze_chosen():
        i = pick.currentIndex()
        if i < 0 or i >= len(state["dispatchers"]):
            ida_kernwin.info(tr("none"))
            return
        d = state["dispatchers"][i]
        state["handlers"] = analyze_handlers(d["func"], d["jump"])
        fill(handlers, [(",".join("%02X" % c if isinstance(c, int) else str(c) for c in r["cases"]), hexa(r["handler"]), r["size"], r["kind"], r["summary"]) for r in state["handlers"]], mono=(0, 1))

    def export():
        path, _ = QtWidgets.QFileDialog.getSaveFileName(parent, tr("export"), "vm_handlers.json", "JSON (*.json)")
        if path:
            with open(path, "w", encoding="utf-8") as f:
                json.dump([dict(r, handler="0x%X" % r["handler"]) for r in state["handlers"]], f, indent=2)

    handlers.doubleClicked.connect(lambda: jump_to(handlers, 1))
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("to_handlers"), analyze_chosen, True))
    row.addWidget(button(tr("name"), lambda: name_handlers(state["handlers"])))
    row.addWidget(button(tr("export"), export))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("handlers"))


    page = QtWidgets.QWidget()
    links_page = page
    lay = QtWidgets.QVBoxLayout(page)
    top = QtWidgets.QHBoxLayout()
    deep_box = QtWidgets.QCheckBox(tr("deep"))
    kind_pick = QtWidgets.QComboBox()
    kind_pick.addItem(tr("all"))
    kind_pick.addItems(KINDS + ["text"])
    search = QtWidgets.QLineEdit()
    search.setPlaceholderText(tr("filter"))
    top.addWidget(deep_box)
    top.addStretch()
    top.addWidget(kind_pick)
    top.addWidget(search, 1)
    lay.addLayout(top)
    links = table([tr("kind_col"), tr("value"), tr("source"), tr("address"), tr("function")])
    lay.addWidget(links)
    note = QtWidgets.QLabel(tr("stack_note"))
    note.setStyleSheet("color: gray")
    lay.addWidget(note)

    def show_links():
        kind = kind_pick.currentText()
        needle = search.text().lower()
        rows = [r for r in state["links"] if (kind == tr("all") or r["kind"] == kind) and needle in (r["value"] + r["source"]).lower()]
        state["shown_links"] = rows
        fill(links, [(r["kind"], r["value"], r["source"], hexa(r["ea"]), r["function"]) for r in rows], mono=(1, 3))

    def find_links():
        wait(tr("working"))
        try:
            state["links"] = collect_links(deep_box.isChecked(), cancelled)
        finally:
            ida_kernwin.hide_wait_box()
        show_links()
        if not state["links"]:
            ida_kernwin.info(tr("none"))

    def export_links():
        path, _ = QtWidgets.QFileDialog.getSaveFileName(parent, tr("export_csv"), "links.csv", "CSV (*.csv)")
        if path:
            import csv

            with open(path, "w", newline="", encoding="utf-8") as f:
                w = csv.writer(f)
                w.writerow(["kind", "value", "source", "address", "function"])
                for r in state["shown_links"]:
                    w.writerow([r["kind"], r["value"], r["source"], hexa(r["ea"]), r["function"]])

    def comment_link():
        row = links.currentRow()
        if 0 <= row < len(state["shown_links"]):
            r = state["shown_links"][row]
            idc.set_cmt(r["ea"], "alsoRE: %s %s" % (r["kind"], r["value"]), 1)

    kind_pick.currentIndexChanged.connect(lambda _: show_links())
    search.textChanged.connect(lambda _: show_links())
    links.doubleClicked.connect(lambda: jump_to(links, 3))
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("find_links"), find_links, True))
    row.addWidget(button(tr("comment_sel"), comment_link))
    row.addWidget(button(tr("export_csv"), export_links))
    row.addStretch()
    lay.addLayout(row)
    state["links"], state["shown_links"] = [], []
    tabs.addTab(page, tr("links"))


    page = QtWidgets.QWidget()
    decrypt_page = page
    lay = QtWidgets.QVBoxLayout(page)
    grid = QtWidgets.QGridLayout()
    d_addr = QtWidgets.QLineEdit()
    d_addr.setPlaceholderText(tr("address") + " (0x…)")
    d_len = QtWidgets.QLineEdit()
    d_len.setPlaceholderText(tr("length"))
    d_len.setMaximumWidth(90)
    d_algo = QtWidgets.QComboBox()
    for ident, label, needs in crypto.ALGORITHMS:
        d_algo.addItem(label, ident)
    d_key = QtWidgets.QLineEdit()
    d_key.setPlaceholderText(tr("key_field"))
    d_kind = QtWidgets.QComboBox()
    d_kind.addItems([tr("as_text"), tr("as_hex")])
    d_iv = QtWidgets.QLineEdit()
    d_iv.setPlaceholderText(tr("iv_field") + " (hex)")
    d_unpad = QtWidgets.QCheckBox(tr("unpad"))
    d_unpad.setChecked(True)
    grid.addWidget(QtWidgets.QLabel(tr("data_source")), 0, 0)
    grid.addWidget(d_addr, 0, 1)
    grid.addWidget(d_len, 0, 2)
    grid.addWidget(QtWidgets.QLabel(tr("algorithm")), 1, 0)
    grid.addWidget(d_algo, 1, 1, 1, 2)
    grid.addWidget(QtWidgets.QLabel(tr("key_field")), 2, 0)
    grid.addWidget(d_key, 2, 1)
    grid.addWidget(d_kind, 2, 2)
    grid.addWidget(QtWidgets.QLabel(tr("iv_field")), 3, 0)
    grid.addWidget(d_iv, 3, 1)
    grid.addWidget(d_unpad, 3, 2)
    lay.addLayout(grid)
    d_out = QtWidgets.QPlainTextEdit()
    d_out.setReadOnly(True)
    d_out.setFont(QtGui.QFontDatabase.systemFont(QtGui.QFontDatabase.FixedFont))
    lay.addWidget(d_out, 1)

    def read_input():
        ok, start, end = ida_kernwin.read_range_selection(None)
        if ok and end > start and not d_addr.text().strip():
            d_addr.setText("0x%X" % start)
            d_len.setText(str(end - start))
        ea = int(d_addr.text().strip(), 0)
        n = int(d_len.text().strip(), 0)
        return ea, ida_bytes.get_bytes(ea, min(n, 1 << 20)) or b""

    def read_key():
        return crypto.parse_key(d_key.text(), "hex" if d_kind.currentIndex() == 1 else "text")

    def read_iv():
        text = d_iv.text().strip()
        if not text:
            return b""
        try:
            return crypto.parse_key(text, "hex")
        except Exception:
            return crypto.parse_key(text, "text")

    def show_output(ea, data):
        state["decrypted"] = (ea, data)
        head = "%d %s   %s\n\n" % (len(data), tr("bytes_read"), data[:32].hex(" "))
        d_out.setPlainText(head + preview(data, 6000))

    def decrypt_now():
        try:
            ea, data = read_input()
            out = crypto.run(d_algo.currentData(), data, read_key(), read_iv(), d_unpad.isChecked())
        except Exception as e:
            d_out.setPlainText(str(e))
            return
        show_output(ea, out)

    def try_all():
        try:
            ea, data = read_input()
        except Exception as e:
            d_out.setPlainText(str(e))
            return
        keys = [read_key()] if d_key.text().strip() else [k["key"] for k in state.get("key_rows", [])]
        if not keys:
            d_out.setPlainText(tr("none"))
            return
        found = crypto.auto(data, keys)
        if not found:
            d_out.setPlainText(tr("none"))
            return
        lines = [tr("tried")]
        for score, label, key in found:
            lines.append("%.2f  %s  %s" % (score, label, key.decode("latin-1") if printable_score(key) >= 0.99 else key.hex()))
        d_out.setPlainText("\n".join(lines))

    def decrypted_comment():
        got = state.get("decrypted")
        if got:
            idc.set_cmt(got[0], "alsoRE: " + preview(got[1], 200), 1)

    def decrypted_patch():
        got = state.get("decrypted")
        if got and ida_kernwin.ask_yn(ida_kernwin.ASKBTN_NO, "Overwrite the bytes at 0x%X with the decrypted data?" % got[0]) == ida_kernwin.ASKBTN_YES:
            ida_bytes.patch_bytes(got[0], got[1])

    def decrypted_save():
        got = state.get("decrypted")
        if got:
            path, _ = QtWidgets.QFileDialog.getSaveFileName(parent, tr("save_file"), "decrypted.bin")
            if path:
                with open(path, "wb") as f:
                    f.write(got[1])

    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("run"), decrypt_now, True))
    row.addWidget(button(tr("auto"), try_all))
    row.addWidget(button(tr("comment"), decrypted_comment))
    row.addWidget(button(tr("patch"), decrypted_patch))
    row.addWidget(button(tr("save_file"), decrypted_save))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("decrypt"))


    page = QtWidgets.QWidget()
    keys_page = page
    lay = QtWidgets.QVBoxLayout(page)
    lay.addWidget(QtWidgets.QLabel("<b>%s</b>" % tr("constants")))
    consts = table([tr("kind_col"), tr("address"), tr("functions_found")])
    lay.addWidget(consts, 1)
    lay.addWidget(QtWidgets.QLabel("<b>%s</b>" % tr("candidates")))
    cands = table([tr("confidence"), tr("key_field"), tr("address"), tr("source"), tr("data_source")])
    lay.addWidget(cands, 2)

    def find_keys():
        wait(tr("working"))
        try:
            hits, labelled, rows = find_crypto(cancelled)
        finally:
            ida_kernwin.hide_wait_box()
        state["crypto"], state["labelled"], state["key_rows"] = hits, labelled, rows
        fill(consts, [(h["name"], hexa(h["ea"]), ", ".join(function_name(f) for f in h["functions"])) for h in hits], mono=(1,))
        shown = []
        for r in rows:
            result = "%s: %s" % (tr("verified"), preview(r["verified"][1], 50)) if r["verified"] else tr("unverified")
            key = r["text"] if r["text"] else r["key"].hex(" ")
            shown.append((result, key, hexa(r["ea"]), r["why"], hexa(r["data"]) if r["data"] else ""))
        fill(cands, shown, mono=(1, 2, 4))
        if not hits and not rows:
            ida_kernwin.info(tr("none"))

    def send_key():
        row = cands.currentRow()
        if not 0 <= row < len(state.get("key_rows", [])):
            return
        r = state["key_rows"][row]
        if r["text"]:
            d_key.setText(r["text"])
            d_kind.setCurrentIndex(0)
        else:
            d_key.setText(r["key"].hex())
            d_kind.setCurrentIndex(1)
        if r["data"]:
            d_addr.setText("0x%X" % r["data"])
        if r["length"]:
            d_len.setText(str(r["length"]))
        if r["verified"]:
            ident = r["verified"][0].split(" ")[0]
            index = d_algo.findData(ident)
            if index >= 0:
                d_algo.setCurrentIndex(index)
        tabs.setCurrentWidget(decrypt_page)

    consts.doubleClicked.connect(lambda: jump_to(consts, 1))
    cands.doubleClicked.connect(lambda: jump_to(cands, 2))
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("find_keys"), find_keys, True))
    row.addWidget(button(tr("name_funcs"), lambda: name_crypto(state.get("labelled", {}))))
    row.addWidget(button(tr("to_decrypter"), send_key))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("keys"))


    page = QtWidgets.QWidget()
    lay = QtWidgets.QVBoxLayout(page)
    info = QtWidgets.QLabel("")
    lay.addWidget(info)
    sem_table = table([tr("opcode"), tr("handler"), tr("operand_bytes"), tr("stack_change"), tr("semantic")])
    sem_table.setMaximumHeight(230)
    lay.addWidget(sem_table)
    form = QtWidgets.QHBoxLayout()
    code_addr = QtWidgets.QLineEdit()
    code_addr.setPlaceholderText(tr("code_at") + " (0x…)")
    code_pick = QtWidgets.QComboBox()
    jump_base = QtWidgets.QComboBox()
    jump_base.addItems([tr("start_of_code"), tr("after_operand")])
    form.addWidget(code_addr)
    form.addWidget(code_pick, 1)
    form.addWidget(QtWidgets.QLabel(tr("jump_base")))
    form.addWidget(jump_base)
    lay.addLayout(form)
    split = QtWidgets.QSplitter(QtCore.Qt.Horizontal)
    listing = table([tr("address"), tr("opcode"), tr("listing")])
    pseudo = QtWidgets.QPlainTextEdit()
    pseudo.setReadOnly(True)
    pseudo.setFont(QtGui.QFontDatabase.systemFont(QtGui.QFontDatabase.FixedFont))
    split.addWidget(listing)
    split.addWidget(pseudo)
    split.setSizes([380, 520])
    lay.addWidget(split, 1)

    def analyze_vm():
        if not state["dispatchers"]:
            scan_dispatchers()
        i = pick.currentIndex()
        if i < 0 or i >= len(state["dispatchers"]):
            ida_kernwin.info(tr("no_dispatcher"))
            return
        d = state["dispatchers"][i]
        wait(tr("working"))
        try:
            model = vm_model(d["func"], d["jump"])
        finally:
            ida_kernwin.hide_wait_box()
        if not model:
            ida_kernwin.info(tr("none"))
            return
        state["model"], state["vm_func"] = model, d["func"]
        info.setText("%s: <b>%s</b> &nbsp; %s: <b>%s</b>" % (tr("pc_reg"), model["pc"] or "?", tr("sp_reg"), model["sp"] or "?"))
        fill(sem_table, [(",".join("%02X" % c if isinstance(c, int) else str(c) for c in r["cases"]), hexa(r["handler"]), "", "%+d" % r["delta"], "") for r in model["rows"]], mono=(0, 1))
        sem_table.setSortingEnabled(False)
        for i, r in enumerate(model["rows"]):
            spin = QtWidgets.QSpinBox()
            spin.setRange(0, 8)
            spin.setValue(r["operand"])
            sem_table.setCellWidget(i, 2, spin)
            combo = QtWidgets.QComboBox()
            combo.addItems(SEMANTICS)
            combo.setCurrentText(r["kind"] if r["kind"] in SEMANTICS else "unknown")
            sem_table.setCellWidget(i, 4, combo)
        jump_base.setCurrentIndex(0 if any(r["absolute"] for r in model["rows"]) else 1)
        find_code()

    def vm_table():
        model = state.get("model")
        if not model:
            return None
        out = {}
        for i, r in enumerate(model["rows"]):
            sem = sem_table.cellWidget(i, 4).currentText()
            width = sem_table.cellWidget(i, 2).value()
            for c in r["cases"]:
                if isinstance(c, int):
                    out[c] = (sem, width, jump_base.currentIndex() == 0)
        return out

    def code_bytes(ea):
        seg = ida_segment.getseg(ea)
        n = min(4096, seg.end_ea - ea) if seg else 256
        return ida_bytes.get_bytes(ea, n) or b""

    def find_code():
        model = state.get("model")
        if not model:
            return
        state["code_sites"] = find_vm_code(state["vm_func"])
        table_ = vm_table()
        best = None
        code_pick.clear()
        for call, ptr in state["code_sites"]:
            ins = decode_bytecode(code_bytes(ptr), table_)
            good = bool(ins) and ins[-1]["sem"] == "halt"
            code_pick.addItem("%s  %X → %X%s" % (tr("code_at"), call, ptr, "  ✓" if good else ""), ptr)
            if good and best is None:
                best = ptr
        if best is None and state["code_sites"]:
            best = state["code_sites"][0][1]
        if best is not None:
            code_addr.setText("0x%X" % best)

    def pick_code(i):
        if i >= 0:
            code_addr.setText("0x%X" % code_pick.itemData(i))

    def decode_now():
        table_ = vm_table()
        if table_ is None:
            ida_kernwin.info(tr("need_vm"))
            return None
        try:
            ea = int(code_addr.text().strip(), 0)
        except ValueError:
            ida_kernwin.warning(tr("need_sel"))
            return None
        ins = decode_bytecode(code_bytes(ea), table_)
        state["instructions"], state["code_ea"] = ins, ea
        fill(listing, [("%04X" % i["pc"], "%02X" % i["op"], listing_line(i)) for i in ins], mono=(0, 1, 2))
        listing.sortByColumn(0, QtCore.Qt.AscendingOrder)
        pseudo.setPlainText(lift(ins))
        return ins

    def comment_code():
        if not state.get("instructions"):
            return
        for i in state["instructions"]:
            idc.set_cmt(state["code_ea"] + i["pc"], "vm: " + listing_line(i), 1)

    def export_lift():
        path, _ = QtWidgets.QFileDialog.getSaveFileName(parent, tr("export"), "vm_lifted.txt", "Text (*.txt)")
        if path:
            with open(path, "w", encoding="utf-8") as f:
                f.write("\n".join("%04X  %s" % (i["pc"], listing_line(i)) for i in state.get("instructions", [])) + "\n\n" + pseudo.toPlainText() + "\n")

    code_pick.currentIndexChanged.connect(pick_code)
    row = QtWidgets.QHBoxLayout()
    row.addWidget(button(tr("analyze_vm"), analyze_vm, True))
    row.addWidget(button(tr("decode"), decode_now))
    row.addWidget(button(tr("comment_code"), comment_code))
    row.addWidget(button(tr("save_file"), export_lift))
    row.addStretch()
    lay.addLayout(row)
    tabs.addTab(page, tr("lifter"))
    for name, at in ((links_page, 1), (keys_page, 2), (decrypt_page, 3)):
        tabs.tabBar().moveTab(tabs.indexOf(name), at)

    return {"tabs": tabs, "state": state, "analyze_chosen": analyze_chosen, "scan_dispatchers": scan_dispatchers, "scan_stubs": scan_stubs, "find_decoders": find_decoders, "analyze": analyze, "addr": addr, "size": size, "find_links": find_links, "find_keys": find_keys, "analyze_vm": analyze_vm, "decode_now": decode_now, "decrypt_now": decrypt_now, "try_all": try_all, "send_key": send_key, "d_out": d_out, "pseudo": pseudo, "cands": cands, "links": links, "listing": listing, "sem_table": sem_table, "d_addr": d_addr, "d_len": d_len, "d_key": d_key, "d_algo": d_algo, "d_kind": d_kind, "keys_page": keys_page, "links_page": links_page, "decrypt_page": decrypt_page}


class ToolkitForm(ida_kernwin.PluginForm):
    def OnCreate(self, form):
        self.parent = self.FormToPySideWidget(form)
        self.parts = build_window(self.parent)

    def OnClose(self, form):
        pass


_form = None


def show():
    global _form
    if _form is None:
        _form = ToolkitForm()
    _form.Show(NAME, options=ida_kernwin.PluginForm.WOPN_PERSIST)
    return _form


class AlsorePlugin(idaapi.plugin_t):
    flags = idaapi.PLUGIN_KEEP
    comment = "XOR decoder, VM dispatcher, stub and handler finders"
    help = "Open it from Edit > Plugins > alsoRE Toolkit"
    wanted_name = NAME
    wanted_hotkey = "Ctrl-Alt-R"

    def init(self):
        return idaapi.PLUGIN_KEEP

    def run(self, arg):
        show()

    def term(self):
        pass


def PLUGIN_ENTRY():
    return AlsorePlugin()
