"""A gamepad that Linux makes by `/dev/uinput`, and that is as any other to a program."""

import fcntl
import os
import struct

PATH = "/dev/uinput"
SET_EVENT, SET_KEY, SET_AXIS = 0x40045564, 0x40045565, 0x40045567
SETUP, AXIS_SETUP, CREATE, DESTROY = 0x405C5503, 0x401C5504, 0x5501, 0x5502
SYN, KEY, ABS = 0, 1, 3


def can_make():
    return os.access(PATH, os.W_OK)


class Pad:
    """`keys` are the codes of its buttons, and `axes` how far each axis goes, by its code."""

    def __init__(self, name, vendor, keys, axes):
        self.file = os.open(PATH, os.O_WRONLY | os.O_NONBLOCK)
        for kind in (KEY, ABS):
            fcntl.ioctl(self.file, SET_EVENT, kind)
        for code in keys:
            fcntl.ioctl(self.file, SET_KEY, code)
        for code, (least, most) in axes.items():
            fcntl.ioctl(self.file, SET_AXIS, code)
            fcntl.ioctl(self.file, AXIS_SETUP, struct.pack("=HxxiiiiiI", code, 0, least, most, 0, 0, 0))
        # A device of USB.
        fcntl.ioctl(self.file, SETUP, struct.pack("=HHHH80sI", 3, vendor, 1, 1, name.encode(), 0))
        fcntl.ioctl(self.file, CREATE)

    def say(self, *events):
        """Each a kind, a code and a value, told together."""
        for kind, code, value in (*events, (SYN, 0, 0)):
            os.write(self.file, struct.pack("=qqHHi", 0, 0, kind, code, value))

    def end(self):
        fcntl.ioctl(self.file, DESTROY)
        os.close(self.file)
