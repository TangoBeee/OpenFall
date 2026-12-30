import AppKit
import QuartzCore

/// The first start, in four steps: on the left what there is to do, on the right a picture of it. Later only the
/// one with the permissions comes back, when macOS has forgotten them.
enum Step: Int, CaseIterable { case hello, access, brain, trial }

private func ivory(_ alpha: CGFloat) -> NSColor { .ivory.withAlphaComponent(alpha) }
/// The window is light or dark like the Mac, and stays so while it is open.
private var dim = false
private func ink(_ alpha: CGFloat = 1) -> NSColor { (dim ? NSColor.ivory : NSColor(srgbRed: 0.09, green: 0.09, blue: 0.1, alpha: 1)).withAlphaComponent(alpha) }
private var paper: NSColor { dim ? NSColor(srgbRed: 0.115, green: 0.115, blue: 0.12, alpha: 1) : .white }
private var grass: NSColor { dim ? .leaf : NSColor(srgbRed: 0.1, green: 0.55, blue: 0.27, alpha: 1) }
private let easy = CAMediaTimingFunction(controlPoints: 0.2, 0.8, 0.2, 1)

// MARK: - What the pages are made of

/// Words of a page. `wide` is where they turn into a second line.
private func words(_ text: String, _ size: CGFloat, _ weight: NSFont.Weight = .regular, _ alpha: CGFloat = 1, wide: CGFloat, center: Bool = false) -> NSTextField {
  let field = NSTextField(wrappingLabelWithString: text), style = NSMutableParagraphStyle()
  (style.lineSpacing, style.alignment) = (size < 20 ? 2 : 0, center ? .center : .left)
  // Large letters stand too far apart, small ones too close.
  field.attributedStringValue = NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: ink(alpha), .paragraphStyle: style, .kern: size > 20 ? -0.4 : size < 12 ? 0.1 : 0])
  field.isSelectable = false
  field.frame.size = NSSize(width: wide, height: ceil(field.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: wide, height: 1000)).height))
  return field
}
private func symbol(_ name: String, _ size: CGFloat, _ colour: NSColor, _ weight: NSFont.Weight = .medium) -> NSImage? {
  NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: size, weight: weight).applying(.init(paletteColors: [colour])))
}

/// What can be pressed in this window. It lights up under the pointer, gives way while it is held down, and acts
/// when it is let go: who pressed by mistake can still move away from it.
class Plate: Control {
  private let radius: CGFloat, small: CGFloat
  /// Its ground, and that with the pointer on it.
  var ground: (rest: CGFloat, over: CGFloat) = (0, 0) { didSet { paint() } }
  private var over = false, down = false

  init(_ size: NSSize, _ radius: CGFloat, gives small: CGFloat = 0.985) {
    (self.radius, self.small) = (radius, small)
    super.init(frame: NSRect(origin: .zero, size: size))
    (isBordered, title, wantsLayer) = (false, "", true)
    setButtonType(.momentaryChange)
    layer?.cornerRadius = radius
    layer?.cornerCurve = .continuous
    addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseEnteredAndExited], owner: self))
  }
  required init?(coder: NSCoder) { nil }
  // A button counts from its top; these are built like the rest, from below.
  override var isFlipped: Bool { false }
  /// Pictures and words in it are only to be seen: the press is for all of it.
  override func hitTest(_ point: NSPoint) -> NSView? { super.hitTest(point) == nil ? nil : self }
  /// What cannot be pressed just now is dim.
  override var isEnabled: Bool { didSet { layer?.opacity = isEnabled ? 1 : 0.45 } }
  // For who goes through a window with the keyboard.
  override var focusRingMaskBounds: NSRect { bounds }
  override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: radius, yRadius: radius).fill() }

  private func paint() { layer?.backgroundColor = ink(over ? ground.over : ground.rest).cgColor }
  override func mouseEntered(with event: NSEvent) { over = true; paint() }
  override func mouseExited(with event: NSEvent) { over = false; paint() }
  override func mouseDown(with event: NSEvent) { give(true); super.mouseDown(with: event); give(false) }
  override func sendAction(_ action: Selector?, to target: Any?) -> Bool { give(false); return super.sendAction(action, to: target) }
  private func give(_ to: Bool) {
    guard to != down, isEnabled else { return }
    down = to
    guard !Island.still() else { return }
    let middle = CGPoint(x: 0.5, y: 0.5), held = NSValue(caTransform3D: Spring.shrunk(bounds.size, to: middle, by: small))
    if to { layer?.stay(Spring.move("transform", NSValue(caTransform3D: CATransform3DIdentity), held, 0.1), as: "give") } else { layer?.add(Spring.grow(bounds.size, from: middle, by: small), forKey: "give") }
  }
}

/// A button with a word on it: the one that goes on, another one, or no more than the word.
final class Key: Plate {
  enum Look { case main, soft, plain }
  private(set) var look = Look.plain

  init(_ name: String, _ look: Look, _ target: AnyObject?, _ action: Selector?) {
    super.init(.zero, 10, gives: 0.96)
    (self.target, self.action) = (target, action)
    say(name, look)
  }
  required init?(coder: NSCoder) { nil }

  func say(_ name: String, _ to: Look? = nil) {
    look = to ?? look
    attributedTitle = NSAttributedString(string: name, attributes: [.font: NSFont.systemFont(ofSize: 13, weight: look == .main ? .semibold : .medium), .foregroundColor: look == .main ? paper : ink(look == .plain ? 0.6 : 0.95)])
    setAccessibilityLabel(name)
    ground = switch look { case .main: (0.94, 1); case .soft: (0.11, 0.18); case .plain: (0, 0.08) }
  }
  /// As wide as its words, with some room on both sides.
  func fit(_ height: CGFloat, least: CGFloat = 0) { frame.size = NSSize(width: max(least, ceil(attributedTitle.size().width) + 30), height: height) }
}

/// A green tick in a circle, drawn when something goes on.
final class Tick: CALayer {
  private let line = CAShapeLayer()
  init(_ side: CGFloat) {
    super.init()
    bounds = CGRect(x: 0, y: 0, width: side, height: side)
    cornerRadius = side / 2
    backgroundColor = grass.withAlphaComponent(0.18).cgColor
    let path = CGMutablePath(), k = side / 24
    path.addLines(between: [CGPoint(x: 7 * k, y: 12.2 * k), CGPoint(x: 10.6 * k, y: 8.6 * k), CGPoint(x: 17 * k, y: 15.8 * k)])
    (line.path, line.fillColor, line.strokeColor, line.lineWidth, line.lineCap, line.lineJoin) = (path, nil, grass.cgColor, 2.1 * k, .round, .round)
    line.contentsScale = 2
    addSublayer(line)
  }
  override init(layer: Any) { super.init(layer: layer) }
  required init?(coder: NSCoder) { nil }
  func draw() {
    guard !Island.still() else { return }
    line.go("strokeEnd", 0, 1, 0.3, after: 0.08, .easeInEaseOut)
    play(Spring.move("transform.scale", 0.5, 1, 0.3), as: "pop")
    go("opacity", 0, 1, 0.12)
  }
}

/// One row of a list: a picture, a name, and why.
class Row: Plate {
  static let height: CGFloat = 50
  let name: String
  init(_ icon: String, _ name: String, _ why: String, _ width: CGFloat, room: CGFloat = 100) {
    self.name = name
    super.init(NSSize(width: width, height: Self.height), 14)
    let picture = NSImageView(frame: NSRect(x: 14, y: (Self.height - 24) / 2, width: 26, height: 24))
    picture.image = symbol(icon, 16, ink(0.9))
    let head = words(name, 13.5, .semibold, wide: width - 52 - room), tail = words(why, 12, .regular, 0.58, wide: width - 52 - room)
    head.frame.origin = NSPoint(x: 52, y: Self.height / 2 - 0.5)
    tail.frame.origin = NSPoint(x: 52, y: Self.height / 2 - 1 - tail.frame.height)
    for view in [picture, head, tail] { addSubview(view) }
    setAccessibilityLabel(name)
    setAccessibilityHelp(why)
  }
  required init?(coder: NSCoder) { nil }
}

/// A permission: a button until it is on, and then a tick.
final class Permit: Row {
  let key: String, allow: Key
  private let tick = Tick(22)
  private(set) var on: Bool?
  init(_ key: String, _ icon: String, _ name: String, _ why: String, _ width: CGFloat, _ target: AnyObject, _ action: Selector) {
    self.key = key
    allow = Key("Allow", .soft, target, action)
    super.init(icon, name, why, width)
    allow.identifier = NSUserInterfaceItemIdentifier(key)
    allow.fit(28, least: 72)
    allow.frame.origin = NSPoint(x: width - 14 - allow.frame.width, y: (Self.height - 28) / 2)
    allow.setAccessibilityLabel("Allow " + name)
    addSubview(allow)
    CALayer.quiet { tick.position = CGPoint(x: width - 14 - 36, y: Self.height / 2); tick.isHidden = true; layer?.addSublayer(tick) }
    // Only its button does something.
    refusesFirstResponder = true
    setAccessibilityRole(.group)
  }
  required init?(coder: NSCoder) { nil }
  override func hitTest(_ point: NSPoint) -> NSView? { allow.hitTest(convert(point, from: superview)) }
  /// Says whether that is news.
  func set(_ granted: Bool) -> Bool {
    guard on != granted else { return false }
    let first = on == nil
    on = granted
    allow.isHidden = granted
    CALayer.quiet { tick.isHidden = !granted }
    if granted, !first { tick.draw() }
    setAccessibilityLabel(name + (granted ? ", allowed" : ", not allowed yet"))
    return true
  }
}

/// One of several, of which one is taken. One that is not ready yet only says how it would be.
final class Choice: Row {
  let id: String
  private let ring = CALayer(), dot = CALayer()
  private(set) var on = false
  init(_ id: String, _ icon: String, _ name: String, _ why: String, _ width: CGFloat, ready: Bool = true, opens: Bool = false, _ target: AnyObject, _ action: Selector) {
    self.id = id
    super.init(icon, name, why, width, room: 52)
    (self.target, self.action, isEnabled) = (target, action, ready || opens)
    setAccessibilityRole(ready ? .radioButton : .button)
    if ready || opens { ground = (0, 0.05) }
    // One that only opens a sign-in has no ring: it cannot be picked yet.
    guard ready else { return }
    CALayer.quiet {
      for (layer, side) in [(ring, 18), (dot, 8)] as [(CALayer, CGFloat)] {
        (layer.bounds, layer.cornerRadius) = (CGRect(x: 0, y: 0, width: side, height: side), side / 2)
        layer.position = CGPoint(x: width - 27, y: Self.height / 2)
        self.layer?.addSublayer(layer)
      }
      ring.borderWidth = 1.5
      dot.backgroundColor = paper.cgColor
      show()
    }
  }
  required init?(coder: NSCoder) { nil }
  func set(_ to: Bool) {
    guard on != to else { return }
    on = to
    show()
    if to, !Island.still() { dot.add(Spring.move("transform.scale", 0.2, 1, 0.25), forKey: "pop") }
  }
  private func show() {
    (ring.backgroundColor, ring.borderColor) = (on ? ink().cgColor : nil, ink(on ? 1 : 0.35).cgColor)
    dot.opacity = on ? 1 : 0
    setAccessibilityValue(on)
  }
}

/// A request to try: it goes to the island with one click, and gets a tick when it is done.
final class Trial: Plate {
  let request: String
  private let tick = Tick(20), arrow = NSImageView()
  private(set) var went = false
  init(_ icon: String, _ request: String, _ width: CGFloat, _ target: AnyObject, _ action: Selector) {
    self.request = request
    super.init(NSSize(width: width, height: 42), 12)
    (self.target, self.action, ground) = (target, action, (0.07, 0.13))
    let picture = NSImageView(frame: NSRect(x: 13, y: 10, width: 24, height: 22)), text = words(request, 13.5, .medium, wide: width - 96)
    picture.image = symbol(icon, 14, ink(0.8))
    text.frame.origin = NSPoint(x: 48, y: (42 - text.frame.height) / 2)
    arrow.frame = NSRect(x: width - 38, y: 11, width: 24, height: 20)
    arrow.image = symbol("return", 11, ink(0.45), .semibold)
    for view in [picture, text, arrow] { addSubview(view) }
    CALayer.quiet { tick.position = CGPoint(x: width - 26, y: 21); tick.isHidden = true; layer?.addSublayer(tick) }
    setAccessibilityLabel("Try: " + request)
  }
  required init?(coder: NSCoder) { nil }
  func done() {
    (went, arrow.isHidden) = (true, true)
    CALayer.quiet { tick.isHidden = false }
    tick.draw()
  }
}

/// Where one is: the dot of this step is a longer one.
final class Dots: NSView {
  private let dots: [CALayer]
  init(_ count: Int) {
    dots = (0..<count).map { _ in CALayer() }
    super.init(frame: NSRect(x: 0, y: 0, width: CGFloat(count) * 14 + 14, height: 6))
    wantsLayer = true
    for dot in dots { dot.cornerRadius = 3; layer?.addSublayer(dot) }
    CALayer.quiet { at(0) }
    setAccessibilityElement(true)
    setAccessibilityRole(.staticText)
  }
  required init?(coder: NSCoder) { nil }
  func at(_ step: Int) {
    CATransaction.begin()
    if CATransaction.disableActions() == false { CATransaction.setAnimationDuration(Island.still() ? 0 : 0.28); CATransaction.setAnimationTimingFunction(easy) }
    var x: CGFloat = 0
    for (i, dot) in dots.enumerated() {
      let wide: CGFloat = i == step ? 20 : 6
      dot.frame = CGRect(x: x, y: 0, width: wide, height: 6)
      dot.backgroundColor = ink(i == step ? 1 : 0.24).cgColor
      x += wide + 8
    }
    CATransaction.commit()
    setAccessibilityLabel("Step \(step + 1) of \(dots.count)")
  }
}

// MARK: - The pictures on the right

/// What the picture shows.
enum Scene: Equatable { case job, permit(String, on: Bool), brain(String?), keys(String?) }

/// A picture that moves and repeats: a job being done, the switch to turn on, where a request goes, the keys to press.
/// Every layer has its own tracks, all of one length. Core Animation plays them; no timer runs, nothing is recorded.
final class Demo: NSView {
  static let size = NSSize(width: 428, height: 536)
  let scene: Scene
  private let long: Double
  /// Who wants no movement sees how it ends.
  private let end: Double
  private let since = CACurrentMediaTime()
  private let still = Island.still()

  /// From the first value to the next ones: when each change begins, how long it takes, and where it goes.
  private func play(_ layer: CALayer, _ path: String, _ first: Any, _ moves: [(at: Double, takes: Double, to: Any)], _ pace: CAMediaTimingFunction = easy) {
    if still { CALayer.quiet { layer.setValue(moves.last { $0.at <= end }?.to ?? first, forKeyPath: path) }; return }
    var (values, times, was) = ([first], [0.0], first)
    for move in moves { values += [was, move.to]; times += [move.at, move.at + move.takes]; was = move.to }
    let way = CAKeyframeAnimation(keyPath: path)
    (way.values, way.keyTimes) = (values + [was], (times + [long]).map { NSNumber(value: $0 / long) })
    way.timingFunctions = Array(repeating: pace, count: values.count)
    (way.duration, way.repeatCount, way.beginTime) = (long, .infinity, since)
    layer.add(way, forKey: path)
  }
  /// It is there from one moment to another.
  private func shows(_ layer: CALayer, _ from: Double, _ to: Double, _ takes: Double = 0.16) { play(layer, "opacity", 0, [(from, takes, 1), (to, takes, 0)]) }

  private func text(_ string: String, _ size: CGFloat, _ colour: NSColor, _ weight: NSFont.Weight = .medium) -> CATextLayer {
    let layer = CATextLayer(), words = NSAttributedString(string: string, attributes: [.font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: colour])
    (layer.string, layer.contentsScale, layer.anchorPoint) = (words, 2, CGPoint(x: 0, y: 0.5))
    layer.bounds = CGRect(origin: .zero, size: CGSize(width: ceil(words.size().width) + 2, height: ceil(words.size().height)))
    return layer
  }
  /// The words come letter by letter.
  private func types(_ words: CATextLayer, _ from: Double, _ seconds: Double) {
    guard !still, let all = words.string as? NSAttributedString else { return }
    let mask = CALayer(), count = all.length
    (mask.backgroundColor, mask.anchorPoint, mask.bounds) = (.black, .zero, words.bounds)
    words.mask = mask
    let way = CAKeyframeAnimation(keyPath: "bounds.size.width"), start = from / long, each = seconds / long / Double(count)
    // One value for each stretch between two times.
    way.values = [0] + (1...count).map { $0 == count ? words.bounds.width : all.attributedSubstring(from: NSRange(location: 0, length: $0)).size().width }
    way.keyTimes = ([0] + (0..<count).map { start + Double($0) * each } + [1]).map { NSNumber(value: $0) }
    way.calculationMode = .discrete
    (way.duration, way.repeatCount, way.beginTime) = (long, .infinity, since)
    mask.add(way, forKey: "types")
  }
  private func box(_ rect: CGRect, _ colour: NSColor, _ radius: CGFloat, in parent: CALayer) -> CALayer {
    let layer = CALayer()
    (layer.frame, layer.backgroundColor, layer.cornerRadius, layer.cornerCurve) = (rect, colour.cgColor, radius, .continuous)
    parent.addSublayer(layer)
    return layer
  }

  init(_ scene: Scene) {
    self.scene = scene
    (long, end) = switch scene { case .job: (10.5, 7.4); case .permit: (4, 2.6); case .brain: (2.4, 1.2); case .keys: (3.2, 0.2) }
    super.init(frame: NSRect(origin: .zero, size: Self.size))
    wantsLayer = true
    layer?.masksToBounds = true
    layer?.cornerRadius = 14
    layer?.cornerCurve = .continuous
    layer?.backgroundColor = (dim ? NSColor(srgbRed: 0.18, green: 0.18, blue: 0.19, alpha: 1) : NSColor(srgbRed: 0.925, green: 0.932, blue: 0.945, alpha: 1)).cgColor
    setAccessibilityElement(true)
    setAccessibilityRole(.image)
    CALayer.quiet {
      switch scene {
      case .job: job(in: layer!)
      case let .permit(name, on): permit(in: layer!, name, on)
      case let .brain(name): brain(in: layer!, name)
      case let .keys(first): keys(in: layer!, first)
      }
    }
  }
  required init?(coder: NSCoder) { nil }

  /// Words under a picture.
  private func caption(_ text: String, top: CGFloat) {
    let field = words(text, 14, .regular, 0.72, wide: 300, center: true)
    field.frame.origin = NSPoint(x: (frame.width - 300) / 2, y: top - field.frame.height)
    addSubview(field)
  }
  private func shadow(_ layer: CALayer) { (layer.shadowColor, layer.shadowOpacity, layer.shadowRadius, layer.shadowOffset) = (.black, dim ? 0.4 : 0.14, 14, CGSize(width: 0, height: -5)) }
  private func lights(on window: CALayer) {
    for (i, colour) in [NSColor.systemRed, .systemYellow, .systemGreen].enumerated() { _ = box(CGRect(x: 13 + CGFloat(i) * 14, y: window.bounds.height - 21, width: 8, height: 8), colour.withAlphaComponent(0.85), 4, in: window) }
  }

  /// Three receipts become a sheet, with their sum.
  private func job(in scene: CALayer) {
    setAccessibilityLabel("Openfall is asked to put three receipts in a sheet, and does it while you watch")
    let all = CALayer(), w = frame.width, h = frame.height, dark = NSColor(white: 0.13, alpha: 1), grey = NSColor(white: 0.45, alpha: 1), blue = NSColor(srgbRed: 0.2, green: 0.45, blue: 0.95, alpha: 1)
    all.frame = CGRect(origin: .zero, size: frame.size)
    scene.addSublayer(all)
    // All that moves goes together before it begins again.
    play(all, "opacity", 0, [(0.05, 0.2, 1), (long - 0.55, 0.35, 0)])
    let bills = [("Taxi", "$18.40"), ("Hotel", "$214.00"), ("Lunch", "$23.15")], picks = [3.7, 4.4, 5.1]
    let sheet = box(CGRect(x: 34, y: 36, width: w - 68, height: 206), .white, 12, in: all)
    shadow(sheet)
    lights(on: sheet)
    let title = text("Trip costs", 12, dark, .semibold)
    title.position = CGPoint(x: (sheet.bounds.width - title.bounds.width) / 2, y: 189)
    sheet.addSublayer(title)
    func cell(_ words: String, _ row: Int, right: Bool, _ colour: NSColor, _ weight: NSFont.Weight, from: Double?) {
      let cell = text(words, 12.5, colour, weight), y = 158 - CGFloat(row) * 30
      cell.position = CGPoint(x: right ? sheet.bounds.width - 18 - cell.bounds.width : 18, y: y)
      sheet.addSublayer(cell)
      if let from { play(cell, "opacity", 0, [(from, 0.12, 1)]) }
    }
    for row in 0..<5 { _ = box(CGRect(x: 0, y: 173 - CGFloat(row) * 30, width: sheet.bounds.width, height: 1), NSColor(white: 0, alpha: 0.08), 0, in: sheet) }
    cell("Item", 0, right: false, grey, .medium, from: nil)
    cell("Amount", 0, right: true, grey, .medium, from: nil)
    var stops: [(at: Double, takes: Double, to: CGPoint)] = [(0.95, 0.5, CGPoint(x: w / 2 + 160, y: h - 62))]
    for (i, bill) in bills.enumerated() {
      let slip = box(CGRect(x: 34 + CGFloat(i) * 124, y: 278, width: 112, height: 138), .white, 6, in: all), ring = box(slip.bounds.insetBy(dx: -3, dy: -3), .clear, 9, in: slip)
      shadow(slip)
      (slip.shadowRadius, slip.shadowOffset) = (4, CGSize(width: 0, height: -2))
      (ring.borderColor, ring.borderWidth) = (blue.cgColor, 2)
      shows(ring, picks[i], long, 0.08)
      for (words, y, colour, weight) in [(bill.0, 116, dark, .semibold), (bill.1, 20, dark, .semibold)] as [(String, CGFloat, NSColor, NSFont.Weight)] {
        let line = text(words, 12.5, colour, weight)
        line.position = CGPoint(x: 12, y: y)
        slip.addSublayer(line)
      }
      for (j, wide) in [76, 52, 64].enumerated() { _ = box(CGRect(x: 12, y: 88 - CGFloat(j) * 14, width: CGFloat(wide), height: 4), NSColor(white: 0, alpha: 0.1), 2, in: slip) }
      stops.append((picks[i] - 0.42, 0.36, CGPoint(x: 34 + CGFloat(i) * 124 + 70, y: 332)))
      cell(bill.0, i + 1, right: false, dark, .regular, from: picks[i] + 0.1)
      cell(bill.1, i + 1, right: true, dark, .regular, from: picks[i] + 0.16)
    }
    stops.append((5.35, 0.36, CGPoint(x: w - 128, y: 70)))
    cell("Total", 4, right: false, dark, .semibold, from: 5.8)
    cell("$255.55", 4, right: true, dark, .semibold, from: 5.85)
    reply(in: all, CGPoint(x: w / 2, y: h - 88))
    island(in: all, CGPoint(x: w / 2, y: h - 44))
    pointer(in: all, stops, from: CGPoint(x: w / 2 + 20, y: h - 44), clicks: picks + [5.75])
  }

  /// The list in System Settings, and the switch in it that belongs to Openfall.
  private func permit(in scene: CALayer, _ name: String, _ on: Bool) {
    // Newer systems call the same list by a longer name.
    let long = name == "Screen Recording" && ProcessInfo.processInfo.isOperatingSystemAtLeast(.init(majorVersion: 15, minorVersion: 0, patchVersion: 0)) ? "Screen & System Audio Recording" : name
    setAccessibilityLabel(on ? "Openfall is switched on in System Settings" : "In System Settings, under \(long), the switch beside Openfall is turned on")
    let window = box(CGRect(x: 44, y: 206, width: frame.width - 88, height: 196), dim ? NSColor(white: 0.12, alpha: 1) : .white, 12, in: scene), wide = window.bounds.width
    shadow(window)
    lights(on: window)
    let title = text(long, 13, ink(), .semibold), list = box(CGRect(x: 16, y: 18, width: wide - 32, height: 112), ink(0.05), 9, in: window)
    title.position = CGPoint(x: 18, y: 150)
    window.addSublayer(title)
    _ = box(CGRect(x: 12, y: 56, width: list.bounds.width - 12, height: 1), ink(0.09), 0, in: list)
    // Another app, which is nobody's.
    _ = box(CGRect(x: 12, y: 15, width: 26, height: 26), ink(0.13), 7, in: list)
    _ = box(CGRect(x: 48, y: 25, width: 78, height: 6), ink(0.13), 3, in: list)
    _ = box(CGRect(x: list.bounds.width - 46, y: 18, width: 34, height: 20), ink(0.1), 10, in: list)
    let tile = box(CGRect(x: 12, y: 71, width: 26, height: 26), .night, 7, in: list), bird = Bird(17), own = text("Openfall", 13, ink(), .medium)
    bird.position = CGPoint(x: 13, y: 13)
    tile.addSublayer(bird)
    own.position = CGPoint(x: 48, y: 84)
    list.addSublayer(own)
    let off = ink(0.2).cgColor, blue = NSColor.controlAccentColor.usingColorSpace(.sRGB)!.cgColor
    let track = box(CGRect(x: list.bounds.width - 46, y: 74, width: 34, height: 20), .clear, 10, in: list), knob = box(CGRect(x: 2, y: 2, width: 16, height: 16), .white, 8, in: track)
    track.backgroundColor = on ? blue : off
    if on { knob.position.x = 24 } else {
      play(track, "backgroundColor", off, [(1.35, 0.15, blue), (self.long - 0.3, 0.15, off)])
      play(knob, "position.x", 10, [(1.35, 0.2, 24), (self.long - 0.3, 0.15, 10)])
      let spot = CGPoint(x: 44 + 16 + list.bounds.width - 27, y: 206 + 18 + 82)
      pointer(in: scene, [(0.35, 0.7, spot)], from: CGPoint(x: 250, y: 236), clicks: [1.3])
    }
    caption(on ? "Both are on. Thank you!" : "Press Allow, then turn on Openfall\nin the list that opens.", top: 172)
  }

  /// From this Mac to the AI that was picked, or nowhere.
  private func brain(in scene: CALayer, _ name: String?) {
    let w = frame.width, said = name.map { "What you ask, and what I see for it,\ngoes to \($0).\n" + ($0 == "your plan’s AI" ? "I keep none of it." : "I have no servers, and I collect nothing.") } ?? "It thinks on this Mac.\nNothing you ask leaves it."
    setAccessibilityLabel(said)
    func place(_ y: CGFloat, _ icon: String, _ words: String) {
      let tile = box(CGRect(x: w / 2 - 110, y: y - 28, width: 220, height: 56), dim ? NSColor(white: 0.12, alpha: 1) : .white, 12, in: scene), glyph = CALayer(), label = text(words, 14, ink(), .semibold)
      shadow(tile)
      glyph.frame = CGRect(x: 18, y: 16, width: 26, height: 24)
      (glyph.contents, glyph.contentsGravity) = (symbol(icon, 18, ink(0.85))?.layerContents(forContentsScale: 2), .resizeAspect)
      label.position = CGPoint(x: 56, y: 28)
      for part in [glyph, label] { tile.addSublayer(part) }
    }
    if let name {
      _ = box(CGRect(x: w / 2 - 1, y: 312, width: 2, height: 70), ink(0.18), 1, in: scene)
      // Asked, and answered.
      let dot = box(CGRect(x: w / 2 - 4, y: 378, width: 8, height: 8), NSColor(srgbRed: 0.25, green: 0.5, blue: 1, alpha: 1), 4, in: scene)
      play(dot, "position.y", 382, [(0.1, 0.8, 312), (1.3, 0.8, 382)], CAMediaTimingFunction(name: .easeInEaseOut))
      place(410, "laptopcomputer", "This Mac")
      place(284, "brain", name == "the AI you pick" ? "Your AI" : name == "your plan’s AI" ? "Your plan’s AI" : name)
      caption(said, top: 222)
    } else {
      place(330, "laptopcomputer", "This Mac")
      caption(said, top: 268)
    }
  }

  /// The keys that open it, as they are pressed.
  private func keys(in scene: CALayer, _ first: String?) {
    let w = frame.width
    if let first {
      for (x, wide, sign, name) in [(w / 2 - 158, 92, first, first == "⌥" ? "option" : "control"), (w / 2 - 54, 212, "", "space")] as [(CGFloat, CGFloat, String, String)] {
        // It goes down into its own edge.
        _ = box(CGRect(x: x, y: 262, width: wide, height: 88), dim ? NSColor(white: 0.07, alpha: 1) : NSColor(srgbRed: 0.77, green: 0.785, blue: 0.81, alpha: 1), 14, in: scene)
        let cap = box(CGRect(x: x, y: 268, width: wide, height: 88), dim ? NSColor(white: 0.26, alpha: 1) : .white, 14, in: scene), mark = text(sign, 20, ink(0.85)), word = text(name, 13, ink(0.85))
        mark.position = CGPoint(x: wide - 14 - mark.bounds.width, y: 66)
        word.position = CGPoint(x: sign.isEmpty ? (wide - word.bounds.width) / 2 : 13, y: 20)
        for part in [mark, word] { cap.addSublayer(part) }
        let down = sign.isEmpty ? 0.95 : 0.7
        play(cap, "transform.translation.y", 0, [(down, 0.08, -5), (1.35, 0.14, 0)])
      }
    } else {
      let glyph = CALayer()
      glyph.frame = CGRect(x: w / 2 - 34, y: 276, width: 68, height: 60)
      (glyph.contents, glyph.contentsGravity) = (symbol("menubar.arrow.up.rectangle", 44, ink(0.8), .regular)?.layerContents(forContentsScale: 2), .resizeAspect)
      scene.addSublayer(glyph)
    }
    let said = (first == nil ? "I’m in the menu bar." : "Opens me in any app.") + "\nSay “stop” or press Escape twice to stop me."
    setAccessibilityLabel(said)
    caption(said, top: 232)
  }

  /// The island, smaller than the real one: the bird comes, it opens, is typed into, works, and is done.
  private func island(in all: CALayer, _ middle: CGPoint) {
    let high: CGFloat = 34, pill = CALayer(), asked = text("put these receipts in a sheet", 12.5, .ivory), works = text("Adding…", 12.5, .ivory), wide = ceil(asked.bounds.width) + 84
    /// How wide it is, and when that changes.
    let widths: [(at: Double, takes: Double, to: CGFloat)] = [(0.75, 0.3, 76), (1.35, 0.25, wide), (3.1, 0.25, 136), (6.05, 0.25, 76)]
    (pill.bounds, pill.position, pill.cornerRadius) = (CGRect(x: 0, y: 0, width: high, height: high), middle, high / 2)
    (pill.backgroundColor, pill.borderColor, pill.borderWidth) = (NSColor.night.cgColor, ivory(0.45).cgColor, 1)
    all.addSublayer(pill)
    play(pill, "opacity", 0, [(0.66, 0.1, 1)])
    play(pill, "bounds.size.width", high, widths.map { ($0.at, $0.takes, $0.to) })
    // A light goes round its edge while it works.
    let ring = CALayer(), edge = CALayer(), light = CAGradientLayer()
    for part in [edge, ring] {
      (part.bounds, part.position, part.cornerRadius) = (CGRect(x: 0, y: 0, width: 136, height: high), middle, high / 2)
    }
    ring.position = CGPoint(x: 68, y: high / 2)
    (ring.borderWidth, ring.borderColor) = (1.75, .black)
    edge.mask = ring
    all.addSublayer(edge)
    (light.type, light.bounds, light.startPoint, light.endPoint) = (.radial, CGRect(x: 0, y: 0, width: 96, height: 96), CGPoint(x: 0.5, y: 0.5), CGPoint(x: 1, y: 1))
    light.colors = [1, 0.55, 0].map { ivory($0).cgColor }
    edge.addSublayer(light)
    shows(edge, 3.35, 6.0, 0.15)
    let level = CAMediaTimingFunction(name: .linear)
    play(light, "position.x", 0, [(3.3, 0.6, 136), (4.0, 0.6, 0), (4.7, 0.6, 136), (5.4, 0.6, 0)], level)
    play(light, "position.y", high, [(3.9, 0.1, 0), (4.6, 0.1, high), (5.3, 0.1, 0), (6.0, 0.1, high)], level)

    // Words in the middle, the bird on the left, and what one can press on the right.
    asked.position = CGPoint(x: middle.x - wide / 2 + 34, y: middle.y)
    works.position = CGPoint(x: middle.x - 34, y: middle.y)
    for words in [asked, works] { all.addSublayer(words) }
    shows(asked, 1.5, 3.05, 0.08)
    types(asked, 1.65, 1.15)
    shows(works, 3.3, 6.0, 0.12)
    let bird = Bird(19), mic = CALayer(), stop = CALayer(), left = widths.map { ($0.at, $0.takes, middle.x - $0.to / 2 + 17 as Any) }, right = widths.map { ($0.at, $0.takes, middle.x + $0.to / 2 - 17 as Any) }
    for (knob, name, front, back) in [(mic, "mic.fill", NSColor.ivory, NSColor(white: 0.17, alpha: 1)), (stop, "stop.fill", .night, .ivory)] {
      (knob.bounds, knob.cornerRadius, knob.backgroundColor, knob.position) = (CGRect(x: 0, y: 0, width: 26, height: 26), 13, back.cgColor, middle)
      let glyph = CALayer()
      glyph.frame = CGRect(x: 6, y: 6, width: 14, height: 14)
      (glyph.contents, glyph.contentsGravity) = (symbol(name, 12, front, .semibold)?.layerContents(forContentsScale: 2), .resizeAspect)
      knob.addSublayer(glyph)
      all.addSublayer(knob)
      play(knob, "position.x", middle.x, right)
    }
    play(mic, "opacity", 0, [(0.85, 0.15, 1), (3.1, 0.1, 0), (6.05, 0.15, 1)])
    shows(stop, 3.1, 6.05, 0.1)
    bird.position = middle
    all.addSublayer(bird)
    play(bird, "position.x", middle.x - 250, [(0, 0.7, middle.x)] + left)
    play(bird, "position.y", middle.y - 46, [(0.1, 0.6, middle.y), (6.2, 0.15, middle.y + 7), (8.1, 0.15, middle.y)])
    play(bird, "opacity", 1, [(6.2, 0.12, 0), (8.1, 0.15, 1)])
    if !still { bird.beat(fast: 0...0.8, calm: 3.3...6.1, of: long, since: since) }
    let tick = CAShapeLayer(), path = CGMutablePath()
    path.addLines(between: [CGPoint(x: -5.5, y: 0), CGPoint(x: -1.6, y: -3.9), CGPoint(x: 5.6, y: 4.8)])
    (tick.path, tick.fillColor, tick.strokeColor, tick.lineWidth, tick.lineCap, tick.lineJoin, tick.contentsScale) = (path, nil, NSColor.leaf.cgColor, 2.4, .round, .round, 2)
    tick.position = CGPoint(x: middle.x - 38 + 17, y: middle.y)
    all.addSublayer(tick)
    shows(tick, 6.25, 8.05, 0.1)
    play(tick, "strokeEnd", 0, [(6.28, 0.26, 1)])
  }

  /// What it says when it is done.
  private func reply(in all: CALayer, _ middle: CGPoint) {
    let words = text("Done, $255.55 in total 🧾", 12.5, .ivory), wide = words.bounds.width + 26, bubble = box(CGRect(x: middle.x - wide / 2, y: middle.y - 16, width: wide, height: 32), .night, 11, in: all)
    (bubble.borderColor, bubble.borderWidth) = (ivory(0.9).cgColor, 1.2)
    words.position = CGPoint(x: 13, y: 16)
    bubble.addSublayer(words)
    shows(bubble, 6.5, 9.85, 0.12)
    play(bubble, "transform.scale", 0.86, [(6.5, 0.28, 1)])
  }

  /// Openfall's own pointer: where it goes and when, and when it presses.
  private func pointer(in all: CALayer, _ stops: [(at: Double, takes: Double, to: CGPoint)], from nest: CGPoint, clicks: [Double]) {
    let pointer = CALayer(), arrow = CGMutablePath(), rim = CAShapeLayer(), fill = CAGradientLayer(), shape = CAShapeLayer()
    arrow.addLines(between: [CGPoint(x: 1, y: 21), CGPoint(x: 1, y: 3), CGPoint(x: 6.2, y: 7.2), CGPoint(x: 14.5, y: 7.6)])
    arrow.closeSubpath()
    (pointer.bounds, pointer.anchorPoint) = (CGRect(x: 0, y: 0, width: 18, height: 22), CGPoint(x: 0.05, y: 0.95))
    (rim.path, rim.fillColor, rim.strokeColor, rim.lineWidth, rim.lineJoin, rim.contentsScale) = (arrow, NSColor.white.cgColor, NSColor.white.cgColor, 3.4, .round, 2)
    (rim.shadowColor, rim.shadowOpacity, rim.shadowRadius, rim.shadowOffset) = (.black, 0.4, 3, CGSize(width: 0, height: -1))
    (shape.path, shape.lineJoin, shape.contentsScale) = (arrow, .round, 2)
    (fill.frame, fill.mask, fill.contentsScale) = (pointer.bounds, shape, 2)
    fill.colors = [NSColor(srgbRed: 0.25, green: 0.55, blue: 1, alpha: 1).cgColor, NSColor(srgbRed: 0.60, green: 0.30, blue: 1, alpha: 1).cgColor]
    (fill.startPoint, fill.endPoint) = (CGPoint(x: 0.3, y: 1), CGPoint(x: 0.7, y: 0))
    for (i, at) in clicks.enumerated() {
      let ripple = CALayer(), place = stops[stops.count - clicks.count + i].to
      (ripple.bounds, ripple.cornerRadius, ripple.position) = (CGRect(x: 0, y: 0, width: 44, height: 44), 22, place)
      (ripple.borderColor, ripple.borderWidth) = (NSColor(srgbRed: 0.38, green: 0.45, blue: 1, alpha: 1).cgColor, 2)
      all.addSublayer(ripple)
      play(ripple, "opacity", 0, [(at, 0.02, 0.9), (at + 0.03, 0.4, 0)])
      play(ripple, "transform.scale", 0.2, [(at, 0.45, 1)])
    }
    for part in [rim, fill] { pointer.addSublayer(part) }
    all.addSublayer(pointer)
    play(pointer, "opacity", 0, [(0.95, 0.15, 1)])
    // Not in a straight line: up and down it starts later than to the side.
    play(pointer, "position.x", nest.x, stops.map { ($0.at, $0.takes, $0.to.x) }, CAMediaTimingFunction(name: .easeInEaseOut))
    play(pointer, "position.y", nest.y, stops.map { ($0.at, $0.takes, $0.to.y) }, CAMediaTimingFunction(controlPoints: 0.6, 0, 0.3, 1))
    play(pointer, "transform.scale", 1, clicks.flatMap { [($0 - 0.06, 0.06, 0.82), ($0 + 0.02, 0.18, 1)] })
  }
}

// MARK: - The window

/// One page, written from the top down.
final class Page: NSView {
  static let side: CGFloat = 40
  /// Where the next thing goes.
  var y: CGFloat = 0
  var permits: [Permit] = [], choices: [Choice] = [], trials: [Trial] = []
  override var isFlipped: Bool { true }
  var wide: CGFloat { Guide.column - 2 * Self.side }
  /// How far down the words may go.
  static let floor = Guide.size.height - Guide.foot
  private(set) var picture: Demo?
  /// Another picture takes the place of the one that is there.
  func show(_ scene: Scene) {
    guard picture?.scene != scene else { return }
    let new = Demo(scene)
    new.setFrameOrigin(NSPoint(x: frame.width - 12 - Demo.size.width, y: 12))
    addSubview(new)
    if let old = picture { new.layer?.go("opacity", 0, 1, 0.2); DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { old.removeFromSuperview() } }
    picture = new
  }

  func add(_ view: NSView, gap: CGFloat = 0, x: CGFloat? = nil) {
    y += gap
    // A field keeps two points free before its words.
    view.setFrameOrigin(NSPoint(x: x ?? (view is NSTextField ? Self.side - 2 : Self.side), y: y.rounded()))
    view.wantsLayer = true
    addSubview(view)
    y += view.frame.height
  }
  private(set) var subtitle: NSTextField?
  func head(_ title: String, _ text: String) {
    add(words(title, 28, .semibold, wide: wide))
    let detail = words(text, 14, .regular, 0.7, wide: wide)
    subtitle = detail
    add(detail, gap: 7)
  }
  /// Rows on a card, with a thin line between them.
  func card(_ rows: [Row], gap: CGFloat) {
    let card = NSView(frame: NSRect(x: 0, y: 0, width: wide, height: CGFloat(rows.count) * Row.height))
    card.wantsLayer = true
    card.layer?.backgroundColor = ink(0.045).cgColor
    card.layer?.cornerRadius = 14
    card.layer?.cornerCurve = .continuous
    for (i, row) in rows.enumerated() {
      row.setFrameOrigin(NSPoint(x: 0, y: card.frame.height - CGFloat(i + 1) * Row.height))
      card.addSubview(row)
      guard i > 0 else { continue }
      let line = NSView(frame: NSRect(x: 52, y: card.frame.height - CGFloat(i) * Row.height, width: wide - 52, height: 1))
      line.wantsLayer = true
      line.layer?.backgroundColor = ink(0.07).cgColor
      card.addSubview(line)
    }
    add(card, gap: gap)
  }
  /// Everything on it comes from the side where the page comes from, one thing after the other.
  func come(_ way: CGFloat) {
    let still = Island.still()
    for (i, view) in subviews.enumerated() {
      guard let layer = view.layer else { continue }
      let after = still ? 0 : 0.05 + Double(i) * 0.035
      layer.go("opacity", 0, 1, 0.24, after: after)
      if !still, way != 0, view !== picture { layer.play(Spring.move("transform.translation.x", way * 34, 0, 0.45), after: after, as: "comes") }
    }
  }
}

/// The words slide, the picture gives way to the next; the bird above and the buttons below stand still.
final class Guide: NSView {
  static let size = NSSize(width: 880, height: 560), column: CGFloat = 440, foot: CGFloat = 76
  let back: Key, next: Key, dots = Dots(Step.allCases.count)
  private(set) var page = Page()
  private let bird = Bird(28), perch = NSView(), up = NSImageView()

  init(_ target: AnyObject, back: Selector, next: Selector) {
    (self.back, self.next) = (Key("Back", .plain, target, back), Key("Continue", .main, target, next))
    super.init(frame: NSRect(origin: .zero, size: Self.size))
    wantsLayer = true
    layer?.backgroundColor = paper.cgColor
    self.next.fit(36, least: 116)
    self.next.setFrameOrigin(NSPoint(x: Self.column - Page.side - self.next.frame.width, y: 28))
    self.next.keyEquivalent = "\r"
    self.back.fit(36)
    // Its word stands under the others, not its edge.
    self.back.setFrameOrigin(NSPoint(x: Page.side - 15, y: 28))
    dots.setFrameOrigin(NSPoint(x: ((Self.column - dots.frame.width) / 2).rounded(), y: 43))
    perch.frame = NSRect(x: Page.side, y: Self.size.height - 98, width: 46, height: 46)
    perch.wantsLayer = true
    perch.layer?.backgroundColor = NSColor.night.cgColor
    perch.layer?.cornerRadius = 12
    perch.layer?.cornerCurve = .continuous
    bird.position = CGPoint(x: 23, y: 23)
    perch.layer?.addSublayer(bird)
    up.frame = perch.frame
    up.image = symbol("arrow.up", 18, .ivory, .semibold)
    up.wantsLayer = true
    for view in [self.back, self.next, dots, perch, up] { addSubview(view) }
    up.isHidden = true
  }
  required init?(coder: NSCoder) { nil }

  /// Where the bird sits, in this view.
  var nest: NSPoint { NSPoint(x: perch.frame.midX, y: perch.frame.midY) }

  /// This page instead of the one that is there. `way` is 1 for one that comes from the right.
  func turn(to new: Page, _ step: Step, _ way: CGFloat) {
    let old = page
    page = new
    addSubview(new, positioned: .below, relativeTo: back)
    if old.superview != nil {
      let layer = old.layer!
      layer.stay({ let fade = CABasicAnimation(keyPath: "opacity"); (fade.fromValue, fade.toValue, fade.duration) = (1, 0, 0.14); return fade }(), as: "goes")
      if !Island.still() { layer.stay(Spring.move("transform.translation.x", 0, -way * 26, 0.3), as: "leaves") }
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.16) { old.removeFromSuperview() }
    }
    new.come(way)
    // The bird sits above the pages until it has flown.
    if step == .trial { bird.go("opacity", 1, 0, 0.12) } else if bird.isHidden { cheer() }
    CALayer.quiet { bird.isHidden = step == .trial }
    up.isHidden = step != .trial
    guard step == .trial else { up.layer?.removeAllAnimations(); return }
    up.layer?.go("opacity", 0, 1, 0.3, after: 0.1)
    guard !Island.still() else { return }
    let bob = CABasicAnimation(keyPath: "transform.translation.y")
    (bob.fromValue, bob.toValue, bob.duration, bob.autoreverses, bob.repeatCount) = (-2, 3, 0.7, true, .infinity)
    bob.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
    bob.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 60, preferred: 30)
    up.layer?.add(bob, forKey: "bob")
  }
  func cheer() { if !Island.still() { bird.cheer() } }
  /// The way on is bright, or may still wait.
  func onward(_ name: String, bright: Bool) {
    guard next.accessibilityLabel() != name || (next.look == .main) != bright else { return }
    let was = next.superview != nil && window?.isVisible == true
    next.say(name, bright ? .main : .soft)
    if was, bright, !Island.still() { next.layer?.add(Spring.grow(next.bounds.size, from: CGPoint(x: 0.5, y: 0.5), by: 0.92), forKey: "pop") }
  }
}

extension Composer: NSWindowDelegate {
  /// The window is open, and not yet at its last step: there the island is up and works like always.
  var settingUp: Bool { accessPanel != nil && step != .trial }
  private static let stepKey = "openfall.setup.step", tourKey = "openfall.setup.tour"
  /// Another number shows all of it once more after an update: when there is something new in it.
  private static let seenKey = "openfall.welcome.v3"

  var unfinishedSetup: Bool {
    setupDefaults.object(forKey: Self.stepKey) != nil || !setupDefaults.bool(forKey: Self.seenKey)
  }
  func restoreSetup() {
    // macOS starts Openfall anew after some permissions: it goes on where it was.
    if let saved = (setupDefaults.object(forKey: Self.stepKey) as? Int).flatMap(Step.init) {
      touring = setupDefaults.bool(forKey: Self.tourKey)
      present(saved)
    } else if CommandLine.arguments.contains("--tour") || !setupDefaults.bool(forKey: Self.seenKey) {
      welcome()
    } else if missingAccess {
      // An update can drop what was allowed before. Say so now, not in the middle of a task.
      setupAccess()
    } else {
      unhide(from: sky)
    }
  }
  /// The two Openfall cannot work well without: acting in apps, and seeing their windows.
  var missingAccess: Bool {
    #if CHECK_UI
    return Self.lacks
    #else
    return !AXIsProcessTrusted() || !CGPreflightScreenCaptureAccess() && !setupDefaults.bool(forKey: "openfall.noScreenRecording")
    #endif
  }
  #if CHECK_UI
  static var lacks = false
  #endif
  @objc func welcome() { touring = true; present(.hello) }
  /// Only the permissions, unless one is on the way through all of it.
  @discardableResult @objc func setupAccess() -> Bool {
    guard canPresent else { return false }
    touring = touring && accessPanel != nil
    present(.access)
    return true
  }

  /// Only the page with the AIs: something is wrong with the one that thinks.
  func setupBrain() -> Bool {
    guard canPresent else { return false }
    touring = touring && accessPanel != nil
    present(.brain)
    return true
  }
  /// A key was put in on that page. A good one is taken, and what was asked goes on.
  func keyCame(_ id: String?, _ said: String) {
    guard step == .brain, accessPanel != nil else { return }
    guard let id, agents.contains(where: { $0.id == id && $0.available }) else { brainTrouble = said; present(.brain); return }
    if agent != id { let item = NSMenuItem(); item.representedObject = id; chooseAgent(item) }
    brainWorks()
  }
  /// The way back from that page: to the last one of the first start, or out of the window.
  private func brainWorks() {
    let resume = afterBrain
    (brainTrouble, afterBrain) = (nil, nil)
    if touring { present(.trial) } else { finishAccess() }
    resume?()
  }

  private var canPresent: Bool { run == nil && captureID == nil && !recording && selection == nil && dragHelp == nil }

  func present(_ next: Step) {
    guard canPresent else { return }
    // Before the last page there is no island, nor anything it said.
    if next != .trial, panel.isVisible { vanish(); notice.close(); bubble.tuck() }
    let fresh = accessPanel == nil, window = accessPanel ?? setupWindow(), guide = window.contentView as! Guide
    let way: CGFloat = fresh || next == step ? 0 : next.rawValue > step.rawValue ? 1 : -1
    accessPanel = window
    accessTimer?.invalidate()
    accessTimer = nil
    step = next
    setupDefaults.set(next.rawValue, forKey: Self.stepKey)
    setupDefaults.set(touring, forKey: Self.tourKey)
    let page = Page(frame: NSRect(origin: .zero, size: Guide.size))
    page.wantsLayer = true
    page.y = 118
    switch next {
    case .hello: hello(page)
    case .access: access(page)
    case .brain: brain(page)
    case .trial: trial(page)
    }
    guide.turn(to: page, next, way)
    guide.dots.isHidden = !touring
    guide.dots.at(next.rawValue)
    guide.back.isHidden = !touring
    guide.back.say(next == .hello ? "Skip" : "Back")
    let waits = next == .brain && brains.isEmpty
    guide.onward(next == .hello ? "Let’s go" : next == .brain && afterBrain != nil && !waits ? "Try again" : next == .trial || !touring ? "Done" : waits ? "Later" : "Continue", bright: !waits)
    // What they do elsewhere shows here by itself: a switch in System Settings, or a sign-in.
    if next == .access { refreshAccess(); watch(every: 0.35) { [weak self] in self?.refreshAccess() } }
    if next == .brain { refreshBrain(); watch(every: 3) { [weak self] in self?.refreshBrain() } }
    // The keyboard only when they are in Openfall anyway, as at its first start.
    if NSApp.isActive { window.makeKeyAndOrderFront(nil) } else { window.orderFrontRegardless() }
    if fresh {
      // Animate the guide. A window animator can keep the closed panel alive.
      guide.layer?.go("opacity", 0, 1, 0.2)
      if !Island.still() { guide.layer?.add(Spring.grow(Guide.size, from: CGPoint(x: 0.5, y: 0.5), by: 0.96), forKey: "grow") }
    }
    // Now for real: the bird flies up to where it lives, and the island opens round it.
    guard next == .trial else { return }
    unhide(from: window.convertPoint(toScreen: guide.nest))
    // A request that needed a permission waits in the field.
    if typing { startTyping() }
  }
  /// While a request is being done, the last page waits with it.
  func pause() {
    guard step == .trial, let guide = accessPanel?.contentView as? Guide else { return }
    guide.back.isEnabled = run == nil
    for one in guide.page.trials { one.isEnabled = run == nil }
  }
  private func watch(every seconds: Double, _ look: @escaping () -> Void) {
    let timer = Timer(timeInterval: seconds, repeats: true) { _ in look() }
    timer.tolerance = seconds * 0.2
    RunLoop.main.add(timer, forMode: .common)
    accessTimer = timer
  }
  private func setupWindow() -> NSPanel {
    dim = NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    let window = NSPanel(contentRect: NSRect(origin: .zero, size: Guide.size), styleMask: [.titled, .closable, .fullSizeContentView, .nonactivatingPanel], backing: .buffered, defer: false)
    (window.title, window.titleVisibility, window.titlebarAppearsTransparent) = ("Welcome to Openfall", .hidden, true)
    window.isMovableByWindowBackground = true
    // Shown over a full-screen app too, as the bar is.
    window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    (window.hidesOnDeactivate, window.isReleasedWhenClosed, window.isFloatingPanel) = (false, false, false)
    (window.level, window.animationBehavior) = (.normal, .none)
    window.isOpaque = false
    (window.backgroundColor, window.appearance) = (.clear, NSAppearance(named: dim ? .darkAqua : .aqua))
    for name in [NSWindow.ButtonType.miniaturizeButton, .zoomButton] { window.standardWindowButton(name)?.isHidden = true }
    window.delegate = self
    window.contentView = Guide(self, back: #selector(previousSetup), next: #selector(nextSetup))
    window.center()
    return window
  }

  // The four pages.

  private func hello(_ page: Page) {
    page.show(.job)
    page.y = 176
    page.add(words("Hi, I’m Openfall", 36, .semibold, wide: page.wide))
    page.add(words("Tell me what you need done. I do it on your Mac, in your own apps, while you watch.", 16, .regular, 0.7, wide: page.wide), gap: 12)
  }
  private func access(_ page: Page) {
    if let neededAccess {
      let name = neededAccess == "Accessibility" ? "Accessibility" : "Screen Recording"
      page.head(name + " is off", "System Settings → Privacy & Security → " + name + "\n" + (afterAccess == nil ? "Turn on Openfall and try again." : "Turn on Openfall and I’ll try again."))
    } else if touring { page.head("Let me see and click", "I need the first two to work. The other two are only for talking with me.") }
    else if missingAccess { page.head("Let me back in", "The update made macOS forget what you allowed. Two switches, and I’m back.") }
    else { page.head("What I may do", "I need the first two to work. The other two are only for talking with me.") }
    page.permits = [
      ("Accessibility", "cursorarrow.click.2", "Accessibility", "To click and type for you"),
      ("ScreenCapture", "rectangle.dashed.badge.record", "Screen Recording", "To see what is on the screen"),
      ("Microphone", "mic.fill", "Microphone", "To hear you when I listen"),
      ("SpeechRecognition", "waveform", "Speech Recognition", "To turn your voice into text"),
    ].map { Permit($0, $1, $2, $3, page.wide, self, #selector(requestAccess(_:))) }
    page.card(Array(page.permits[..<2]), gap: 18)
    page.card(Array(page.permits[2...]), gap: 10)
    page.add(words("Already on there, but not here? Take Openfall off that list with the minus, and add it again.", 12, .regular, 0.6, wide: page.wide), gap: 12)
    page.show(.permit(neededAccess == "ScreenCapture" ? "Screen Recording" : "Accessibility", on: false))
  }
  /// The AIs that are ready to think for it.
  private var brains: [AgentChoice] { agents.filter { $0.available && $0.id != "local" && !$0.isLive } }
  private func brain(_ page: Page) {
    if let brainTrouble { page.head(brains.isEmpty ? "I need an AI" : "My AI can’t go on", brainTrouble) }
    else { page.head("Which AI thinks for me?", "You can change it any time in Settings.") }
    let icons = ["chatgpt": "bubble.left.and.bubble.right", "codex": "terminal", "claude": "terminal", "ollama": "desktopcomputer", "lmstudio": "desktopcomputer", "local": "command"]
    let why = ["openfall": "The AI is included in your plan", "openai": "Your API key", "anthropic": "Your API key", "gemini": "Your API key", "gemini-live": "Your Gemini key, live voice", "openrouter": "Your API key, with many models", "realtime": "Your OpenAI key, live voice", "chatgpt": "Your ChatGPT plan", "codex": "With your ChatGPT plan",
               "claude": "With your own sign-in", "ollama": "On this Mac: nothing leaves it", "lmstudio": "On this Mac: nothing leaves it", "agy": "Your Antigravity", "local": "No AI, only simple commands"]
    // An engine without that sign-in does not name it.
    let signable = agents.contains { $0.id == "chatgpt" } ? ["chatgpt", "claude"] : ["claude"]
    let how = [("chatgpt", "Continue with ChatGPT", "Sign in once in your browser"), ("claude", "Claude Code", "Sign in there with your own account"), ("ollama", "Ollama", "Free, on this Mac. Set it up in Settings")]
    // Three that are ready, and among them always the one that was picked in the menu. With fewer, also what else there is.
    let ready = brains, other = agents.filter { a in !autoAgent && a.id == agent && !ready.prefix(3).contains { $0.id == a.id } }, some = ready.prefix(3 - other.count) + other
    let best = agents.first { $0.id == bestAgent() }
    let auto = ready.isEmpty ? "The best one that is ready. So far none" : "The best one ready. Now: \(best?.name ?? "")"
    page.choices = [Choice("auto", "sparkles", "Auto", auto, page.wide, self, #selector(pickBrain(_:)))]
      + some.map { Choice($0.id, icons[$0.id] ?? "key.fill", $0.name, why[$0.id] ?? "Your own server", page.wide, self, #selector(pickBrain(_:))) }
      + how.filter { h in (h.0 != "chatgpt" || signable.contains(h.0)) && !ready.contains { $0.id == h.0 } }.prefix(max(0, 3 - some.count)).map { Choice($0.0, icons[$0.0]!, $0.1, $0.2, page.wide, ready: false, opens: signable.contains($0.0), self, #selector(pickBrain(_:))) }
    page.card(page.choices, gap: 18)
    // Installed, but nobody is signed in there: its own sign-in, without typing anything.
    var beside: CGFloat?
    if let brainTrouble, let program = ["Claude Code", "Codex"].first(where: { brainTrouble.hasPrefix($0 + " is not signed in") }) {
      let enter = Key("Sign in to " + program, .main, self, #selector(enterBrain(_:)))
      enter.identifier = NSUserInterfaceItemIdentifier(program == "Codex" ? "codex" : "claude")
      enter.fit(32)
      page.add(enter, gap: 14)
      (page.y, beside) = (page.y - 46, Page.side + enter.frame.width + 8)
    }
    let add = Key("Add an API key…", .soft, self, #selector(addBrain))
    add.fit(32)
    page.add(add, gap: 14, x: beside)
    showBrain(on: page)
  }
  private func trial(_ page: Page) {
    let keys = ["Option-Space": "⌥", "Control-Space": "⌃", "Option-Space or Control-Space": "⌥"][shortcut.name]
    page.show(.keys(keys))
    page.head("I’m up there now", "At the top of your screen. Type there, or talk with the microphone on. Try one of these:")
    for (i, (icon, request)) in [("moon", "Explain how an eclipse works"), ("film", "Compare this year’s three best films"), ("alarm", "Remind me in 2 minutes to stretch")].enumerated() {
      page.trials.append(Trial(icon, request, page.wide, self, #selector(tryOut(_:))))
      page.add(page.trials[i], gap: i == 0 ? 18 : 8)
    }
  }

  private var page: Page? { (accessPanel?.contentView as? Guide)?.page }
  /// How the permissions stand. Says how many of them are news.
  @discardableResult
  func renderAccess(_ rows: [(String, String, Bool)]) -> Int {
    guard step == .access, let guide = accessPanel?.contentView as? Guide else { return 0 }
    var (news, gained) = (0, false)
    for permit in guide.page.permits {
      guard let row = rows.first(where: { $0.1 == permit.key }) else { continue }
      let was = permit.on
      guard permit.set(row.2) else { continue }
      news += 1
      gained = gained || was == false
    }
    if let pending = afterAccess, pending.until <= Date() {
      (neededAccess, afterAccess) = (nil, nil)
      log("request: permission wait expired")
      if let field = guide.page.subtitle {
        let text = field.stringValue.components(separatedBy: "\n").first ?? ""
        field.attributedStringValue = words(text + "\nPermission wait expired. Try again.", 14, .regular, 0.7, wide: field.frame.width).attributedStringValue
      }
    }
    if !touring, let key = neededAccess, let resume = afterAccess?.resume, rows.contains(where: { $0.1 == key && $0.2 }), !away, run == nil {
      afterAccess = nil
      finishAccess()
      resume()
      return news
    }
    if gained { guide.cheer() }
    let ready = guide.page.permits.prefix(2).allSatisfy { $0.on == true }
    // The picture shows the switch that comes next.
    let missing = guide.page.permits.prefix(2).first { $0.on != true }
    guide.page.show(.permit(missing?.name ?? "Screen Recording", on: ready))
    guide.onward(ready ? touring ? "Continue" : "Done" : "Later", bright: ready)
    return news
  }
  private func showBrain(on page: Page?) {
    for choice in page?.choices ?? [] { choice.set(autoAgent ? choice.id == "auto" : choice.id == agent) }
    let one = brains.first { $0.id == (autoAgent ? bestAgent() : agent) }
    page?.show(.brain(!autoAgent && ["ollama", "lmstudio", "local"].contains(agent) || one.map { ["ollama", "lmstudio"].contains($0.id) } == true ? nil : one?.id == "openfall" ? "your plan’s AI" : one?.name ?? "the AI you pick"))
  }
  @objc func pickBrain(_ choice: Choice) {
    if ["chatgpt", "claude"].contains(choice.id), run == nil, !agents.contains(where: { $0.id == choice.id && $0.available }) { signIn(choice.id); return }
    if choice.id == "auto" { chooseAuto() } else { let item = NSMenuItem(); item.representedObject = choice.id; chooseAgent(item) }
    showBrain(on: page)
  }
  @objc func enterBrain(_ sender: NSView) { if let what = sender.identifier?.rawValue { signIn(what) } }
  @objc func addBrain() {
    addKey()
    if step == .brain, accessPanel != nil { present(.brain) }
  }
  /// A key or a sign-in that is there now shows up on the page. Looking for it takes a moment.
  private func refreshBrain() {
    let paths = commandPath
    DispatchQueue.global(qos: .userInitiated).async {
      guard let found = Self.catalog(paths) else { return }
      DispatchQueue.main.async { [weak self] in
        guard let self, self.step == .brain, self.accessPanel != nil, self.run == nil, found != self.agents else { return }
        let had = Set(self.brains.map(\.id))
        self.know(found)
        // They signed in, or put in a key, somewhere else.
        if self.brainTrouble != nil, let new = self.brains.first(where: { !had.contains($0.id) }) { self.keyCame(new.id, ""); return }
        self.present(.brain)
      }
    }
  }
  @objc func tryOut(_ one: Trial) {
    guard run == nil else { return }
    tried = one
    sendRequest(one.request, spoken: false)
  }

  @objc func previousSetup() {
    guard step == .hello else { present(Step(rawValue: step.rawValue - 1)!); return }
    // Without the tour only what it cannot do without.
    touring = false
    if missingAccess { present(.access) } else { finishAccess() }
  }
  @objc func nextSetup() {
    if step == .brain, brainTrouble != nil, !brains.isEmpty { brainWorks(); return }
    if touring, let next = Step(rawValue: step.rawValue + 1) { present(next) } else { finishAccess() }
  }
  func windowShouldClose(_ sender: NSWindow) -> Bool {
    if sender === accessPanel { finishAccess(); return false }
    return true
  }
  /// The window goes, and with it what was still to do in it.
  func endSetup() {
    if afterAccess != nil { log("request: permission panel closed") }
    (neededAccess, afterAccess, brainTrouble, afterBrain) = (nil, nil, nil, nil)
    accessTimer?.invalidate()
    (accessTimer, tried) = (nil, nil)
    if let window = accessPanel {
      let fade = CABasicAnimation(keyPath: "opacity")
      (fade.fromValue, fade.toValue, fade.duration) = (window.contentView?.layer?.presentation()?.opacity ?? 1, 0, 0.16)
      window.contentView?.layer?.stay(fade, as: "opacity")
      if !Island.still() { window.contentView?.layer?.stay(Spring.move("transform", NSValue(caTransform3D: CATransform3DIdentity), NSValue(caTransform3D: Spring.shrunk(Guide.size, to: CGPoint(x: 0.5, y: 0.5), by: 0.97))), as: "grow") }
      // This panel is never reused. Release its looping film when the fade ends.
      window.delegate = nil
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) {
        autoreleasepool {
          window.close()
          window.contentView = nil
        }
      }
    }
    accessPanel = nil
    dragHelp?.stop()
    setupDefaults.set(true, forKey: Self.seenKey)
    for key in [Self.stepKey, Self.tourKey] { setupDefaults.removeObject(forKey: key) }
    setupDefaults.set(AXIsProcessTrusted() && !CGPreflightScreenCaptureAccess(), forKey: "openfall.noScreenRecording")
  }
  @objc func finishAccess() {
    let from = accessPanel.flatMap { window in (window.contentView as? Guide).map { window.convertPoint(toScreen: $0.nest) } }
    // On its last page a reply may just be there.
    let quiet = accessPanel != nil && step == .trial
    endSetup()
    if !quiet { show("") }
    unhide(from: from)
    // The request that needed the permission waits in the field.
    if typing { startTyping() }
    // The microphone may just have been allowed again.
    if !listening { listenAgain() }
    #if !CHECK_UI
    warnShortcut()
    #endif
  }
}
