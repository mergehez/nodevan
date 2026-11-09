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
    image.draw(in: NSRect(x: padding.width, y: padding.height,
                          width: sizes.width, height: sizes.height),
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

try render("scripts/tray-v-clean-template.svg", "src-tauri/icons/nodevan-tray-template.png")
try render("scripts/tray-v-clean-active.svg", "src-tauri/icons/nodevan-tray-active.png")
print("wrote tray icons at \(Int(canvasSize.width))x\(Int(canvasSize.height)) with \(Int(padding.width))px/\(Int(padding.height))px padding")
