"""A bus of the person's session with a portal on it, for `compositor.py`: it speaks D-Bus itself, so it sees each byte that a program sends.

https://dbus.freedesktop.org/doc/dbus-specification.html
"""

import os
import queue
import socket
import struct
import threading

NAME = ":1.42"
OWNER = ":1.7"
DESKTOP = "org.freedesktop.portal.Desktop"
CHOOSER = "org.freedesktop.portal.FileChooser"
REQUEST = "org.freedesktop.portal.Request"
BUS = "org.freedesktop.DBus"
ALIGN = {"y": 1, "b": 4, "u": 4, "s": 4, "o": 4, "g": 1, "a": 4, "v": 1, "(": 8, "{": 8}


def first(types):
    """The first type of several."""
    if types[0] == "a":
        return "a" + first(types[1:])
    if types[0] not in "({":
        return types[0]
    depth = 0
    for at, letter in enumerate(types):
        depth += (letter in "({") - (letter in ")}")
        if depth == 0:
            return types[: at + 1]


def split(types):
    while types:
        one = first(types)
        yield one
        types = types[len(one) :]


class Writer:
    def __init__(self):
        self.bytes = b""

    def align(self, to):
        self.bytes += bytes(-len(self.bytes) % to)

    def write(self, type_, value):
        kind = type_[0]
        self.align(ALIGN[kind])
        if kind == "y":
            self.bytes += bytes([value])
        elif kind in "bu":
            self.bytes += struct.pack("<I", value)
        elif kind in "so":
            self.bytes += struct.pack("<I", len(value.encode())) + value.encode() + b"\0"
        elif kind == "g":
            self.bytes += bytes([len(value)]) + value.encode() + b"\0"
        elif kind == "v":
            self.write("g", value[0])
            self.write(*value)
        elif kind == "a":
            at = len(self.bytes)
            self.bytes += bytes(4)
            self.align(ALIGN[type_[1]])
            start = len(self.bytes)
            for one in value.items() if isinstance(value, dict) else value:
                self.write(type_[1:], one)
            self.bytes = self.bytes[:at] + struct.pack("<I", len(self.bytes) - start) + self.bytes[at + 4 :]
        else:
            for one, of in zip(split(type_[1:-1]), value, strict=True):
                self.write(one, of)


class Reader:
    """It fails on whatever is not as the specification has it, the bytes between values too."""

    def __init__(self, data):
        self.data, self.at = data, 0

    def take(self, count):
        assert self.at + count <= len(self.data), "a message ends within a value"
        self.at += count
        return self.data[self.at - count : self.at]

    def align(self, to):
        assert self.take(-self.at % to).strip(b"\0") == b"", "what is between two values is not 0"

    def read(self, type_):
        kind = type_[0]
        self.align(ALIGN[kind])
        if kind == "y":
            return self.take(1)[0]
        if kind in "bu":
            (value,) = struct.unpack("<I", self.take(4))
            assert kind == "u" or value < 2
            return value
        if kind in "sog":
            value = self.take(self.read("y") if kind == "g" else self.read("u")).decode()
            assert self.take(1) == b"\0" and "\0" not in value
            return value
        if kind == "v":
            return self.read(self.read("g"))
        if kind == "a":
            size = self.read("u")
            self.align(ALIGN[type_[1]])
            end, values = self.at + size, []
            while self.at < end:
                values.append(self.read(type_[1:]))
            assert self.at == end
            return dict(values) if type_[1] == "{" else values
        return tuple(self.read(one) for one in split(type_[1:-1]))


class Portal:
    """Answers as a desktop of this version of the dialogs does, or where that is None as a bus with no desktop."""

    def __init__(self, folder, version=4):
        self.version = version
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        path = os.path.join(folder, "a bus")
        self.listener.bind(path)
        self.listener.listen()
        self.address = "tcp:host=nobody;unix:path=" + path.replace(" ", "%20") + ",guid=00"
        self.connection = None
        self.serial = 0
        self.rules = []
        # The calls of the portal, or what was wrong.
        self.calls = queue.Queue()
        threading.Thread(target=self.serve, daemon=True).start()

    def close(self):
        self.listener.close()
        self.leave()

    def leave(self):
        """The bus goes."""
        if self.connection:
            self.connection.shutdown(socket.SHUT_RDWR)

    def serve(self):
        try:
            while True:
                self.connection, _ = self.listener.accept()
                self.speak()
        except OSError:
            pass
        except Exception as error:
            self.calls.put(error)

    def call(self):
        """The next call: its path, its method, what it was given, and its number."""
        said = self.calls.get(timeout=20)
        if isinstance(said, Exception):
            raise said
        return said

    def speak(self):
        received = b""

        def more():
            nonlocal received
            data = self.connection.recv(65536)
            received += data
            return data

        while not received.endswith(b"BEGIN\r\n"):
            if not more():
                return
        assert received == b"\0AUTH EXTERNAL\r\nDATA\r\nBEGIN\r\n", received
        received = b""
        # In two parts, of which the first has half a line.
        self.connection.sendall(b"DATA\r\nOK 00")
        self.connection.sendall(b"ff\r\n")
        while True:
            while len(received) < 16 or len(received) < self.length(received):
                if not more():
                    return
            size = self.length(received)
            message, received = received[:size], received[size:]
            self.take(message)

    @staticmethod
    def length(received):
        body, _, fields = struct.unpack_from("<III", received, 4)
        return 16 + fields + -fields % 8 + body

    def send(self, kind, types, values, reply_to=None, sender=OWNER, **fields):
        """A message as the bus gives it to the program, in two halves."""
        body = Writer()
        for type_, value in zip(split(types), values, strict=True):
            body.write(type_, value)
        self.serial += 1
        codes = {"path": (1, "o"), "interface": (2, "s"), "member": (3, "s"), "error": (4, "s")}
        head = [(codes[name][0], (codes[name][1], value)) for name, value in fields.items()]
        head += [(5, ("u", reply_to))] if reply_to else []
        head += [(6, ("s", NAME)), (7, ("s", sender))] + ([(8, ("g", types))] if types else [])
        message = Writer()
        for value in (ord("l"), kind, 1, 1):
            message.write("y", value)
        message.write("u", len(body.bytes))
        message.write("u", self.serial)
        message.write("a(yv)", head)
        message.align(8)
        data = message.bytes + body.bytes
        self.connection.sendall(data[: len(data) // 2])
        self.connection.sendall(data[len(data) // 2 :])

    def reply(self, to, types="", *values):
        self.send(2, types, values, to)

    def fail(self, to):
        self.send(3, "s", ["nothing has it"], to, error=f"{BUS}.Error.ServiceUnknown")

    def signal(self, path, interface, member, types, *values, sender=OWNER):
        self.send(4, types, values, sender=sender, path=path, interface=interface, member=member)

    def respond(self, path, code, results):
        self.signal(path, REQUEST, "Response", "ua{sv}", code, results)

    def take(self, message):
        reader = Reader(message)
        order, kind, flags, version = (reader.read("y") for _ in range(4))
        assert (order, kind, flags, version) == (ord("l"), 1, 0, 1)
        size, serial = reader.read("u"), reader.read("u")
        # The codes of the fields are in the order of their numbers here.
        fields = reader.read("a(yv)")
        reader.align(8)
        assert len(message) - reader.at == size
        body = Reader(message[reader.at :])
        path, interface, member, to, types = (dict(fields).get(code) for code in (1, 2, 3, 6, 8))
        assert len(dict(fields)) == len(fields)
        given = [body.read(one) for one in split(types or "")]
        assert body.at == size
        if (path, interface, to) == ("/org/freedesktop/DBus", BUS, BUS):
            if member == "Hello":
                self.reply(serial, "s", NAME)
                self.signal(path, BUS, "NameAcquired", "s", NAME)
            else:
                assert member == "AddMatch"
                self.rules += given
                self.reply(serial)
        elif self.version is None:
            self.fail(serial)
        elif member == "Get":
            assert (to, path, given) == (DESKTOP, "/org/freedesktop/portal/desktop", [CHOOSER, "version"])
            self.reply(serial, "v", ("u", self.version))
        else:
            assert to == DESKTOP and interface == (REQUEST if member == "Close" else CHOOSER)
            self.calls.put((path, member, given, serial))
