import AppKit

let url = URL(fileURLWithPath: "site/brand/openfall.svg")
guard let mark = NSImage(contentsOf: url) else { fatalError("Invalid mark") }
for n in [16, 32, 128, 256, 512] {
  for scale in [1, 2] {
    let size = n * scale
    let rep = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
      samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
      bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    let context = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.current = context
    context.cgContext.scaleBy(x: CGFloat(size) / 1024, y: CGFloat(size) / 1024)
    let tile = NSBezierPath(
      roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 188, yRadius: 188)
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.20)
    shadow.shadowBlurRadius = CGFloat(size) * 0.02
    shadow.shadowOffset = NSSize(width: 0, height: -CGFloat(size) * 0.014)
    NSGraphicsContext.saveGraphicsState()
    shadow.set()
    NSColor.black.setFill()
    tile.fill()
    NSGraphicsContext.restoreGraphicsState()
    NSGradient(
      starting: NSColor(srgbRed: 0.171, green: 0.17, blue: 0.164, alpha: 1),
      ending: NSColor(srgbRed: 0.032, green: 0.032, blue: 0.031, alpha: 1))!
      .draw(in: tile, angle: -90)
    mark.draw(in: NSRect(x: 209, y: 202, width: 606, height: 606))
    NSGraphicsContext.restoreGraphicsState()
    let suffix = scale == 2 ? "@2x" : ""
    let file = "build/Openfall.iconset/icon_\(n)x\(n)\(suffix).png"
    try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: file))
  }
}
