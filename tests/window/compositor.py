#!/usr/bin/env python3
"""A compositor with no screen that holds `examples/triangle` and the package `events` to what they are to do.

    tests/window/compositor.py [--validated] <triangle> <events>

`--validated` runs `triangle` with Vulkan's validation layer, which has to be installed, and fails on each thing that it says.

It speaks Wayland's protocol itself, so it sees each request and sends each event when it wants to. It resizes the window
and changes its scale while the program draws, and checks for each picture:

- that it has as many pixels as the size and the scale that the program last answered to make,
- that it is shown as large as that size,
- that the triangle covers as much of it as its corners say, in its colors and not mirrored.

`events` presents nothing and prints what it is told, which is compared: this compositor types, moves the pointer and touches.

Pictures come by `wl_shm`, as Mesa's software driver gives them, or as a dma-buf where the machine has a GPU.
"""

import array
import fcntl
import math
import mmap
import os
import select
import socket
import struct
import subprocess
import sys
import tempfile
import time

# What the program is offered, each in the version that is spoken here.
GLOBALS = {
    "wl_compositor": 6,
    "wl_shm": 1,
    "xdg_wm_base": 6,
    "wl_seat": 9,
}
# What some compositors lack. Without these a scale is a whole number, and the program draws no less.
MORE = {
    "wp_viewporter": 1,
    "wp_fractional_scale_manager_v1": 1,
    "zxdg_decoration_manager_v1": 1,
    "wp_cursor_shape_manager_v1": 1,
    "wp_pointer_warp_v1": 1,
    "wl_data_device_manager": 3,
    "zwp_text_input_manager_v3": 1,
}
DMABUF = ("zwp_linux_dmabuf_v1", 4)
XRGB8888 = 0x34325258
ARGB8888 = 0x34325241
DMA_BUF_IOCTL_SYNC = 0x40086200
READ_START, READ_END = 1, 5

# How long a step may take. Software drawing on a busy machine is slow.
STEP_S = 20.0

# What `examples/triangle` draws, in linear light.
CLEAR = 0.02
SIDE = 0.9
# Of the clear color, whose encoding is exact, a driver may round either way.
CLEAR_SLACK = 1

# Keys by their numbers in `linux/input-event-codes.h`, which X's keymaps have 8 higher.
E, A, QUOTE, SHIFT, C, F1, F4 = 18, 30, 40, 42, 46, 59, 62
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
""".replace("FUNCTION_CODES", " ".join(f"<F{at}> = {66 + at};" for at in range(1, 9))).replace(
    "FUNCTION_KEYS",
    " ".join(f'key <F{at}> {{ type = "ONE_LEVEL", repeat = No, symbols[1] = [F{at}] }};' for at in range(1, 9)),
)
# The characters of several keys, in the place of those that the machine has.
COMPOSE = '<dead_acute> <e> : "é" eacute\n<dead_acute> <dead_acute> : "´" acute\n'
NO_MODIFIERS = "Modifiers(shift: false, control: false, alt: false, logo: false)"
WITH_SHIFT = NO_MODIFIERS.replace("shift: false", "shift: true")
WITH_CONTROL = NO_MODIFIERS.replace("control: false", "control: true")
# What a program ends before it goes, by interface.
ENDED = ("wl_surface", "xdg_surface", "xdg_toplevel", "xdg_wm_base", "wp_viewport", "wl_buffer", "wp_fractional_scale_v1", "wl_seat", "wl_keyboard", "wl_pointer", "wl_touch",
         "wp_cursor_shape_device_v1", "wl_data_device", "wl_data_source", "wl_data_offer", "zwp_text_input_v3")
# What `events` gives to the clipboard, and what a program may say it is.
GIVEN = "é" * 100_000
TEXT_KINDS = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]


def encoded(linear):
    return round(255 * (1.055 * linear ** (1 / 2.4) - 0.055 if linear > 0.0031308 else 12.92 * linear))


class Failure(Exception):
    pass


def expect(holds, message):
    if not holds:
        raise Failure(message)


class Buffer:
    def __init__(self, fd, offset, width, height, stride, is_dmabuf):
        self.fd, self.offset, self.is_dmabuf = fd, offset, is_dmabuf
        self.width, self.height, self.stride = width, height, stride

    def rows(self):
        """The rows of pixels, each blue, green, red and one byte that says nothing."""
        length = self.offset + self.stride * self.height
        with mmap.mmap(self.fd, length, mmap.MAP_SHARED, mmap.PROT_READ) as memory:
            # Waits until the GPU has written it.
            if self.is_dmabuf:
                fcntl.ioctl(self.fd, DMA_BUF_IOCTL_SYNC, struct.pack("=Q", READ_START))
            starts = [self.offset + y * self.stride for y in range(self.height)]
            rows = [memory[start : start + self.width * 4] for start in starts]
            if self.is_dmabuf:
                fcntl.ioctl(self.fd, DMA_BUF_IOCTL_SYNC, struct.pack("=Q", READ_END))
        return rows


class Compositor:
    def __init__(self, connection, is_plain):
        self.connection = connection
        self.is_plain = is_plain
        self.received = b""
        self.fds = []
        self.objects = {1: "wl_display"}
        self.serial = 0
        # Each configure that was sent: its serial, and the size and scale the window has by it.
        self.sent = {}
        self.points = (800, 600)
        self.scale = 120
        self.answered = None
        self.pending = {"buffer": None, "destination": None, "factor": 1, "frames": []}
        self.destination = None
        # The buffer that is shown, and the size and scale it was drawn for.
        self.shown = None
        self.shown_as = None
        self.pictures = 0
        self.commits = 0
        self.pools = {}
        self.buffers = {}
        self.params = {}
        self.title = None
        self.surface = None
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
        # What was said of the text area since the last commit, and each commit of it.
        self.area = []
        self.areas = []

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
            self.send(new, 0, struct.pack("=I", 0))
            self.deleted(new)
        else:
            self.objects[new] = "wl_registry"
            names = list(GLOBALS.items()) + ([] if self.is_plain else list(MORE.items()))
            names += [DMABUF] if self.device is not None else []
            for name, (interface, version) in enumerate(names):
                self.send(new, 0, struct.pack("=I", name) + text(interface) + struct.pack("=I", version))

    def wl_registry(self, _, opcode, body):
        interface, at = read_text(body, 4)
        _, new = struct.unpack_from("=II", body, at)
        self.objects[new] = interface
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
        self.surface = new

    def wl_surface(self, target, opcode, body):
        numbers = struct.unpack(f"={len(body) // 4}i", body)
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            self.pending["buffer"] = numbers[0]
        elif opcode == 3:
            self.objects[numbers[0]] = "wl_callback"
            self.pending["frames"].append(numbers[0])
        elif opcode == 6:
            self.commit()
        elif opcode == 8:
            self.pending["factor"] = numbers[0]

    def wl_callback(self, target, opcode, _):
        raise Failure("a callback has no requests")

    def xdg_wm_base(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 2:
            new, _ = struct.unpack("=II", body)
            self.objects[new] = "xdg_surface"
            self.xdg = new

    def xdg_surface(self, target, opcode, body):
        numbers = struct.unpack(f"={len(body) // 4}I", body)
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            self.objects[numbers[0]] = "xdg_toplevel"
            self.top = numbers[0]
        elif opcode == 4:
            expect(numbers[0] in self.sent, f"an answer to {numbers[0]}, which was not asked or was answered")
            self.answered = self.sent[numbers[0]]
            # An answer is one to all that was asked before, too.
            self.sent = {serial: asked for serial, asked in self.sent.items() if serial > numbers[0]}

    def xdg_toplevel(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 2:
            self.title, _ = read_text(body, 0)

    def wp_viewporter(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            new, _ = struct.unpack("=II", body)
            self.objects[new] = "wp_viewport"

    def wp_viewport(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 2:
            self.pending["destination"] = struct.unpack("=ii", body)

    def wp_fractional_scale_manager_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            self.fraction, _ = struct.unpack("=II", body)
            self.objects[self.fraction] = "wp_fractional_scale_v1"

    def wp_fractional_scale_v1(self, target, opcode, _):
        self.deleted(target)

    def zxdg_decoration_manager_v1(self, target, opcode, body):
        if opcode == 0:
            self.deleted(target)
        elif opcode == 1:
            new, _ = struct.unpack("=II", body)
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
        else:
            # Its number is of the compositor, which tells nobody that it is free.
            del self.objects[target]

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
            self.buffers[new] = Buffer(fd, offset, width, height, stride, False)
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
        # Rows one after another, which is what is read here.
        table = b"".join(struct.pack("=IIQ", code, 0, 0) for code in (XRGB8888, ARGB8888))
        with tempfile.TemporaryFile() as file:
            file.write(table)
            file.flush()
            self.send(new, 1, struct.pack("=I", len(table)), [file.fileno()])
        device = struct.pack("=IQ", 8, self.device)
        self.send(new, 2, device)
        self.send(new, 4, device)
        self.send(new, 5, struct.pack("=IHH", 4, 0, 1))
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
            expect((high, low) == (0, 0), "a picture whose rows are not one after another")
            self.params[target] = (self.fds.pop(0), offset, stride)
        else:
            expect(opcode == 3, "a buffer is made at once")
            new, width, height, code, _ = struct.unpack("=IiiII", body)
            expect(code in (XRGB8888, ARGB8888), f"a picture of the format {code:#x}")
            fd, offset, stride = self.params.pop(target)
            self.objects[new] = "wl_buffer"
            self.buffers[new] = Buffer(fd, offset, width, height, stride, True)

    def wl_buffer(self, target, _, body):
        os.close(self.buffers.pop(target).fd)
        if self.shown == target:
            self.shown = None
        self.deleted(target)

    # What the window does.

    def configure(self, points=None, scale=None):
        """Asks for another size or scale, as a person does who pulls at the window or moves it to another screen."""
        self.scale = scale or self.scale
        self.points = points or self.points
        self.serial += 1
        self.sent[self.serial] = (self.points, self.scale)
        scaled = (
            event(self.surface, 2, struct.pack("=i", self.scale // 120))
            if self.is_plain
            else event(self.fraction, 0, struct.pack("=I", self.scale))
        )
        self.send_all(
            scaled
            # Resizing, activated.
            + event(self.top, 0, struct.pack("=iiIII", *self.points, 8, 3, 4))
            + event(self.xdg, 0, struct.pack("=I", self.serial))
        )

    def commit(self):
        self.commits += 1
        frames, self.pending["frames"] = self.pending["frames"], []
        number, self.pending["buffer"] = self.pending["buffer"], None
        if self.pending["destination"] is not None:
            self.destination = self.pending["destination"]
        if number is not None:
            expect(self.answered is not None, "a picture before the first size was answered")
            if self.shown is not None and self.shown != number:
                self.send(self.shown, 0)
            self.shown = number
            self.shown_as = self.answered
            self.pictures += 1
            self.check_size()
        elif self.shown is None and self.serial == 0:
            # The first commit, with which the program asks for a size: it is to have its own.
            self.serial = 1
            self.sent[1] = (self.points, self.scale)
            self.send(self.top, 0, struct.pack("=iiI", 0, 0, 0))
            self.send(self.xdg, 0, struct.pack("=I", 1))
        # A picture for each, at once: there is no screen to wait for.
        for callback in frames:
            self.send(callback, 0, struct.pack("=I", int(time.monotonic() * 1000) & 0xFFFFFFFF))
            self.deleted(callback)

    def check_size(self):
        picture = self.buffers[self.shown]
        points, scale = self.shown_as
        expected = tuple((side * scale + 60) // 120 for side in points)
        found = (picture.width, picture.height)
        expect(found == expected, f"a picture of {found} for a window of {points} at {scale}/120, not of {expected}")
        factor = self.pending["factor"]
        shown = tuple(side // factor for side in found) if self.is_plain else self.destination
        expect(shown == points, f"a window of {points} is shown as {shown}")

    def check_picture(self):
        picture = self.buffers[self.shown]
        rows = picture.rows()
        width, height = picture.width, picture.height
        clear = encoded(CLEAR)
        for x, y in ((0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1)):
            pixel = rows[y][x * 4 : x * 4 + 3]
            expect(
                all(abs(channel - clear) <= CLEAR_SLACK for channel in pixel),
                f"the corner {x}, {y} is {tuple(pixel)}, not {clear}",
            )
        covered = 0
        # The sums of where red, green and blue are the most of a pixel.
        sums = {channel: [0, 0, 0] for channel in range(3)}
        for y, row in enumerate(rows):
            for x in range(width):
                pixel = row[x * 4 : x * 4 + 3]
                if max(pixel) > clear + CLEAR_SLACK:
                    covered += 1
                    of = sums[2 - pixel.index(max(pixel))]
                    of[0] += x
                    of[1] += y
                    of[2] += 1
        # Three corners on a circle.
        radius = SIDE * min(width, height) / 2
        area = 3 * math.sqrt(3) / 4 * radius * radius
        # Each edge may be off by half a pixel, all along it.
        slack = 3 * math.sqrt(3) * radius / 2
        expect(abs(covered - area) <= slack, f"the triangle covers {covered} pixels, not {area:.0f}")
        red, green, blue = ((of[0] / of[2], of[1] / of[2]) for of in sums.values())
        # Red, green, blue go around to the left, where y goes down: a picture upside down has them to the right.
        turn = (green[0] - red[0]) * (blue[1] - red[1]) - (green[1] - red[1]) * (blue[0] - red[0])
        expect(turn < 0, "the triangle is mirrored")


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
            return compositor.shown_as == (points, scale)

        return is_shown

    run_until(compositor, program, shows((800, 600), 120), "the first picture")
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
    for scale in (240, 360, 120) if compositor.is_plain else (150, 180, 240, 120):
        compositor.configure(scale=scale)
        run_until(compositor, program, shows((599, 302), scale), f"a picture at the scale {scale}/120")
        compositor.check_picture()
    # It goes on with nothing asked.
    drawn = compositor.pictures
    run_until(compositor, program, lambda: compositor.pictures >= drawn + 30, "30 more pictures")
    close(compositor, program)
    expect(said.rest() == "", f"it says:\n{said.rest()}")


def check_validation(program):
    with open(f"/proc/{program.pid}/maps") as maps:
        expect("VkLayer_khronos_validation" in maps.read(), "the validation layer is not there")


class Said:
    """What the program printed, line by line."""

    def __init__(self, compositor, program, file):
        self.compositor, self.program, self.file = compositor, program, file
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
    said.expect("Cursors false", "PointerWarp false", "Clipboard false", "TextInput false", "Redraw", "Woken", "Redraw")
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
    said.expect("Cursors true", "PointerWarp true", "Clipboard true", "TextInput true", "Redraw", "Woken", "Redraw")
    # One that asked for a size, and one for each draw.
    run_until(compositor, program, lambda: compositor.commits == 3, "two draws")
    compositor.configure((500, 400), 150)
    # 500 and 400 points at 150/120 are 625 and 500 pixels.
    said.expect("Resized 625 500 1.25", "Redraw")
    play_keyboard(compositor, said)
    play_clipboard(compositor, program, said)
    play_text_input(compositor, program, said)
    play_pointer(compositor, program, said)
    play_touch(compositor, said)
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
    compositor.send(compositor.seat["wl_keyboard"], 3, struct.pack("=IIII", 70 + number, 0, F1 + number - 1, 1))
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
    press(compositor, said, 8)
    said.expect("Composing  None")
    expect(area(3) == ["disable"], f"the text area is {compositor.areas}")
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
    down, right = 0, 1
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


def close(compositor, program):
    compositor.send(compositor.top, 1)
    end = time.monotonic() + STEP_S
    while compositor.receive():
        expect(time.monotonic() < end, "the program did not end as its window was closed")
    expect(program.wait() == 0, f"the program ended with {program.returncode}")
    left = sorted(name for name in compositor.objects.values() if name in ENDED)
    expect(left == [], f"the program left {left}")


def run(program_path, script, is_plain, is_validated):
    with tempfile.TemporaryDirectory() as folder, socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        path = os.path.join(folder, "wayland")
        listener.bind(path)
        listener.listen()
        listener.settimeout(STEP_S)
        compose = os.path.join(folder, "compose")
        with open(compose, "w") as file:
            file.write(COMPOSE)
        environment = {**os.environ, "WAYLAND_DISPLAY": path, "XCOMPOSEFILE": compose, "LC_ALL": "C.UTF-8"}
        if is_validated:
            environment["VK_INSTANCE_LAYERS"] = "VK_LAYER_KHRONOS_validation"
        said = tempfile.TemporaryFile(dir=folder)
        program = subprocess.Popen([program_path], env=environment, stdout=said, stderr=said)
        try:
            while True:
                connection, _ = listener.accept()
                compositor = Compositor(connection, is_plain)
                # A driver may connect by itself first, to see what the compositor has.
                while compositor.surface is None and compositor.receive():
                    pass
                if compositor.surface is not None:
                    break
            if is_validated:
                check_validation(program)
            script(compositor, program, Said(compositor, program, said))
            return compositor.pictures
        finally:
            program.kill()
            program.wait()


def main():
    arguments = sys.argv[1:]
    is_validated = arguments[:1] == ["--validated"]
    if len(arguments) != 2 + is_validated:
        sys.exit(__doc__)
    triangle, events = arguments[-2:]
    try:
        for is_plain in (False, True):
            name = "a plain compositor" if is_plain else "a compositor with every extension"
            pictures = run(triangle, play_triangle, is_plain, is_validated)
            print(f"{name}: {pictures} pictures are as large as the window and hold the triangle")
        run(events, play_events, False, False)
        run(events, play_little, True, False)
        print("each event is told")
    except (Failure, TimeoutError) as failure:
        sys.exit(f"failed: {failure}")


if __name__ == "__main__":
    main()
