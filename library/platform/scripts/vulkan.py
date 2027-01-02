#!/usr/bin/env python3
"""Writes what `hype.platform` declares of Vulkan, `src/vulkan.hype`, and the list of its structs that
`library/platform/tests/layouts` holds to C's headers.

    library/platform/scripts/vulkan.py <vk.xml>
    hype fmt library/platform

`<vk.xml>` is the registry of a release, as https://github.com/KhronosGroup/Vulkan-Headers has it at
`registry/vk.xml`. The names below are what is taken of it, with each type that these need.
"""

import re
import sys
import textwrap
import xml.etree.ElementTree as ElementTree
from pathlib import Path

PACKAGE = Path(__file__).resolve().parent.parent
TESTED = PACKAGE / "tests/layouts/src/vulkan_structs.hype"

# Each table of commands, by what has to be there before its commands can be looked up.
TABLES = {
    "GlobalCommands": (
        "What is asked before there is an instance.",
        "vkCreateInstance vkEnumerateInstanceExtensionProperties",
    ),
    "InstanceCommands": (
        "What an instance of 1.4 is asked.",
        "vkCreateDevice vkDestroyInstance vkEnumerateDeviceExtensionProperties vkEnumeratePhysicalDevices"
        " vkGetDeviceProcAddr vkGetPhysicalDeviceFeatures2"
        " vkGetPhysicalDeviceMemoryProperties vkGetPhysicalDeviceProperties2"
        " vkGetPhysicalDeviceQueueFamilyProperties",
    ),
    "SurfaceCommands": (
        "What an instance with `VK_KHR_surface` is asked.",
        "vkDestroySurfaceKHR vkGetPhysicalDeviceSurfaceCapabilitiesKHR vkGetPhysicalDeviceSurfaceFormatsKHR"
        " vkGetPhysicalDeviceSurfacePresentModesKHR vkGetPhysicalDeviceSurfaceSupportKHR",
    ),
    "WaylandCommands": (
        "What an instance with `VK_KHR_wayland_surface` is asked.",
        "vkCreateWaylandSurfaceKHR",
    ),
    "Win32Commands": (
        "What an instance with `VK_KHR_win32_surface` is asked.",
        "vkCreateWin32SurfaceKHR",
    ),
    "DeviceCommands": (
        "What a device of 1.4 is asked.",
        "vkAllocateCommandBuffers vkAllocateDescriptorSets vkAllocateMemory vkBeginCommandBuffer"
        " vkBindBufferMemory vkBindImageMemory vkCmdBeginRendering vkCmdBindDescriptorSets"
        " vkCmdBindIndexBuffer vkCmdBindPipeline vkCmdBlitImage vkCmdCopyBuffer vkCmdCopyBufferToImage"
        " vkCmdCopyImageToBuffer vkCmdDispatch vkCmdDispatchIndirect vkCmdDraw vkCmdDrawIndexed"
        " vkCmdDrawIndexedIndirectCount vkCmdDrawIndirectCount vkCmdEndRendering vkCmdExecuteCommands"
        " vkCmdPipelineBarrier2 vkCmdPushConstants vkCmdSetScissor vkCmdSetViewport"
        " vkCreateBuffer vkCreateCommandPool vkCreateComputePipelines vkCreateDescriptorPool"
        " vkCreateDescriptorSetLayout vkCreateFence vkCreateGraphicsPipelines vkCreateImage vkCreateImageView"
        " vkCreatePipelineLayout vkCreateSampler vkCreateSemaphore vkDestroyBuffer vkDestroyCommandPool"
        " vkDestroyDescriptorPool vkDestroyDescriptorSetLayout vkDestroyDevice vkDestroyFence vkDestroyImage"
        " vkDestroyImageView vkDestroyPipeline vkDestroyPipelineLayout vkDestroySampler vkDestroySemaphore"
        " vkDeviceWaitIdle vkEndCommandBuffer vkFreeMemory vkGetBufferDeviceAddress"
        " vkGetBufferMemoryRequirements vkGetDeviceQueue vkGetFenceStatus vkGetImageMemoryRequirements"
        " vkGetSemaphoreCounterValue vkMapMemory vkQueueSubmit2 vkResetCommandPool vkResetFences vkUpdateDescriptorSets"
        " vkWaitForFences vkWaitSemaphores",
    ),
    "MeshCommands": (
        "What a device with `VK_EXT_mesh_shader` is asked.",
        "vkCmdDrawMeshTasksEXT vkCmdDrawMeshTasksIndirectEXT",
    ),
    "RayCommands": (
        "What a device with `VK_KHR_acceleration_structure` is asked.",
        "vkCmdBuildAccelerationStructuresKHR vkCreateAccelerationStructureKHR vkDestroyAccelerationStructureKHR"
        " vkGetAccelerationStructureBuildSizesKHR vkGetAccelerationStructureDeviceAddressKHR",
    ),
    "SwapchainCommands": (
        "What a device with `VK_KHR_swapchain` is asked.",
        "vkAcquireNextImageKHR vkCreateSwapchainKHR vkDestroySwapchainKHR vkGetSwapchainImagesKHR"
        " vkQueuePresentKHR",
    ),
}

# The structs that no command names, as they hang on another by its `pNext`.
STRUCTS = """
VkCommandBufferInheritanceRenderingInfo
VkDescriptorSetLayoutBindingFlagsCreateInfo VkMemoryAllocateFlagsInfo
VkPhysicalDeviceAccelerationStructureFeaturesKHR VkPhysicalDeviceMeshShaderFeaturesEXT
VkPhysicalDeviceRayQueryFeaturesKHR VkPhysicalDeviceSwapchainMaintenance1FeaturesKHR
VkPhysicalDeviceVulkan11Features VkPhysicalDeviceVulkan11Properties VkPhysicalDeviceVulkan12Features
VkPhysicalDeviceVulkan13Features VkPhysicalDeviceVulkan14Features VkPipelineRenderingCreateInfo VkSemaphoreTypeCreateInfo VkShaderModuleCreateInfo
VkSwapchainPresentFenceInfoKHR
"""

CONSTANTS = """
VK_ACCELERATION_STRUCTURE_BUILD_TYPE_DEVICE_KHR VK_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL_KHR
VK_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL_KHR
VK_ACCESS_2_HOST_READ_BIT VK_ACCESS_2_MEMORY_READ_BIT VK_ACCESS_2_MEMORY_WRITE_BIT
VK_ATTACHMENT_LOAD_OP_CLEAR VK_ATTACHMENT_LOAD_OP_DONT_CARE VK_ATTACHMENT_LOAD_OP_LOAD
VK_ATTACHMENT_STORE_OP_STORE
VK_BLEND_FACTOR_ONE VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA VK_BLEND_FACTOR_ZERO
VK_BLEND_OP_ADD
VK_BUFFER_USAGE_ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_BIT_KHR
VK_BUFFER_USAGE_ACCELERATION_STRUCTURE_STORAGE_BIT_KHR
VK_BUFFER_USAGE_INDEX_BUFFER_BIT VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT VK_BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT
VK_BUFFER_USAGE_STORAGE_BUFFER_BIT VK_BUFFER_USAGE_TRANSFER_DST_BIT VK_BUFFER_USAGE_TRANSFER_SRC_BIT
VK_BUILD_ACCELERATION_STRUCTURE_MODE_BUILD_KHR VK_BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR
VK_COLOR_SPACE_EXTENDED_SRGB_LINEAR_EXT VK_COLOR_SPACE_SRGB_NONLINEAR_KHR
VK_COLOR_COMPONENT_A_BIT VK_COLOR_COMPONENT_B_BIT VK_COLOR_COMPONENT_G_BIT VK_COLOR_COMPONENT_R_BIT
VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK
VK_COMMAND_BUFFER_LEVEL_PRIMARY VK_COMMAND_BUFFER_LEVEL_SECONDARY VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT
VK_COMMAND_BUFFER_USAGE_RENDER_PASS_CONTINUE_BIT
VK_COMPARE_OP_ALWAYS VK_COMPARE_OP_EQUAL VK_COMPARE_OP_GREATER VK_COMPARE_OP_GREATER_OR_EQUAL VK_COMPARE_OP_LESS
VK_COMPARE_OP_LESS_OR_EQUAL VK_COMPARE_OP_NOT_EQUAL
VK_COMPONENT_SWIZZLE_IDENTITY
VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR
VK_CULL_MODE_BACK_BIT VK_CULL_MODE_FRONT_BIT VK_CULL_MODE_NONE
VK_DESCRIPTOR_BINDING_PARTIALLY_BOUND_BIT VK_DESCRIPTOR_BINDING_UPDATE_AFTER_BIND_BIT
VK_DESCRIPTOR_BINDING_UPDATE_UNUSED_WHILE_PENDING_BIT
VK_DESCRIPTOR_POOL_CREATE_UPDATE_AFTER_BIND_BIT
VK_DESCRIPTOR_SET_LAYOUT_CREATE_UPDATE_AFTER_BIND_POOL_BIT
VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE VK_DESCRIPTOR_TYPE_SAMPLER VK_DESCRIPTOR_TYPE_STORAGE_IMAGE
VK_DYNAMIC_STATE_SCISSOR VK_DYNAMIC_STATE_VIEWPORT
VK_ERROR_DEVICE_LOST VK_ERROR_INCOMPATIBLE_DRIVER VK_ERROR_OUT_OF_DATE_KHR VK_ERROR_OUT_OF_DEVICE_MEMORY
VK_ERROR_OUT_OF_HOST_MEMORY VK_ERROR_SURFACE_LOST_KHR
VK_FILTER_LINEAR VK_FILTER_NEAREST
VK_FORMAT_A2B10G10R10_UNORM_PACK32 VK_FORMAT_B8G8R8A8_SRGB
VK_FORMAT_B8G8R8A8_UNORM VK_FORMAT_BC1_RGBA_SRGB_BLOCK VK_FORMAT_BC1_RGBA_UNORM_BLOCK VK_FORMAT_BC3_SRGB_BLOCK
VK_FORMAT_BC3_UNORM_BLOCK VK_FORMAT_BC4_UNORM_BLOCK VK_FORMAT_BC5_UNORM_BLOCK VK_FORMAT_BC6H_UFLOAT_BLOCK
VK_FORMAT_BC7_SRGB_BLOCK VK_FORMAT_BC7_UNORM_BLOCK VK_FORMAT_D32_SFLOAT
VK_FORMAT_R16G16B16A16_SFLOAT VK_FORMAT_R16G16_SFLOAT VK_FORMAT_R16_SFLOAT
VK_FORMAT_R32G32B32A32_SFLOAT VK_FORMAT_R32G32B32_SFLOAT VK_FORMAT_R32G32_SFLOAT VK_FORMAT_R32_SFLOAT VK_FORMAT_R32_UINT
VK_FORMAT_R8G8B8A8_SRGB VK_FORMAT_R8G8B8A8_UNORM VK_FORMAT_R8G8_UNORM VK_FORMAT_R8_UNORM VK_FORMAT_UNDEFINED
VK_FRONT_FACE_COUNTER_CLOCKWISE
VK_GEOMETRY_OPAQUE_BIT_KHR VK_GEOMETRY_TYPE_INSTANCES_KHR
VK_GEOMETRY_TYPE_TRIANGLES_KHR
VK_IMAGE_ASPECT_COLOR_BIT VK_IMAGE_ASPECT_DEPTH_BIT
VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT
VK_IMAGE_LAYOUT_GENERAL VK_IMAGE_LAYOUT_PRESENT_SRC_KHR VK_IMAGE_LAYOUT_UNDEFINED
VK_IMAGE_TILING_OPTIMAL
VK_IMAGE_TYPE_2D VK_IMAGE_TYPE_3D
VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT VK_IMAGE_USAGE_SAMPLED_BIT
VK_IMAGE_USAGE_STORAGE_BIT VK_IMAGE_USAGE_TRANSFER_DST_BIT VK_IMAGE_USAGE_TRANSFER_SRC_BIT
VK_IMAGE_VIEW_TYPE_2D VK_IMAGE_VIEW_TYPE_2D_ARRAY VK_IMAGE_VIEW_TYPE_3D VK_IMAGE_VIEW_TYPE_CUBE
VK_INCOMPLETE
VK_INDEX_TYPE_UINT16 VK_INDEX_TYPE_UINT32
VK_MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT
VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT VK_MEMORY_PROPERTY_HOST_CACHED_BIT VK_MEMORY_PROPERTY_HOST_COHERENT_BIT
VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
VK_NOT_READY
VK_PHYSICAL_DEVICE_TYPE_CPU VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU
VK_PIPELINE_BIND_POINT_COMPUTE VK_PIPELINE_BIND_POINT_GRAPHICS
VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT VK_PIPELINE_STAGE_2_HOST_BIT
VK_POLYGON_MODE_FILL
VK_PRESENT_MODE_FIFO_KHR VK_PRESENT_MODE_IMMEDIATE_KHR VK_PRESENT_MODE_MAILBOX_KHR
VK_PRIMITIVE_TOPOLOGY_LINE_LIST VK_PRIMITIVE_TOPOLOGY_POINT_LIST VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST
VK_QUEUE_COMPUTE_BIT VK_QUEUE_GRAPHICS_BIT
VK_RENDERING_CONTENTS_SECONDARY_COMMAND_BUFFERS_BIT
VK_RESOLVE_MODE_AVERAGE_BIT
VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT VK_SAMPLER_ADDRESS_MODE_REPEAT
VK_SAMPLER_MIPMAP_MODE_LINEAR VK_SAMPLER_MIPMAP_MODE_NEAREST
VK_SAMPLE_COUNT_1_BIT VK_SAMPLE_COUNT_4_BIT
VK_SEMAPHORE_TYPE_TIMELINE
VK_SHADER_STAGE_ALL VK_SHADER_STAGE_COMPUTE_BIT VK_SHADER_STAGE_FRAGMENT_BIT
VK_SHADER_STAGE_MESH_BIT_EXT VK_SHADER_STAGE_TASK_BIT_EXT VK_SHADER_STAGE_VERTEX_BIT
VK_SHARING_MODE_EXCLUSIVE
VK_SUBGROUP_FEATURE_ARITHMETIC_BIT VK_SUBGROUP_FEATURE_BALLOT_BIT VK_SUBGROUP_FEATURE_BASIC_BIT
VK_SUBGROUP_FEATURE_QUAD_BIT VK_SUBGROUP_FEATURE_SHUFFLE_BIT VK_SUBGROUP_FEATURE_SHUFFLE_RELATIVE_BIT
VK_SUBGROUP_FEATURE_VOTE_BIT
VK_SUBOPTIMAL_KHR VK_SUCCESS
VK_WHOLE_SIZE
"""

NUMBERS = {
    "char": "u8",
    "double": "f64",
    "float": "f32",
    "int32_t": "i32",
    "int64_t": "i64",
    "size_t": "usize",
    "uint8_t": "u8",
    "uint16_t": "u16",
    "uint32_t": "u32",
    "uint64_t": "u64",
    "VkBool32": "u32",
    "VkDeviceAddress": "u64",
    "VkDeviceSize": "u64",
    "VkFlags": "u32",
    "VkFlags64": "u64",
    "HINSTANCE": "isize",
    "HWND": "isize",
}
SIZES = {"u8": 1, "u16": 2, "u32": 4, "i32": 4, "f32": 4, "u64": 8, "i64": 8, "f64": 8, "usize": 8}
# What is behind a pointer alone. No memory of the CPU is given to Vulkan, so its callbacks are never set.
OPAQUE = {"VkAllocationCallbacks", "void", "wl_display", "wl_surface"}


def is_of_vulkan(element):
    """Whether it is of Vulkan and not of Vulkan SC alone."""
    return "vulkan" in element.get("api", "vulkan").split(",")


class Registry:
    def __init__(self, root):
        self.root = root
        self.types = {}
        for kind in root.findall("types/type"):
            if is_of_vulkan(kind):
                name = kind.get("name") or kind.findtext("name")
                self.types.setdefault(name, kind)
        self.commands, self.aliases = {}, {}
        for command in root.findall("commands/command"):
            if is_of_vulkan(command):
                if command.get("alias"):
                    self.aliases[command.get("name")] = command.get("alias")
                else:
                    self.commands[command.findtext("proto/name")] = command
        self.values = {}
        for block in root.findall("enums"):
            wide = block.get("bitwidth") == "64"
            for value in block.findall("enum"):
                self.add_value(value, block.get("type"), wide, None)
        for part in [*root.findall("feature"), *root.findall("extensions/extension")]:
            supported = part.get("api") or part.get("supported") or ""
            if "vulkan" in supported.split(","):
                for value in part.findall("require/enum"):
                    if is_of_vulkan(value):
                        extends = value.get("extends")
                        kind, wide = None, False
                        if extends:
                            block = next(it for it in root.findall("enums") if it.get("name") == extends)
                            kind, wide = block.get("type"), block.get("bitwidth") == "64"
                        self.add_value(value, kind, wide, part.get("number"))

    def add_value(self, value, kind, wide, extension):
        """Keeps a constant as `(type, number)`, or as the name of the one it is another name of."""
        name = value.get("name")
        if value.get("alias"):
            self.values.setdefault(name, value.get("alias"))
        elif value.get("bitpos"):
            self.values[name] = ("u64" if wide else "u32", 1 << int(value.get("bitpos")))
        elif value.get("offset"):
            number = 1_000_000_000 + (int(value.get("extnumber") or extension) - 1) * 1000 + int(value.get("offset"))
            self.values[name] = ("i32", -number if value.get("dir") == "-" else number)
        elif value.get("value"):
            text = value.get("value")
            if text.startswith('"'):
                return
            stated = NUMBERS.get(value.get("type"))
            if number := re.fullmatch(r"-?\d+|0x[0-9A-Fa-f]+", text):
                kind = stated or {"bitmask": "u64" if wide else "u32", "enum": "i32"}.get(kind)
                if kind:
                    self.values[name] = (kind, int(number[0], 0))
            elif number := re.fullmatch(r"\(~(\d+)U(LL)?\)", text):
                bits = 64 if number[2] else 32
                self.values[name] = (f"u{bits}", (1 << bits) - 1 - int(number[1]))

    def value(self, name):
        found = self.values[name]
        return self.value(found) if isinstance(found, str) else found


class Writer:
    def __init__(self, registry):
        self.registry = registry
        # The text of each struct, union and handle, in the order they were met.
        self.structs, self.handles = {}, {}
        self.sizes = {}

    def resolved(self, name):
        """The type `name` as this language has it, declared by then."""
        if name in NUMBERS:
            return NUMBERS[name]
        if name in OPAQUE:
            return "u8"
        kind = self.registry.types[name]
        if kind.get("alias"):
            return self.resolved(kind.get("alias"))
        match kind.get("category"):
            case "enum":
                block = next(it for it in self.registry.root.findall("enums") if it.get("name") == name)
                assert block.get("type") in ("enum", "bitmask"), name
                if block.get("type") == "enum":
                    return "i32"
                return "u64" if block.get("bitwidth") == "64" else "u32"
            case "bitmask" | "basetype":
                return NUMBERS[kind.findtext("type")]
            case "handle":
                self.handles[name] = None
                return name
            case "struct":
                self.struct(name, kind)
                return name
            case "union":
                self.union(name, kind)
                return name
            case "funcpointer":
                return "Option<*u8>"
        raise AssertionError(name)

    def member(self, element, counts):
        """The type of a field or a parameter, and whether it may be left out."""
        name = element.findtext("type")
        text = (element.text or "") + "".join((it.text or "") * (it.tag != "comment") + (it.tail or "") for it in element)
        assert ":" not in text, text
        stars = text.count("*")
        optional = (element.get("optional") or "false").split(",")
        kind = self.resolved(name)
        if not stars:
            lengths = re.findall(r"\[(\w+)\]", text)
            for length in reversed(lengths):
                number = int(length) if length.isdigit() else self.registry.value(length)[1]
                kind = f"Array<{kind}, {number}>"
            return kind, optional[0] == "true"
        assert stars <= 2, text
        for depth in range(stars):
            # `const` before the type, or after the star that is inside, is of what this star points to.
            is_const = text.lstrip().startswith("const") if depth == 0 else "* const" in text or "*const" in text
            kind = f"*{kind}" if is_const else f"*mut {kind}"
        length = (element.get("len") or "").split(",")[0]
        # Such a list is read in some cases alone, which its neighbors say.
        is_maybe_read = length != "" and element.get("noautovalidity") == "true"
        is_missing = optional[0] == "true" or counts.get(length) == "true" or is_maybe_read
        return (f"Option<{kind}>", True) if is_missing else (kind, False)

    def fields(self, members):
        counts = {it.findtext("name"): it.get("optional") for it in members}
        return [(it.findtext("name"), *self.member(it, counts), it.get("values")) for it in members]

    def struct(self, name, kind):
        if name in self.structs:
            return
        # A struct refers to itself by `pNext` alone, which is a `void*`.
        self.structs[name] = None
        given = kind.get("returnedonly") == "true"
        is_features = "Features" in name
        lines = []
        for field, type_, may_miss, values in self.fields([it for it in kind.findall("member") if is_of_vulkan(it)]):
            default = None
            if field == "sType":
                default = str(self.registry.value(values)[1])
            elif may_miss or given or is_features:
                default = self.zero(type_)
            lines.append(f"    export {field}: {type_}" + (f" = {default}," if default else ","))
        self.structs[name] = f"@layout(c)\n@derive(Copy)\nexport struct {name} {{\n" + "\n".join(lines) + "\n}\n"

    def union(self, name, kind):
        """A union is as many words as its largest member, each as large as the member that has to be aligned the most."""
        if name in self.structs:
            return
        self.structs[name] = None
        layouts = [self.layout(type_) for _, type_, _, _ in self.fields(kind.findall("member"))]
        size, word = (max(it) for it in zip(*layouts))
        assert word in (4, 8) and size % word == 0, name
        self.structs[name] = (
            f"/// A union, by its words.\n@layout(c)\n@derive(Copy)\nexport struct {name} {{ export words: Array<u{word * 8}, {size // word}> }}\n"
        )

    def layout(self, type_):
        """How large it is, and what it is aligned to."""
        if type_ in SIZES:
            return SIZES[type_], SIZES[type_]
        if type_ in self.handles or re.match(r"\*|Option<\*", type_):
            return 8, 8
        if array := re.fullmatch(r"Array<(.+), (\d+)>", type_):
            size, align = self.layout(array[1])
            return size * int(array[2]), align
        fields = re.findall(r"^    export \w+: (.+?)(?: = .+)?,$", self.structs[type_], re.MULTILINE)
        fields += re.findall(r"\{ export words: (.+) \}", self.structs[type_])
        assert fields, type_
        end, aligned = 0, 1
        for size, align in map(self.layout, fields):
            end = (end + align - 1) // align * align + size
            aligned = max(aligned, align)
        return (end + aligned - 1) // aligned * aligned, aligned

    def zero(self, type_):
        if type_.startswith("Option<"):
            return "None"
        if array := re.fullmatch(r"Array<(.+), (\d+)>", type_):
            return f"Array.filled({self.zero(array[1])})"
        if type_ in ("f32", "f64"):
            return "0.0"
        if type_ in SIZES:
            return "0"
        required = re.findall(r"export (\w+): ([^=]+?),?(?: }|$)", self.structs.get(type_, ""), re.MULTILINE)
        return f"{type_}({', '.join(f'{name}: {self.zero(kind)}' for name, kind in required)})"

    def command(self, name):
        command = self.registry.commands[name]
        params = [it for it in command.findall("param") if is_of_vulkan(it)]
        types = [type_ for _, type_, _, _ in self.fields(params)]
        result = command.findtext("proto/type")
        back = "" if result == "void" else f" -> {self.returned(result)}"
        return f"    export {name}: extern fn({', '.join(types)}){back},"

    def returned(self, name):
        if name.startswith("PFN_"):
            return "Option<*u8>"
        return self.resolved(name)


def main():
    registry = Registry(ElementTree.parse(sys.argv[1]).getroot())
    version = registry.types["VK_HEADER_VERSION_COMPLETE"]
    header = re.search(r"\d+", "".join(registry.types["VK_HEADER_VERSION"].itertext()).split("VK_HEADER_VERSION")[-1])[0]
    release = "1.4." + header
    assert "VK_MAKE_API_VERSION" in "".join(version.itertext())

    writer = Writer(registry)
    tables = []
    for table, (says, names) in TABLES.items():
        lines = [writer.command(name) for name in names.split()]
        assert names.split() == sorted(names.split()), table
        tables.append(f"/// {says}\n@derive(Copy, CommandTable)\nexport struct {table} {{\n" + "\n".join(lines) + "\n}\n")
    for name in STRUCTS.split():
        writer.resolved(name)
    constants = []
    for name in CONSTANTS.split():
        kind, number = registry.value(name)
        constants.append(f"export comptime {name}: {kind} = {number}\n")

    text = textwrap.dedent(
        f"""\
        //! What is used of Vulkan {release}, by the names its specification has. A field that C may leave zero
        //! has that as its default, and one that has none has to be given.
        //!
        //! Written by `scripts/vulkan.py`, which says what is taken: not to be changed by hand.

        use vulkan_loader.CommandTable

        """
    )
    text += "".join(constants) + "\n"
    text += "\n".join(
        f"@layout(c)\n@derive(Copy)\nexport struct {name} {{ export handle: u64 = 0 }}\n" for name in sorted(writer.handles)
    )
    text += "\n" + "\n".join(writer.structs[name] for name in sorted(writer.structs))
    text += "\n" + "\n".join(tables)
    (PACKAGE / "src/vulkan.hype").write_text(text)

    names = [*sorted(writer.handles), *sorted(writer.structs)]
    listed = "".join(f"    print_layout<vulkan.{name}>(heap)?\n" for name in names)
    TESTED.parent.mkdir(parents=True, exist_ok=True)
    TESTED.write_text(
        "//! Written by `library/platform/scripts/vulkan.py`: not to be changed by hand.\n\n"
        "use layout.print_layout\nuse platform.vulkan\nuse std.out.Out\n\n"
        f"pub fn print_structs{{Out}}(heap: Heap) -> Result<(), OutOfMemory> {{\n{listed}}}\n"
    )


main()
