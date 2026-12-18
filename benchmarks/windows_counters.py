"""Read B8 process totals at retirement. No object names, stacks or memory contents."""
import ctypes as c

kernel = c.WinDLL("kernel32", use_last_error=True)
kernel.GetCurrentProcess.restype = c.c_void_p


class Memory(c.Structure):
    # PROCESS_MEMORY_COUNTERS_EX2
    _fields_ = [("size", c.c_uint32), ("faults", c.c_uint32), ("peak", c.c_size_t),
                ("working_set", c.c_size_t), ("pools_and_pagefile", c.c_size_t*6),
                ("private_commit", c.c_size_t), ("private_ws", c.c_size_t),
                ("shared_commit", c.c_uint64)]


class Handle(c.Structure):
    _fields_ = [("handle", c.c_void_p), ("flags", c.c_uint32), ("kind", c.c_uint32)]


class Region(c.Structure):
    _fields_ = [("base", c.c_void_p), ("allocation", c.c_void_p), ("protection", c.c_uint32),
                ("size", c.c_size_t), ("state", c.c_uint32), ("protect", c.c_uint32),
                ("kind", c.c_uint32)]


def check(error):
    if error:
        raise c.WinError(error)


def entries(snapshot, category, header):
    marker = c.c_void_p()
    check(kernel.PssWalkMarkerCreate(None, c.byref(marker)))
    try:
        # Read the prefixes of PSS_VA_SPACE_ENTRY and PSS_HANDLE_ENTRY on Win64.
        buf = c.create_string_buffer({1: 80, 2: 136}[category])
        while True:
            status = kernel.PssWalkSnapshot(snapshot, category, marker, buf, len(buf))
            if status == 259:  # ERROR_NO_MORE_ITEMS
                return
            check(status)
            yield header.from_buffer(buf)
    finally:
        check(kernel.PssWalkMarkerFree(marker))


def sample(process):
    handle = c.c_void_p(int(process._handle))
    mem = Memory()
    mem.size = c.sizeof(mem)
    total = c.c_uint32()
    if not kernel.K32GetProcessMemoryInfo(handle, c.byref(mem), mem.size):
        raise c.WinError(c.get_last_error())
    if not kernel.GetProcessHandleCount(handle, c.byref(total)):
        raise c.WinError(c.get_last_error())
    gui = c.windll.user32.GetGuiResources
    result = dict(handles=total.value, gdi=gui(handle, 0), user=gui(handle, 1),
                  private_commit=mem.private_commit, private_ws=mem.private_ws)
    if c.sizeof(c.c_void_p) == 8:
        snapshot = c.c_void_p()
        # VA space, handles, basic information and type-specific information.
        check(kernel.PssCaptureSnapshot(handle, 0x800 | 4 | 16 | 32, 0, c.byref(snapshot)))
        try:
            types = [h.kind for h in entries(snapshot, 2, Handle)]
            result.update(mutex=types.count(3), section=types.count(5),
                          mapped=sum(r.size for r in entries(snapshot, 1, Region)
                                     if r.state == 0x1000 and r.kind == 0x40000))
        finally:
            check(kernel.PssFreeSnapshot(c.c_void_p(kernel.GetCurrentProcess()), snapshot))
    return mem.working_set, result
