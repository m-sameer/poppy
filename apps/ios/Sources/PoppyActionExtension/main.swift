import Foundation

// App-extension entry point. Xcode templates emit a C main() calling
// NSExtensionMain; SPM has no equivalent shim, and the iOS 27 SDK ships
// no header declaration for it (the symbol is exported by Foundation —
// verified in Foundation.tbd), so bind it directly.
#if os(iOS)
    @_silgen_name("NSExtensionMain")
    private func poppyNSExtensionMain(
        _ argc: Int32,
        _ argv: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
    ) -> Int32

    let poppyStatus = poppyNSExtensionMain(CommandLine.argc, CommandLine.unsafeArgv)
    Darwin.exit(poppyStatus)
#else
    print("PoppyActionExtension is an iOS app-extension binary; build it with --swift-sdk arm64-apple-ios17.0-simulator.")
#endif
