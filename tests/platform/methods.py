#!/usr/bin/env python3
"""Holds what `hype.platform` declares of the frameworks of macOS to their headers: the types of each method, the fields of each struct that one
is given or gives, and each number.

    tests/platform/methods.py <folder>

`<folder>` is where what is built is kept. It runs on macOS and needs `clang` with the system's SDK.
"""

import pathlib
import re
import subprocess
import sys

DECLARED = pathlib.Path(__file__).resolve().parents[2] / "library/platform/src/macos"

# Who has the methods of each table: `@` before a class, and a protocol without.
HAVE = {
    "ObjectMethods": ["@NSObject", "@NSString", "@NSError", "@NSArray"],
    "DeviceMethods": ["MTLDevice"],
    "ResourceMethods": ["MTLBuffer", "MTLHeap", "MTLTexture", "MTLSamplerState", "MTLIndirectCommandBuffer"],
    "QueueMethods": ["MTL4CommandQueue", "MTLSharedEvent", "MTLResidencySet", "MTL4CommitFeedback", "@MTL4CommitOptions"],
    "CommandMethods": ["MTL4CommandBuffer", "MTL4CommandAllocator", "MTL4ComputeCommandEncoder", "MTL4ArgumentTable"],
    "PassMethods": ["MTL4RenderCommandEncoder"],
    "CompilerMethods": ["MTL4Compiler"],
    "DescriptorMethods": [
        "@MTL4ArgumentTableDescriptor", "@MTLHeapDescriptor", "@MTLTextureDescriptor", "@MTLSamplerDescriptor",
        "@MTLDepthStencilDescriptor", "@MTL4LibraryFunctionDescriptor", "@MTL4ComputePipelineDescriptor",
        "@MTL4RenderPipelineDescriptor", "@MTL4RenderPipelineColorAttachmentDescriptor", "@MTL4RenderPassDescriptor",
        "@MTLRenderPassColorAttachmentDescriptor", "@MTLRenderPassDepthAttachmentDescriptor",
        "@MTLIndirectCommandBufferDescriptor", "@MTLCompileOptions",
    ],
}

# As the runtime writes a type down, https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/ObjCRuntimeGuide/.
CODES = {
    "Id": "@", "usize": "Q", "u64": "Q", "isize": "q", "i32": "i", "u32": "I", "bool": "B", "f64": "d", "f32": "f",
    "*u8": "*", "*mut u8": "^", "*Id": "^", "*mut Id": "^", "*CommitHandler": "@?",
}
# Whose fields C has no names for, or others.
NAMELESS = {"MTLResourceID", "CommitHandler", "BlockDescriptor"}

PROGRAM = """
#import <Metal/Metal.h>
#import <objc/runtime.h>
#include <stdio.h>

static void ask(const char *table, const char *name, const char *want, id has, BOOL is_class) {
    SEL method = sel_registerName(name);
    const char *types = NULL;
    if (is_class) {
        Method found = class_getInstanceMethod([has class], method);
        if (!found) found = class_getClassMethod([has class], method);
        // A class may make another one, which has them.
        if (!found) found = class_getInstanceMethod([[has new] class], method);
        if (!found) found = class_getInstanceMethod([[has alloc] class], method);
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


def structs(text):
    """Learns the code of each struct that is laid out as in C, and gives where each field is."""
    places = {}
    for name, body in re.findall(r"@layout\(c\)\n@derive\(Copy\)\nexport struct (\w+) \{(.*?)\}", text, re.S):
        fields = re.findall(r"export (\w+): (\w+)", body)
        if name in ("Id", "Selector"):
            continue
        CODES[name] = "{" + "".join(CODES[kind] for _, kind in fields) + "}"
        if name not in NAMELESS:
            # Each is of 8 bytes.
            places |= {f"offsetof({name}, {field})": 8 * nth for nth, (field, _) in enumerate(fields)}
            places[f"sizeof({name})"] = 8 * len(fields)
    return places


def plain(code):
    """Without what is promised of a value, which is not its type."""
    code = re.sub(r"^[rnNoORV]+", "", code)
    if code[0] in "^*":
        return "^"
    # The runtime has no name for most structs.
    return re.sub(r"\{[^=]*=", "{", re.sub(r'"[^"]*"', "", code))


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    texts = [it.read_text() for it in sorted(DECLARED.glob("*.hype"))]
    declared, lines, numbers = {}, [], {}
    for text in texts:
        numbers |= structs(text)
    for text in texts:
        for table, body in re.findall(r"export struct (\w+Methods) \{\n(.*?)\n\}", text, re.S):
            for name, types, result in re.findall(
                r"export (\w+): Method\[\s*extern fn\(([^()]*)\)(?: -> ([^,\]]+?))?,?\s*\]", body
            ):
                types = [it.strip() for it in types.split(",") if it.strip()]
                assert types[:2] == ["Id", "Selector"], (table, name)
                method = name.replace("_", ":")
                declared[table, method] = [CODES[result] if result else "v"] + [CODES[it] for it in types[2:]]
                for has in HAVE[table]:
                    value = f"[{has[1:]} class], YES" if has[0] == "@" else f"(id)@protocol({has}), NO"
                    lines.append(f'        ask("{table}", "{method}", "{has}", {value});\n')
        for name, value in re.findall(r"^export comptime ((?:MTL|NS)\w+) = (0x[0-9a-f_]+|\d+)_(?:usize|isize|u32|i32)$", text, re.M):
            numbers[name] = int(value.replace("_", ""), 0)
    for name in numbers:
        lines.append(f'        printf("= %lld {name}\\n", (long long){name});\n')
    # A list that lost its end would agree with anything.
    assert len(declared) > 100, len(declared)
    assert len(numbers) > 70, len(numbers)

    source = folder / "methods.m"
    source.write_text(PROGRAM.replace("@ASKED@\n", "".join(lines)))
    program = folder / "methods"
    frameworks = [part for it in ("Foundation", "Metal") for part in ("-framework", it)]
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
