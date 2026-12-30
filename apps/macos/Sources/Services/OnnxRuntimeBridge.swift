import COnnxRuntime
import Darwin
import Foundation

public enum OnnxRuntimeError: LocalizedError {
    case libraryNotFound(String)
    case apiUnavailable
    case runtimeError(String)
    case missingOutput(String)

    public var errorDescription: String? {
        switch self {
        case .libraryNotFound(let msg): return "ONNX Runtime library unavailable: \(msg)"
        case .apiUnavailable: return "Failed to resolve OrtGetApiBase(ORT_API_VERSION)"
        case .runtimeError(let msg): return "ONNX Runtime error: \(msg)"
        case .missingOutput(let name): return "Missing ONNX output tensor: \(name)"
        }
    }
}

public enum OnnxInputValue {
    case int64(data: [Int64], shape: [Int64])
    case float32(data: [Float], shape: [Int64])
    case bool(data: [Bool], shape: [Int64])
}

public struct OnnxFloatOutput {
    public let data: [Float]
    public let shape: [Int64]
}

public struct OnnxInt64Output {
    public let data: [Int64]
    public let shape: [Int64]
}

/// Thin, thread-safe dynamic-loader wrapper around `libonnxruntime.dylib` (`OrtApi`).
public final class OnnxRuntimeEnv: @unchecked Sendable {
    public static let shared = OnnxRuntimeEnv()

    private let lock = NSLock()
    private var handle: UnsafeMutableRawPointer?
    private var apiPtr: UnsafePointer<OrtApi>?
    private var envPtr: OpaquePointer?
    private var memInfoPtr: OpaquePointer?

    private init() {}

    public func ensureReady() throws -> (api: UnsafePointer<OrtApi>, env: OpaquePointer, memInfo: OpaquePointer) {
        lock.lock()
        defer { lock.unlock() }
        if let api = apiPtr, let env = envPtr, let mem = memInfoPtr {
            return (api, env, mem)
        }

        let candidatePaths: [String] = {
            var paths: [String] = []
            if let fwDir = Bundle.main.privateFrameworksURL {
                paths.append(fwDir.appendingPathComponent("libonnxruntime.dylib").path)
            }
            if let resDir = Bundle.main.resourceURL {
                paths.append(resDir.appendingPathComponent("libonnxruntime.dylib").path)
            }
            // Development / swift test fallback inside repo tree
            let fileURL = URL(fileURLWithPath: #filePath)
            let macosDir = fileURL
                .deletingLastPathComponent() // Services
                .deletingLastPathComponent() // Sources
                .deletingLastPathComponent() // macos
            paths.append(macosDir.appendingPathComponent("Frameworks/OnnxRuntime/libonnxruntime.dylib").path)
            paths.append("/opt/homebrew/opt/onnxruntime/lib/libonnxruntime.dylib")
            paths.append("/usr/local/opt/onnxruntime/lib/libonnxruntime.dylib")
            return paths
        }()

        var loaded: UnsafeMutableRawPointer?
        for path in candidatePaths where FileManager.default.fileExists(atPath: path) {
            if let h = dlopen(path, RTLD_NOW | RTLD_LOCAL) {
                loaded = h
                break
            }
        }
        guard let dylib = loaded else {
            throw OnnxRuntimeError.libraryNotFound("Searched: \(candidatePaths.joined(separator: ", "))")
        }
        guard let sym = dlsym(dylib, "OrtGetApiBase") else {
            throw OnnxRuntimeError.apiUnavailable
        }
        typealias GetApiBaseFn = @convention(c) () -> UnsafePointer<OrtApiBase>?
        let getApiBase = unsafeBitCast(sym, to: GetApiBaseFn.self)
        guard let base = getApiBase(),
              let getApi = base.pointee.GetApi,
              let api = getApi(UInt32(ORT_API_VERSION))
        else {
            throw OnnxRuntimeError.apiUnavailable
        }

        var env: OpaquePointer?
        if let status = api.pointee.CreateEnv(ORT_LOGGING_LEVEL_WARNING, "poppy", &env) {
            let msg = Self.consumeStatus(api, status)
            throw OnnxRuntimeError.runtimeError(msg)
        }
        guard let createdEnv = env else {
            throw OnnxRuntimeError.runtimeError("CreateEnv returned nil")
        }

        var memInfo: OpaquePointer?
        if let status = api.pointee.CreateCpuMemoryInfo(OrtArenaAllocator, OrtMemTypeDefault, &memInfo) {
            let msg = Self.consumeStatus(api, status)
            throw OnnxRuntimeError.runtimeError(msg)
        }
        guard let createdMem = memInfo else {
            throw OnnxRuntimeError.runtimeError("CreateCpuMemoryInfo returned nil")
        }

        self.handle = dylib
        self.apiPtr = api
        self.envPtr = createdEnv
        self.memInfoPtr = createdMem
        return (api, createdEnv, createdMem)
    }

    static func consumeStatus(_ api: UnsafePointer<OrtApi>, _ status: OpaquePointer) -> String {
        let msg = api.pointee.GetErrorMessage(status).map { String(cString: $0) } ?? "unknown ORT error"
        api.pointee.ReleaseStatus(status)
        return msg
    }
}

/// Owned ONNX Runtime CPU inference session.
public final class OnnxSession: @unchecked Sendable {
    private let api: UnsafePointer<OrtApi>
    private let memInfo: OpaquePointer
    private let session: OpaquePointer
    public let outputNames: [String]
    private let lock = NSLock()

    public init(modelPath: String, intraOpThreads: Int32 = 3) throws {
        let ctx = try OnnxRuntimeEnv.shared.ensureReady()
        let ortApi = ctx.api
        self.api = ortApi
        self.memInfo = ctx.memInfo

        var opts: OpaquePointer?
        if let st = ortApi.pointee.CreateSessionOptions(&opts) {
            throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(ortApi, st))
        }
        guard let sessionOpts = opts else {
            throw OnnxRuntimeError.runtimeError("CreateSessionOptions returned nil")
        }
        defer { ortApi.pointee.ReleaseSessionOptions(sessionOpts) }

        if let st = ortApi.pointee.SetIntraOpNumThreads(sessionOpts, intraOpThreads) {
            throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(ortApi, st))
        }
        if let st = ortApi.pointee.SetSessionGraphOptimizationLevel(sessionOpts, ORT_ENABLE_BASIC) {
            throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(ortApi, st))
        }

        var sess: OpaquePointer?
        let status = modelPath.withCString { cPath in
            ortApi.pointee.CreateSession(ctx.env, cPath, sessionOpts, &sess)
        }
        if let st = status {
            throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(ortApi, st))
        }
        guard let created = sess else {
            throw OnnxRuntimeError.runtimeError("CreateSession returned nil for \(modelPath)")
        }
        var outCount: Int = 0
        var names: [String] = []
        if ortApi.pointee.SessionGetOutputCount(created, &outCount) == nil {
            var alloc: UnsafeMutablePointer<OrtAllocator>?
            if ortApi.pointee.GetAllocatorWithDefaultOptions(&alloc) == nil, let allocator = alloc {
                for idx in 0..<outCount {
                    var cname: UnsafeMutablePointer<CChar>?
                    if ortApi.pointee.SessionGetOutputName(created, idx, allocator, &cname) == nil,
                       let cstr = cname
                    {
                        names.append(String(cString: cstr))
                        _ = ortApi.pointee.AllocatorFree(allocator, cstr)
                    }
                }
            }
        }
        self.outputNames = names
        self.session = created
    }

    deinit {
        api.pointee.ReleaseSession(session)
    }

    /// Run the session and return all float32 outputs in graph index order.
    public func runFloatOutputsPositional(
        inputs: [(String, OnnxInputValue)]
    ) throws -> [OnnxFloatOutput] {
        let map = try runFloatOutputs(inputs: inputs, outputNames: outputNames)
        return outputNames.compactMap { map[$0] }
    }

    /// Run the session and return float32 outputs keyed by output name.
    public func runFloatOutputs(
        inputs: [(String, OnnxInputValue)],
        outputNames: [String]
    ) throws -> [String: OnnxFloatOutput] {
        try runRaw(inputs: inputs, outputNames: outputNames) { val, shape in
            var rawPtr: UnsafeMutableRawPointer?
            if let st = api.pointee.GetTensorMutableData(val, &rawPtr) {
                throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st))
            }
            let count = shape.reduce(1) { $0 * Int($1) }
            let buf = rawPtr!.bindMemory(to: Float.self, capacity: count)
            return OnnxFloatOutput(data: Array(UnsafeBufferPointer(start: buf, count: count)), shape: shape)
        }
    }

    /// Run the session and return int64 outputs keyed by output name.
    public func runInt64Outputs(
        inputs: [(String, OnnxInputValue)],
        outputNames: [String]
    ) throws -> [String: OnnxInt64Output] {
        try runRaw(inputs: inputs, outputNames: outputNames) { val, shape in
            var rawPtr: UnsafeMutableRawPointer?
            if let st = api.pointee.GetTensorMutableData(val, &rawPtr) {
                throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st))
            }
            let count = shape.reduce(1) { $0 * Int($1) }
            let buf = rawPtr!.bindMemory(to: Int64.self, capacity: count)
            return OnnxInt64Output(data: Array(UnsafeBufferPointer(start: buf, count: count)), shape: shape)
        }
    }

    private func runRaw<T>(
        inputs: [(String, OnnxInputValue)],
        outputNames: [String],
        extract: (OpaquePointer, [Int64]) throws -> T
    ) throws -> [String: T] {
        lock.lock()
        defer { lock.unlock() }

        // Hold pinned backing storage alive until OrtApi.Run finishes.
        var backingData: [NSMutableData] = []
        var ortInputs: [OpaquePointer?] = []
        var inputCStrs: [UnsafeMutablePointer<CChar>] = []
        var outputCStrs: [UnsafeMutablePointer<CChar>] = []

        defer {
            for ptr in ortInputs { if let p = ptr { api.pointee.ReleaseValue(p) } }
            for s in inputCStrs { free(s) }
            for s in outputCStrs { free(s) }
        }

        for (name, value) in inputs {
            inputCStrs.append(strdup(name))
            var tensor: OpaquePointer?
            switch value {
            case .int64(let arr, let shape):
                let byteCount = max(1, arr.count) * MemoryLayout<Int64>.stride
                let buf = NSMutableData(length: byteCount)!
                if !arr.isEmpty {
                    _ = arr.withUnsafeBytes { memcpy(buf.mutableBytes, $0.baseAddress!, arr.count * MemoryLayout<Int64>.stride) }
                }
                backingData.append(buf)
                let st = shape.withUnsafeBufferPointer { sBuf in
                    api.pointee.CreateTensorWithDataAsOrtValue(
                        memInfo, buf.mutableBytes, arr.count * MemoryLayout<Int64>.stride,
                        sBuf.baseAddress, shape.count, ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64, &tensor
                    )
                }
                if let st { throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st)) }

            case .float32(let arr, let shape):
                let byteCount = max(1, arr.count) * MemoryLayout<Float>.stride
                let buf = NSMutableData(length: byteCount)!
                if !arr.isEmpty {
                    _ = arr.withUnsafeBytes { memcpy(buf.mutableBytes, $0.baseAddress!, arr.count * MemoryLayout<Float>.stride) }
                }
                backingData.append(buf)
                let st = shape.withUnsafeBufferPointer { sBuf in
                    api.pointee.CreateTensorWithDataAsOrtValue(
                        memInfo, buf.mutableBytes, arr.count * MemoryLayout<Float>.stride,
                        sBuf.baseAddress, shape.count, ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT, &tensor
                    )
                }
                if let st { throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st)) }

            case .bool(let arr, let shape):
                let bytes = arr.map { $0 ? UInt8(1) : UInt8(0) }
                let buf = NSMutableData(length: max(1, bytes.count))!
                if !bytes.isEmpty {
                    _ = bytes.withUnsafeBytes { memcpy(buf.mutableBytes, $0.baseAddress!, bytes.count) }
                }
                backingData.append(buf)
                let st = shape.withUnsafeBufferPointer { sBuf in
                    api.pointee.CreateTensorWithDataAsOrtValue(
                        memInfo, buf.mutableBytes, bytes.count,
                        sBuf.baseAddress, shape.count, ONNX_TENSOR_ELEMENT_DATA_TYPE_BOOL, &tensor
                    )
                }
                if let st { throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st)) }
            }
            ortInputs.append(tensor)
        }

        for name in outputNames {
            outputCStrs.append(strdup(name))
        }

        var ortOutputs: [OpaquePointer?] = Array(repeating: nil, count: outputNames.count)
        defer {
            for ptr in ortOutputs { if let p = ptr { api.pointee.ReleaseValue(p) } }
        }

        let inputNameConstPtrs: [UnsafePointer<CChar>?] = inputCStrs.map { UnsafePointer($0) }
        let outputNameConstPtrs: [UnsafePointer<CChar>?] = outputCStrs.map { UnsafePointer($0) }

        let runStatus = inputNameConstPtrs.withUnsafeBufferPointer { inNames in
            ortInputs.withUnsafeBufferPointer { inVals in
                outputNameConstPtrs.withUnsafeBufferPointer { outNames in
                    ortOutputs.withUnsafeMutableBufferPointer { outVals in
                        api.pointee.Run(
                            session, nil,
                            inNames.baseAddress, inVals.baseAddress, inputs.count,
                            outNames.baseAddress, outputNames.count, outVals.baseAddress
                        )
                    }
                }
            }
        }
        if let st = runStatus {
            throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st))
        }

        var results: [String: T] = [:]
        for (idx, name) in outputNames.enumerated() {
            guard let outVal = ortOutputs[idx] else {
                throw OnnxRuntimeError.missingOutput(name)
            }
            var typeInfo: OpaquePointer?
            if let st = api.pointee.GetTensorTypeAndShape(outVal, &typeInfo) {
                throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st))
            }
            defer { if let ti = typeInfo { api.pointee.ReleaseTensorTypeAndShapeInfo(ti) } }
            var dimCount: Int = 0
            if let st = api.pointee.GetDimensionsCount(typeInfo, &dimCount) {
                throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st))
            }
            var dims = Array(repeating: Int64(0), count: dimCount)
            if dimCount > 0 {
                let st = dims.withUnsafeMutableBufferPointer { buf in
                    api.pointee.GetDimensions(typeInfo, buf.baseAddress, dimCount)
                }
                if let st { throw OnnxRuntimeError.runtimeError(OnnxRuntimeEnv.consumeStatus(api, st)) }
            }
            results[name] = try extract(outVal, dims)
        }
        _ = backingData.count
        return results
    }
}
