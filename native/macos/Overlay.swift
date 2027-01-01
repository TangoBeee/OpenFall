// openfall-overlay: Openfall's own pointer and sketch layer.
// Shows only a custom pointer that flies to each target and pulses on clicks,
// a small state badge on the pointer (thinking, working, asking, done...),
// numbered badges when asked for, and drawings the user requested. The window
// is click-through, never takes focus, sits above everything and is excluded
// from screen capture. Escape twice stops the running task.
// Reads JSON lines on stdin; prints "stop" on stdout.
//
// Modes:
//   (no argument)  one task: the pointer shows on the first event and fades
//                  out after "end" or when stdin closes.
//   --persistent   owned by the menu-bar app for its whole life: the pointer
//                  is always visible, never moves on its own, and only fades
//                  out when stdin closes.
//
// Events (besides aim, click, status, say, step, badges, draw, clear, end):
//   {"ev":"home","at":[x,y],"from":[x,y],"after":s}   resting spot before the first aim; with "from" the
//                  pointer comes out of there, so many seconds from now
//   {"ev":"leave","to":[x,y]}   it goes in there and is gone; stdin closes next
//   {"ev":"at","x":x,"y":y,"down":bool}   live control: the pointer is here now, many times a second
//   {"ev":"state","state":"idle|listening|thinking|working|loading|asking|approval|done|error"}
//   any event may carry "window":[x,y,w,h], the attached window.
import AppKit
import QuartzCore

let persistent = CommandLine.arguments.contains("--persistent")
let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion

struct LookStyle {
  var colorName: String = "usual"
  var sizeName: String = "usual"
  var speedName: String = "usual"

  static let swatches: [String: (Double, Double, Double, Bool)] = [
    "orange": (1.0, 122.0 / 255.0, 69.0 / 255.0, false),
    "blue": (29.0 / 255.0, 100.0 / 255.0, 232.0 / 255.0, true),
    "green": (46.0 / 255.0, 204.0 / 255.0, 89.0 / 255.0, false),
    "red": (217.0 / 255.0, 45.0 / 255.0, 45.0 / 255.0, true),
    "purple": (138.0 / 255.0, 63.0 / 255.0, 214.0 / 255.0, true),
    "teal": (32.0 / 255.0, 196.0 / 255.0, 184.0 / 255.0, false),
    "yellow": (245.0 / 255.0, 196.0 / 255.0, 30.0 / 255.0, false),
  ]

  var colorTop: CGColor {
    guard colorName != "usual", let c = Self.swatches[colorName] else {
      return CGColor(srgbRed: 0.25, green: 0.55, blue: 1.0, alpha: 1)
    }
    return CGColor(srgbRed: c.0, green: c.1, blue: c.2, alpha: 1)
  }
  var colorBottom: CGColor {
    guard colorName != "usual", let c = Self.swatches[colorName] else {
      return CGColor(srgbRed: 0.60, green: 0.30, blue: 1.0, alpha: 1)
    }
    return CGColor(srgbRed: max(0, c.0 * 0.82), green: max(0, c.1 * 0.82), blue: max(0, c.2 * 0.82), alpha: 1)
  }
  var ink: CGColor {
    guard colorName != "usual", let c = Self.swatches[colorName] else {
      return CGColor(srgbRed: 1.0, green: 0.30, blue: 0.12, alpha: 1)
    }
    return CGColor(srgbRed: c.0, green: c.1, blue: c.2, alpha: 1)
  }
  var badgeInk: NSColor {
    guard colorName != "usual", let c = Self.swatches[colorName] else { return .white }
    return c.3 ? .white : NSColor(srgbRed: 17.0 / 255.0, green: 17.0 / 255.0, blue: 17.0 / 255.0, alpha: 1)
  }
  var wordPoints: CGFloat {
    switch sizeName {
    case "small": return 13
    case "large": return 21
    default: return 16
    }
  }
  var speedFactor: Double {
    switch speedName {
    case "calm": return 1.8
    case "fast": return 0.45
    default: return 1.0
    }
  }

  static func from(_ dict: [String: Any]) -> LookStyle {
    var out = LookStyle()
    if let c = (dict["color"] as? String)?.lowercased(), c == "usual" || Self.swatches[c] != nil { out.colorName = c }
    if let s = (dict["size"] as? String)?.lowercased(), ["small", "usual", "large"].contains(s) { out.sizeName = s }
    if let sp = (dict["speed"] as? String)?.lowercased(), ["calm", "usual", "fast"].contains(sp) { out.speedName = sp }
    return out
  }

  static func load() -> LookStyle {
    guard let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else { return LookStyle() }
    let url = support.appendingPathComponent("openfall/look.json")
    guard let data = try? Data(contentsOf: url),
          let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return LookStyle() }
    return from(obj)
  }
}

var lookStyle = LookStyle.load()
var tintTop: CGColor { lookStyle.colorTop }
var tintBottom: CGColor { lookStyle.colorBottom }
var inkDefault: CGColor { lookStyle.ink }
let clearNote = Notification.Name("app.openfall.drawings.clear")
let badgeCenter = CGPoint(x: 22, y: -28)  // the state badge, relative to the pointer tip

// MARK: - Geometry

/// Global top-left coordinates (Accessibility) are flipped against the primary display.
func primaryHeight() -> Double { Double(NSScreen.screens.first?.frame.height ?? 0) }
func flip(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x, y: primaryHeight() - y) }
func screenPoint(_ any: Any?) -> CGPoint? {
  guard let a = any as? [Double], a.count >= 2 else { return nil }
  return flip(a[0], a[1])
}
func screenRect(_ any: Any?) -> CGRect? {
  guard let r = any as? [Double], r.count == 4, r[2] >= 0, r[3] >= 0 else { return nil }
  return CGRect(x: r[0], y: primaryHeight() - r[1] - r[3], width: r[2], height: r[3])
}
// Keep the stroke and the whole label on the display containing the target.
func markFrames(_ target: CGRect, _ label: CGSize, _ screen: CGRect) -> (CGRect, CGRect) {
  let safe = screen.insetBy(dx: 4, dy: 4)
  let ring = target.insetBy(dx: -5, dy: -5).intersection(safe)
  let above = ring.maxY + 8
  let y = above + label.height <= safe.maxY ? above : ring.minY - 8 - label.height
  let plate = CGRect(x: max(safe.minX, min(ring.midX - label.width / 2, safe.maxX - label.width)),
                     y: max(safe.minY, min(y, safe.maxY - label.height)), width: label.width, height: label.height)
  return (ring, plate)
}

func desktopFrame() -> CGRect { NSScreen.screens.reduce(CGRect.null) { $0.union($1.frame) } }
func backingScale() -> CGFloat { NSScreen.screens.map(\.backingScaleFactor).max() ?? 2 }
func distance(_ a: CGPoint, _ b: CGPoint) -> CGFloat { hypot(b.x - a.x, b.y - a.y) }

func roundedPolygon(_ pts: [CGPoint], radii: [CGFloat]) -> CGPath {
  let p = CGMutablePath()
  let first = pts[0], last = pts[pts.count - 1]
  p.move(to: CGPoint(x: (first.x + last.x) / 2, y: (first.y + last.y) / 2))
  for i in pts.indices {
    p.addArc(tangent1End: pts[i], tangent2End: pts[(i + 1) % pts.count], radius: radii[i])
  }
  p.closeSubpath()
  return p
}

/// A polyline smoothed into cubic segments through every point.
func smoothPath(_ pts: [CGPoint]) -> CGPath {
  let p = CGMutablePath()
  p.move(to: pts[0])
  for i in 0..<(pts.count - 1) {
    let p0 = pts[max(i - 1, 0)], p1 = pts[i], p2 = pts[i + 1], p3 = pts[min(i + 2, pts.count - 1)]
    p.addCurve(to: p2,
               control1: CGPoint(x: p1.x + (p2.x - p0.x) / 6, y: p1.y + (p2.y - p0.y) / 6),
               control2: CGPoint(x: p2.x - (p3.x - p1.x) / 6, y: p2.y - (p3.y - p1.y) / 6))
  }
  return p
}

func basicAnim(_ key: String, from: Any?, to: Any? = nil, _ duration: CFTimeInterval,
               _ timing: CAMediaTimingFunctionName = .easeOut) -> CABasicAnimation {
  let a = CABasicAnimation(keyPath: key)
  a.fromValue = from
  a.toValue = to
  a.duration = duration
  a.timingFunction = CAMediaTimingFunction(name: timing)
  return a
}

/// Applies layer changes at once, without implicit animations.
func quiet(_ changes: () -> Void) {
  CATransaction.begin()
  CATransaction.setDisableActions(true)
  changes()
  CATransaction.commit()
}

func setShadow(_ l: CALayer, _ color: CGColor = CGColor(gray: 0, alpha: 1), opacity: Float, radius: CGFloat, dy: CGFloat = -1) {
  l.shadowColor = color
  l.shadowOpacity = opacity
  l.shadowRadius = radius
  l.shadowOffset = CGSize(width: 0, height: dy)
}

func parseColor(_ any: Any?) -> CGColor? {
  guard let s = (any as? String)?.lowercased().trimmingCharacters(in: .whitespaces), !s.isEmpty else { return nil }
  let named: [String: (Double, Double, Double)] = [
    "red": (1.0, 0.23, 0.19), "blue": (0.16, 0.48, 1.0), "green": (0.18, 0.80, 0.35),
    "yellow": (1.0, 0.84, 0.04), "orange": (1.0, 0.58, 0.0), "purple": (0.69, 0.32, 0.87),
    "teal": (32.0 / 255.0, 196.0 / 255.0, 184.0 / 255.0),
    "pink": (1.0, 0.41, 0.71), "gray": (0.56, 0.56, 0.58), "grey": (0.56, 0.56, 0.58),
    "white": (1, 1, 1), "black": (0.05, 0.05, 0.06),
  ]
  if let c = named[s] { return CGColor(srgbRed: c.0, green: c.1, blue: c.2, alpha: 1) }
  guard s.hasPrefix("#"), s.count == 7 || s.count == 9, let v = UInt64(s.dropFirst(), radix: 16) else { return nil }
  let rgba = s.count == 7 ? (v << 8) | 0xFF : v
  func byte(_ shift: UInt64) -> Double { Double((rgba >> shift) & 0xFF) / 255 }
  return CGColor(srgbRed: byte(24), green: byte(16), blue: byte(8), alpha: byte(0))
}

/// An SF Symbol rendered once into a crisp bitmap of `side` points, centered.
func symbolImage(_ name: String, _ color: NSColor, side: CGFloat, pointSize: CGFloat, scale: CGFloat) -> CGImage? {
  let config = NSImage.SymbolConfiguration(pointSize: pointSize, weight: .bold)
    .applying(NSImage.SymbolConfiguration(paletteColors: [color]))
  guard let img = NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(config) else { return nil }
  let px = Int(ceil(side * scale))
  guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
                                   samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                                   bytesPerRow: 0, bitsPerPixel: 0) else { return nil }
  rep.size = NSSize(width: side, height: side)
  NSGraphicsContext.saveGraphicsState()
  NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
  let s = img.size
  img.draw(in: NSRect(x: (side - s.width) / 2, y: (side - s.height) / 2, width: s.width, height: s.height))
  NSGraphicsContext.restoreGraphicsState()
  return rep.cgImage
}

// MARK: - State badge

enum Mood: String {
  case idle, listening, thinking, working, loading, asking, approval, done, error

  var spins: Bool { self == .working || self == .loading }
  /// SF Symbol name and color; nil for the spinner and for idle.
  var symbol: (String, NSColor)? {
    switch self {
    case .listening: return ("mic.fill", NSColor(srgbRed: 1.0, green: 0.27, blue: 0.33, alpha: 1))
    case .thinking: return ("lightbulb.fill", NSColor(srgbRed: 1.0, green: 0.70, blue: 0.0, alpha: 1))
    case .asking: return ("questionmark", NSColor(cgColor: tintBottom)!)
    case .approval: return ("hand.raised.fill", NSColor(srgbRed: 1.0, green: 0.55, blue: 0.0, alpha: 1))
    case .done: return ("checkmark", NSColor(srgbRed: 0.16, green: 0.72, blue: 0.36, alpha: 1))
    case .error: return ("exclamationmark", NSColor(srgbRed: 0.95, green: 0.22, blue: 0.20, alpha: 1))
    case .idle, .working, .loading: return nil
    }
  }
}

/// A round glass chip under the pointer's tail. It hangs off the pointer's
/// root, so it moves with the pointer but never takes its tilt.
final class StateBadge {
  let root = CALayer()     // carries the pop scale
  let disc = CALayer()
  let symbol = CALayer()
  let spinner = CAShapeLayer()
  private(set) var mood = Mood.idle
  private var images: [String: CGImage] = [:]
  private let scale: CGFloat
  private let side: CGFloat = 20

  init(scale: CGFloat) {
    self.scale = scale
    root.bounds = CGRect(x: -side / 2, y: -side / 2, width: side, height: side)
    root.position = badgeCenter
    root.opacity = 0
    disc.frame = root.bounds
    disc.cornerRadius = side / 2
    disc.backgroundColor = CGColor(gray: 1, alpha: 0.96)
    disc.borderColor = CGColor(gray: 0, alpha: 0.10)
    disc.borderWidth = 0.5
    setShadow(disc, opacity: 0.30, radius: 2.5)
    disc.shadowPath = CGPath(ellipseIn: CGRect(origin: .zero, size: disc.bounds.size), transform: nil)
    symbol.frame = CGRect(x: 0, y: 0, width: side, height: side)
    symbol.contentsGravity = .center
    symbol.contentsScale = scale
    spinner.frame = symbol.frame
    let arc = CGMutablePath()
    arc.addArc(center: CGPoint(x: side / 2, y: side / 2), radius: 5.5, startAngle: 0, endAngle: .pi * 1.45, clockwise: false)
    spinner.path = arc
    spinner.fillColor = nil
    spinner.strokeColor = tintBottom
    spinner.lineWidth = 2.2
    spinner.lineCap = .round
    spinner.opacity = 0
    for l in [disc, symbol, spinner] as [CALayer] { l.contentsScale = scale }
    disc.addSublayer(symbol)
    disc.addSublayer(spinner)
    root.addSublayer(disc)
  }

  private func image(_ name: String, _ color: NSColor) -> CGImage? {
    if let img = images[name] { return img }
    let img = symbolImage(name, color, side: side, pointSize: 10.5, scale: scale)
    images[name] = img
    return img
  }

  func set(_ m: Mood) {
    guard m != mood else { return }
    let wasHidden = mood == .idle
    mood = m
    CATransaction.begin()
    CATransaction.setAnimationDuration(reduceMotion ? 0 : 0.15)
    defer { CATransaction.commit() }
    symbol.removeAnimation(forKey: "pulse")
    if m == .idle {
      root.opacity = 0
      spinner.removeAnimation(forKey: "spin")
      return
    }
    root.opacity = 1
    // Implicit animations cross-fade the symbol bitmap and the spinner.
    symbol.contents = m.symbol.flatMap { image($0.0, $0.1) }
    symbol.opacity = m.spins ? 0 : 1
    spinner.opacity = m.spins ? 1 : 0
    if m.spins {
      if spinner.animation(forKey: "spin") == nil {
        let spin = CABasicAnimation(keyPath: "transform.rotation.z")
        spin.fromValue = 0
        spin.toValue = -2 * Double.pi
        spin.duration = reduceMotion ? 1.6 : 0.8
        spin.repeatCount = .infinity
        spinner.add(spin, forKey: "spin")
      }
    } else {
      spinner.removeAnimation(forKey: "spin")
    }
    guard !reduceMotion else { return }
    if m == .thinking {
      let pulse = basicAnim("transform.scale", from: 0.9, to: 1.1, 0.75, .easeInEaseOut)
      pulse.autoreverses = true
      pulse.repeatCount = .infinity
      symbol.add(pulse, forKey: "pulse")
    }
    let pop = CAKeyframeAnimation(keyPath: "transform.scale")
    pop.values = wasHidden ? [0.4, 1.12, 1] : [1, 1.16, 1]
    pop.keyTimes = [0, 0.55, 1]
    pop.duration = 0.22
    pop.timingFunctions = [CAMediaTimingFunction(name: .easeOut), CAMediaTimingFunction(name: .easeInEaseOut)]
    root.add(pop, forKey: "pop")
  }
}

// MARK: - Pointer

/// A rounded dart, tip at the layer origin. `root` carries position and
/// opacity, `tilt` the lean in flight, `body` the press scale, so they never
/// fight. The state badge hangs off `root` and so never tilts.
final class Pointer {
  let root = CALayer()
  let tilt = CALayer()
  let body = CALayer()
  let glow = CAShapeLayer()
  let fill = CAGradientLayer()
  let edge = CAShapeLayer()
  let badge: StateBadge
  let taskName = CATextLayer()

  init(scale: CGFloat) {
    badge = StateBadge(scale: scale)
    let k: CGFloat = 1.1
    let pts = [CGPoint(x: 0, y: 0), CGPoint(x: 0.6, y: -25), CGPoint(x: 8.2, y: -18.8), CGPoint(x: 18.4, y: -17.2)]
      .map { CGPoint(x: $0.x * k, y: $0.y * k) }
    let shape = roundedPolygon(pts, radii: [2.0, 3.4, 2.6, 3.4])
    let box = shape.boundingBoxOfPath.insetBy(dx: -2, dy: -2)

    for l in [root, tilt, body] { l.bounds = .zero }
    root.opacity = 0
    root.addSublayer(tilt)
    tilt.addSublayer(body)
    root.addSublayer(badge.root)
    taskName.frame = CGRect(x: 32, y: -21, width: 118, height: 16)
    taskName.contentsScale = scale
    taskName.fontSize = 11
    taskName.truncationMode = .end
    taskName.alignmentMode = .center
    taskName.backgroundColor = NSColor.black.withAlphaComponent(0.72).cgColor
    taskName.cornerRadius = 6
    taskName.isHidden = true
    root.addSublayer(taskName)

    glow.path = shape
    glow.fillColor = tintBottom
    glow.shadowPath = shape
    setShadow(glow, tintBottom, opacity: 0.55, radius: 7, dy: 0)

    fill.bounds = box
    fill.position = CGPoint(x: box.midX, y: box.midY)
    fill.colors = [tintTop, tintBottom]
    fill.startPoint = CGPoint(x: 0.1, y: 1)
    fill.endPoint = CGPoint(x: 0.9, y: 0)
    let mask = CAShapeLayer()
    mask.bounds = box
    mask.position = CGPoint(x: box.midX, y: box.midY)
    mask.path = shape
    fill.mask = mask

    edge.path = shape
    edge.fillColor = nil
    edge.strokeColor = CGColor(gray: 1, alpha: 1)
    edge.lineWidth = 1.8
    edge.lineJoin = .round
    edge.shadowPath = shape
    setShadow(edge, opacity: 0.28, radius: 1.5)

    for l in [glow, fill, edge] as [CALayer] { body.addSublayer(l) }
    for l in [glow, fill, mask, edge] as [CALayer] { l.contentsScale = scale }
  }

  func applyLook() {
    quiet {
      glow.fillColor = tintBottom
      glow.shadowColor = tintBottom
      fill.colors = [tintTop, tintBottom]
      badge.spinner.strokeColor = tintBottom
    }
  }

  func setVisible(_ on: Bool, duration: CFTimeInterval) {
    let from = root.presentation()?.opacity ?? root.opacity
    root.opacity = on ? 1 : 0
    guard !reduceMotion, duration > 0 else { return }
    root.add(basicAnim("opacity", from: from, duration), forKey: "fade")
    if on { body.add(basicAnim("transform.scale", from: 0.6, to: 1, duration), forKey: "grow") }
  }

  /// A slow glow pulse while Openfall is busy.
  func breathe(_ on: Bool) {
    if !on || reduceMotion { glow.removeAnimation(forKey: "breathe"); return }
    guard glow.animation(forKey: "breathe") == nil else { return }
    let pulse = basicAnim("shadowOpacity", from: 0.3, to: 0.85, 0.9, .easeInEaseOut)
    pulse.autoreverses = true
    pulse.repeatCount = .infinity
    glow.add(pulse, forKey: "breathe")
  }

  /// Down in `lead` seconds, held for `hold`, then let go.
  func press(lead: Double, hold: Double) {
    guard !reduceMotion else { return }
    let up = 0.09, total = lead + hold + up
    let squeeze = CAKeyframeAnimation(keyPath: "transform.scale")
    squeeze.values = [1, 0.8, 0.8, 1]
    squeeze.keyTimes = [0, lead / total, (lead + hold) / total, 1].map { NSNumber(value: $0) }
    squeeze.duration = total
    body.add(squeeze, forKey: "press")
  }

  private(set) var held = false
  /// Down for as long as a button is.
  func hold(_ on: Bool) {
    guard on != held else { return }
    held = on
    let from = (body.presentation() ?? body).value(forKeyPath: "transform.scale")
    quiet { body.transform = on ? CATransform3DMakeScale(0.8, 0.8, 0.8) : CATransform3DIdentity }
    guard !reduceMotion else { return }
    body.add(basicAnim("transform.scale", from: from, on ? 0.04 : 0.09), forKey: "hold")
  }
}

// MARK: - Stage

/// Seconds from now until a moment the engine named on the clock both processes share.
func until(_ any: Any?) -> Double? { (any as? Double).map { $0 - Date().timeIntervalSince1970 } }

/// Seconds a hand takes to reach something `d` points away: farther takes longer, but not
/// in proportion. Used when an event does not say when to land.
func flightTime(_ d: Double) -> Double { 0.11 + 0.05 * log2(d / 20 + 1) }

/// Visual flight duration in seconds: never exceeds a landing time; "calm" only slows flights without one.
func scaledFlightDuration(base: Double, hasLand: Bool, speedFactor: Double) -> Double {
  let clamped = min(2.0, max(0.03, base))
  let factor = hasLand ? min(1.0, speedFactor) : speedFactor
  return min(hasLand ? clamped : 2.0, max(0.03, clamped * factor))
}

/// The panel's content. `world` uses global AppKit coordinates, so screen
/// changes only move the window, never the things drawn in it.
final class Stage: NSView {
  let world = CALayer()
  let sketches = CALayer()
  let sampleLayer = CALayer()
  let marks = CALayer()
  var pointer: Pointer
  var pos = CGPoint.zero
  var placed = false   // the pointer has a position
  var aimed = false    // the pointer has flown to a target at least once
  var home: CGPoint?
  var windowRect: CGRect?
  typealias Flight = (from: CGPoint, arc: CGPoint, speed: CGPoint, to: CGPoint, start: CFTimeInterval, dur: CFTimeInterval, lean: CGFloat)
  var flight: Flight?
  var side: CGFloat = 1
  var pressOnLanding: (() -> Void)?
  var link: CADisplayLink?
  var badgeTimer: Timer?
  var scale = backingScale()
  var hideToken = 0
  var moodToken = 0

  override init(frame: NSRect) {
    pointer = Pointer(scale: scale)
    super.init(frame: frame)
    layer = CALayer()
    wantsLayer = true
    world.anchorPoint = .zero
    world.position = .zero
    for l in [sketches, sampleLayer, marks, pointer.root] { world.addSublayer(l) }
    layer!.addSublayer(world)
  }
  required init?(coder: NSCoder) { nil }

  /// Follow the window: the world's bounds origin is the window's global origin.
  func fit(_ desktop: CGRect) {
    quiet { world.bounds = CGRect(origin: desktop.origin, size: desktop.size) }
  }

  override func viewDidMoveToWindow() {
    super.viewDidMoveToWindow()
    guard window != nil, link == nil else { return }
    let l = displayLink(target: self, selector: #selector(tick(_:)))
    l.add(to: .main, forMode: .common)
    l.isPaused = true
    link = l
  }

  func place(_ p: CGPoint) {
    pos = p
    placed = true
    pointer.root.position = p
  }

  var visible: Bool { pointer.root.opacity > 0 }

  /// Where the pointer rests before it has worked anywhere.
  func startPoint() -> CGPoint {
    if let home { return home }
    if !persistent, let w = windowRect, w.width > 0 { return CGPoint(x: w.midX, y: w.midY) }
    let f = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame ?? CGRect(x: 0, y: 0, width: 800, height: 600)
    return persistent ? CGPoint(x: f.maxX - 120, y: f.minY + 120) : CGPoint(x: f.midX + 40, y: f.midY - 40)
  }

  func show() {
    hideToken += 1
    guard !visible else { return }
    quiet {
      if !placed && flight == nil { place(startPoint()) }
      pointer.setVisible(true, duration: 0.15)
    }
    pointer.breathe(busy)
  }

  func hide(after delay: TimeInterval, fade: CFTimeInterval = 0.3) {
    hideToken += 1
    let token = hideToken
    DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
      guard let self, self.hideToken == token else { return }
      quiet { self.pointer.setVisible(false, duration: fade) }
      self.pointer.breathe(false)
    }
  }

  /// It has yet to come out of its nest, or is on its way into it.
  private(set) var coming = false, leaving = false
  func comeOut(of nest: CGPoint, to p: CGPoint, after seconds: Double) {
    home = p
    coming = true
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
      guard let self, self.coming else { return }
      self.coming = false
      // A task was quicker.
      guard !self.visible, !self.aimed, !self.leaving else { return }
      quiet { self.place(nest) }
      self.fly(to: p, aim: false, lands: 0.45)
    }
  }
  func goIn(to nest: CGPoint) {
    coming = false
    guard visible else { return }
    leaving = true
    fly(to: nest, aim: false, lands: 0.3)
    hide(after: 0.2, fade: 0.12)
  }

  /// A home spot only moves a pointer that has never worked and is at rest.
  func setHome(_ p: CGPoint) {
    home = p
    guard !aimed, flight == nil else { return }
    if placed && visible { fly(to: p, aim: false) } else if placed { quiet { place(p) } }
  }

  // MARK: Mood

  var busy: Bool { [.thinking, .listening, .working, .loading].contains(pointer.badge.mood) }

  /// Sets the state badge. Done and error settle back to idle on their own.
  func setMood(_ m: Mood) {
    moodToken += 1
    pointer.badge.set(m)
    if flight == nil { pointer.breathe(busy && visible) }
    guard m == .done || m == .error else { return }
    let token = moodToken
    DispatchQueue.main.asyncAfter(deadline: .now() + 1.6) { [weak self] in
      guard let self, self.moodToken == token else { return }
      self.setMood(.idle)
    }
  }

  // MARK: Motion

  /// When live control last told where the pointer is.
  var followed: CFTimeInterval = 0
  private var checking = false

  /// Live control moves the pointer many times a second. It goes straight there, in about the time
  /// until the next of these comes, so that all of them look like one movement: no swing, no ring.
  /// The system draws what is in between, so one costs next to nothing.
  func follow(to p: CGPoint, down: Bool) {
    let now = CACurrentMediaTime(), gap = now - followed
    followed = now
    aimed = true
    pressOnLanding = nil
    show()
    let from = placed ? seen : p
    if flight != nil {
      flight = nil
      quiet { pointer.tilt.setAffineTransform(.identity) }
      pointer.breathe(busy)
    }
    quiet { place(p) }
    let d = Double(distance(from, p))
    if reduceMotion || d < 0.5 {
      pointer.root.removeAnimation(forKey: "follow")
    } else {
      // After a pause it may have some way to go, and is not to jump.
      let time = gap < 0.1 ? min(max(gap, 0.016), 0.05) : min(0.03 + d / 8000, 0.12)
      pointer.root.add(basicAnim("position", from: from, to: p, time, .linear), forKey: "follow")
    }
    pointer.hold(down)
    if down { letGoLater() }
  }

  /// A press is told again and again. When that ends without a word, nothing is held any more.
  private func letGoLater() {
    guard !checking else { return }
    checking = true
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in
      guard let self else { return }
      self.checking = false
      guard self.pointer.held else { return }
      if CACurrentMediaTime() - self.followed > 0.75 { self.pointer.hold(false) } else { self.letGoLater() }
    }
  }

  /// Where the pointer is seen: while it follows, a little before its place.
  var seen: CGPoint { pointer.root.animation(forKey: "follow") == nil ? pos : pointer.root.presentation()?.position ?? pos }

  /// `lands` is how many seconds from now the pointer must be there.
  func fly(to p: CGPoint, aim: Bool = true, lands: Double? = nil) {
    if aim { aimed = true }
    if !placed { quiet { place(startPoint()) } }
    if pointer.root.animation(forKey: "follow") != nil {
      let here = seen
      pointer.root.removeAnimation(forKey: "follow")
      quiet { place(here) }
    }
    show()
    let d = distance(pos, p)
    guard !reduceMotion, d > 1.5 else {
      flight = nil
      quiet {
        place(p)
        pointer.tilt.setAffineTransform(.identity)
      }
      return
    }
    // Changing course mid-flight keeps the current speed, so the path bends instead of jerking.
    let speed = flight.map { velocity($0) } ?? .zero
    let dx = (p.x - pos.x) / d, dy = (p.y - pos.y) / d
    // A hand swings slightly to one side, and not always to the same one.
    // Nor by the same amount: two trips never look alike.
    if Double.random(in: 0..<1) < 0.65 { side = -side }
    let bow = min(d * CGFloat.random(in: 0.02...0.085), 42) * side
    let baseDur = lands.map { min(2, max(0.03, $0)) } ?? flightTime(Double(d))
    let visualDur = scaledFlightDuration(base: baseDur, hasLand: lands != nil, speedFactor: lookStyle.speedFactor)
    flight = (pos, CGPoint(x: -dy * bow, y: dx * bow), speed, p, CACurrentMediaTime(), visualDur, dx)
    pointer.breathe(false)
    link?.isPaused = false
  }

  func velocity(_ f: Flight) -> CGPoint {
    let h = 0.004, now = (CACurrentMediaTime() - f.start) / f.dur
    guard now > 0, now < 1 else { return .zero }
    let a = point(f, max(0, now - h)), b = point(f, min(1, now + h))
    return CGPoint(x: (b.x - a.x) / (2 * h * f.dur), y: (b.y - a.y) / (2 * h * f.dur))
  }

  /// Minimum-jerk motion, the way a hand reaches: it starts from the current speed,
  /// accelerates smoothly, brakes smoothly and stops exactly on the target.
  func point(_ f: Flight, _ t: Double) -> CGPoint {
    let t3 = t * t * t, t4 = t3 * t, t5 = t4 * t
    let go = CGFloat(10 * t3 - 15 * t4 + 6 * t5)
    let carry = CGFloat((t - 6 * t3 + 8 * t4 - 3 * t5) * f.dur)
    let arc = CGFloat(16 * t * t * (1 - t) * (1 - t))
    return CGPoint(x: f.from.x + (f.to.x - f.from.x) * go + f.speed.x * carry + f.arc.x * arc,
                   y: f.from.y + (f.to.y - f.from.y) * go + f.speed.y * carry + f.arc.y * arc)
  }

  @objc func tick(_ l: CADisplayLink) {
    guard let f = flight else { l.isPaused = true; return }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    defer { CATransaction.commit() }
    let t = min(1, (CACurrentMediaTime() - f.start) / f.dur)
    place(point(f, t))
    pointer.tilt.setAffineTransform(CGAffineTransform(rotationAngle: -f.lean * 0.12 * CGFloat(sin(Double.pi * t))))
    if t >= 1 {
      flight = nil
      debug("landed")
      pointer.tilt.setAffineTransform(.identity)
      pointer.breathe(busy)
      if let press = pressOnLanding { pressOnLanding = nil; press() }
    }
  }

  /// The button is fully down `down` seconds from now and let go at `up`: the same moments
  /// at which the app really gets them.
  func click(at p: CGPoint, down: Double? = nil, up: Double? = nil) {
    show()
    let due = CACurrentMediaTime() + max(0.02, down ?? 0.05)
    let hold = max(0.04, (up ?? 0.12) - max(0.02, down ?? 0.05))
    // The press happens where the pointer is. One still on its way finishes its path first;
    // it never jumps.
    if (flight?.to).map({ distance($0, p) > 2 }) ?? (distance(pos, p) > 2 || !placed) { fly(to: p, lands: down) }
    aimed = true
    let press = { [weak self] in
      guard let self else { return }
      let lead = max(0.02, due - CACurrentMediaTime())
      self.pointer.press(lead: lead, hold: hold)
      DispatchQueue.main.asyncAfter(deadline: .now() + lead) { [weak self] in
        guard let self else { return }
        self.ripple(at: self.pos)
        self.debug("pressed")
      }
    }
    if flight == nil { press() } else { pressOnLanding = press }
  }

  /// Say when and where, on the shared clock, for checks against the engine's own times.
  func debug(_ what: String) {
    guard let to = ProcessInfo.processInfo.environment["OPENFALL_OVERLAY_DEBUG"], let win = window else { return }
    let onScreen = win.convertPoint(toScreen: convert(layer!.convert(pos, from: world), to: nil))
    let line = "\(what) \(Int(onScreen.x)) \(Int(primaryHeight() - onScreen.y)) \(String(format: "%.3f", Date().timeIntervalSince1970))\n"
    // "1" prints; anything else is a file to add to.
    let out = to == "1" ? FileHandle.standardOutput : FileHandle(forWritingAtPath: to)
    _ = try? out?.seekToEnd()
    out?.write(Data(line.utf8))
  }

  func ripple(at p: CGPoint) {
    let ring = CAShapeLayer()
    ring.contentsScale = scale
    ring.fillColor = nil
    ring.strokeColor = tintBottom
    ring.lineWidth = 2.5
    ring.position = p
    let small = CGPath(ellipseIn: CGRect(x: -5, y: -5, width: 10, height: 10), transform: nil)
    let big = CGPath(ellipseIn: CGRect(x: -26, y: -26, width: 52, height: 52), transform: nil)
    ring.path = reduceMotion ? big : small
    ring.opacity = 0
    marks.addSublayer(ring)
    let fade = basicAnim("opacity", from: 0.95, to: 0, 0.35)
    let group = CAAnimationGroup()
    group.animations = reduceMotion ? [fade]
      : [basicAnim("path", from: small, to: big, 0.35), basicAnim("lineWidth", from: 3, to: 1, 0.35), fade]
    group.duration = 0.35
    group.timingFunction = CAMediaTimingFunction(name: .easeOut)
    CATransaction.begin()
    CATransaction.setCompletionBlock { ring.removeFromSuperlayer() }
    ring.add(group, forKey: "ripple")
    CATransaction.commit()
  }

  // MARK: Badges

  func badges(_ rects: [CGRect]) {
    badgeTimer?.invalidate()
    marks.sublayers?.filter { $0.name == "badge" }.forEach { $0.removeFromSuperlayer() }
    guard !rects.isEmpty else { return }
    for (i, r) in rects.enumerated() where r.width > 0 && r.height > 0 {
      let text = String(i + 1)
      let w: CGFloat = text.count > 1 ? 26 : 20
      let pill = CALayer()
      pill.name = "badge"
      pill.frame = CGRect(x: r.minX, y: r.maxY - 18, width: w, height: 18)
      pill.backgroundColor = tintTop
      pill.cornerRadius = 9
      pill.borderColor = CGColor(gray: 1, alpha: 0.9)
      pill.borderWidth = 1
      setShadow(pill, opacity: 0.3, radius: 2)
      let label = CATextLayer()
      label.string = NSAttributedString(string: text, attributes: [
        .font: NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .bold), .foregroundColor: lookStyle.badgeInk,
      ])
      label.alignmentMode = .center
      label.frame = CGRect(x: 0, y: 2, width: w, height: 14)
      label.contentsScale = scale
      pill.addSublayer(label)
      marks.addSublayer(pill)
    }
    badgeTimer = Timer.scheduledTimer(withTimeInterval: 20, repeats: false) { [weak self] _ in self?.badges([]) }
  }

  // MARK: Drawings

  var hasSketches: Bool { !(sketches.sublayers ?? []).isEmpty }

  func clearSketches() {
    quiet { sketches.sublayers?.forEach { $0.removeFromSuperlayer() } }
  }

  func draw(_ shapes: [[String: Any]]) {
    for s in shapes {
      let color = parseColor(s["color"]) ?? inkDefault
      let width = CGFloat(max(1, min(40, (s["width"] as? Double) ?? 4)))
      let label = s["text"] as? String ?? ""
      switch s["kind"] as? String {
      case "line":
        guard let a = screenPoint(s["from"]), let b = screenPoint(s["to"]) else { continue }
        let p = CGMutablePath()
        p.move(to: a)
        p.addLine(to: b)
        add(stroke(p, color, width))
        if !label.isEmpty { add(note(label, color: s["color"] == nil ? nil : color, bottomLeft: CGPoint(x: (a.x + b.x) / 2, y: max(a.y, b.y) + 6))) }
      case "arrow":
        guard let a = screenPoint(s["from"]), let b = screenPoint(s["to"]), distance(a, b) > 1 else { continue }
        arrow(from: a, to: b, color, width)
        if !label.isEmpty { add(note(label, color: s["color"] == nil ? nil : color, bottomLeft: CGPoint(x: a.x, y: a.y + 6))) }
      case "rect", "ellipse":
        guard let r = screenRect(s["rect"]) else { continue }
        let p = s["kind"] as? String == "rect"
          ? CGPath(roundedRect: r, cornerWidth: 3, cornerHeight: 3, transform: nil)
          : CGPath(ellipseIn: r, transform: nil)
        add(stroke(p, color, width))
        if !label.isEmpty { add(note(label, color: s["color"] == nil ? nil : color, bottomLeft: CGPoint(x: r.minX, y: r.maxY + 6))) }
      case "text":
        guard !label.isEmpty else { continue }
        let topLeft: CGPoint
        if let p = screenPoint(s["from"]) { topLeft = p } else if let r = screenRect(s["rect"]) { topLeft = CGPoint(x: r.minX, y: r.maxY) } else { continue }
        add(note(label, color: s["color"] == nil ? nil : color, topLeft: topLeft))
      case "path":
        let pts = (s["points"] as? [Any] ?? []).compactMap { screenPoint($0) }
        guard pts.count >= 2 else { continue }
        add(stroke(smoothPath(pts), color, width))
        if !label.isEmpty, let first = pts.first { add(note(label, color: s["color"] == nil ? nil : color, bottomLeft: CGPoint(x: first.x, y: first.y + 6))) }
      default: continue
      }
    }
  }

  func add(_ l: CALayer) {
    quiet { sketches.addSublayer(l) }
  }

  func stroke(_ path: CGPath, _ color: CGColor, _ width: CGFloat) -> CAShapeLayer {
    let l = CAShapeLayer()
    l.contentsScale = scale
    l.path = path
    l.fillColor = nil
    l.strokeColor = color
    l.lineWidth = width
    l.lineCap = .round
    l.lineJoin = .round
    setShadow(l, opacity: 0.3, radius: 2)
    if !reduceMotion { l.add(basicAnim("strokeEnd", from: 0, 0.15), forKey: "drawOn") }
    return l
  }

  func arrow(from a: CGPoint, to b: CGPoint, _ color: CGColor, _ width: CGFloat) {
    let d = distance(a, b)
    let ux = (b.x - a.x) / d, uy = (b.y - a.y) / d
    let len = min(max(12, width * 3.6), d * 0.6), half = len * 0.58
    let back = CGPoint(x: b.x - ux * len, y: b.y - uy * len)
    let shaft = CGMutablePath()
    shaft.move(to: a)
    shaft.addLine(to: CGPoint(x: b.x - ux * len * 0.7, y: b.y - uy * len * 0.7))
    add(stroke(shaft, color, width))
    let head = stroke(roundedPolygon([b, CGPoint(x: back.x - uy * half, y: back.y + ux * half),
                                      CGPoint(x: back.x + uy * half, y: back.y - ux * half)], radii: [1.5, 2, 2]),
                      color, 1.5)
    head.removeAnimation(forKey: "drawOn")
    head.fillColor = color
    if !reduceMotion {
      let appear = basicAnim("opacity", from: 0, 0.08)
      appear.beginTime = CACurrentMediaTime() + 0.1
      appear.fillMode = .backwards
      head.add(appear, forKey: "appear")
    }
    add(head)
  }

  /// A readable label on a soft dark plate. Anchored by its top-left or bottom-left corner.
  func note(_ text: String, color: CGColor?, topLeft: CGPoint? = nil, bottomLeft: CGPoint? = nil) -> CALayer {
    let attr = NSAttributedString(string: text, attributes: [
      .font: NSFont.systemFont(ofSize: lookStyle.wordPoints, weight: .semibold), .foregroundColor: NSColor.white,
    ])
    let size = attr.boundingRect(with: CGSize(width: 520, height: 4000), options: [.usesLineFragmentOrigin, .usesFontLeading]).size
    let w = ceil(size.width) + 2, h = ceil(size.height)
    let plate = CALayer()
    let origin = bottomLeft ?? CGPoint(x: topLeft?.x ?? 0, y: (topLeft?.y ?? 0) - h - 12)
    plate.frame = CGRect(x: origin.x, y: origin.y, width: w + 20, height: h + 12)
    plate.backgroundColor = CGColor(gray: 0.08, alpha: 0.78)
    plate.cornerRadius = 8
    if let color {
      plate.borderColor = color
      plate.borderWidth = 1.5
    }
    setShadow(plate, opacity: 0.3, radius: 4)
    let label = CATextLayer()
    label.string = attr
    label.isWrapped = true
    label.frame = CGRect(x: 10, y: 6, width: w, height: h)
    label.contentsScale = scale
    plate.addSublayer(label)
    if !reduceMotion { plate.add(basicAnim("opacity", from: 0, 0.12), forKey: "appear") }
    return plate
  }
}

// MARK: - App

final class Panel: NSPanel {
  override var canBecomeKey: Bool { false }
  override var canBecomeMain: Bool { false }
  override func constrainFrameRect(_ r: NSRect, to s: NSScreen?) -> NSRect { r }
}

final class Overlay: NSObject, NSApplicationDelegate {
  var panel: Panel!
  var mark: Panel? {
    willSet {
      if mark != nil {
        cancelMenus(markedMenus)
        markedMenus.removeAll()
      }
    }
  }
  var markedMenus = [AXUIElement]()

  func cancelMenus(_ menus: [AXUIElement]) {
    for menu in menus { AXUIElementPerformAction(menu, kAXCancelAction as CFString) }
  }

  // Keep the actual menus under the mark. Escape could reach a different window by now.
  func menusUnderMark(_ shape: [String: Any]) -> [AXUIElement] {
    guard let pid = shape["menuPid"] as? Int32, let r = shape["rect"] as? [Double], r.count == 4 else { return [] }
    let app = AXUIElementCreateApplication(pid)
    guard AXUIElementSetMessagingTimeout(app, 0.2) == .success else { return [] }
    var hit: AXUIElement?
    guard AXUIElementCopyElementAtPosition(app, Float(r[0]+r[2]/2),
      Float(r[1]+r[3]/2), &hit) == .success, var item = hit else { return [] }
    var menus = [AXUIElement]()
    for _ in 0..<16 {
      guard AXUIElementSetMessagingTimeout(item, 0.2) == .success else { break }
      var role: CFTypeRef?
      guard AXUIElementCopyAttributeValue(item, kAXRoleAttribute as CFString, &role) == .success else { break }
      if role as? String == "AXMenu" { menus.append(item) }
      if role as? String == "AXMenuBarItem" { break }
      var parent: CFTypeRef?
      guard AXUIElementCopyAttributeValue(item, kAXParentAttribute as CFString, &parent) == .success,
            let parent, CFGetTypeID(parent) == AXUIElementGetTypeID() else { break }
      item = parent as! AXUIElement
    }
    return menus
  }
  var sketchWindow: [Double]?
  var sketchWatch: Timer?
  var stage: Stage!
  private var workers = [String:Stage]()

  private func roster(_ jobs: [[String:Any]]) {
    let active = Set(jobs.compactMap { $0["id"] as? String })
    for id in Array(workers.keys) where !active.contains(id) {
      let old = workers.removeValue(forKey: id)
      old?.link?.invalidate()
      old?.removeFromSuperview()
    }
    stage.pointer.root.isHidden = !active.isEmpty
    for (i,job) in jobs.enumerated() {
      guard let id = job["id"] as? String, workers[id] == nil, let rgb = job["rgb"] as? [Double], rgb.count == 3 else { continue }
      let view = Stage(frame: stage.bounds)
      stage.addSubview(view)
      view.fit(desktopFrame())
      let p = view.pointer
      let color = NSColor(srgbRed: rgb[0], green: rgb[1], blue: rgb[2], alpha: 1).cgColor
      p.fill.colors = [color,color]
      p.glow.fillColor = color
      p.glow.shadowColor = color
      p.taskName.foregroundColor = color
      p.taskName.backgroundColor = NSColor(white: 0.08, alpha: 0.96).cgColor
      p.taskName.string = job["label"] as? String
      p.taskName.isHidden = false
      let origin = stage.startPoint()
      view.place(CGPoint(x: origin.x - 60, y: origin.y - CGFloat(i)*36))
      view.show()
      workers[id] = view
    }
  }
  var lastEscape = Date.distantPast
  var ended = false        // "end" received (and nothing since)
  var inputClosed = false  // stdin closed
  var taskActive = false   // between the first busy event and the next "end"
  var sampleToken = 0
  var badgesUntil = Date.distantPast
  var monitor: Any?
  /// Escape twice stops only a task that is actually running.
  var stoppable: Bool { persistent ? taskActive && !inputClosed : !inputClosed }
  /// A single Escape clears drawings only when nothing is running.
  var running: Bool { persistent ? taskActive && !inputClosed : !ended && !inputClosed }

  func layerPanel(_ frame: CGRect) -> Panel {
    let panel = Panel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    panel.isOpaque = false
    panel.backgroundColor = .clear
    panel.hasShadow = false
    panel.hidesOnDeactivate = false
    panel.level = .screenSaver
    panel.ignoresMouseEvents = true
    // Hidden from screenshots and recordings so models never see it, unless a demo asks.
    panel.sharingType = ProcessInfo.processInfo.environment["OPENFALL_OVERLAY_IN_CAPTURES"] == "1" ? .readOnly : .none
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
    return panel
  }

  // A window spanning separate Spaces may be clipped to one screen. Give this
  // mark its own panel wholly on the target screen, independent of the cursor.
  func locate(_ shape: [String: Any]) -> Bool {
    let menus = menusUnderMark(shape)
    guard let r = screenRect(shape["rect"]),
          let screen = NSScreen.screens.first(where: { $0.frame.contains(CGPoint(x: r.midX, y: r.midY)) }) else { cancelMenus(menus); return false }
    let markColor = parseColor(shape["color"]) ?? inkDefault
    let plate = stage.note(shape["text"] as? String ?? "", color: markColor, bottomLeft: .zero)
    let (ring, label) = markFrames(r, plate.bounds.size, screen.frame)
    guard !ring.isNull else { cancelMenus(menus); return false }
    let frame = ring.union(label).insetBy(dx: -4, dy: -4).integral.intersection(screen.frame)
    let panel = layerPanel(frame)
    let view = NSView(frame: CGRect(origin: .zero, size: frame.size))
    let layer = CALayer()
    view.layer = layer
    view.wantsLayer = true
    panel.contentView = view
    let box = ring.offsetBy(dx: -frame.minX, dy: -frame.minY)
    let path = shape["kind"] as? String == "ellipse" ? CGPath(ellipseIn: box, transform: nil)
      : CGPath(roundedRect: box, cornerWidth: 5, cornerHeight: 5, transform: nil)
    layer.addSublayer(stage.stroke(path, CGColor(gray: 0, alpha: 0.8), 7))
    layer.addSublayer(stage.stroke(path, markColor, 4))
    plate.frame = label.offsetBy(dx: -frame.minX, dy: -frame.minY)
    layer.addSublayer(plate)
    mark?.orderOut(nil)
    mark = panel
    markedMenus = menus
    panel.orderFrontRegardless()
    DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self, weak panel] in
      guard let self, let panel, self.mark === panel else { return }
      panel.orderOut(nil)
      self.mark = nil
    }
    return panel.isVisible
  }

  func applicationDidFinishLaunching(_ n: Notification) {
    signal(SIGPIPE, SIG_IGN)
    let frame = desktopFrame()
    panel = layerPanel(frame)
    stage = Stage(frame: NSRect(origin: .zero, size: frame.size))
    panel.contentView = stage
    fitScreens()
    panel.orderFrontRegardless()

    monitor = NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { [weak self] e in
      guard let self, e.keyCode == 53 else { return }
      if !self.running && (self.stage.hasSketches || self.mark != nil) {
        self.clearDrawings(broadcast: false)
        return
      }
      if self.stoppable && Date().timeIntervalSince(self.lastEscape) < 0.8 {
        print("stop")
        fflush(stdout)
        self.lastEscape = .distantPast
        return
      }
      self.lastEscape = Date()
    }
    DistributedNotificationCenter.default().addObserver(
      self, selector: #selector(clearNotified), name: clearNote, object: nil, suspensionBehavior: .deliverImmediately)

    if persistent {
      // A brief grace lets an early "home" event pick the first spot.
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
        guard let self, !self.inputClosed, !self.stage.coming else { return }
        self.stage.show()
      }
    }

    Thread.detachNewThread { [weak self] in
      while let line = readLine(strippingNewline: true) {
        guard let data = line.data(using: .utf8),
          let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { continue }
        DispatchQueue.main.async { self?.handle(obj) }
      }
      DispatchQueue.main.async { self?.inputDidClose() }
    }
  }

  func fitScreens() {
    let frame = desktopFrame()
    panel.setFrame(frame, display: false)
    stage.frame = NSRect(origin: .zero, size: frame.size)
    stage.fit(frame)
    for view in workers.values { view.frame = stage.bounds; view.fit(frame) }
  }

  func applicationDidChangeScreenParameters(_ notification: Notification) {
    fitScreens()
  }

  func handle(_ e: [String: Any]) {
    let ev = e["ev"] as? String ?? ""
    if ev == "workers" { roster(e["jobs"] as? [[String:Any]] ?? []); return }
    let stage: Stage = (e["worker"] as? String).flatMap { workers[$0] } ?? self.stage
    if let w = screenRect(e["window"]) { stage.windowRect = w }
    let state = (e["state"] as? String).flatMap(Mood.init(rawValue:))
    let starts = ["status", "step", "aim", "click", "at"].contains(ev)
      || (ev == "state" && state != nil && ![.idle, .done, .error].contains(state!))
    if starts { taskActive = true }
    if ["aim","click","at","step","end","home"].contains(ev) {
      let name = e["task"] as? String
      stage.pointer.taskName.string = name
      stage.pointer.taskName.isHidden = name == nil
    }
    if persistent {
      if ev != "end" && ev != "home" && ev != "leave" && inputClosed == false { stage.show() }
      if starts { ended = false }
    } else if !["end", "clear", "home"].contains(ev) && (!ended || starts || ev == "say") {
      ended = false
      stage.show()
    }
    // Whatever live control held is let go of by then.
    if ["aim", "click", "home", "end"].contains(ev) || (ev == "state" && !starts) { stage.pointer.hold(false) }
    switch ev {
    case "home":
      guard let p = screenPoint(e["at"]) else { break }
      if let nest = screenPoint(e["from"]), !reduceMotion, !stage.placed { stage.comeOut(of: nest, to: p, after: e["after"] as? Double ?? 0) } else { stage.setHome(p) }
    case "leave":
      if let p = screenPoint(e["to"]), !reduceMotion { stage.goIn(to: p) }
    case "state":
      if let state { stage.setMood(state); if state == .idle { taskActive = false; ended = true } }
    case "status":
      // While live control plays, the model thinks beside it: the badge does not go back and forth.
      if ![.approval, .asking].contains(stage.pointer.badge.mood), CACurrentMediaTime() - stage.followed > 0.5 { stage.setMood(.thinking) }
    case "at":
      if ![.approval, .asking, .working].contains(stage.pointer.badge.mood) { stage.setMood(.working) }
      if let x = e["x"] as? Double, let y = e["y"] as? Double { stage.follow(to: flip(x, y), down: e["down"] as? Bool == true) }
    case "step":
      switch e["state"] as? String {
      case "ask": stage.setMood(.approval)
      case "run" where [.approval, .asking].contains(stage.pointer.badge.mood): stage.setMood(.working)
      default: break
      }
    case "aim":
      stage.sampleLayer.sublayers?.forEach { $0.removeFromSuperlayer() }
      stage.setMood(.working)
      if let r = screenRect(e["rect"]) { stage.fly(to: CGPoint(x: r.midX, y: r.midY), lands: until(e["land"])) }
    case "click":
      stage.sampleLayer.sublayers?.forEach { $0.removeFromSuperlayer() }
      stage.setMood(.working)
      if let r = screenRect(e["rect"]) {
        stage.click(at: CGPoint(x: r.midX, y: r.midY), down: until(e["down"]), up: until(e["up"]))
      } else if let p = screenPoint(e["at"]) {
        stage.click(at: p)
      }
    case "badges":
      let rects = (e["rects"] as? [Any] ?? []).compactMap { screenRect($0) }
      badgesUntil = rects.isEmpty ? .distantPast : Date().addingTimeInterval(20)
      stage.badges(rects)
    case "draw":
      var drew = false, located = false
      let count = stage.sketches.sublayers?.count ?? 0
      for shape in e["shapes"] as? [[String: Any]] ?? [] {
        if shape["locate"] as? Bool == true { located = locate(shape) || located } else { stage.draw([shape]); drew = true }
      }
      if let receipt = e["receipt"] as? String, located || (stage.sketches.sublayers?.count ?? 0) > count {
        print("marked " + receipt)
        fflush(stdout)
      }
      if drew {
        if let w = e["window"] as? [Double], w.count == 4 { sketchWindow = w }
        watchSketchWindow()
      }
    case "look":
      lookStyle = LookStyle.from(e)
      stage.pointer.applyLook()
      if e["sample"] as? Bool == true && !taskActive {
        sampleToken += 1
        let token = sampleToken
        stage.show()
        let screen = NSScreen.screens.first?.frame ?? CGRect(x: 0, y: 0, width: 1280, height: 800)
        let center = CGPoint(x: screen.midX, y: screen.midY)
        let start = CGPoint(x: center.x - 110, y: center.y - 24)
        stage.sampleLayer.sublayers?.forEach { $0.removeFromSuperlayer() }
        quiet { stage.place(start) }
        stage.fly(to: center, lands: nil)
        let ring = CGPath(ellipseIn: CGRect(x: center.x - 22, y: center.y - 22, width: 44, height: 44), transform: nil)
        stage.sampleLayer.addSublayer(stage.stroke(ring, inkDefault, 4))
        stage.sampleLayer.addSublayer(stage.note("Openfall", color: inkDefault, bottomLeft: CGPoint(x: center.x + 28, y: center.y - 12)))
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.2) { [weak self] in
          guard let self, self.sampleToken == token else { return }
          self.stage.sampleLayer.sublayers?.forEach { $0.removeFromSuperlayer() }
          if !self.taskActive, let home = self.stage.home { self.stage.fly(to: home, lands: nil) }
        }
      }
    case "clear":
      clearDrawings(broadcast: true)
    case "end":
      ended = true
      taskActive = false
      let text = (e["text"] as? String ?? "").trimmingCharacters(in: .whitespaces)
      let failed = text.hasPrefix("Stopped") || text.hasPrefix("Error")
      if stage.visible { stage.setMood(failed ? .error : .done) } else { stage.setMood(.idle) }
      if !persistent { stage.hide(after: 1.6) }
    default:
      break  // say: text is shown in the command bar, not here.
    }
  }

  func inputDidClose() {
    if persistent { stage.clearSketches() }
    inputClosed = true
    taskActive = false
    stage.pointer.hold(false)
    let wait = max(mark == nil ? 1.5 : 6, badgesUntil.timeIntervalSinceNow)
    if !stage.leaving { stage.hide(after: ended ? 1.2 : 0) }
    DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in
      guard let self else { return }
      if self.stage.hasSketches {
        // Keep the drawings up until Escape, a clear, or ten minutes.
        DispatchQueue.main.asyncAfter(deadline: .now() + 600) { NSApp.terminate(nil) }
      } else {
        self.quit()
      }
    }
  }

  func watchSketchWindow() {
    sketchWatch?.invalidate()
    guard sketchWindow != nil else { return }
    sketchWatch = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] _ in
      guard let self, self.stage.hasSketches, let w = self.sketchWindow else {
        self?.sketchWatch?.invalidate()
        self?.sketchWatch = nil
        return
      }
      let opts: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
      guard let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] else { return }
      let stillThere = list.contains { info in
        guard (info[kCGWindowLayer as String] as? Int ?? 1) == 0,
              let b = info[kCGWindowBounds as String] as? [String: Any],
              let x = b["X"] as? Double, let y = b["Y"] as? Double,
              let bw = b["Width"] as? Double, let bh = b["Height"] as? Double else { return false }
        return abs(x - w[0]) <= 4 && abs(y - w[1]) <= 4 && abs(bw - w[2]) <= 4 && abs(bh - w[3]) <= 4
      }
      if !stillThere { self.clearDrawings(broadcast: false) }
    }
    sketchWatch?.tolerance = 0.25
  }

  func clearDrawings(broadcast: Bool) {
    sketchWatch?.invalidate()
    sketchWatch = nil
    sketchWindow = nil
    mark?.orderOut(nil)
    mark = nil
    stage.clearSketches()
    if broadcast {
      DistributedNotificationCenter.default().postNotificationName(clearNote, object: nil, userInfo: nil, deliverImmediately: true)
    }
    if inputClosed {
      DispatchQueue.main.asyncAfter(deadline: .now() + max(0, badgesUntil.timeIntervalSinceNow)) { [weak self] in
        if self?.stage.hasSketches == false { self?.quit() }
      }
    }
  }

  @objc func clearNotified(_ n: Notification) {
    DispatchQueue.main.async { self.clearDrawings(broadcast: false) }
  }

  func quit() {
    mark?.orderOut(nil)
    mark = nil
    stage.badges([])
    stage.hide(after: 0)
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) { NSApp.terminate(nil) }
  }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let delegate = Overlay()
app.delegate = delegate
app.run()
