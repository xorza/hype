#!/usr/bin/env python3
"""A compositor with no screen that holds `examples/triangle` and the package `events` to what they are to do.

    tests/window/compositor.py [--validated] <triangle> <events>

`--validated` runs `triangle` with Vulkan's validation layer, which has to be installed, and fails on each thing that it says.

It speaks Wayland's protocol itself, so it sees each request and sends each event when it wants to. It resizes the window
and changes its scale while the program draws, and checks for each picture:

- that it has as many pixels as the size and the scale that the program last answered to make,
- that it is shown as large as that size,
- that the triangle covers as much of it as its corners say, in its colors and not mirrored.

`events` presents nothing and prints what it is told, which is compared.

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
}
# What some compositors lack. Without these a scale is a whole number, and the program draws no less.
MORE = {
    "wp_viewporter": 1,
    "wp_fractional_scale_manager_v1": 1,
    "zxdg_decoration_manager_v1": 1,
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

# What `events` prints: 500 and 400 points at 150/120 are 625 and 500 pixels.
EVENTS = "Redraw\nWoken\nRedraw\nResized 625 500 1.25\nRedraw\nCloseAsked\n"
# What a program ends before it goes, by interface.
ENDED = ("wl_surface", "xdg_surface", "xdg_toplevel", "xdg_wm_base", "wp_viewport", "wl_buffer", "wp_fractional_scale_v1")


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


def play_triangle(compositor, program):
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


def check_validation(program):
    with open(f"/proc/{program.pid}/maps") as maps:
        expect("VkLayer_khronos_validation" in maps.read(), "the validation layer is not there")


def play_events(compositor, program):
    # One that asks for a size, one for the first draw, and one for the draw it asks for as it is woken.
    run_until(compositor, program, lambda: compositor.commits == 3, "two draws")
    compositor.configure((500, 400), 150)
    run_until(compositor, program, lambda: compositor.commits == 4, "a draw of another size")
    close(compositor, program)


def close(compositor, program):
    compositor.send(compositor.top, 1)
    end = time.monotonic() + STEP_S
    while compositor.receive():
        expect(time.monotonic() < end, "the program did not end as its window was closed")
    expect(program.wait() == 0, f"the program ended with {program.returncode}")
    left = sorted(name for name in compositor.objects.values() if name in ENDED)
    expect(left == [], f"the program left {left}")


def run(program_path, script, said_expected, is_plain, is_validated):
    with tempfile.TemporaryDirectory() as folder, socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        path = os.path.join(folder, "wayland")
        listener.bind(path)
        listener.listen()
        listener.settimeout(STEP_S)
        environment = {**os.environ, "WAYLAND_DISPLAY": path}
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
            script(compositor, program)
            said.seek(0)
            words = said.read().decode()
            expect(words == said_expected, f"it says:\n{words}")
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
            pictures = run(triangle, play_triangle, "", is_plain, is_validated)
            print(f"{name}: {pictures} pictures are as large as the window and hold the triangle")
        run(events, play_events, EVENTS, False, False)
        print("each event is told")
    except (Failure, TimeoutError) as failure:
        sys.exit(f"failed: {failure}")


if __name__ == "__main__":
    main()
