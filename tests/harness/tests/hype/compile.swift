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

var refused = false
for path in CommandLine.arguments.dropFirst() {
    do {
        let text = try String(contentsOfFile: path, encoding: .utf8)
        let library = try device.makeLibrary(source: text, options: options)
        let function = try library.makeFunction(name: "main0", constantValues: fixed)
        _ = try device.makeComputePipelineState(function: function)
    } catch {
        refused = true
        FileHandle.standardError.write("\(path): \(error)\n".data(using: .utf8)!)
    }
}
exit(refused ? 1 : 0)
