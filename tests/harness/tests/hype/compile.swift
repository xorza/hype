// Makes a pipeline of each shader whose file it is given, as `library/gpu/src/metal/metal_pipeline.hype` does.
import Foundation
import Metal

guard let device = MTLCreateSystemDefaultDevice() else {
    fatalError("the machine has no GPU for Metal")
}
let options = MTLCompileOptions()
options.languageVersion = .version3_2
options.mathMode = .safe
let fixed = MTLFunctionConstantValues()
fixed.setConstantValues([UInt32](repeating: 0, count: 19), type: .uint, range: 0..<19)

func shader(_ text: String) throws -> MTLFunction {
    let library = try device.makeLibrary(source: text, options: options)
    return try library.makeFunction(name: "main0", constantValues: fixed)
}

/// The fields of `text` with a `kind`, `color(` in `float4 v9 [[color(0)]];`, each by its type and its number.
func fields(_ text: String, _ kind: String) -> [(type: String, number: Int)] {
    text.split(separator: "\n").compactMap { line in
        guard let start = line.range(of: "[[\(kind)"),
            let end = line.range(of: ")", range: start.upperBound..<line.endIndex),
            let number = Int(line[start.upperBound..<end.lowerBound]),
            let type = line.split(separator: " ").first
        else { return nil }
        return (String(type), number)
    }
}

/// Corners that give what the shader of pixels in `text` takes. Metal makes no pipeline of one alone.
func corners(for text: String) throws -> MTLFunction {
    let parts = fields(text, "user(locn").map { "\($0.type) v\($0.number) [[user(locn\($0.number))]];" }
    return try shader(
        "struct Out { float4 place [[position]]; \(parts.joined(separator: " ")) };\n"
            + "vertex Out main0() { return Out{}; }")
}

/// A mesh of nothing that takes what the task in `text` gives, as many bytes as Metal has a task give.
let noMesh = """
    struct Out { float4 place [[position]]; };
    [[mesh]] void main0(mesh<Out, void, 3, 1, topology::triangle> made) { made.set_primitive_count(0); }
    """

func makePipeline(_ text: String) throws {
    let function = try shader(text)
    // The Mac of CI has a simulated GPU, which may trace no rays. The text is compiled there all the same.
    if text.contains("raytracing::") && !device.supportsRaytracing {
        return
    }
    if function.functionType == .kernel {
        _ = try device.makeComputePipelineState(function: function)
        return
    }
    if function.functionType == .mesh || function.functionType == .object {
        // As for the rays above.
        guard device.supportsFamily(.apple7) || device.supportsFamily(.mac2) else { return }
        let info = MTLMeshRenderPipelineDescriptor()
        info.depthAttachmentPixelFormat = .depth32Float
        if function.functionType == .object {
            info.objectFunction = function
            info.meshFunction = try shader("#include <metal_stdlib>\nusing namespace metal;\n" + noMesh)
        } else {
            info.meshFunction = function
        }
        _ = try device.makeRenderPipelineState(descriptor: info, options: [])
        return
    }
    let info = MTLRenderPipelineDescriptor()
    info.depthAttachmentPixelFormat = .depth32Float
    switch function.functionType {
    case .vertex:
        info.vertexFunction = function
    case .fragment:
        info.vertexFunction = try corners(for: text)
        info.fragmentFunction = function
        for (type, number) in fields(text, "color(") {
            info.colorAttachments[number].pixelFormat =
                type.hasPrefix("uint") ? .rgba32Uint : type.hasPrefix("int") ? .rgba32Sint : .rgba32Float
        }
    default:
        fatalError("no shader of Hype is of the kind \(function.functionType.rawValue)")
    }
    _ = try device.makeRenderPipelineState(descriptor: info)
}

var refused = false
for path in CommandLine.arguments.dropFirst() {
    do {
        try makePipeline(String(contentsOfFile: path, encoding: .utf8))
    } catch {
        refused = true
        FileHandle.standardError.write("\(path): \(error)\n".data(using: .utf8)!)
    }
}
exit(refused ? 1 : 0)
