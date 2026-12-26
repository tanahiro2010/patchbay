// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Patchbay",
    platforms: [
        .macOS(.v15)
    ],
    products: [
        .executable(name: "patchbay", targets: ["PatchbayApp"])
    ],
    targets: [
        .target(
            name: "PatchbayCore",
            path: "Sources/PatchbayCore"
        ),
        .target(
            name: "PatchbayHardware",
            dependencies: ["PatchbayCore"],
            path: "Sources/PatchbayHardware",
            linkerSettings: [
                .linkedFramework("CoreAudio"),
                .linkedFramework("AudioToolbox"),
                .linkedFramework("IOBluetooth"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("ColorSync"),
                .linkedFramework("IOKit"),
                .linkedFramework("ServiceManagement"),
                .linkedFramework("ApplicationServices"),
                .linkedFramework("Security"),
                .linkedFramework("AppKit")
            ]
        ),
        .executableTarget(
            name: "PatchbayApp",
            dependencies: ["PatchbayCore", "PatchbayHardware"],
            path: "Sources/PatchbayApp",
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("QuartzCore")
            ]
        ),
        .testTarget(
            name: "PatchbayCoreTests",
            dependencies: ["PatchbayCore"],
            path: "Tests/PatchbayCoreTests"
        )
    ]
)
