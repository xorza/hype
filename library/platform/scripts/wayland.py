#!/usr/bin/env python3
"""Writes what `hype.platform` declares of Wayland's protocols, `src/linux/wayland_protocol.hype`.

    library/platform/scripts/wayland.py <folder>
    hype fmt library/platform

`<folder>` has the XML file of each protocol below: `wayland.xml` of a release of
https://gitlab.freedesktop.org/wayland/wayland, and the others of one of
https://gitlab.freedesktop.org/wayland/wayland-protocols, where they lie in folders of their own.
A request that is given an object of an interface not listed is left out.
"""

import re
import sys
import xml.etree.ElementTree as ElementTree
from pathlib import Path

PACKAGE = Path(__file__).resolve().parent.parent

# The interfaces taken of each file, and the newest version of each that the code knows the events of.
INTERFACES = {
    "wayland": {
        "wl_buffer": 1,
        "wl_callback": 1,
        "wl_compositor": 6,
        "wl_data_device": 3,
        "wl_data_device_manager": 3,
        "wl_data_offer": 3,
        "wl_data_source": 3,
        "wl_display": 1,
        "wl_keyboard": 9,
        "wl_output": 4,
        "wl_pointer": 9,
        "wl_registry": 1,
        "wl_seat": 9,
        "wl_shm": 1,
        "wl_shm_pool": 1,
        "wl_subcompositor": 1,
        "wl_subsurface": 1,
        "wl_surface": 6,
        "wl_touch": 9,
    },
    "xdg-shell": {"xdg_surface": 6, "xdg_toplevel": 6, "xdg_wm_base": 6},
    "xdg-decoration-unstable-v1": {"zxdg_decoration_manager_v1": 1, "zxdg_toplevel_decoration_v1": 1},
    "viewporter": {"wp_viewport": 1, "wp_viewporter": 1},
    "fractional-scale-v1": {"wp_fractional_scale_manager_v1": 1, "wp_fractional_scale_v1": 1},
    "cursor-shape-v1": {"wp_cursor_shape_device_v1": 1, "wp_cursor_shape_manager_v1": 1},
    "pointer-warp-v1": {"wp_pointer_warp_v1": 1},
    "xdg-foreign-unstable-v2": {"zxdg_exported_v2": 1, "zxdg_exporter_v2": 1},
    "text-input-unstable-v3": {"zwp_text_input_manager_v3": 1, "zwp_text_input_v3": 1},
}

# The enums whose numbers are taken, a constant for each.
ENUMS = """
wl_data_device_manager.dnd_action wl_keyboard.key_state wl_keyboard.keymap_format wl_output.mode wl_output.transform
wl_pointer.axis wl_pointer.axis_source wl_pointer.button_state wl_seat.capability
wp_cursor_shape_device_v1.shape xdg_toplevel.resize_edge xdg_toplevel.state xdg_toplevel.wm_capabilities
zwp_text_input_v3.change_cause zwp_text_input_v3.content_hint zwp_text_input_v3.content_purpose
zxdg_toplevel_decoration_v1.mode
""".split()

KEYWORDS = {"async", "bench", "catch", "const", "from", "in", "is", "match", "move", "mut", "static", "test", "type", "use"}
LETTERS = {"int": "i", "uint": "u", "fixed": "f", "string": "s", "object": "o", "new_id": "n", "array": "a", "fd": "h"}


def camel(name):
    return "".join(it[:1].upper() + it[1:] for it in name.split("_"))


def plain(name):
    return name + "_" if name in KEYWORDS else name


class Message:
    def __init__(self, element, opcode):
        self.name = element.get("name")
        self.opcode = opcode
        self.since = int(element.get("since", "1"))
        self.is_destructor = element.get("type") == "destructor"
        self.args = element.findall("arg")

    def signature(self):
        """As `wayland-scanner` writes it: `?` before what may be null, and three letters for an object of any interface."""
        text = str(self.since) if self.since > 1 else ""
        for arg in self.args:
            text += "?" if arg.get("allow-null") == "true" else ""
            text += "su" if arg.get("type") == "new_id" and not arg.get("interface") else ""
            text += LETTERS[arg.get("type")]
        return text

    def count(self):
        """How many arguments are on the wire."""
        return sum(3 if it.get("type") == "new_id" and not it.get("interface") else 1 for it in self.args)

    def needs(self):
        return {it.get("interface") for it in self.args if it.get("interface")}

    def made(self):
        """The interface of the object it makes, or `None`."""
        return next((it.get("interface") for it in self.args if it.get("type") == "new_id"), None)


def messages(interface, kind):
    return [Message(it, opcode) for opcode, it in enumerate(interface.findall(kind))]


def table(name, of, interface_messages, listed):
    """The `wl_message`s of an interface. What C looks an argument's interface up for is an event that makes an object."""
    if not interface_messages:
        return ""
    lines = []
    for message in interface_messages:
        types = "&NO_TYPES"
        if of == "EVENTS" and message.made():
            assert message.made() in listed and len(message.args) == 1, message.name
            types = f"&NEW_{message.made().upper()}"
        lines.append(f'    message("{message.name}\\0", "{message.signature()}\\0", {types}),\n')
    return f"comptime {name.upper()}_{of}: Array<wl_message, {len(lines)}> = [\n{''.join(lines)}]\n"


def request(message, interface, listed):
    """A request as a method, or nothing where it takes an interface that is not listed."""
    if not message.needs() <= listed.keys() or any(it.get("type") == "new_id" and not it.get("interface") for it in message.args):
        return ""
    params, passed = [], []
    for arg in message.args:
        name = plain(arg.get("name"))
        may_miss = arg.get("allow-null") == "true"
        match arg.get("type"):
            case "new_id":
                passed.append("0_u32")
                continue
            case "int" | "fd":
                kind, value = "i32", name
            case "uint":
                kind, value = "u32", name
            case "fixed":
                kind, value = "f64", f"to_fixed({name})"
            case "string":
                kind, value = ("Option<*u8>" if may_miss else "*u8"), name
            case "object":
                kind = camel(arg.get("interface"))
                value = f"{name}.proxy"
                if may_miss:
                    kind, value = f"Option<{kind}>", f"proxy_of({name})"
        params.append(f", {name}: {kind}")
        passed.append(value)
    made = message.made()
    flags = "WL_MARSHAL_FLAG_DESTROY" if message.is_destructor else "0"
    table_of = f"some(&{made.upper()})" if made else "None"
    arguments = "".join(f", {it}" for it in passed)
    call = f"wl_proxy_marshal_flags(self.proxy, {message.opcode}, {table_of}, wl_proxy_get_version(self.proxy), {flags}{arguments})"
    says = f"    /// Since version {message.since}.\n" if message.since > 1 and not message.is_destructor else ""
    if made:
        body = f"unsafe {{ {camel(made)}(proxy: made({call})) }}"
        return f"{says}    export unsafe fn {plain(message.name)}(self: Self{''.join(params)}) -> {camel(made)} {{\n        {body}\n    }}\n"
    body = f"unsafe {{ {call} }}.drop()"
    if message.is_destructor and message.since > 1:
        old = "wl_proxy_destroy(self.proxy)"
        body = f"unsafe {{\n            if wl_proxy_get_version(self.proxy) >= {message.since} {{ {call}.drop() }} else {{ {old} }}\n        }}"
    return f"{says}    export unsafe fn {plain(message.name)}(self: Self{''.join(params)}) {{\n        {body}\n    }}\n"


def event_field(arg):
    name = plain(arg.get("name"))
    may_miss = arg.get("allow-null") == "true"
    match arg.get("type"):
        case "int" | "fd":
            return name, "i32", "as_i32"
        case "uint":
            return name, "u32", "as_u32"
        case "fixed":
            return name, "f64", "as_fixed"
        case "string" if may_miss:
            return name, "Option<*u8>", "as_optional"
        case "string":
            return name, "*u8", "as_pointer"
        case "array":
            return name, "*wl_array", "as_array"
        case "object" | "new_id":
            # One that the program destroyed meanwhile is null, whatever the protocol says.
            return name, f"Option<{camel(arg.get('interface'))}>", "as_object"


def events(name, interface, interface_events, listed):
    """The events as an enum, and how one is read of what C hands over."""
    if not interface_events:
        return ""
    variants, arms = [], []
    for event in interface_events:
        assert event.needs() <= listed.keys(), (name, event.name)
        fields = [event_field(it) for it in event.args]
        inside = ", ".join(f"{field}: {kind}" for field, kind, _ in fields)
        variants.append(f"    {camel(event.name)}{f'({inside})' if fields else ''},\n")
        values = []
        for nth, (field, kind, reader) in enumerate(fields):
            value = f"arguments.add({nth}).read().{reader}()"
            if reader == "as_object":
                value = f"match arguments.add({nth}).read().as_optional_mut() {{ Some(proxy) => Some({kind[7:-1]}(proxy:)), None => None }}"
            values.append(value if len(fields) == 1 else f"{field}: {value}")
        made = f"{camel(name)}Event.{camel(event.name)}" + (f"({', '.join(values)})" if fields else "")
        arms.append(f"                {event.opcode} => {made},\n")
    return (
        f"@derive(Copy)\nexport enum {camel(name)}Event {{\n{''.join(variants)}}}\n\n"
        f"impl {camel(name)}Event {{\n"
        f"    unsafe fn read(opcode: u32, arguments: *wl_argument) -> {camel(name)}Event {{\n"
        f"        unsafe {{\n            match opcode {{\n{''.join(arms)}                _ => unreachable(),\n            }}\n        }}\n    }}\n}}\n\n"
    )


def constants(name, enum):
    lines = []
    for entry in enum.findall("entry"):
        number = int(entry.get("value"), 0)
        lines.append(f"export comptime {name.upper()}_{enum.get('name').upper()}_{entry.get('name').upper()}: u32 = {number}\n")
    return "".join(lines)


HEAD = """\
//! The protocols of Wayland, as {sources} have them: an object as a struct of its own,
//! whose methods are its requests, and its events as an enum.
//!
//! A method is given an object that is there, of a version that has the request, and an object ends with its `destroy` or
//! `release`. An argument that is a text ends with a zero.
//!
//! Written by `scripts/wayland.py`, which says what is taken: not to be changed by hand.

@when(target.os == Os.Linux) module

use core.marker.Copy
use core.panic.unreachable
use core.target
use core.target.Os
use linux.wayland.{{WL_MARSHAL_FLAG_DESTROY, interface, made, message, some, to_fixed}}
use linux.wayland.{{wl_argument, wl_array, wl_interface, wl_message}}
use linux.wayland.{{wl_proxy_destroy, wl_proxy_get_version, wl_proxy_marshal_flags}}

"""


def main():
    folder = Path(sys.argv[1])
    listed = {name: version for names in INTERFACES.values() for name, version in names.items()}
    found = {}
    for file in INTERFACES:
        path = next(iter(folder.rglob(f"{file}.xml")))
        for interface in ElementTree.parse(path).getroot().findall("interface"):
            if interface.get("name") in listed:
                found[interface.get("name")] = interface
    assert found.keys() == listed.keys(), listed.keys() - found.keys()

    text = HEAD.format(sources="`wayland` 1.26.0 and `wayland-protocols` 1.50")
    most = max(it.count() for one in found.values() for kind in ("request", "event") for it in messages(one, kind))
    text += "/// The interfaces of the arguments of a message, where C looks none up.\n"
    text += f"comptime NO_TYPES: Array<Option<*wl_interface>, {most}> = Array.filled(None)\n\n"
    for wanted in ENUMS:
        name, enum = wanted.split(".")
        text += constants(name, next(it for it in found[name].findall("enum") if it.get("name") == enum)) + "\n"

    kinds, reads = [], []
    for nth, name in enumerate(sorted(found), start=1):
        interface = found[name]
        version = listed[name]
        assert version <= int(interface.get("version")), name
        requests, all_events = messages(interface, "request"), messages(interface, "event")
        for made in filter(None, (it.made() for it in all_events)):
            text += f"comptime NEW_{made.upper()}: Array<Option<*wl_interface>, 1> = [some(&{made.upper()})]\n"
        text += table(name, "REQUESTS", requests, listed) + table(name, "EVENTS", all_events, listed)
        parts = [f"&{name.upper()}_{of}" if of_kind else "&[]" for of, of_kind in (("REQUESTS", requests), ("EVENTS", all_events))]
        text += f'comptime {name.upper()}: wl_interface = interface("{name}\\0", {interface.get("version")}, {", ".join(parts)})\n\n'
        type_ = camel(name)
        text += f"@derive(Copy)\nexport struct {type_} {{ export proxy: *mut u8 }}\n\n"
        text += f"impl Object for {type_} {{\n"
        text += f"    fn proxy(self: Self) -> *mut u8 {{ self.proxy }}\n\n"
        text += f"    unsafe fn from_proxy(proxy: *mut u8) -> {type_} {{ {type_}(proxy:) }}\n\n"
        text += f"    fn interface() -> &wl_interface {{ &{name.upper()} }}\n\n"
        text += f"    fn kind() -> usize {{ {nth} }}\n\n"
        text += f"    fn version_max() -> u32 {{ {version} }}\n}}\n\n"
        methods = [request(it, name, listed) for it in requests if it.since <= version]
        if not any(it.is_destructor and it.since <= version for it in requests) and name != "wl_display":
            methods.append("    /// Ends it here alone, as the protocol has no word for it.\n"
                           "    export unsafe fn destroy(self: Self) {\n        unsafe { wl_proxy_destroy(self.proxy) }\n    }\n")
        text += f"impl {type_} {{\n" + "\n".join(filter(None, methods)) + "}\n\n"
        # libwayland takes those of the display itself.
        known = [it for it in all_events if it.since <= version and name != "wl_display"]
        text += events(name, interface, known, listed)
        if known:
            kinds.append(f"    {type_}(object: {type_}, event: {type_}Event),\n")
            reads.append(f"                {nth} => Event.{type_}(object: {type_}(proxy:), event: {type_}Event.read(opcode, arguments)),\n")
    text += (
        "/// An object of the protocols.\n"
        "export trait Object: Copy {\n"
        "    fn proxy(self: Self) -> *mut u8\n\n"
        "    fn is_same(self: Self, other: Self) -> bool { self.proxy().address() == other.proxy().address() }\n\n"
        "    /// The object behind `proxy`, which is one of this interface.\n"
        "    unsafe fn from_proxy(proxy: *mut u8) -> Self\n\n"
        "    fn interface() -> &wl_interface\n\n"
        "    /// A number of the interface's own, from 1 on.\n"
        "    fn kind() -> usize\n\n"
        "    /// The newest version whose events are known here.\n"
        "    fn version_max() -> u32\n}\n\n"
        "fn proxy_of<T: Object>(object: Option<T>) -> Option<*mut u8> {\n"
        "    match object {\n        Some(object) => Some(object.proxy()),\n        None => None,\n    }\n}\n\n"
        "/// An event of any object, and whose it is.\n"
        f"@derive(Copy)\nexport enum Event {{\n{''.join(kinds)}}}\n\n"
        "impl Event {\n"
        "    /// What a dispatcher is given, of an object of the interface whose `kind` it is.\n"
        "    export unsafe fn read(kind: usize, proxy: *mut u8, opcode: u32, arguments: *wl_argument) -> Event {\n"
        f"        unsafe {{\n            match kind {{\n{''.join(reads)}                _ => unreachable(),\n            }}\n        }}\n    }}\n}}\n"
    )
    assert not re.search(r"\w+\([^)]*, ,", text)
    (PACKAGE / "src/linux/wayland_protocol.hype").write_text(text)


main()
