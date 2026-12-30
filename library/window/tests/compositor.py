"""A compositor with no screen that holds `examples/triangle` and the package `events` to what they are to do.

`window.py` runs it, on Linux. `triangle` has Vulkan's validation layer, and it fails on each thing that this says.

It speaks Wayland's protocol itself, so it sees each request and sends each event when it wants to. It resizes the window
and changes its scale while the program draws, and checks for each picture:

- that it has as many pixels as the size and the scale that the program last answered to make,
- that it is shown as large as that size,
- that the triangle covers as much of it as its corners say, in its colors and not mirrored.

`events` presents nothing and prints what it is told, which is compared: this compositor types, moves the pointer and touches.

Where it lacks `zxdg_decoration_manager_v1`, as GNOME's does, the program has to draw a title bar, which is looked at and used.

Pictures come by `wl_shm`, as Mesa's software driver gives them, or as a dma-buf where the machine has a GPU. NVIDIA's proprietary
driver shows blocks whatever it is offered, and calls them rows where rows are all there is. So blocks are offered too, as a desktop does.
"""

import array
import contextlib
import fcntl
import mmap
import os
import select
import socket
import struct
import subprocess
import sys
import tempfile
import time

import picture
import portal
import virtual_pad

# What the program is offered, each in the version that is spoken here.
GLOBALS = {
    "wl_compositor": 6,
    "wl_shm": 1,
    "xdg_wm_base": 6,
    "wl_seat": 9,
    "wl_output": 4,
    "wl_subcompositor": 1,
}
# What some compositors lack. Without the first two a scale is a whole number, and the program draws no less.
MORE = {
    "wp_viewporter": 1,
    "wp_fractional_scale_manager_v1": 1,
    "zxdg_decoration_manager_v1": 1,
    "wp_cursor_shape_manager_v1": 1,
    "wp_pointer_warp_v1": 1,
    "wl_data_device_manager": 3,
    "zwp_text_input_manager_v3": 1,
    "zxdg_exporter_v2": 1,
}
# One with nothing but what each has, one as GNOME's, where a program draws its own title bar, and one that wants the same with
# whole scales.
PLAIN = {*MORE, "wl_subcompositor"}
OWN_BAR = {"zxdg_decoration_manager_v1"}
OWN_WHOLE_BAR = {"zxdg_decoration_manager_v1", "wp_viewporter", "wp_fractional_scale_manager_v1"}
DMABUF = ("zwp_linux_dmabuf_v1", 4)
XRGB8888 = 0x34325258
ARGB8888 = 0x34325241
# The modifiers of `drm_fourcc.h` that are read here: rows one after another, and the blocks of NVIDIA's GPUs from Turing to Ada, by
# how many GOBs high one is.
ROWS = 0
BLOCKS = {0x0300000000606010 | height_log2: 1 << height_log2 for height_log2 in range(6)}
GOB_WIDTH, GOB_ROWS, GOB_SIZE = 64, 8, 512
SECTOR_WIDTH = 16
DMA_BUF_IOCTL_SYNC = 0x40086200
READ_START, READ_END = 1, 5

# How long a step may take. Software drawing on a busy machine is slow.
STEP_S = 20.0

# Keys by their numbers in `linux/input-event-codes.h`, which X's keymaps have 8 higher.
E, A, QUOTE, SHIFT, C, F4 = 18, 30, 40, 42, 46, 62
FUNCTIONS = [*range(59, 69), 87, 88, 183]
# The bits of X's modifiers.
SHIFT_ON, CONTROL_ON = 1, 4
# A layout with Latin letters, and one with Cyrillic ones.
KEYMAP = """
xkb_keymap {
    xkb_keycodes {
        minimum = 8; maximum = 255;
        <E> = 26; <A> = 38; <QUOTE> = 48; <SHIFT> = 50; <C> = 54; FUNCTION_CODES
    };
    xkb_types {
        type "ONE_LEVEL" { modifiers = none; level_name[Level1] = "Any"; };
        type "TWO_LEVEL" { modifiers = Shift; map[Shift] = Level2; };
    };
    xkb_compatibility { };
    xkb_symbols {
        key <E> { type = "TWO_LEVEL", symbols[1] = [e, E], symbols[2] = [Cyrillic_u, Cyrillic_U] };
        key <A> { type = "TWO_LEVEL", symbols[1] = [a, A], symbols[2] = [Cyrillic_ef, Cyrillic_EF] };
        key <C> { type = "TWO_LEVEL", symbols[1] = [c, C], symbols[2] = [Cyrillic_es, Cyrillic_ES] };
        key <QUOTE> { type = "ONE_LEVEL", symbols[1] = [dead_acute] };
        key <SHIFT> { type = "ONE_LEVEL", repeat = No, symbols[1] = [Shift_L] };
        FUNCTION_KEYS
    };
};
""".replace("FUNCTION_CODES", " ".join(f"<F{at}> = {code + 8};" for at, code in enumerate(FUNCTIONS, 1))).replace(
    "FUNCTION_KEYS",
    " ".join(f'key <F{at}> {{ type = "ONE_LEVEL", repeat = No, symbols[1] = [F{at}] }};' for at in range(1, len(FUNCTIONS) + 1)),
)
# The characters of several keys, in the place of those that the machine has.
COMPOSE = '<dead_acute> <e> : "é" eacute\n<dead_acute> <dead_acute> : "´" acute\n'
NO_MODIFIERS = "Modifiers(has_shift: false, has_ctrl: false, has_alt: false, has_super: false)"
WITH_SHIFT = NO_MODIFIERS.replace("has_shift: false", "has_shift: true")
WITH_CONTROL = NO_MODIFIERS.replace("has_ctrl: false", "has_ctrl: true")
# What a program ends before it goes, by interface.
ENDED = ("wl_surface", "xdg_surface", "xdg_toplevel", "xdg_wm_base", "wp_viewporter", "wp_viewport", "wl_buffer", "wp_fractional_scale_v1", "wl_seat", "wl_keyboard", "wl_pointer", "wl_touch",
         "wp_cursor_shape_device_v1", "wl_data_device", "wl_data_source", "wl_data_offer", "zwp_text_input_v3", "wl_output", "wl_subsurface", "wl_shm_pool", "zxdg_exported_v2")
# What `events` gives to the clipboard, and what a program may say it is.
GIVEN = "é" * 100_000
TEXT_KINDS = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]


# The title bar a program draws, and how far around the window it is resized by, in points. Colors are red, green, blue.
BAR, EDGE = 36, 10
BAR_COLOR, BAR_BUTTON, BAR_HOVERED, BAR_SIGN = "2e2e32", "434347", "58585c", "ffffff"
BAR_INACTIVE = "242428"


class Failure(Exception):
    pass


def expect(holds, message):
    if not holds:
        raise Failure(message)


class Buffer:
    def __init__(self, fd, offset, width, height, stride, modifier=None):
        """`modifier` is that of a dma-buf."""
        self.fd, self.offset, self.modifier = fd, offset, modifier
        self.width, self.height, self.stride = width, height, stride

    def rows(self):
        """The rows of pixels, each blue, green, red and one byte that says nothing."""
        block_gobs = BLOCKS.get(self.modifier)
        is_dmabuf = self.modifier is not None
        # The last blocks are whole, whatever the height.
        whole = GOB_ROWS * block_gobs if block_gobs else 1
        length = self.offset + self.stride * (-(-self.height // whole) * whole)
        with mmap.mmap(self.fd, length, mmap.MAP_SHARED, mmap.PROT_READ) as memory:
            # Waits until the GPU has written it.
            if is_dmabuf:
                fcntl.ioctl(self.fd, DMA_BUF_IOCTL_SYNC, struct.pack("=Q", READ_START))
            pixels = memory[self.offset :]
            if is_dmabuf:
                fcntl.ioctl(self.fd, DMA_BUF_IOCTL_SYNC, struct.pack("=Q", READ_END))
        if block_gobs is None:
            return [pixels[y * self.stride :][: self.width * 4] for y in range(self.height)]
        return [self.row_of_blocks(pixels, y, block_gobs) for y in range(self.height)]

    def row_of_blocks(self, pixels, y, block_gobs):
        """One row where a block is a GOB wide and `block_gobs` high, and a GOB is of columns of 16 bytes by 4 rows, as desktop GPUs have it."""
        gob_y, in_gob = divmod(y, GOB_ROWS)
        block_y, in_block = divmod(gob_y, block_gobs)
        blocks = self.stride // GOB_WIDTH
        row = bytearray()
        for block_x in range(blocks):
            gob = ((block_y * blocks + block_x) * block_gobs + in_block) * GOB_SIZE
            for x in range(0, GOB_WIDTH, SECTOR_WIDTH):
                at = gob | (x & 32) << 3 | (in_gob & 4) << 5 | (x & 16) << 2 | (in_gob & 3) << 4
                row += pixels[at : at + SECTOR_WIDTH]
        return bytes(row[: self.width * 4])


class Surface:
    """What a surface shows, what holds from its next commit on, and where it is on its parent."""

    def __init__(self):
        self.pending = {}
        self.frames = []
        # What a subsurface was told to show by the next commit of its parent.
        self.cached = {}
        self.buffer = self.destination = self.geometry = self.parent = self.place = None
        self.factor = 1
        self.is_below = False


class Window:
    """A window of the program: its objects, what it was asked, and what it said."""

    def __init__(self):
        self.surface = self.xdg = self.top = self.fraction = self.decoration = None
        self.title = self.app = self.size_min = None
        # Each configure that was sent: its serial, and the size and scale the window has by it.
        self.sent = {}
        self.points = (800, 600)
        self.scale = 120
        self.answered = None
        # The size and scale that what is shown was drawn for, and how many pictures were.
        self.shown_as = None
        self.pictures = 0


class Compositor:
    """Every attribute of `Window` is one of its own, by which it has that of the window that `window` says."""

    def __init__(self, connection, lacks):
        self.connection = connection
        self.lacks = lacks
        self.has_whole_scales = "wp_viewporter" in lacks
        # Whether the program draws a title bar now.
        self.has_bar = "zxdg_decoration_manager_v1" in lacks and "wl_subcompositor" not in lacks
        self.received = b""
        self.fds = []
        self.objects = {1: "wl_display"}
        self.serial = 0
        # In the order that they were opened, and the one that is spoken of.
        self.windows = []
        # What `wl_display.sync` waits for, while none is answered.
        self.unanswered = None
        self.window = Window()
        self.surfaces = {}
        self.viewports = {}
        # What is kept of what nobody sees any more, where that is None at once given back.
        self.kept = None
        self.subsurfaces = {}
        self.commits = 0
        self.pools = {}
        self.buffers = {}
        self.params = {}
        self.device = render_node()
        # The devices of the seat by interface, and what was asked of the pointer.
        self.seat = {}
        self.asked = []
        # Of the clipboard: the kinds of each source, the one that is given with its serial, and each reader's kind and pipe.
        self.sources = {}
        self.given = None
        self.readers = []
        # The first number of what a compositor makes, less one: libwayland takes none out of turn.
        self.offer = 0xFF000000 - 1
        # The monitors, and what the program asked of its window.
        self.outputs = []
        self.wanted = []
        # What was said of the text area since the last commit, and each commit of it.
        self.area = []
        self.areas = []
        # How often a window was given to another program.
        self.exported = 0
        # What was done with something that is dragged.
        self.dragged = []

    @contextlib.contextmanager
    def of(self, window):
        """Has what is done meanwhile be of `window`."""
        before, self.window = self.window, window
        yield
        self.window = before

    def window_with(self, name, target):
        (window,) = [it for it in self.windows if getattr(it, name) == target]
        return window

    # What the wire carries.

    def send(self, target, opcode, body=b"", fds=()):
        self.send_all(event(target, opcode, body), fds)

    def send_all(self, events, fds=()):
        """Sends several events at once, which the program reads at once too."""
        ancillary = [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", fds))] if fds else []
        try:
            self.connection.sendmsg([events], ancillary)
        except BrokenPipeError:
            # It ended the connection, which `receive` tells once all it sent before is handled.
            pass

    def receive(self):
        """Handles what the program sent, and says whether it is still there."""
        try:
            data, ancillary, _, _ = self.connection.recvmsg(65536, socket.CMSG_SPACE(28 * 4))
        except ConnectionResetError:
            return False
        for level, kind, payload in ancillary:
            if level == socket.SOL_SOCKET and kind == socket.SCM_RIGHTS:
                numbers = array.array("i")
                numbers.frombytes(payload[: len(payload) - len(payload) % numbers.itemsize])
                self.fds.extend(numbers)
        self.received += data
        while len(self.received) >= 8:
            target, head = struct.unpack_from("=II", self.received)
            size = head >> 16
            if len(self.received) < size:
                break
            body, self.received = self.received[8:size], self.received[size:]
            interface = self.objects.get(target)
            expect(interface is not None, f"a request to the object {target}, which is not there")
            getattr(self, interface)(target, head & 0xFFFF, body)
        return bool(data)

    def deleted(self, target):
        del self.objects[target]
        self.send(1, 1, struct.pack("=I", target))

    # The objects.

    def wl_display(self, _, opcode, body):
        (new,) = struct.unpack("=I", body)
        if opcode == 0:
            self.objects[new] = "wl_callback"
            if self.unanswered is None:
                self.answer_sync(new)
            else:
                self.unanswered.append(new)
        else:
            self.objects[new] = "wl_registry"
            names = [it for it in (GLOBALS | MORE).items() if it[0] not in self.lacks]
            names += [DMABUF] if self.device is not None else []
            # A second of a kind, of which a program that bound it too would leave one.
            names += [it for it in names if it[0] in ("xdg_wm_base", "wp_viewporter")]
            self.registry = new
            for name, (interface, version) in enumerate(names):
                self.send(new, 0, struct.pack("=I", name) + text(interface) + struct.pack("=I", version))

    def answer_sync(self, callback):
        self.send(callback, 0, struct.pack("=I", 0))
        self.deleted(callback)

    def wl_registry(self, _, opcode, body):
        interface, at = read_text(body, 4)
        _, new = struct.unpack_from("=II", body, at)
        self.objects[new] = interface
        if interface == "wl_output":
            self.outputs.append(new)
            if self.lacks:
                # As any does, all is said of it at once. The one with every extension leaves it to its script.
                self.send(new, 2)
        if interface == "wl_seat":
            # A pointer, a keyboard and a touchscreen.
            self.seat = {"wl_seat": new}
            self.send(new, 0, struct.pack("=I", 7))
        if interface == "wl_shm":
            for code in (0, 1):
                self.send(new, 0, struct.pack("=I", code))

    def wl_compositor(self, _, opcode, body):
        (new,) = struct.unpack("=I", body)
        expect(opcode == 0, "a region was made")
        self.objects[new] = "wl_surface"
        self.surfaces[new] = Surface()

    def wl_surface(self, target, opcode, body):
        numbers = struct.unpack(f"={len(body) // 4}i", body)
        surface = self.surfaces[target]
        if opcode == 0:
            if surface.buffer is not None:
                self.send(surface.buffer, 0)
            del self.surfaces[target]
            self.deleted(target)
        elif opcode == 1:
            surface.pending["buffer"] = numbers[0]
        elif opcode == 3:
            self.objects[numbers[0]] = "wl_callback"
            surface.frames.append(numbers[0])
        elif opcode == 6:
            self.commit(target, surface)
        elif opcode == 8:
            surface.pending["factor"] = numbers[0]

    def wl_subcompositor(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        else:
            new, surface, parent = struct.unpack("=III", body)
            self.objects[new] = "wl_subsurface"
            self.subsurfaces[new] = self.surfaces[surface]
            self.surfaces[surface].parent = parent

    def wl_subsurface(self, target, opcode, body):
        numbers = struct.unpack(f"={len(body) // 4}i", body)
        surface = self.subsurfaces[target]
        if opcode == 0:
            surface.parent = None
            del self.subsurfaces[target]
            self.deleted(target)
        elif opcode == 1:
            surface.place = numbers
        else:
            expect((opcode, numbers[0]) == (3, surface.parent), "a subsurface is put below another than its parent")
            surface.is_below = True

    def wl_callback(self, target, opcode, _):
        raise Failure("a callback has no requests")

    def xdg_wm_base(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 2:
            window = Window()
            window.xdg, window.surface = struct.unpack("=II", body)
            self.objects[window.xdg] = "xdg_surface"
            self.windows.append(window)
            # The scripts speak of the first unless they say another.
            if len(self.windows) == 1:
                self.window = window

    def xdg_surface(self, target, opcode, body):
        window = self.window_with("xdg", target)
        numbers = struct.unpack(f"={len(body) // 4}I", body)
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            self.objects[numbers[0]] = "xdg_toplevel"
            window.top = numbers[0]
        elif opcode == 3:
            geometry = struct.unpack("=iiii", body)
            expect(min(geometry[2:]) > 0, f"a window's geometry is {geometry}")
            self.surfaces[window.surface].pending["geometry"] = geometry
        elif opcode == 4:
            expect(numbers[0] in window.sent, f"an answer to {numbers[0]}, which was not asked or was answered")
            window.answered = window.sent[numbers[0]]
            # An answer is one to all that was asked before, too.
            window.sent = {serial: asked for serial, asked in window.sent.items() if serial > numbers[0]}

    def xdg_toplevel(self, target, opcode, body):
        window = self.window_with("top", target)
        if opcode == 0:
            self.deleted(target)
        elif opcode == 2:
            window.title, _ = read_text(body, 0)
        elif opcode == 3:
            window.app, _ = read_text(body, 0)
        elif opcode == 8:
            window.size_min = struct.unpack("=ii", body)
        else:
            names = {4: "menu", 5: "move", 6: "resize", 9: "maximize", 10: "unmaximize", 11: "fullscreen", 12: "window", 13: "minimize"}
            self.wanted.append((names[opcode], *struct.unpack(f"={len(body) // 4}i", body)))

    def wp_viewporter(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            new, surface = struct.unpack("=II", body)
            self.objects[new] = "wp_viewport"
            self.viewports[new] = self.surfaces[surface]

    def wp_viewport(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 2:
            self.viewports[target].pending["destination"] = struct.unpack("=ii", body)

    def wp_fractional_scale_manager_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            new, surface = struct.unpack("=II", body)
            self.window_with("surface", surface).fraction = new
            self.objects[new] = "wp_fractional_scale_v1"

    def wp_fractional_scale_v1(self, target, opcode, _):
        self.deleted(target)

    def zxdg_decoration_manager_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            new, top = struct.unpack("=II", body)
            self.window_with("top", top).decoration = new
            self.objects[new] = "zxdg_toplevel_decoration_v1"

    def zxdg_toplevel_decoration_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)

    def wl_seat(self, target, opcode, body):
        if opcode == 3:
            self.deleted(target)
            return
        (new,) = struct.unpack("=I", body)
        interface = ("wl_pointer", "wl_keyboard", "wl_touch")[opcode]
        self.objects[new] = interface
        self.seat[interface] = new

    def wl_pointer(self, target, opcode, body):
        if opcode == 0:
            self.asked.append(("set_cursor", *struct.unpack("=IIii", body)))
        else:
            self.deleted(target)

    def wl_keyboard(self, target, _, body):
        self.deleted(target)

    def wl_touch(self, target, _, body):
        self.deleted(target)

    def wp_cursor_shape_manager_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        else:
            new, _ = struct.unpack("=II", body)
            self.objects[new] = "wp_cursor_shape_device_v1"

    def wp_cursor_shape_device_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        else:
            self.asked.append(("set_shape", *struct.unpack("=II", body)))

    def wp_pointer_warp_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        else:
            surface, pointer, x, y, serial = struct.unpack("=IIiiI", body)
            expect((surface, pointer) == (self.surface, self.seat["wl_pointer"]), "a warp of another pointer")
            self.asked.append(("warp", x / 256, y / 256, serial))

    def wl_output(self, target, _, body):
        self.deleted(target)

    def wl_data_device_manager(self, target, opcode, body):
        (new,) = struct.unpack_from("=I", body)
        if opcode == 0:
            self.objects[new] = "wl_data_source"
            self.sources[new] = []
        else:
            self.objects[new] = "wl_data_device"
            self.seat["wl_data_device"] = new

    def wl_data_source(self, target, opcode, body):
        if opcode == 0:
            self.sources[target].append(read_text(body, 0)[0])
        else:
            expect(self.given is None or self.given[0] != target, "what the clipboard has is destroyed")
            self.deleted(target)

    def wl_data_device(self, target, opcode, body):
        if opcode == 1:
            self.given = struct.unpack("=II", body)
        else:
            self.deleted(target)

    def wl_data_offer(self, target, opcode, body):
        if opcode == 1:
            self.readers.append((read_text(body, 0)[0], self.fds.pop(0)))
        elif opcode == 0:
            (serial, length) = struct.unpack_from("=II", body)
            self.dragged.append(("accept", serial, read_text(body, 4)[0] if length else None))
        elif opcode == 3:
            self.dragged.append(("finish",))
        elif opcode == 4:
            self.dragged.append(("set_actions", *struct.unpack("=II", body)))
        else:
            self.dragged.append(("destroy",))
            # Its number is of the compositor, which tells nobody that it is free.
            del self.objects[target]

    def zxdg_exporter_v2(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        else:
            new, surface = struct.unpack("=II", body)
            expect(surface == self.surface, "another surface than the window's is exported")
            self.objects[new] = "zxdg_exported_v2"
            self.exported += 1
            self.send(new, 0, text(f"hand {self.exported}"))

    def zxdg_exported_v2(self, target, opcode, _):
        expect(opcode == 0, "what is exported is asked for more")
        self.deleted(target)

    def zwp_text_input_manager_v3(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        else:
            new, _ = struct.unpack("=II", body)
            self.objects[new] = "zwp_text_input_v3"
            self.seat["zwp_text_input_v3"] = new

    def zwp_text_input_v3(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode in (1, 2):
            self.area.append(("enable", "disable")[opcode - 1])
        elif opcode == 3:
            words, at = read_text(body, 0)
            self.area.append(("around", words, *struct.unpack_from("=ii", body, at)))
        elif opcode in (5, 6):
            self.area.append(({5: "content", 6: "caret"}[opcode], *struct.unpack(f"={len(body) // 4}i", body)))
        else:
            expect(opcode == 7, f"the request {opcode} of a text input")
            self.areas.append(self.area)
            self.area = []

    def wl_shm(self, _, opcode, body):
        if opcode == 0:
            new, _ = struct.unpack("=Ii", body)
            self.objects[new] = "wl_shm_pool"
            self.pools[new] = self.fds.pop(0)

    def wl_shm_pool(self, target, opcode, body):
        if opcode == 0:
            new, offset, width, height, stride, code = struct.unpack("=IiiiiI", body)
            expect(code in (0, 1), f"a picture of the format {code}")
            self.objects[new] = "wl_buffer"
            # The pool may end before its buffers.
            fd = os.dup(self.pools[target])
            self.buffers[new] = Buffer(fd, offset, width, height, stride)
        elif opcode == 1:
            os.close(self.pools.pop(target))
            self.deleted(target)

    def zwp_linux_dmabuf_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
            return
        (new,) = struct.unpack_from("=I", body)
        if opcode == 1:
            self.objects[new] = "zwp_linux_buffer_params_v1"
            return
        self.objects[new] = "zwp_linux_dmabuf_feedback_v1"
        table = b"".join(struct.pack("=IIQ", code, 0, modifier) for code in (XRGB8888, ARGB8888) for modifier in (*BLOCKS, ROWS))
        entries = range(len(table) // 16)
        with tempfile.TemporaryFile() as file:
            file.write(table)
            file.flush()
            self.send(new, 1, struct.pack("=I", len(table)), [file.fileno()])
        device = struct.pack("=IQ", 8, self.device)
        self.send(new, 2, device)
        self.send(new, 4, device)
        self.send(new, 5, struct.pack(f"=I{len(entries)}H", 2 * len(entries), *entries))
        self.send(new, 6, struct.pack("=I", 0))
        self.send(new, 3)
        self.send(new, 0)

    def zwp_linux_dmabuf_feedback_v1(self, target, _, body):
        self.deleted(target)

    def zwp_linux_buffer_params_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            _, offset, stride, high, low = struct.unpack("=IIIII", body)
            modifier = high << 32 | low
            expect(modifier == ROWS or modifier in BLOCKS, f"a picture of the modifier {modifier:#x}")
            self.params[target] = (self.fds.pop(0), offset, stride, modifier)
        else:
            expect(opcode == 3, "a buffer is made at once")
            new, width, height, code, _ = struct.unpack("=IiiII", body)
            expect(code in (XRGB8888, ARGB8888), f"a picture of the format {code:#x}")
            fd, offset, stride, modifier = self.params.pop(target)
            self.objects[new] = "wl_buffer"
            self.buffers[new] = Buffer(fd, offset, width, height, stride, modifier)

    def wl_buffer(self, target, _, body):
        os.close(self.buffers.pop(target).fd)
        for surface in self.surfaces.values():
            if surface.buffer == target:
                surface.buffer = None
        self.deleted(target)

    # What the window does.

    def configure(self, points=None, scale=None, states=(3, 4)):
        """Asks for another size or scale, as a person does who pulls at the window or moves it to another screen."""
        self.scale = scale or self.scale
        self.points = points or self.points
        self.serial += 1
        self.sent[self.serial] = (self.content(self.points), self.scale)
        scaled = (
            event(self.surface, 2, struct.pack("=i", self.scale // 120))
            if self.has_whole_scales
            else event(self.fraction, 0, struct.pack("=I", self.scale))
        )
        self.send_all(
            scaled
            # Resizing, activated.
            + event(self.top, 0, struct.pack(f"=iiI{len(states)}I", *self.points, 4 * len(states), *states))
            + event(self.xdg, 0, struct.pack("=I", self.serial))
        )

    def content(self, points):
        """How much of a window of so many points the program draws to."""
        return (points[0], max(points[1] - BAR, 1)) if self.has_bar else points

    def commit(self, target, surface):
        now, surface.pending = surface.pending, {}
        if surface.parent is not None:
            # It waits for its parent, and one that is replaced before that is seen by nobody.
            if "buffer" in now and surface.cached.get("buffer"):
                self.send(surface.cached["buffer"], 0)
            surface.cached |= now
            return
        with self.of(self.window_with("surface", target)):
            self.commit_window(surface, now)

    def commit_window(self, surface, now):
        self.commits += 1
        expect(self.answered is not None or not self.sent, "a commit before the first size was answered")
        self.apply(surface, now)
        for child in self.children():
            cached, child.cached = child.cached, {}
            self.apply(child, cached)
        if now.get("buffer"):
            expect(self.answered is not None, "a picture before the first size was answered")
            self.shown_as = self.answered
            self.pictures += 1
            self.check_size()
        elif surface.buffer is None and self.answered is None and not self.sent:
            # The first commit, with which the program asks for a size: it is to have its own.
            self.serial += 1
            self.sent[self.serial] = (self.points, self.scale)
            self.send(self.top, 0, struct.pack("=iiI", 0, 0, 0))
            self.send(self.xdg, 0, struct.pack("=I", self.serial))
        if surface.buffer is None:
            # Nobody sees it.
            return
        # A picture for each, at once: there is no screen to wait for.
        frames, surface.frames = surface.frames, []
        for callback in frames:
            self.send(callback, 0, struct.pack("=I", int(time.monotonic() * 1000) & 0xFFFFFFFF))
            self.deleted(callback)

    def apply(self, surface, now):
        if "buffer" in now:
            if surface.buffer is not None and surface.buffer != now["buffer"]:
                self.give_back(surface.buffer)
            surface.buffer = now["buffer"] or None
        surface.destination = now.get("destination", surface.destination)
        surface.factor = now.get("factor", surface.factor)
        surface.geometry = now.get("geometry", surface.geometry)

    def give_back(self, buffer):
        if self.kept is None:
            self.send(buffer, 0)
        else:
            self.kept.append(buffer)

    def children(self):
        return [it for it in self.surfaces.values() if it.parent == self.surface]

    def check_size(self):
        """Holds the picture to the size it is for, and all that is shown with it."""
        points, scale = self.shown_as
        self.check_shown(self.surfaces[self.surface], points, scale)
        self.check_bar(points, scale)

    def check_shown(self, surface, points, scale):
        picture = self.buffers[surface.buffer]
        expected = tuple((side * scale + 60) // 120 for side in points)
        found = (picture.width, picture.height)
        expect(found == expected, f"a picture of {found} for {points} at {scale}/120, not of {expected}")
        shown = tuple(side // surface.factor for side in found) if self.has_whole_scales else surface.destination
        expect(shown == points, f"what is of {points} is shown as {shown}")

    def check_bar(self, points, scale, has_edge=True):
        """Holds the title bar and the edges to a content of so many points, or to be hidden where the program has none."""
        geometry = self.surfaces[self.surface].geometry
        bars = [it for it in self.children() if not it.is_below]
        edges = [it for it in self.children() if it.is_below]
        if not self.has_bar:
            expect(all(it.buffer is None for it in bars + edges), "a title bar is shown that nobody asked for")
            expect(geometry in (None, (0, 0, *points)), f"a window of {points} is said to be {geometry}")
            return
        width, height = points
        expect(geometry == (0, -BAR, width, height + BAR), f"a window with a content of {points} is said to be {geometry}")
        expect([it.place for it in bars] == [(0, -BAR)], f"the title bars are at {[it.place for it in bars]}")
        self.check_shown(bars[0], (width, BAR), scale)
        if self.has_whole_scales or not has_edge:
            expect(all(it.buffer is None for it in edges), "a window that has none is resized by its edges")
            return
        expect([it.place for it in edges] == [(-EDGE, -BAR - EDGE)], f"the edges are at {[it.place for it in edges]}")
        around = (width + 2 * EDGE, height + BAR + 2 * EDGE)
        expect(edges[0].destination == around, f"the edges of {points} are {edges[0].destination}")
        expect(self.buffers[edges[0].buffer].rows() == [bytes(4)], "the edges are seen")

    def bar_color(self, x, y):
        """The color that the title bar has at a place in points."""
        (bar,) = [it for it in self.children() if not it.is_below]
        at = int(x * self.scale / 120) * 4
        blue, green, red, alpha = self.buffers[bar.buffer].rows()[int(y * self.scale / 120)][at : at + 4]
        expect(alpha == 255, "what is behind a title bar is seen")
        return f"{red:02x}{green:02x}{blue:02x}"

    def check_picture(self):
        shown = self.buffers[self.surfaces[self.surface].buffer]
        rows = shown.rows()
        wrong = picture.wrong_with(rows, shown.width, shown.height)
        if wrong is not None:
            raise Failure(f"{wrong}, in {picture.kept(rows, shown.width, shown.height)}")


def of_window(name):
    return property(lambda self: getattr(self.window, name), lambda self, value: setattr(self.window, name, value))


for name in vars(Window()):
    setattr(Compositor, name, of_window(name))


def render_node():
    """The number of the first GPU there is a file for."""
    try:
        names = sorted(name for name in os.listdir("/dev/dri") if name.startswith("renderD"))
    except FileNotFoundError:
        return None
    return os.stat(f"/dev/dri/{names[0]}").st_rdev if names else None


def event(target, opcode, body=b""):
    return struct.pack("=II", target, (8 + len(body)) << 16 | opcode) + body


def text(value):
    data = value.encode() + b"\0"
    return struct.pack("=I", len(data)) + data + b"\0" * (-len(data) % 4)


def read_text(body, at):
    (length,) = struct.unpack_from("=I", body, at)
    start = at + 4
    return body[start : start + length - 1].decode(), start + (length + 3) // 4 * 4


def run_until(compositor, program, is_done, what):
    end = time.monotonic() + STEP_S
    while not is_done():
        left = end - time.monotonic()
        expect(left > 0, f"{what} took more than {STEP_S:.0f} s")
        ready, _, _ = select.select([compositor.connection], [], [], left)
        if ready and not compositor.receive():
            raise Failure(f"the program ended with {program.wait()} before {what}")


def play_triangle(compositor, program, said):
    def shows(points, scale):
        def is_shown():
            return compositor.shown_as == (compositor.content(points), scale)

        return is_shown

    # Its own size, which has no title bar in it.
    run_until(compositor, program, lambda: compositor.shown_as == ((800, 600), 120), "the first picture")
    expect(compositor.title == "Triangle", f"the title is {compositor.title!r}")
    compositor.check_picture()
    # One size at a time, each seen.
    for points in ((640, 480), (333, 777), (1, 1), (801, 601)):
        compositor.configure(points)
        run_until(compositor, program, shows(points, 120), f"a picture of {points}")
        if min(points) > 100:
            compositor.check_picture()
    # As a person pulls at it: faster than it is drawn, so an answer may be to several.
    for step in range(200):
        compositor.configure((400 + step, 700 - 2 * step))
        while select.select([compositor.connection], [], [], 0)[0]:
            expect(compositor.receive(), "the program ended while it was resized")
    run_until(compositor, program, shows((599, 302), 120), "the last of many sizes")
    compositor.check_picture()
    for scale in (240, 360, 120) if compositor.has_whole_scales else (150, 180, 240, 120):
        compositor.configure(scale=scale)
        run_until(compositor, program, shows((599, 302), scale), f"a picture at the scale {scale}/120")
        compositor.check_picture()
    # It goes on with nothing asked.
    drawn = compositor.pictures
    run_until(compositor, program, lambda: compositor.pictures >= drawn + 30, "30 more pictures")
    close(compositor, program)
    expect(said.rest() == "", f"it says:\n{said.rest()}")


def play_frames(compositor, program, said):
    """Two windows whose frames are begun before either is presented."""
    colors = {"First": bytes((0, 0, 255)), "Second": bytes((255, 0, 0))}

    def drawn(count):
        return lambda: len(compositor.windows) == 2 and all(it.pictures >= count for it in compositor.windows)

    def check_colors():
        for window in compositor.windows:
            rows = compositor.buffers[compositor.surfaces[window.surface].buffer].rows()
            found = {row[at : at + 3] for row in rows for at in range(0, len(row), 4)}
            expect(found == {colors[window.title]}, f"{window.title} is of {found}")

    run_until(compositor, program, drawn(10), "10 pictures of each")
    check_colors()
    # Another size of one is a chain of its own, and the other goes on.
    with compositor.of(compositor.windows[1]):
        compositor.configure((333, 444))
        run_until(compositor, program, lambda: compositor.shown_as == ((333, 444), 120), "a picture of another size")
    counts = max(it.pictures for it in compositor.windows)
    run_until(compositor, program, drawn(counts + 10), "10 more of each")
    check_colors()
    close(compositor, program)
    expect(said.rest() == "", f"it says:\n{said.rest()}")


def play_crossed(compositor, program, said):
    end = time.monotonic() + STEP_S
    while compositor.receive():
        expect(time.monotonic() < end, "a frame is presented by another window")
    expect(program.wait() != 0, "the program ended well, which presents a frame by another window")
    wanted = "the commands draw to another frame than the one they are presented with"
    expect(wanted in said.rest(), f"it says:\n{said.rest()}")


def check_validation(program):
    with open(f"/proc/{program.pid}/maps") as maps:
        expect("VkLayer_khronos_validation" in maps.read(), "the validation layer is not there")


class Said:
    """What the program printed, line by line."""

    def __init__(self, compositor, program, file, pads, bus):
        self.compositor, self.program, self.file, self.pads, self.bus = compositor, program, file, pads, bus
        self.at = 0

    def rest(self):
        # The program writes at the same place of the file, so this one is not moved.
        words = os.pread(self.file.fileno(), 1 << 20, self.at).decode()
        return words[: words.rfind("\n") + 1]

    def expect(self, *lines):
        """Waits for as many lines as these, and holds them to be the same."""
        for at, line in enumerate(lines):
            said = self.line()
            expect(said == line, f"line {at} of {lines} is {said!r}")

    def line(self):
        """Waits for one more line."""
        end = time.monotonic() + STEP_S
        while not (words := self.rest()):
            expect(time.monotonic() < end, "the program says nothing")
            if select.select([self.compositor.connection], [], [], 0.002)[0]:
                expect(self.compositor.receive(), "the program ended as it was to say something")
        line = words[: words.index("\n")]
        self.at += len(line.encode()) + 1
        return line


def play_little(compositor, program, said):
    """Without what a compositor may lack, a program that asks for it goes on."""
    said.expect("Cursors false", "PointerWarp false", "Clipboard false", "TextInput false", "DroppedFiles false", "Redraw", "Woken", "Redraw")
    pointer = compositor.seat["wl_pointer"]
    start_keyboard(compositor, said)
    compositor.send(pointer, 0, struct.pack("=IIii", 41, compositor.surface, 0, 0))
    said.expect("PointerMoved 0.0 0.0")
    for number in (1, 2, 3, 5, 6, 7, 8):
        press(compositor, said, number)
        if number == 6:
            said.expect("ClipboardRead None")
    close(compositor, program)
    said.expect("CloseAsked")
    # The pointer is hidden by Wayland itself.
    expect(compositor.asked == [("set_cursor", 41, 0, 0, 0)], f"the pointer is asked {compositor.asked}")


def play_events(compositor, program, said):
    said.expect("Cursors true", "PointerWarp true", "Clipboard true", "TextInput true", "DroppedFiles true", "Redraw", "Woken", "Redraw")
    # One that asked for a size, and one for each draw.
    run_until(compositor, program, lambda: compositor.commits == 3, "two draws")
    compositor.configure((500, 400), 150)
    # 500 and 400 points at 150/120 are 625 and 500 pixels.
    said.expect("Resized 625 500 1.25", "Redraw")
    play_keyboard(compositor, said)
    play_clipboard(compositor, program, said)
    play_files(compositor, program, said)
    play_text_input(compositor, program, said)
    play_pointer(compositor, program, said)
    play_touch(compositor, said)
    play_monitors(compositor, program, said)
    close(compositor, program)
    said.expect("CloseAsked")
    expect(said.rest() == "", f"it says too:\n{said.rest()}")


def start_keyboard(compositor, said):
    """Has the keys go to the window, by the layout that is held here."""
    keyboard = compositor.seat["wl_keyboard"]
    with tempfile.TemporaryFile() as file:
        keymap = KEYMAP.encode() + b"\0"
        file.write(keymap)
        file.flush()
        compositor.send(keyboard, 0, struct.pack("=II", 1, len(keymap)), [file.fileno()])
    # Never again while nothing is held on purpose.
    compositor.send(keyboard, 5, struct.pack("=ii", 25, 60_000))
    # With one key held already, which is no press.
    compositor.send(keyboard, 1, struct.pack("=IIII", 6, compositor.surface, 4, A))
    said.expect("Focused true")


def play_keyboard(compositor, said):
    keyboard = compositor.seat["wl_keyboard"]

    def key(number, is_down, *lines):
        compositor.send(keyboard, 3, struct.pack("=IIII", 7, 0, number, is_down))
        said.expect(*lines)

    def modifiers(depressed, group=0):
        compositor.send(keyboard, 4, struct.pack("=IIIII", 7, depressed, 0, 0, group))

    def line(state, key, shortcut, code, held=NO_MODIFIERS):
        return f"Key {state} {key} {shortcut} {code} {held}"

    start_keyboard(compositor, said)

    key(A, 1, line("Pressed", "Char('a')", "Char('a')", "A"), "Text a")
    key(A, 0, line("Released", "Char('a')", "Char('a')", "A"))
    key(SHIFT, 1, line("Pressed", "Named(Shift)", "Named(Shift)", "ShiftLeft"))
    modifiers(SHIFT_ON)
    key(A, 1, line("Pressed", "Char('A')", "Char('a')", "A", WITH_SHIFT), "Text A")
    modifiers(CONTROL_ON)
    key(C, 1, line("Pressed", "Char('c')", "Char('c')", "C", WITH_CONTROL))
    # On the other layout the letter is another, and the shortcut is not.
    modifiers(CONTROL_ON, group=1)
    key(C, 1, line("Pressed", "Char('с')", "Char('c')", "C", WITH_CONTROL))
    modifiers(0, group=1)
    key(C, 1, line("Pressed", "Char('с')", "Char('c')", "C"), "Text с")
    modifiers(0)
    # Two keys for one character, of which a Shift between them is no part, nor one after them.
    key(QUOTE, 1, line("Pressed", "Dead", "Dead", "Quote"))
    key(SHIFT, 1, line("Pressed", "Named(Shift)", "Named(Shift)", "ShiftLeft"))
    key(E, 1, line("Pressed", "Char('e')", "Char('e')", "E"), "Text é")
    key(SHIFT, 1, line("Pressed", "Named(Shift)", "Named(Shift)", "ShiftLeft"))
    key(E, 1, line("Pressed", "Char('e')", "Char('e')", "E"), "Text e")
    # It has no place in the character, which is given up.
    key(QUOTE, 1, line("Pressed", "Dead", "Dead", "Quote"))
    key(A, 1, line("Pressed", "Char('a')", "Char('a')", "A"))
    key(A, 1, line("Pressed", "Char('a')", "Char('a')", "A"), "Text a")
    # A key that is held comes again, until it is up. That one goes on is seen by the third.
    compositor.send(keyboard, 5, struct.pack("=ii", 1000, 20))
    again = (line("Repeated", "Char('e')", "Char('e')", "E"), "Text e")
    start = time.monotonic()
    key(E, 1, line("Pressed", "Char('e')", "Char('e')", "E"), "Text e", *again, *again)
    expect(time.monotonic() - start >= 0.021, "a key is told again too early")
    compositor.send(keyboard, 3, struct.pack("=IIII", 7, 0, E, 0))
    released = line("Released", "Char('e')", "Char('e')", "E")
    while (told := said.line()) != released:
        expect(told == again[0], f"a key that is held tells {told!r}")
        said.expect(again[1])
    compositor.send(keyboard, 5, struct.pack("=ii", 0, 0))
    # A character that was begun is forgotten with the keyboard.
    key(QUOTE, 1, line("Pressed", "Dead", "Dead", "Quote"))
    compositor.send(keyboard, 2, struct.pack("=II", 8, compositor.surface))
    compositor.send(keyboard, 1, struct.pack("=III", 9, compositor.surface, 0))
    said.expect("Focused false", "Focused true")
    key(E, 1, line("Pressed", "Char('e')", "Char('e')", "E"), "Text e")
    # A window with no picture that asks for a draw at each is told of the keys all the same.
    f4 = line("Pressed", "Named(F(4))", "Named(F(4))", "Function(4)")
    key(F4, 1, f4)
    key(F4, 1, f4, "Redraw")


def press(compositor, said, number):
    """Presses the function key of `number`, by which `events` does something."""
    compositor.send(compositor.seat["wl_keyboard"], 3, struct.pack("=IIII", 70 + number, 0, FUNCTIONS[number - 1], 1))
    named = f"Named(F({number}))"
    said.expect(f"Key Pressed {named} {named} Function({number}) {NO_MODIFIERS}")


def drain(pipe, length=None):
    """Reads `length` bytes, or all there are and closes it."""
    words = b""
    while length is None or len(words) < length:
        expect(select.select([pipe], [], [], STEP_S)[0], "a text from the clipboard stops in its middle")
        more = os.read(pipe, 65536 if length is None else length - len(words))
        if not more:
            break
        words += more
    if length is None:
        os.close(pipe)
    return words


def play_clipboard(compositor, program, said):
    device = compositor.seat["wl_data_device"]

    def offer(*kinds, code=5):
        """Another program gives a text of these kinds, or drags it with another `code`."""
        compositor.offer += 1
        compositor.objects[compositor.offer] = "wl_data_offer"
        number = struct.pack("=I", compositor.offer)
        named = b"".join(event(compositor.offer, 0, text(kind)) for kind in kinds)
        # With a serial and a surface before it, and a place.
        body = number if code == 5 else struct.pack("=IIii", 60, compositor.surface, 0, 0) + number
        compositor.send_all(event(device, 0, number) + named + event(device, code, body))

    def reader():
        compositor.readers.clear()
        press(compositor, said, 6)
        run_until(compositor, program, lambda: compositor.readers, "a reader of the clipboard")
        return compositor.readers.pop()

    # Nobody gave anything.
    press(compositor, said, 6)
    said.expect("ClipboardRead None")
    # No text.
    offer("image/png")
    press(compositor, said, 6)
    said.expect("ClipboardRead None")
    # What is dragged is not in the clipboard, which has nothing, and then what it had.
    offer("text/plain", code=1)
    compositor.send_all(event(device, 2) + event(device, 5, struct.pack("=I", 0)))
    press(compositor, said, 6)
    said.expect("ClipboardRead None")
    offer("text/plain", "image/png", "text/plain;charset=utf-8")
    offer("UTF8_STRING", code=1)
    compositor.send(device, 2)
    kind, pipe = reader()
    expect(kind == "text/plain;charset=utf-8", f"the clipboard is read as {kind}")
    # The other program takes its time, in which this one is told of all else, and stops within a character.
    os.write(pipe, "aé".encode()[:2])
    press(compositor, said, 3)
    os.write(pipe, "aé".encode()[2:])
    os.close(pipe)
    said.expect('ClipboardRead Some("aé")')
    # Nothing, and no UTF-8.
    for words in (b"", b"\xff"):
        _, pipe = reader()
        os.write(pipe, words)
        os.close(pipe)
        said.expect("ClipboardRead None")
    # The program asks again before the first is read, which is given up.
    _, first = reader()
    _, second = reader()
    os.write(second, b"second")
    os.close(second)
    said.expect('ClipboardRead Some("second")')
    try:
        os.write(first, b"first")
        raise Failure("a text that was given up is read still")
    except BrokenPipeError:
        os.close(first)

    # The program gives a text, by the serial of the key that was pressed last.
    press(compositor, said, 5)
    run_until(compositor, program, lambda: compositor.given, "a text for the clipboard")
    source, serial = compositor.given
    expect(serial == 75, f"a text is given by the serial {serial}")
    expect(compositor.sources[source] == TEXT_KINDS, f"a text is given as {compositor.sources[source]}")
    press(compositor, said, 6)
    said.expect(f'ClipboardRead Some("{GIVEN}")')
    pipes = [os.pipe() for _ in range(2)]
    for _, end in pipes:
        compositor.send(source, 1, text(TEXT_KINDS[0]), [end])
        os.close(end)
    # Nobody reads yet, and it does not wait for them.
    press(compositor, said, 3)
    # One goes away with most of it unread, and the other takes all.
    os.read(pipes[0][0], 10)
    os.close(pipes[0][0])
    press(compositor, said, 3)
    words = drain(pipes[1][0])
    expect(words.decode() == GIVEN, f"{len(words)} bytes come from the clipboard")
    # It gives another in its place, and then another program does.
    press(compositor, said, 5)
    run_until(compositor, program, lambda: compositor.given[0] != source, "another text for the clipboard")
    run_until(compositor, program, lambda: source not in compositor.objects, "the end of the first text")
    source, _ = compositor.given
    compositor.given = None
    # Who reads the text it gave has it whole, whatever the clipboard has meanwhile.
    late, end = os.pipe()
    compositor.send(source, 1, text(TEXT_KINDS[1]), [end])
    os.close(end)
    compositor.send(source, 2)
    offer("text/plain")
    run_until(compositor, program, lambda: source not in compositor.objects, "the end of the second text")
    kind, pipe = reader()
    expect(kind == "text/plain", f"the clipboard is read as {kind}")
    # One pipe goes on while the other has nothing yet.
    words = drain(late, 100_000)
    press(compositor, said, 3)
    words += drain(late)
    expect(words.decode() == GIVEN, f"{len(words)} bytes come from the clipboard")
    os.close(pipe)
    said.expect("ClipboardRead None")


def drag_over(compositor, *kinds, target=None):
    """Something with these kinds comes over the window, or over another surface of it."""
    device = compositor.seat["wl_data_device"]
    compositor.offer += 1
    compositor.objects[compositor.offer] = "wl_data_offer"
    compositor.dragged.clear()
    number = struct.pack("=I", compositor.offer)
    named = b"".join(event(compositor.offer, 0, text(kind)) for kind in kinds)
    body = struct.pack("=IIii", 60, target or compositor.surface, 2688, 20 * 256) + number
    compositor.send_all(event(device, 0, number) + named + event(device, 1, body))


def play_files(compositor, program, said):
    device = compositor.seat["wl_data_device"]
    taken = [("accept", 60, "text/uri-list"), ("set_actions", 1, 1)]

    def done(*expected):
        run_until(compositor, program, lambda: len(compositor.dragged) >= len(expected), f"{expected} of what is dragged")
        expect(compositor.dragged == [*expected], f"what is dragged is told {compositor.dragged}")

    def over(action=1):
        drag_over(compositor, "text/plain", "text/uri-list")
        said.expect("FilesOver 10.5 20.0")
        done(*taken)
        compositor.send(compositor.offer, 2, struct.pack("=I", action))

    def drop():
        """The compositor says that it left as well, as some do."""
        compositor.readers.clear()
        compositor.send_all(event(device, 4) + event(device, 2))
        run_until(compositor, program, lambda: compositor.readers, "a reader of what was dropped")
        kind, pipe = compositor.readers.pop()
        expect(kind == "text/uri-list", f"what was dropped is read as {kind}")
        return pipe

    # What is no file is given back at once.
    drag_over(compositor, "text/plain")
    done(("destroy",))
    compositor.send(device, 2)
    # It moves and leaves.
    over()
    compositor.send(device, 3, struct.pack("=Iii", 1, 11 * 256, 21 * 256))
    said.expect("FilesOver 11.0 21.0")
    compositor.send(device, 2)
    said.expect("FilesLeft")
    done(*taken, ("destroy",))
    # It is dropped, and the names take their time, in which the program is told of all else.
    over()
    pipe = drop()
    os.write(pipe, b"file:///a/b%20c\r\nfile:///%C3")
    press(compositor, said, 3)
    done(*taken)
    os.write(pipe, b"%A9\r\nhttps://example.org/\r\n")
    os.close(pipe)
    said.expect('FilesDropped 10.5 20.0 ["/a/b c", "/é"]')
    done(*taken, ("finish",), ("destroy",))
    # None of them is a file of this machine.
    over()
    pipe = drop()
    os.write(pipe, b"https://example.org/\r\n")
    os.close(pipe)
    said.expect("FilesLeft")
    done(*taken, ("finish",), ("destroy",))
    # Nobody agreed on what is to be done with them, which is an error to finish.
    over(action=0)
    compositor.send(device, 4)
    said.expect("FilesLeft")
    done(*taken, ("destroy",))
    # Others are dropped while the first are still to come.
    over()
    first = drop()
    over()
    second = drop()
    said.expect("FilesLeft")
    os.write(second, b"file:///d")
    os.close(second)
    said.expect('FilesDropped 10.5 20.0 ["/d"]')
    os.close(first)


def play_no_files(compositor, program, said):
    """A window that takes no files."""
    while said.line() != "Woken":
        pass
    said.expect("Redraw")
    drag_over(compositor, "text/uri-list")
    run_until(compositor, program, lambda: compositor.dragged, "what becomes of the files")
    expect(compositor.dragged == [("destroy",)], f"what is dragged is told {compositor.dragged}")
    compositor.send(compositor.seat["wl_data_device"], 2)
    close(compositor, program)
    said.expect("CloseAsked")


def start_dialogs(compositor, said, has_files):
    expect([said.line() for _ in range(5)][-1].startswith("DroppedFiles"), "it says something else first")
    said.expect(f"FileDialogs {has_files}", "Redraw", "Woken", "Redraw")
    start_keyboard(compositor, said)


def called(compositor, said):
    """The next call of the portal, for which the program may ask the compositor first."""
    end = time.monotonic() + STEP_S
    while said.bus.calls.empty():
        expect(time.monotonic() < end, "the desktop is not asked")
        if select.select([compositor.connection], [], [], 0.002)[0]:
            expect(compositor.receive(), "the program ended as it was to ask the desktop")
    return said.bus.call()


def play_dialogs(compositor, program, said):
    start_dialogs(compositor, said, "true")
    bus = said.bus
    folder = b"/usr\0"
    pictures = ("Pictures", [(0, "*.[pP][nN][gG]"), (0, "*.[hH]5")])
    everything = ("All é", [(0, "*")])
    kinds = (
        (1, "OpenFile", "Which é?", {"current_folder": folder, "filters": [pictures, everything]}),
        (6, "OpenFile", "", {"multiple": 1}),
        (3, "SaveFile", "Where?", {"current_name": "a b.png", "current_folder": folder, "filters": [pictures]}),
        (5, "OpenFile", "", {"directory": 1, "current_folder": folder}),
    )
    # What becomes of each: the answer, and what the program is told.
    good = ("(sa(us))", ("Pictures", [(0, "*")]))
    ends = (
        ((0, {"current_filter": good, "uris": ("as", ["file:///a%20b/%C3%A9"])}), '["/a b/é"]'),
        ((0, {"uris": ("as", ["file:///a", "file:///b", "https://c"]), "choices": ("a(ss)", [])}), '["/a", "/b"]'),
        ((1, {}), "[]"),
        ((2, {"uris": ("as", ["file:///a"])}), "[]"),
    )
    tokens = set()
    for nth, ((number, method, title, options), (answer, told)) in enumerate(zip(kinds, ends, strict=True), 1):
        press(compositor, said, number)
        path, member, (parent, words, given), serial = called(compositor, said)
        token = given.pop("handle_token")
        if "current_folder" in given:
            given["current_folder"] = bytes(given["current_folder"])
        expect((path, member) == ("/org/freedesktop/portal/desktop", method), f"{method} is called as {member} of {path}")
        expect((parent, words, given) == (f"wayland:hand {nth}", title, options), f"it is given {(parent, words, given)}")
        handle = f"/org/freedesktop/portal/desktop/request/1_42/{token}"
        # The answer to another is nothing to it.
        bus.respond(handle + "0", 0, {"uris": ("as", ["file:///x"])})
        bus.reply(serial, "o", handle)
        expect(list(compositor.objects.values()).count("zxdg_exported_v2") == 1, "the window is not held for the dialog")
        bus.respond(handle, *answer)
        said.expect(f"FilesChosen {told}")
        tokens.add(token)
    expect(len(tokens) == 4, f"it asks by {tokens}")

    def change_owner(old, new, sender=portal.BUS):
        bus.signal("/org/freedesktop/DBus", portal.BUS, "NameOwnerChanged", "sss", portal.DESKTOP, old, new, sender=sender)

    # Another program says that the desktop is gone, as only the bus itself can.
    press(compositor, said, 2)
    _, _, (_, _, given), _ = called(compositor, said)
    change_owner(portal.OWNER, "", ":1.9")
    bus.respond(f"/org/freedesktop/portal/desktop/request/1_42/{given['handle_token']}", 0, {"uris": ("as", ["file:///x"])})
    said.expect('FilesChosen ["/x"]')
    # The desktop fails, and then it goes and comes back.
    press(compositor, said, 2)
    bus.fail(called(compositor, said)[3])
    said.expect("FilesChosen []")
    press(compositor, said, 2)
    bus.reply(called(compositor, said)[3], "o", "/a")
    change_owner("", ":1.8")
    change_owner(portal.OWNER, "")
    said.expect("FilesChosen []")
    expect(said.rest() == "", f"it says too:\n{said.rest()}")
    expect(sorted(bus.rules) == [
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.portal.Desktop'",
        "type='signal',sender='org.freedesktop.portal.Desktop',interface='org.freedesktop.portal.Request',member='Response'",
    ], f"it listens to {bus.rules}")
    close(compositor, program)
    said.expect("CloseAsked")


def play_no_dialogs(compositor, program, said):
    """A desktop of an older version, a bus with none, and no bus at all."""
    start_dialogs(compositor, said, "false")
    for _ in range(2):
        press(compositor, said, 1)
        said.expect("FilesChosen []")
    close(compositor, program)
    said.expect("CloseAsked")


def play_lost_bus(compositor, program, said):
    """A compositor that gives no window to others, and a bus that goes, and is there again."""
    start_dialogs(compositor, said, "true")
    press(compositor, said, 1)
    expect(called(compositor, said)[2][0] == "", "the dialog is told of a window")
    said.bus.leave()
    said.expect("FilesChosen []")
    press(compositor, said, 2)
    path, _, (_, _, given), _ = called(compositor, said)
    said.bus.respond(f"{path}/request/1_42/{given['handle_token']}", 0, {"uris": ("as", ["file:///a"])})
    said.expect('FilesChosen ["/a"]')
    close(compositor, program)
    said.expect("CloseAsked")


def play_closed_dialog(compositor, program, said):
    """The window is closed before the dialog is."""
    start_dialogs(compositor, said, "true")
    press(compositor, said, 1)
    path, _, (_, _, given), _ = called(compositor, said)
    close(compositor, program)
    said.expect("CloseAsked")
    closed = said.bus.call()[:3]
    expect(closed == (f"{path}/request/1_42/{given['handle_token']}", "Close", []), f"it ends the dialog by {closed}")


def play_pads(compositor, program, said):
    """Gamepads that are plugged in before the program starts and later, one as `xpad` has it and one by the kernel's rules."""
    first = said.pads[0]
    plugged = "PadPlugged 1 a pad of old"
    started = [said.line() for _ in range(10)]
    # It is told as the loop starts, and the draws may come before it.
    expect(sorted(started[5:]) == sorted(["Gamepads true", plugged, "Redraw", "Woken", "Redraw"]), f"it says as it starts {started}")
    # No window has the keys yet.
    first.say((virtual_pad.KEY, 0x130, 1), (virtual_pad.ABS, 0, 32767))
    first.say((virtual_pad.KEY, 0x130, 0))
    first.say((virtual_pad.KEY, 0x131, 1))
    # It took them once it has them all, and no event is lost by the time that this waits.
    time.sleep(0.2)
    expect(said.rest() == "", f"it says with no keys:\n{said.rest()}")
    start_keyboard(compositor, said)
    said.expect("PadMoved 1 LeftX 1.0")
    first.say((virtual_pad.KEY, 0x131, 0), (virtual_pad.KEY, 0x133, 1))
    said.expect("PadPressed 1 West true")
    first.say((virtual_pad.KEY, 0x133, 0), (virtual_pad.ABS, 1, 32767), (virtual_pad.ABS, 2, 255), (virtual_pad.ABS, 0x11, -1))
    said.expect("PadPressed 1 West false", "PadPressed 1 Up true", "PadMoved 1 LeftY -1.0", "PadMoved 1 LeftTrigger 1.0")
    # One that comes while the program runs, whose file is the system's alone for a moment.
    second = virtual_pad.Pad("a pad of rules", 0x54C, [*PAD_KEYS, 0x220, 0x221, 0x222, 0x223], {0x15: (0, 100)})
    said.pads.append(second)
    said.expect("PadPlugged 2 a pad of rules")
    second.say((virtual_pad.KEY, 0x133, 1), (virtual_pad.KEY, 0x223, 1), (virtual_pad.ABS, 0x15, 25))
    said.expect("PadPressed 2 North true", "PadPressed 2 Right true", "PadMoved 2 LeftTrigger 0.25")
    # What is held then the kernel lets go of, and whether that is still read is a matter of moments.
    second.say((virtual_pad.KEY, 0x133, 0), (virtual_pad.KEY, 0x223, 0), (virtual_pad.ABS, 0x15, 0))
    said.expect("PadPressed 2 North false", "PadPressed 2 Right false", "PadMoved 2 LeftTrigger 0.0")
    second.end()
    said.pads.remove(second)
    said.expect("PadUnplugged 2")
    # The keys go, and with them the gamepads.
    compositor.send(compositor.seat["wl_keyboard"], 2, struct.pack("=II", 9, compositor.surface))
    said.expect("Focused false")
    first.say((virtual_pad.ABS, 0, -32768))
    time.sleep(0.2)
    expect(said.rest() == "", f"it says once the keys are gone:\n{said.rest()}")
    close(compositor, program)
    said.expect("CloseAsked")


PAD_KEYS = [0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13A, 0x13B, 0x13C, 0x13D, 0x13E]
STICK, TRIGGER, CROSS = (-32768, 32767), (0, 255), (-1, 1)
# An Xbox 360's.
OLD_AXES = {0: STICK, 1: STICK, 2: TRIGGER, 3: STICK, 4: STICK, 5: TRIGGER, 0x10: CROSS, 0x11: CROSS}


def play_text_input(compositor, program, said):
    target = compositor.seat["zwp_text_input_v3"]
    compositor.areas.clear()

    def say(*events):
        compositor.send_all(b"".join(event(target, code, body) for code, body in (*events, (5, struct.pack("=I", 1)))))

    def composing(words, start, end):
        return 2, text(words) + struct.pack("=ii", start, end)

    def area(count):
        run_until(compositor, program, lambda: len(compositor.areas) == count, "a text area")
        return compositor.areas[-1]

    surface = struct.pack("=I", compositor.surface)
    compositor.send(target, 0, surface)
    # Nothing is typed there, so nothing is told.
    say(composing("a", 0, 0))
    press(compositor, said, 7)
    # The selection is from 2 to 4, and the caret at its end. 6 is an email address.
    shown = [("content", 0, 6), ("caret", 10, 20, 2, 16), ("around", "a é", 4, 2)]
    expect(area(1) == ["enable", *shown], f"the text area is {compositor.areas}")
    # The same once more is not sent, and what follows would come after it.
    press(compositor, said, 7)
    say(composing("né", 1, 3))
    said.expect("Composing né Some(Caret(start: 1, end: 3))")
    say(composing("nén", -1, -1))
    said.expect("Composing nén None")
    # All at once, told in the protocol's order whatever order it comes in.
    say(composing("b", 1, 1), (3, text("ねん")), (4, struct.pack("=II", 3, 1)))
    said.expect("Composing  None", "DeleteAround 3 1", "Text ねん", "Composing b Some(Caret(start: 1, end: 1))")
    # With no word of a text that is composed there is none any more.
    say()
    said.expect("Composing  None")
    say()
    # Another window is typed into, and this one again, which is still a text area.
    say(composing("c", 0, 0))
    compositor.send_all(event(target, 1, surface) + event(target, 0, surface))
    said.expect("Composing c Some(Caret(start: 0, end: 0))", "Composing  None")
    expect(area(2) == ["enable", *shown], f"the text area is {compositor.areas}")
    say(composing("d", 0, 0))
    said.expect("Composing d Some(Caret(start: 0, end: 0))")
    # A password is typed in a text area of its own, so nothing of it is taken for an address. 8 is a password, and 192 one that is
    # neither shown nor learned from.
    press(compositor, said, 13)
    said.expect("Composing  None")
    secret = [("content", 192, 8), *shown[1:]]
    expect(area(4)[-1] and compositor.areas[2:] == [["disable"], ["enable", *secret]], f"the text area is {compositor.areas}")
    say(composing("d", 0, 0))
    said.expect("Composing d Some(Caret(start: 0, end: 0))")
    press(compositor, said, 8)
    said.expect("Composing  None")
    expect(area(5) == ["disable"], f"the text area is {compositor.areas}")
    say((3, text("late")))


def play_pointer(compositor, program, said):
    pointer = compositor.seat["wl_pointer"]

    def fixed(*numbers):
        return struct.pack(f"={len(numbers)}i", *(round(number * 256) for number in numbers))

    def frame(*events):
        compositor.send_all(b"".join(event(pointer, code, body) for code, body in (*events, (5, b""))))

    def ask(number, count):
        press(compositor, said, number)
        run_until(compositor, program, lambda: len(compositor.asked) == count, "what a key asks of the pointer")

    frame((0, struct.pack("=II", 41, compositor.surface) + fixed(3.5, 4)))
    said.expect("PointerMoved 3.5 4.0")
    frame((2, struct.pack("=I", 0) + fixed(499.25, 399)))
    said.expect("PointerMoved 499.25 399.0")
    # The numbers of `linux/input-event-codes.h`, two of them for each at the side.
    buttons = ("Left", "Right", "Middle", "Back", "Forward", "Forward", "Back", "Other(279)")
    for at, name in enumerate(buttons):
        frame((3, struct.pack("=IIII", 42, 0, 0x110 + at, 1)))
        frame((3, struct.pack("=IIII", 43, 0, 0x110 + at, 0)))
        said.expect(f"Pressed {name} true", f"Pressed {name} false")
    # Keys that are held are told of once the window has the keys no longer, and count until they are told of again or that ends.
    keyboard = compositor.seat["wl_keyboard"]
    left = struct.pack("=IIII", 42, 0, 0x110, 1), struct.pack("=IIII", 43, 0, 0x110, 0)
    down, right = 0, 1

    def hold(depressed):
        compositor.send(keyboard, 4, struct.pack("=IIIII", 7, depressed, 0, 0, 0))

    hold(4)
    compositor.send(keyboard, 2, struct.pack("=II", 8, compositor.surface))
    frame((3, left[0]))
    hold(4)
    frame((3, left[1]))
    frame((4, struct.pack("=II", 0, down) + fixed(1)))
    said.expect("Focused false", "Pressed Left true", f"Pressed Left false {WITH_CONTROL}", f"Scrolled Points(x: 0.0, y: 1.0) {WITH_CONTROL}")
    compositor.send(keyboard, 1, struct.pack("=IIII", 6, compositor.surface, 4, A))
    hold(0)
    said.expect("Focused true")
    # Half a notch of a wheel, and a notch and a half back.
    frame((6, struct.pack("=I", 0)), (4, struct.pack("=II", 0, down) + fixed(7.5)), (9, struct.pack("=Ii", down, 60)))
    frame((4, struct.pack("=II", 0, right) + fixed(-22.5)), (9, struct.pack("=Ii", right, -180)))
    said.expect("Scrolled Notches(x: 0.0, y: 0.5)", "Scrolled Notches(x: -1.5, y: 0.0)")
    # Two fingers, both ways at once, and then they stop.
    frame((4, struct.pack("=II", 0, down) + fixed(2.25)), (4, struct.pack("=II", 0, right) + fixed(-1)))
    frame((7, struct.pack("=II", 0, down)))
    said.expect("Scrolled Points(x: -1.0, y: 2.25)")
    # The first is of the window that the pointer came into: 1 is the default, and 9 the one for text.
    ask(1, 2)
    ask(2, 3)
    ask(3, 4)
    expect(
        compositor.asked == [("set_shape", 41, 1), ("set_shape", 41, 9), ("set_cursor", 41, 0, 0, 0), ("warp", 10.5, 20.0, 41)],
        f"the pointer is asked {compositor.asked}",
    )
    frame((1, struct.pack("=II", 44, compositor.surface)))
    said.expect("PointerLeft")
    # A window has its cursor again as the pointer comes back.
    frame((0, struct.pack("=II", 45, compositor.surface) + fixed(0, 0)))
    said.expect("PointerMoved 0.0 0.0")
    run_until(compositor, program, lambda: len(compositor.asked) == 5, "the cursor of the window")
    expect(compositor.asked[4] == ("set_cursor", 45, 0, 0, 0), f"the cursor is {compositor.asked[4]}")
    # It is unplugged.
    compositor.send(compositor.seat["wl_seat"], 0, struct.pack("=I", 6))
    said.expect("PointerLeft")
    run_until(compositor, program, lambda: "wl_pointer" not in compositor.objects.values(), "the end of the pointer")


def play_monitors(compositor, program, said):
    expect(compositor.app == "org.example.Events", f"the program is {compositor.app!r}")
    asks = lambda count: run_until(compositor, program, lambda: len(compositor.wanted) == count, "what a key asks of the window")

    def describe(output, transform, width, height, name):
        """Says all of a monitor, and first a mode that it does not have now."""
        geometry = struct.pack("=5i", 0, 0, 600, 340, 0) + text("Maker") + text("Model") + struct.pack("=i", transform)
        compositor.send_all(
            event(output, 0, geometry)
            + event(output, 1, struct.pack("=Iiii", 1, width, height, 59940))
            + event(output, 1, struct.pack("=Iiii", 2, 640, 480, 1000))
            + event(output, 3, struct.pack("=i", 2))
            + event(output, 4, text(name))
            + event(output, 5, text(f"Model of {name}"))
            + event(output, 2)
        )

    def monitor(number, name, width, height):
        return (
            f'Monitor(id: MonitorId(number: {number}), name: "{name}", description: "Model of {name}", '
            f"size: Pixels(width: {width}, height: {height}), refresh_hz: 59.94)"
        )

    windowed = "WindowState(is_maximized: false, is_fullscreen: false)"
    # Nothing was said of the one there is.
    press(compositor, said, 9)
    said.expect(f"on None {windowed}")
    number = list(GLOBALS).index("wl_output")
    describe(compositor.outputs[0], 0, 1920, 1080, "DP-1")
    said.expect("MonitorsChanged")
    # Another is plugged in, which stands on its side.
    compositor.send(compositor.registry, 0, struct.pack("=I", 100) + text("wl_output") + struct.pack("=I", 4))
    run_until(compositor, program, lambda: len(compositor.outputs) == 2, "a second monitor")
    describe(compositor.outputs[1], 3, 2560, 1440, "DP-2")
    said.expect("MonitorsChanged")
    for output in compositor.outputs:
        compositor.send(compositor.surface, 0, struct.pack("=I", output))
    press(compositor, said, 9)
    monitors = [monitor(number, "DP-1", 1920, 1080), monitor(100, "DP-2", 1440, 2560)]
    said.expect(*monitors, f"on Some(MonitorId(number: 100)) {windowed}")

    press(compositor, said, 10)
    asks(1)
    press(compositor, said, 12)
    asks(2)
    compositor.configure((1440, 2560), 120, states=(1, 2, 4))
    said.expect("Resized 1440 2560 1.0", "Redraw")
    press(compositor, said, 9)
    said.expect(*monitors, "on Some(MonitorId(number: 100)) WindowState(is_maximized: true, is_fullscreen: true)")
    press(compositor, said, 12)
    press(compositor, said, 11)
    asks(5)
    wanted = [("fullscreen", compositor.outputs[1]), ("maximize",), ("unmaximize",), ("window",), ("minimize",)]
    expect(compositor.wanted == wanted, f"the window is asked {compositor.wanted}")
    # It goes back to the size that it had for itself.
    compositor.points = (0, 0)
    compositor.configure(states=(4,))
    said.expect("Resized 500 400 1.0", "Redraw")
    # The desktop leaves the title bar to the program after all, and takes it back.
    compositor.has_bar = True
    compositor.send(compositor.decoration, 0, struct.pack("=I", 1))
    compositor.configure((600, 436))
    said.expect("Resized 600 400 1.0", "Redraw")
    after_draw(compositor, program)
    compositor.check_bar((600, 400), 120)
    compositor.has_bar = False
    compositor.send(compositor.decoration, 0, struct.pack("=I", 2))
    compositor.configure((600, 436))
    said.expect("Resized 600 436 1.0", "Redraw")
    after_draw(compositor, program)
    compositor.check_bar((600, 436), 120)
    # The monitor it came to last is unplugged, with no word of the surface.
    compositor.send(compositor.registry, 1, struct.pack("=I", 100))
    said.expect("MonitorsChanged")
    press(compositor, said, 9)
    said.expect(monitors[0], f"on Some(MonitorId(number: {number})) {windowed}")


def after_draw(compositor, program):
    """Waits until the program answered the last size and all of its last draw is here."""
    run_until(compositor, program, lambda: not compositor.sent, "an answer to the last size")


def play_bar(compositor, program, said):
    """What a person does to a title bar and to the edges that a program has for itself."""
    seat, pointer = compositor.seat["wl_seat"], compositor.seat["wl_pointer"]
    has_edges = not compositor.has_whole_scales
    for _ in range(5):
        said.line()
    said.expect("Redraw", "Woken", "Redraw")
    run_until(compositor, program, lambda: compositor.commits == 3, "two draws")
    compositor.check_bar((800, 600), 120)
    expect(compositor.bar_color(1, 1) == BAR_INACTIVE, f"a bar nobody looks at is {compositor.bar_color(1, 1)}")
    # Room for its three buttons, and the bar above the least content.
    expect(compositor.size_min == (160, 1 + BAR), f"the least size is {compositor.size_min}")

    def surface(is_below):
        (number,) = [at for at, it in compositor.surfaces.items() if it.parent and it.is_below == is_below]
        return number

    bar = surface(False)
    # Files are for what the program draws.
    drag_over(compositor, "text/uri-list", target=bar)
    run_until(compositor, program, lambda: compositor.dragged, "what becomes of the files")
    expect(compositor.dragged == [("destroy",)], f"what is dragged is told {compositor.dragged}")
    compositor.send(compositor.seat["wl_data_device"], 2)
    scale = 150 if has_edges else 240
    pixels = "625 500 1.25" if has_edges else "1000 800 2.0"

    def configure(*arguments, said_too=(), **named):
        compositor.configure(*arguments, **named)
        said.expect(*said_too, "Redraw")
        after_draw(compositor, program)

    configure((500, 436), scale, said_too=[f"Resized {pixels}"])
    compositor.check_bar((500, 400), scale)
    expect(compositor.bar_color(1, 1) == BAR_COLOR, f"the bar is {compositor.bar_color(1, 1)}")

    def act(*events):
        compositor.send_all(b"".join(event(pointer, code, body) + event(pointer, 5) for code, body in events))

    def enter(target, x, y):
        return 0, struct.pack("=IIii", 41, target, round(x * 256), round(y * 256))

    def leave(target):
        return 1, struct.pack("=II", 42, target)

    def move(x, y):
        return 2, struct.pack("=Iii", 0, round(x * 256), round(y * 256))

    def button(is_down, at_ms, number=0x110, serial=50):
        return 3, struct.pack("=IIII", serial, at_ms, number, is_down)

    def wanted(*expected):
        run_until(compositor, program, lambda: len(compositor.wanted) >= len(expected), f"{expected}")
        expect(compositor.wanted == list(expected), f"the window is asked {compositor.wanted}, not {expected}")
        compositor.wanted.clear()

    # The middles of the buttons, 36 points each, from 4 points left of the right end.
    close_x, maximize_x, minimize_x = 478, 442, 406
    # The program hears nothing of a pointer there, but draws once more with the button that it is on.
    act(enter(bar, close_x, 18), (4, struct.pack("=IIi", 0, 0, 2560)))
    said.expect("Redraw")
    run_until(compositor, program, lambda: compositor.bar_color(close_x - 8, 18) == BAR_HOVERED, "a button that the pointer is on")
    expect(compositor.bar_color(maximize_x - 8, 18) == BAR_BUTTON, "a button looks as if the pointer were on it")
    expect(compositor.bar_color(close_x, 18) == BAR_SIGN, "the button that closes has no cross")
    # One that is let go elsewhere does nothing.
    act(button(1, 1000), move(100, 18), button(0, 1010))
    said.expect("Redraw")
    # The bar moves the window, and two presses soon after each other have it fill the monitor. A third is the first of two.
    act(button(1, 2000, serial=51))
    wanted(("move", seat, 51))
    act(button(0, 2050), button(1, 2200, serial=52))
    wanted(("maximize",))
    act(button(0, 2250), button(1, 2400, serial=53))
    wanted(("move", seat, 53))
    act(button(0, 2450), button(1, 2800, serial=54), button(0, 2810))
    wanted(("maximize",))
    # Too late, and then too far away.
    act(button(1, 2900, serial=55), button(0, 2910), button(1, 3301, serial=56))
    wanted(("move", seat, 55), ("move", seat, 56))
    act(button(0, 3310), move(105, 18), button(1, 3400, serial=57))
    wanted(("move", seat, 57))
    act(button(0, 3410), move(100, 10), button(1, 3500, number=0x111, serial=58), button(0, 3600, number=0x111))
    wanted(("menu", seat, 58, 100, 10 - BAR))
    act(move(maximize_x, 18), button(1, 4000), button(0, 4010))
    said.expect("Redraw")
    wanted(("maximize",))
    act(move(minimize_x, 18), button(1, 5000), button(0, 5010))
    said.expect("Redraw")
    wanted(("minimize",))
    act(leave(bar))
    said.expect("Redraw")
    if has_edges:
        edge = surface(True)
        compositor.asked.clear()
        # Its corner, and the middle of its right side, by the numbers of `wp_cursor_shape_device_v1.shape`.
        act(enter(edge, 3, 3), button(1, 6000, serial=57), button(0, 6010))
        wanted(("resize", seat, 57, 5))
        act(move(515, 200), button(1, 7000, serial=58), button(0, 7010), leave(edge))
        wanted(("resize", seat, 58, 8))
        expect(compositor.asked == [("set_shape", 41, 21), ("set_shape", 41, 18)], f"the pointer is asked {compositor.asked}")
    # What is the program's is told to it.
    act(enter(compositor.surface, 5, 6), leave(compositor.surface))
    said.expect("PointerMoved 5.0 6.0", "PointerLeft")

    # A window that fills the monitor has no edges, and its button makes it smaller.
    configure((1000, 736), 120, (1, 4), said_too=["Resized 1000 700 1.0"])
    compositor.check_bar((1000, 700), 120, has_edge=False)
    act(enter(bar, 942, 18), button(1, 8000), button(0, 8010), leave(bar))
    wanted(("unmaximize",))
    said.expect("Redraw")
    # One that has the monitor for itself has no bar either.
    compositor.has_bar = False
    configure((1000, 736), 120, (2, 4), said_too=["Resized 1000 736 1.0"])
    compositor.check_bar((1000, 736), 120)
    compositor.has_bar = True
    # A desktop that can neither make it fill the monitor nor hide it has no buttons for that.
    compositor.send(compositor.top, 3, struct.pack("=II", 4, 1))
    configure((0, 0), 120, (4,), said_too=["Resized 500 400 1.0"])
    compositor.check_bar((500, 400), 120)
    expect(compositor.bar_color(maximize_x, 9) == BAR_COLOR, "a button is there that does nothing")

    # While the compositor gives no picture back, the bar is as it was, and is made good as soon as it does.
    compositor.kept = []
    for width in (501, 502, 503):
        compositor.configure((width, 436), 120, (4,))
        said.expect(f"Resized {width} 400 1.0", "Redraw")
        after_draw(compositor, program)
    geometry = compositor.surfaces[compositor.surface].geometry
    expect(geometry == (0, -BAR, 503, 436), f"a window whose bar is late is said to be {geometry}")
    kept, compositor.kept = compositor.kept, None
    expect(len(kept) == 2, f"{len(kept)} pictures of the bar are kept")
    compositor.send_all(b"".join(event(buffer, 0) for buffer in kept))
    said.expect("Redraw")
    after_draw(compositor, program)
    run_until(compositor, program, lambda: compositor.buffers[compositor.surfaces[bar].buffer].width == 503, "the bar of the last size")
    compositor.check_bar((503, 400), 120)
    configure((0, 0), 120, (4,), said_too=[])
    close_x = 503 - 22

    # A finger does as the left button.
    touch = compositor.seat["wl_touch"]

    def touches(number, serial, x, y):
        down = struct.pack("=IIIiii", serial, 9000 * serial, bar, number, x * 256, y * 256)
        return event(touch, 0, down) + event(touch, 1, struct.pack("=IIi", serial, 9000 * serial, number))

    # One that the desktop takes for itself on a button is forgotten: what comes up there later pressed something else.
    down = struct.pack("=IIIiii", 59, 1000, bar, 0, close_x * 256, 18 * 256)
    compositor.send_all(event(touch, 0, down) + event(touch, 4))
    pressed = struct.pack("=IIIiii", 59, 1100, bar, 0, 9 * 256, 18 * 256)
    moved = struct.pack("=Iiii", 1200, 0, close_x * 256, 18 * 256)
    compositor.send_all(event(touch, 0, pressed) + event(touch, 2, moved) + event(touch, 1, struct.pack("=IIi", 59, 1300, 0)))
    wanted(("move", seat, 59))
    compositor.send_all(touches(0, 60, maximize_x, 18))
    wanted(("move", seat, 60))
    compositor.send_all(touches(1, 61, close_x, 18))
    said.expect("CloseAsked")
    ended(compositor, program)


def play_touch(compositor, said):
    touch = compositor.seat["wl_touch"]

    def down(number, x, y):
        body = struct.pack("=IIIiii", 50, 0, compositor.surface, number, round(x * 256), round(y * 256))
        compositor.send(touch, 0, body)

    down(0, 10, 20)
    down(7, 30.5, 40)
    compositor.send(touch, 2, struct.pack("=Iiii", 0, 0, 11 * 256, 21 * 256))
    compositor.send(touch, 1, struct.pack("=IIi", 51, 0, 0))
    # Of one that is up already.
    compositor.send(touch, 2, struct.pack("=Iiii", 0, 0, 0, 0))
    down(1, 1, 2)
    compositor.send(touch, 4)
    said.expect(
        "Touched 0 Down 10.0 20.0",
        "Touched 7 Down 30.5 40.0",
        "Touched 0 Moved 11.0 21.0",
        "Touched 0 Up 11.0 21.0",
        "Touched 1 Down 1.0 2.0",
        "Touched 7 Cancelled 30.5 40.0",
        "Touched 1 Cancelled 1.0 2.0",
    )


def play_two(compositor, program, said):
    """Two windows of one program."""
    pointer, keyboard, touch = (compositor.seat[name] for name in ("wl_pointer", "wl_keyboard", "wl_touch"))
    for _ in range(5):
        said.line()
    # The second has its size from the compositor at any time beside the wakes.
    drawn = sorted(said.line() for _ in range(4))
    expect(drawn == ["Redraw", "Redraw", "Second Redraw", "Woken"], f"it says {drawn} at first")
    first, second = compositor.windows
    # Of a title as long as a message or longer, as much as 1,024 bytes hold of whole characters.
    titles = (first.title, second.title)
    expect(titles == ("Events", "Second " + "é" * 508), f"the windows are {titles}")
    start_keyboard(compositor, said)

    def enter(serial, window):
        compositor.send_all(event(pointer, 0, struct.pack("=IIii", serial, window.surface, 0, 0)) + event(pointer, 5))

    def key(number, is_down):
        compositor.send(keyboard, 3, struct.pack("=IIII", 7, 0, number, is_down))

    def told(state):
        return f"Key {state} Char('e') Char('e') E {NO_MODIFIERS}"

    # That the key held since before is up is no news, and the next is.
    key(A, 0)
    key(E, 1)
    said.expect(told("Pressed"), "Text e")
    # The pointer goes with a button held, whose end the other window is not told.
    enter(41, first)
    compositor.send_all(event(pointer, 3, struct.pack("=IIII", 42, 0, 0x110, 1)) + event(pointer, 5))
    compositor.send_all(event(pointer, 1, struct.pack("=II", 43, first.surface)) + event(pointer, 5))
    enter(44, second)
    compositor.send_all(event(pointer, 3, struct.pack("=IIII", 45, 0, 0x110, 0)) + event(pointer, 5))
    said.expect("PointerMoved 0.0 0.0", "Pressed Left true", "Pressed Left false", "PointerLeft", "Second PointerMoved 0.0 0.0")
    # One draws without a pause, and the other has its turn.
    press(compositor, said, 4)
    drawn = compositor.commits
    run_until(compositor, program, lambda: compositor.commits > drawn + 20, "draws without a pause")
    # But not before the compositor has done what the last one asked, or what it is still to read would grow without an end.
    compositor.unanswered = []
    run_until(compositor, program, lambda: compositor.unanswered, "a draw that waits")
    drawn = compositor.commits
    expect(not select.select([compositor.connection], [], [], 0.05)[0], "it draws all the same")
    (waiting,), compositor.unanswered = compositor.unanswered, None
    compositor.answer_sync(waiting)
    run_until(compositor, program, lambda: compositor.commits > drawn, "the next draw")
    with compositor.of(second):
        compositor.configure((500, 400), 150)
    said.expect("Second Resized 625 500 1.25", "Second Redraw")
    # It is closed with a finger on it, and with the pointer in it. The other keeps the keys.
    compositor.send(touch, 0, struct.pack("=IIIiii", 50, 0, second.surface, 3, 256, 512))
    said.expect("Second Touched 3 Down 1.0 2.0")
    press(compositor, said, 2)
    run_until(compositor, program, lambda: second.surface not in compositor.surfaces, "the end of the second window")
    compositor.send(touch, 1, struct.pack("=IIi", 51, 0, 3))
    compositor.send(touch, 0, struct.pack("=IIIiii", 52, 0, first.surface, 3, 256, 256))
    said.expect("Touched 3 Down 1.0 1.0")
    key(E, 0)
    said.expect(told("Released"))
    # The seat goes with files over the window.
    drag_over(compositor, "text/uri-list")
    said.expect("FilesOver 10.5 20.0")
    seat = [*GLOBALS | MORE].index("wl_seat")
    compositor.send(compositor.registry, 1, struct.pack("=I", seat))
    said.expect("Focused false", "Touched 3 Cancelled 1.0 1.0", "FilesLeft")
    close(compositor, program)
    said.expect("CloseAsked")
    expect(said.rest() == "", f"it says too:\n{said.rest()}")


def close(compositor, program):
    compositor.send(compositor.top, 1)
    ended(compositor, program)


def ended(compositor, program):
    end = time.monotonic() + STEP_S
    while compositor.receive():
        expect(time.monotonic() < end, "the program did not end as its window was closed")
    expect(program.wait() == 0, f"the program ended with {program.returncode}")
    left = sorted(name for name in compositor.objects.values() if name in ENDED)
    expect(left == [], f"the program left {left}")


def run(program_path, script, lacks, is_validated, arguments=(), pads=(), bus=None):
    with tempfile.TemporaryDirectory() as folder, socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        path = os.path.join(folder, "wayland")
        listener.bind(path)
        listener.listen()
        listener.settimeout(STEP_S)
        compose = os.path.join(folder, "compose")
        with open(compose, "w") as file:
            file.write(COMPOSE)
        environment = {**os.environ, "WAYLAND_DISPLAY": path, "XCOMPOSEFILE": compose, "LC_ALL": "C.UTF-8"}
        # Never those of the person at this machine.
        environment["XDG_RUNTIME_DIR"] = folder
        environment["DBUS_SESSION_BUS_ADDRESS"] = bus.address if bus else f"unix:path={folder}/none"
        if is_validated:
            environment["VK_INSTANCE_LAYERS"] = "VK_LAYER_KHRONOS_validation"
        said = tempfile.TemporaryFile(dir=folder)
        program = subprocess.Popen([program_path, *arguments], env=environment, stdout=said, stderr=said)
        try:
            while True:
                connection, _ = listener.accept()
                compositor = Compositor(connection, lacks)
                # A driver may connect by itself first, to see what the compositor has.
                while compositor.surface is None and compositor.receive():
                    pass
                if compositor.surface is not None:
                    break
            if is_validated:
                check_validation(program)
            script(compositor, program, Said(compositor, program, said, pads, bus))
            return compositor.pictures
        finally:
            program.kill()
            program.wait()


def play(events, triangle, folder, without, frames=None):
    """`triangle` and `frames` are `None` where nothing can draw them."""
    is_validated = "layers" not in without
    try:
        for name, lacks in (
            ("a compositor with every extension", set()),
            ("a plain compositor", PLAIN),
            ("a compositor with no title bars", OWN_BAR),
        ) if triangle else ():
            pictures = run(triangle, play_triangle, lacks, is_validated)
            print(f"{name}: {pictures} pictures are as large as the window and hold the triangle")
        if frames:
            run(frames, play_frames, set(), is_validated)
            run(frames, play_crossed, set(), is_validated, ["--crossed"])
            print("each of two windows has its own frames")
        run(events, play_events, set(), False)
        run(events, play_two, set(), False, ["--two"])
        run(events, play_no_files, set(), False, ["--no-files"])
        with tempfile.TemporaryDirectory() as folder:
            for script, version, lacks in (
                (play_dialogs, 3, set()),
                (play_no_dialogs, 2, set()),
                (play_no_dialogs, None, set()),
                (play_lost_bus, 4, PLAIN),
                (play_closed_dialog, 4, set()),
            ):
                bus = portal.Portal(tempfile.mkdtemp(dir=folder), version)
                with contextlib.closing(bus):
                    run(events, script, lacks, False, ["--dialogs", "/usr"], bus=bus)
            run(events, play_no_dialogs, set(), False, ["--dialogs", "/usr"])
        run(events, play_little, PLAIN, False)
        run(events, play_bar, OWN_BAR, False)
        run(events, play_bar, OWN_WHOLE_BAR, False)
        print("each event is told")
        if "pads" not in without:
            pads = [virtual_pad.Pad("a pad of old", 0x45E, PAD_KEYS, OLD_AXES)]
            try:
                run(events, play_pads, set(), False, ["--pads"], pads)
            finally:
                for pad in pads:
                    pad.end()
            print("a gamepad is told")
    except (Failure, TimeoutError) as failure:
        sys.exit(f"failed: {failure}")
