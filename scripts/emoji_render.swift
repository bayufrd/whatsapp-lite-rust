import AppKit
import Foundation

// Usage: emoji_render <out_dir> <hex1_hex2_...> [<hex1_hex2_...> ...]
let args = CommandLine.arguments
if args.count < 3 { exit(0) }
let outDir = URL(fileURLWithPath: args[1], isDirectory: true)
try? FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)

let size = NSSize(width: 40, height: 40)
let font = NSFont(name: "AppleColorEmoji", size: 32) ?? NSFont.systemFont(ofSize: 32)

for key in args.dropFirst(2) {
    let dest = outDir.appendingPathComponent("\(key).png")
    if FileManager.default.fileExists(atPath: dest.path) { continue }
    let scalars = key.split(separator: "_").compactMap { UInt32($0, radix: 16) }.compactMap { UnicodeScalar($0) }
    if scalars.isEmpty { continue }
    var str = ""
    str.unicodeScalars.append(contentsOf: scalars)

    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: Int(size.width),
        pixelsHigh: Int(size.height),
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    NSGraphicsContext.saveGraphicsState()
    if let ctx = NSGraphicsContext(bitmapImageRep: rep) {
        NSGraphicsContext.current = ctx
        NSColor.clear.setFill()
        NSRect(origin: .zero, size: size).fill()
        let attrs: [NSAttributedString.Key: Any] = [.font: font]
        let attrStr = NSAttributedString(string: str, attributes: attrs)
        let sz = attrStr.size()
        let pt = NSPoint(x: (size.width - sz.width) * 0.5, y: (size.height - sz.height) * 0.5)
        attrStr.draw(at: pt)
    }
    NSGraphicsContext.restoreGraphicsState()
    if let png = rep.representation(using: .png, properties: [:]) {
        try? png.write(to: dest)
    }
}
