#!/usr/bin/env python3
"""Holds what `hype.platform` declares of the frameworks of macOS to their headers: the types of each method, the fields of each struct that one
is given or gives, and each number. So it does with the methods of `hype.window` that AppKit calls.

    tests/platform/methods.py <folder>

`<folder>` is where what is built is kept. It runs on macOS and needs `clang` with the system's SDK.
"""

import pathlib
import re
import subprocess
import sys

LIBRARY = pathlib.Path(__file__).resolve().parents[2] / "library"
DECLARED = LIBRARY / "platform/src/macos"
CALLED = LIBRARY / "window/src/macos/view.hype"

# Who has the methods of each table: `@` before a class, and a protocol without.
HAVE = {
    "ObjectMethods": ["@NSObject", "@NSString", "@NSError", "@NSArray"],
    "DeviceMethods": ["MTLDevice"],
    "ResourceMethods": ["MTLBuffer", "MTLHeap", "MTLTexture", "MTLSamplerState", "MTLIndirectCommandBuffer"],
    "LayerMethods": ["@CAMetalLayer", "CAMetalDrawable", "MTLDrawable"],
    "ApplicationMethods": ["@NSApplication", "@NSMenu"],
    "EventMethods": ["@NSEvent"],
    "WindowMethods": ["@NSWindow", "@NSScreen", "@NSButton"],
    "ViewMethods": ["@NSView", "@NSTrackingArea", "@NSTextInputContext", "@CADisplayLink"],
    "CursorMethods": ["@NSCursor", "@NSImage"],
    "FoundationMethods": [
        "@NSArray", "@NSAttributedString", "@NSBundle", "@NSDate", "@NSDictionary", "@NSNumber",
        "@NSObject", "@NSPasteboard", "@NSProcessInfo", "@NSRunLoop", "@NSScreen",
    ],
    "PanelMethods": ["@NSOpenPanel", "@NSSavePanel", "@NSWindow", "@NSURL", "@UTType", "@NSMutableArray"],
    "MenuMethods": ["@NSMenu", "@NSMenuItem"],
    "DragMethods": ["NSDraggingInfo", "@NSDictionary", "@NSNumber", "@NSPasteboard", "@NSURL", "@NSView"],
    "PadMethods": [
        "@GCController", "@GCExtendedGamepad", "@GCControllerButtonInput", "@GCControllerDirectionPad", "@GCControllerAxisInput",
        "@NSNotificationCenter", "@NSNotification",
    ],
    # Those that the library has and AppKit calls.
    "called": ["@NSView", "NSTextInputClient", "NSWindowDelegate", "NSApplicationDelegate", "NSDraggingDestination"],
    "QueueMethods": ["MTL4CommandQueue", "MTLSharedEvent", "MTLResidencySet", "MTL4CommitFeedback", "@MTL4CommitOptions"],
    "CommandMethods": ["MTL4CommandBuffer", "MTL4CommandAllocator", "MTL4ComputeCommandEncoder", "MTL4ArgumentTable"],
    "PassMethods": ["MTL4RenderCommandEncoder"],
    "BuildMethods": ["MTLCommandQueue", "MTLCommandBuffer", "MTLAccelerationStructureCommandEncoder"],
    "CompilerMethods": ["MTL4Compiler"],
    "DescriptorMethods": [
        "@MTL4ArgumentTableDescriptor", "@MTLHeapDescriptor", "@MTLTextureDescriptor", "@MTLSamplerDescriptor",
        "@MTLDepthStencilDescriptor", "@MTL4LibraryFunctionDescriptor", "@MTL4ComputePipelineDescriptor",
        "@MTL4RenderPipelineDescriptor", "@MTL4MeshRenderPipelineDescriptor", "@MTL4RenderPipelineColorAttachmentDescriptor", "@MTL4RenderPassDescriptor",
        "@MTLRenderPassColorAttachmentDescriptor", "@MTLRenderPassDepthAttachmentDescriptor",
        "@MTLIndirectCommandBufferDescriptor", "@MTLCompileOptions", "@MTLPrimitiveAccelerationStructureDescriptor",
        "@MTLAccelerationStructureTriangleGeometryDescriptor", "@MTLIndirectInstanceAccelerationStructureDescriptor",
    ],
}

# As the runtime writes a type down, https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/ObjCRuntimeGuide/.
CODES = {
    "Id": "@", "Selector": ":", "u16": "S", "i16": "s", "usize": "Q", "u64": "Q", "isize": "q", "i32": "i", "u32": "I", "bool": "B", "f64": "d", "f32": "f",
    "*u8": "*", "*mut u8": "^", "*Id": "^", "*mut Id": "^", "*CommitHandler": "@?", "*PanelHandler": "@?", "Option[*PadHandler]": "@?",
    "*mut NSRange": "^",
}
# Of these each object may be of another class, which the class itself makes.
MAKERS = ("MTL", "NSArray", "NSDictionary", "NSString")
# Whose fields C has no names for, or others.
NAMELESS = {"MTLResourceID", "CommitHandler", "BlockDescriptor"}

PROGRAM = """
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <GameController/GameController.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <objc/runtime.h>
#include <stdio.h>

static void ask(const char *table, const char *name, const char *want, id has, BOOL is_class, BOOL makes) {
    SEL method = sel_registerName(name);
    const char *types = NULL;
    if (is_class) {
        Method found = class_getInstanceMethod([has class], method);
        if (!found) found = class_getClassMethod([has class], method);
        if (!found && makes) found = class_getInstanceMethod([[has new] class], method);
        if (!found && makes) found = class_getInstanceMethod([[has alloc] class], method);
        if (found) types = method_getTypeEncoding(found);
    } else {
        types = protocol_getMethodDescription(has, method, YES, YES).types;
        if (!types) types = protocol_getMethodDescription(has, method, NO, YES).types;
    }
    if (!types) return;
    NSMethodSignature *of = [NSMethodSignature signatureWithObjCTypes:types];
    printf("%s %s %s %s", table, name, want, of.methodReturnType);
    for (NSUInteger nth = 2; nth < of.numberOfArguments; nth++) printf(" %s", [of getArgumentTypeAtIndex:nth]);
    printf("\\n");
}

int main(void) {
    @autoreleasepool {
@ASKED@
    }
    return 0;
}
"""


def structs(texts):
    """Learns the code of each struct that is laid out as in C, and gives where each field is."""
    places, sizes = {}, {}
    for name, body in re.findall(r"@layout\(c\)\n@derive\([^)]*\)\nexport struct (\w+) \{(.*?)\}", "\n".join(texts), re.S):
        fields = re.findall(r"export (\w+): (\w+)", body)
        if name in ("Id", "Selector"):
            continue
        CODES[name] = "{" + "".join(CODES[kind] for _, kind in fields) + "}"
        at = 0
        for field, kind in fields:
            places[f"offsetof({name}, {field})"] = at
            # A number is of 8 bytes.
            at += sizes.get(kind, 8)
        places[f"sizeof({name})"] = sizes[name] = at
    return {place: at for place, at in places.items() if not any(f"({name}" in place for name in NAMELESS)}


def called():
    """The methods that AppKit calls, by the types that the functions here take."""
    text = CALLED.read_text()
    types = {}
    for name, takes, gives in re.findall(r"^extern fn (\w+)\(\s*([^)]*?),?\s*\)(?: -> (\w+))? \{", text, re.M):
        takes = [re.sub(r"^\w+: ", "", it.strip()) for it in takes.split(",")]
        assert takes[:2] == ["Id", "Selector"], name
        types[name] = [CODES[gives] if gives else "v"] + [CODES[it] for it in takes[2:]]
    methods = {}
    added = r'for name in &\[(.*?)\] \{\s*\w+\.add\(\s*\*name,\s*"([^"]*)",\s*(\w+),?\s*\)|\.add\(\s*"([^"]*)",\s*"([^"]*)",\s*(\w+),?\s*\)'
    for names, many, by_many, name, one, by_one in re.findall(added, text, re.S):
        for name in re.findall(r'"([^"]*)"', names) or [name]:
            # What is said to the runtime is what the function takes. The first two are the object and the name.
            said = re.findall(r"[@:](?!\?)|\^\{[^}]*\}|\{(?:[^{}]|\{[^{}]*\})*\}|[a-zA-Z]", (many or one).removesuffix("\\0"))
            own = types[by_many or by_one]
            assert [plain(it) for it in said[:1] + said[3:]] == [plain(it) for it in own], (name, said, own)
            methods["called", name.removesuffix("\\0")] = own
    assert len(methods) > 40, len(methods)
    # The library's own, by the names that it gives the screen's pace and a timer.
    del methods["called", "tick:"], methods["called", "minimizeAgain:"]
    return methods


def plain(code):
    """Without what is promised of a value, which is not its type."""
    code = re.sub(r"^[rnNoORV]+", "", code)
    # What Core Graphics makes is held as an object is, and a class is one.
    if code == "#" or re.match(r"\^\{CG\w+=", code):
        return "@"
    if code[0] in "^*":
        return "^"
    # The runtime has no name for most structs.
    return re.sub(r"\{[^=]*=", "{", re.sub(r'"[^"]*"', "", code))


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    texts = [it.read_text() for it in sorted(DECLARED.glob("*.hype"))]
    numbers = structs(texts)
    declared, lines = called(), []
    for text in texts:
        for table, body in re.findall(r"export struct (\w+Methods) \{\n(.*?)\n\}", text, re.S):
            for name, types, result in re.findall(
                r"export (\w+): Method\[\s*extern fn\(([^()]*)\)(?: -> ([^,\]]+?))?,?\s*\]", body
            ):
                types = [it.strip() for it in types.split(",") if it.strip()]
                assert types[:2] == ["Id", "Selector"], (table, name)
                declared[table, name.replace("_", ":")] = [CODES[result] if result else "v"] + [CODES[it] for it in types[2:]]
        for name, value in re.findall(r"^export comptime ((?:MTL|NS|k[A-Z])\w+) = (0x[0-9a-f_]+|\d+)_[ui]\w+$", text, re.M):
            numbers[name] = int(value.replace("_", ""), 0)
    for table, method in declared:
        for has in HAVE[table]:
            makes = "YES" if has[1:].startswith(MAKERS) else "NO"
            value = f"[{has[1:]} class], YES, {makes}" if has[0] == "@" else f"(id)@protocol({has}), NO, NO"
            lines.append(f'        ask("{table}", "{method}", "{has}", {value});\n')
    for name in numbers:
        lines.append(f'        printf("= %lld {name}\\n", (long long){name});\n')
    # A list that lost its end would agree with anything.
    assert len(declared) > 250, len(declared)
    assert len(numbers) > 70, len(numbers)

    source = folder / "methods.m"
    source.write_text(PROGRAM.replace("@ASKED@\n", "".join(lines)))
    program = folder / "methods"
    frameworks = [part for it in ("AppKit", "Carbon", "GameController", "Metal", "QuartzCore", "UniformTypeIdentifiers") for part in ("-framework", it)]
    subprocess.run(["clang", "-fobjc-arc", "-Wno-objc-method-access", *frameworks, source, "-o", program], check=True)
    said = subprocess.run([program.resolve()], check=True, capture_output=True, text=True).stdout.splitlines()

    wrong, found = [], set()
    for line in said:
        if line.startswith("= "):
            _, value, name = line.split(" ", 2)
            if numbers[name] != int(value):
                wrong.append(f"{name} is {value}, not {numbers[name]}")
            continue
        table, name, has, *types = line.split(" ")
        found.add((table, name))
        ours = [plain(it) for it in declared[table, name]]
        if [plain(it) for it in types] != ours:
            wrong.append(f"{table} {name} of {has} is {types}, not {ours}")
    wrong += [f"nobody has {table} {name}" for table, name in declared.keys() - found]
    assert not wrong, "\n".join(sorted(wrong))
    print(f"{len(declared)} methods and {len(numbers)} numbers are the system's")


main()
