import AppKit
import Foundation

let sizes = NSSize(width: 45, height: 30)
let padding = NSSize(width: 2, height: 3)
let canvasSize = NSSize(width: sizes.width + padding.width * 2,
                        height: sizes.height + padding.height * 2)

func render(_ source: String, _ destination: String) throws {
    guard let image = NSImage(contentsOfFile: source) else {
        fatalError("could not load \(source)")
    }
    let canvas = NSImage(size: canvasSize)
    canvas.lockFocus()
    NSColor.clear.setFill()
    NSRect(origin: .zero, size: canvasSize).fill()
    NSGraphicsContext.current?.imageInterpolation = .high
    // Keep the artwork's aspect ratio inside the menu-bar box.
    let scale = min(sizes.width / image.size.width, sizes.height / image.size.height)
    let fit = NSSize(width: image.size.width * scale, height: image.size.height * scale)
    image.draw(in: NSRect(x: padding.width + (sizes.width - fit.width) / 2,
                          y: padding.height + (sizes.height - fit.height) / 2,
                          width: fit.width, height: fit.height),
               from: NSRect(origin: .zero, size: image.size),
               operation: .sourceOver,
               fraction: 1.0)
    canvas.unlockFocus()
    guard let tiff = canvas.tiffRepresentation,
          let rep = NSBitmapImageRep(data: tiff),
          let png = rep.representation(using: .png, properties: [:]) else {
        fatalError("png encode failed")
    }
    try png.write(to: URL(fileURLWithPath: destination))
}

try render("scripts/tray-nodevan-template.svg", "src-tauri/icons/nodevan-tray-template.png")
try render("scripts/tray-nodevan-active.svg", "src-tauri/icons/nodevan-tray-active.png")
print("wrote tray icons at \(Int(canvasSize.width))x\(Int(canvasSize.height)) with \(Int(padding.width))px/\(Int(padding.height))px padding")
