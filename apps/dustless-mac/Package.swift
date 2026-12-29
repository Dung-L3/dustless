// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "DustlessMac",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(url: "https://github.com/EmergeTools/Pow", from: "1.0.0")
    ],
    targets: [
        .target(
            name: "DustlessKit",
            path: "Sources/DustlessKit"
        ),
        .executableTarget(
            name: "DustlessApp",
            dependencies: ["DustlessKit", .product(name: "Pow", package: "Pow")],
            path: "Sources/DustlessApp"
        ),
        .testTarget(
            name: "DustlessAppTests",
            dependencies: ["DustlessKit", "DustlessApp"],
            path: "Tests/DustlessAppTests",
            resources: [.copy("Fixtures")]
        )
    ]
)
