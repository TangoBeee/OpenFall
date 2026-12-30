import AppKit
import QuartzCore

/// What an answer shows besides its words: pages of plain shapes, laid out by the engine
/// (crates/desktop/src/agent/picture.rs) for one width.
struct Drawing {
  struct Page { let height: CGFloat, items: [[Any]], alt: String }
  let width: CGFloat, pages: [Page]
  init?(_ json: String) {
    guard !json.isEmpty, let v = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any], let w = v["w"] as? Double, w > 0, let all = v["pages"] as? [[String: Any]] else { return nil }
    width = w
    pages = all.compactMap { p in
      guard let h = p["h"] as? Double, h > 0, h <= 600, let items = p["items"] as? [[Any]] else { return nil }
      return Page(height: h, items: items, alt: p["alt"] as? String ?? "")
    }
    if pages.isEmpty { return nil }
  }
  /// How long one looks at a page before the next one comes.
  static func time(_ page: Page) -> Double { min(16, 3 + 0.3 * Double(page.items.filter { $0.first as? String == "t" }.map { ($0.last as? String ?? "").split(separator: " ").count }.reduce(0, +))) }
  static func color(_ hex: Any?) -> NSColor? {
    guard let hex = hex as? String, hex.count == 9, let v = UInt32(hex.dropFirst(), radix: 16) else { return nil }
    return NSColor(srgbRed: CGFloat(v >> 24) / 255, green: CGFloat(v >> 16 & 255) / 255, blue: CGFloat(v >> 8 & 255) / 255, alpha: CGFloat(v & 255) / 255)
  }
}

/// Paints one page of it. The parts come one after the other, in the order in which they are read.
final class DrawingView: NSView {
  private(set) var page: Drawing.Page?
  private(set) var shown = 0
  private var timer: Timer?
  override var isFlipped: Bool { true }

  func show(_ page: Drawing.Page, still: Bool) {
    timer?.invalidate()
    self.page = page
    shown = still ? page.items.count : 0
    setAccessibilityElement(true)
    setAccessibilityRole(.image)
    setAccessibilityLabel(page.alt)
    needsDisplay = true
    guard !still else { return }
    let step = max(1, page.items.count / 24)
    let timer = Timer(timeInterval: 0.035, repeats: true) { [weak self] timer in
      guard let self, let page = self.page, self.shown < page.items.count else { timer.invalidate(); return }
      self.shown += step
      self.needsDisplay = true
    }
    RunLoop.main.add(timer, forMode: .common)
    self.timer = timer
  }
  func stop() { timer?.invalidate() }

  override func draw(_ dirty: NSRect) {
    for item in (page?.items ?? []).prefix(shown) { Self.paint(item) }
  }
  private static func paint(_ i: [Any]) {
    func n(_ k: Int) -> CGFloat { i.indices.contains(k) ? CGFloat((i[k] as? NSNumber)?.doubleValue ?? 0) : 0 }
    func filled(_ path: NSBezierPath, _ at: Int) {
      if let fill = Drawing.color(i[at]) { fill.setFill(); path.fill() }
      if let line = Drawing.color(i[at + 1]) { line.setStroke(); path.lineWidth = 1.5; path.stroke() }
    }
    switch i.first as? String {
    case "r" where i.count == 8: filled(NSBezierPath(roundedRect: NSRect(x: n(1), y: n(2), width: n(3), height: n(4)), xRadius: n(5), yRadius: n(5)), 6)
    case "c" where i.count == 6: filled(NSBezierPath(ovalIn: NSRect(x: n(1) - n(3), y: n(2) - n(3), width: 2 * n(3), height: 2 * n(3))), 4)
    case let kind? where (kind == "l" || kind == "a") && i.count == 7:
      guard let color = Drawing.color(i[6]) else { return }
      let a = NSPoint(x: n(1), y: n(2)), b = NSPoint(x: n(3), y: n(4)), long = hypot(b.x - a.x, b.y - a.y)
      guard long > 0.5 else { return }
      let u = NSPoint(x: (b.x - a.x) / long, y: (b.y - a.y) / long), tip = kind == "a" ? min(long, n(5) * 2 + 4) : 0
      let line = NSBezierPath()
      line.lineWidth = n(5)
      line.lineCapStyle = .round
      line.move(to: a)
      line.line(to: NSPoint(x: b.x - u.x * tip * 0.8, y: b.y - u.y * tip * 0.8))
      color.setStroke()
      line.stroke()
      guard tip > 0 else { return }
      let head = NSBezierPath(), back = NSPoint(x: b.x - u.x * tip, y: b.y - u.y * tip), side = tip * 0.55
      head.move(to: b)
      head.line(to: NSPoint(x: back.x - u.y * side, y: back.y + u.x * side))
      head.line(to: NSPoint(x: back.x + u.y * side, y: back.y - u.x * side))
      head.close()
      color.setFill()
      head.fill()
    case "t" where i.count == 10:
      guard let color = Drawing.color(i[8]), let text = i[9] as? String else { return }
      let style = NSMutableParagraphStyle(), box = NSRect(x: n(1), y: n(2), width: n(3), height: n(4))
      style.alignment = n(6) == 1 ? .center : n(6) == 2 ? .right : .left
      var size = n(5), words = NSAttributedString(), need = NSRect.zero
      let widest = text.components(separatedBy: " ").max { $0.count < $1.count } ?? text
      // The place was only estimated: a little smaller rather than cut.
      while true {
        let font = NSFont.systemFont(ofSize: size, weight: i[7] as? Bool == true ? .semibold : .regular)
        words = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color, .paragraphStyle: style])
        need = words.boundingRect(with: NSSize(width: box.width, height: 2000), options: [.usesLineFragmentOrigin])
        if need.height <= box.height + 3 && (widest as NSString).size(withAttributes: [.font: font]).width <= box.width || size <= 9 { break }
        size -= 0.5
      }
      let high = min(need.height, box.height + 3)
      words.draw(with: NSRect(x: box.minX, y: n(6) == 3 ? box.minY : box.midY - high / 2, width: box.width, height: high), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
    default: break
    }
  }
}

/// White words on black in a window of their own, which never takes the keyboard. They go by
/// themselves, but not while the pointer is on them; a click puts them away.
final class Bubble: NSView {
  let panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
  private let words = NSTextField(wrappingLabelWithString: ""), source = NSTextField(labelWithString: "")
  /// A short notice from the bar itself, not a reply.
  private let small: Bool
  private var showButton: Control?
  private var drawing: Drawing?
  private let canvas = DrawingView(), dots = NSTextField(labelWithString: "")
  private(set) var page = 0
  private var pageTimer: Timer?
  private var showFile: (() -> Void)?
  private var line: CGFloat { small ? 1 : 1.5 }
  private var place: (NSSize) -> NSPoint = { _ in .zero }
  private(set) var isUp = false
  private var turn = 0
  /// When it goes, and what keeps that on time in an app nobody looks at.
  private(set) var timer: Timer?
  private var awake: NSObjectProtocol?
  private var seconds = 0.0, cameAt = 0.0, tuckedAt: Double?
  private var said = "", about = ""
  private var now: Double { Ear.clock() }
  var text: String { isUp ? words.stringValue : "" }
  /// Seconds since the mouse or a key was last touched.
  static var idle = { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: CGEventType(rawValue: ~0)!) }
  /// So long a reply waits for somebody who may not have looked yet.
  static let patience = 30.0
  static var announce = { (text: String) in
    NSAccessibility.post(element: NSApp as Any, notification: .announcementRequested, userInfo: [
      .announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
  }

  init(small: Bool) {
    self.small = small
    super.init(frame: .zero)
    panel.title = "Openfall"
    panel.backgroundColor = .clear
    panel.isOpaque = false
    panel.hasShadow = true
    panel.level = .statusBar
    panel.hidesOnDeactivate = false
    panel.isMovable = false
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    panel.contentView = self
    appearance = NSAppearance(named: .darkAqua)
    wantsLayer = true
    layer?.backgroundColor = NSColor.night.cgColor
    layer?.cornerRadius = small ? 14 : 18
    layer?.cornerCurve = .continuous
    // Black on a dark window would be missed: a light line goes all around it.
    layer?.borderColor = NSColor.ivory.withAlphaComponent(small ? 0.6 : 0.9).cgColor
    layer?.borderWidth = line
    words.cell?.truncatesLastVisibleLine = true
    source.font = .systemFont(ofSize: 11.5)
    source.textColor = .ivory.withAlphaComponent(0.55)
    source.lineBreakMode = .byTruncatingTail
    dots.font = .systemFont(ofSize: 11)
    for view in [words, source] { view.wantsLayer = true; addSubview(view) }
    for view in [canvas, dots] { view.wantsLayer = true }
    let menu = NSMenu()
    menu.addItem(withTitle: "Copy", action: #selector(copyWords), keyEquivalent: "").target = self
    self.menu = menu
  }
  required init?(coder: NSCoder) { nil }

  /// Says it at this place, instead of what it said before. Under it stands the site it is from, or
  /// what a question is about.
  func say(_ text: String, about: String = "", from site: String = "", drawn: Drawing? = nil, for time: Double, show file: (() -> Void)? = nil, at spot: @escaping (NSSize) -> NSPoint) {
    // A notice that changes, such as a number that grows, only changes.
    let same = isUp && small
    (seconds, place, cameAt, tuckedAt) = (time, spot, now, nil)
    if !same { panel.alphaValue = 0 }
    self.about = about
    showFile = file
    drawing = drawn
    page = 0
    write(text, site)
    turn += 1
    isUp = true
    panel.setFrameOrigin(spot(frame.size))
    panel.orderFrontRegardless()
    if !same { arrive() }
    stay(for: max(time, drawn.map { $0.pages.map(Drawing.time).reduce(2, +) } ?? 0))
    turnPages()
    Self.announce(text)
  }
  func close() {
    timer?.invalidate()
    pageTimer?.invalidate()
    canvas.stop()
    tuckedAt = nil
    guard isUp else { return }
    isUp = false
    turn += 1
    NSAnimationContext.runAnimationGroup { $0.duration = 0.15; panel.animator().alphaValue = 0 }
    if !Island.still() {
      layer?.stay(Spring.move("transform", NSValue(caTransform3D: CATransform3DIdentity), NSValue(caTransform3D: Spring.shrunk(frame.size, to: out, by: 0.94))), as: "grow")
    }
    // By the clock: while the screen is locked or asleep no animation ever says that it has ended.
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.16) { [weak self, turn] in
      if let self, self.turn == turn { self.leave() }
    }
  }
  /// Hidden together with the island, and back with it if that was a moment ago.
  func tuck() {
    guard isUp else { return }
    close()
    leave()
    tuckedAt = now
  }
  func untuck() {
    guard let at = tuckedAt, now - at < 60 else { return }
    say(said, about: about, from: source.stringValue, drawn: drawing, for: seconds, show: showFile, at: place)
  }
  /// The screens have changed.
  func settle() { if isUp { panel.setFrameOrigin(place(frame.size)) } }

  /// The page after this one or before it. False where there is none.
  @discardableResult func turn(by step: Int) -> Bool {
    guard isUp, let drawing, drawing.pages.indices.contains(page + step) else { return false }
    page += step
    // Its upper edge stays where it is: they are reading there.
    let before = panel.frame
    write(said, source.stringValue)
    let low = max(before.maxY - frame.height, panel.screen?.visibleFrame.minY ?? -.infinity)
    panel.setFrameOrigin(NSPoint(x: before.minX, y: low))
    panel.invalidateShadow()
    turnPages()
    return true
  }
  /// The next one comes by itself, but not while the pointer is on this one.
  private func turnPages() {
    pageTimer?.invalidate()
    guard let drawing, page + 1 < drawing.pages.count else { return }
    let timer = Timer(timeInterval: Drawing.time(drawing.pages[page]), repeats: false) { [weak self] _ in
      guard let self, self.isUp else { return }
      if self.panel.frame.contains(Composer.pointer()) { self.turnPages() } else { self.turn(by: 1) }
    }
    RunLoop.main.add(timer, forMode: .common)
    pageTimer = timer
  }
  private func write(_ text: String, _ site: String) {
    let style = NSMutableParagraphStyle()
    style.lineSpacing = small ? 2 : 3
    let looks: [NSAttributedString.Key: Any] = [
      .font: NSFont.systemFont(ofSize: small ? 13 : 14.5, weight: .medium), .foregroundColor: NSColor.ivory, .paragraphStyle: style]
    said = text
    let all = NSMutableAttributedString(string: text, attributes: looks)
    if !about.isEmpty {
      all.append(NSAttributedString(string: "\n" + about, attributes: [
        .font: NSFont.systemFont(ofSize: 13), .foregroundColor: NSColor.ivory.withAlphaComponent(0.72), .paragraphStyle: style]))
    }
    words.attributedStringValue = all
    source.stringValue = site
    source.isHidden = site.isEmpty
    let now = drawing.map { $0.pages[page] }, wide = drawing?.width ?? 0
    var size = Self.fit(words)
    if now != nil {
      words.maximumNumberOfLines = 9
      size = NSSize(width: wide, height: ceil(words.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: wide, height: 10_000)).height))
    }
    let edge = small ? NSSize(width: 13, height: 8) : NSSize(width: 17, height: 13)
    let from = site.isEmpty ? .zero : NSSize(width: min(300, ceil(source.cell!.cellSize.width)), height: 15), under = site.isEmpty ? 0 : from.height + 5
    if showFile == nil {
      showButton?.removeFromSuperview()
      showButton = nil
    } else if showButton == nil {
      let control = Control(title: "Show", target: self, action: #selector(revealFile))
      addSubview(control)
      showButton = control
    }
    let button: CGFloat = showButton == nil ? 0 : 28
    let many = drawing?.pages.count ?? 0, above: CGFloat = now.map { $0.height + 14 } ?? 0, row: CGFloat = many > 1 ? 18 : 0
    panel.setContentSize(NSSize(width: max(size.width, from.width, button == 0 ? 0 : 64) + 2 * edge.width + (now == nil ? 0 : 4),
                               height: size.height + under + button + above + row + 2 * edge.height))
    if now == nil { canvas.removeFromSuperview() }
    if many < 2 { dots.removeFromSuperview() }
    if let now {
      if canvas.superview == nil { addSubview(canvas) }
      // Words in a label begin two points after its edge.
      canvas.frame = NSRect(x: edge.width + 2, y: edge.height + under + button + size.height + 14 + row, width: wide, height: now.height)
      canvas.show(now, still: Island.still())
    }
    if many > 1 {
      if dots.superview == nil { addSubview(dots) }
      let line = NSMutableAttributedString()
      for i in 0..<many { line.append(NSAttributedString(string: i == 0 ? "●" : "  ●", attributes: [.font: NSFont.systemFont(ofSize: 8), .foregroundColor: NSColor.ivory.withAlphaComponent(i == page ? 0.95 : 0.3)])) }
      dots.attributedStringValue = line
      dots.setAccessibilityLabel("Picture \(page + 1) of \(many)")
      let w = ceil(dots.cell!.cellSize.width)
      dots.frame = NSRect(x: edge.width + (wide - w) / 2, y: canvas.frame.minY - 18, width: w, height: 14)
    }
    words.frame = NSRect(origin: NSPoint(x: edge.width, y: edge.height + under + button), size: size)
    source.frame = NSRect(origin: NSPoint(x: edge.width, y: edge.height + button - 1), size: from)
    showButton?.frame = NSRect(x: edge.width, y: edge.height - 2, width: 64, height: 24)
  }
  /// At most 300 points wide and eight lines high; a long answer gets some more. A shorter text is no
  /// wider than its lines need: a last line with one word in it looks lost.
  static func fit(_ words: NSTextField) -> NSSize {
    func size(_ width: CGFloat, lines: Int = 0) -> NSSize {
      words.maximumNumberOfLines = lines
      let need = words.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: width, height: 10_000))
      return NSSize(width: ceil(need.width), height: ceil(need.height))
    }
    defer { words.maximumNumberOfLines = 9 }
    let full = size(300)
    if size(300, lines: 8).height < full.height { return NSSize(width: 390, height: size(390, lines: 9).height) }
    var (narrow, wide) = (CGFloat(80), full.width)
    while wide - narrow > 4 {
      let half = ((narrow + wide) / 2).rounded()
      if size(half).height > full.height { narrow = half } else { wide = half }
    }
    return NSSize(width: max(wide, 20), height: full.height)
  }
  /// A notice comes out of the island above it, and goes in there again.
  private var out: CGPoint { CGPoint(x: 0.5, y: small ? 1 : 0.5) }
  private func arrive() {
    layer?.removeAnimation(forKey: "grow")
    NSAnimationContext.runAnimationGroup { $0.duration = 0.1; panel.animator().alphaValue = 1 }
    guard !Island.still() else { return }
    // The words come a moment after the box they stand in.
    for (view, after) in [(words, 0.03), (source, 0.09)] {
      view.layer?.play(Spring.move("transform.translation.y", small ? 5 : -7, 0), after: after, as: "rise")
      view.layer?.go("opacity", 0, 1, 0.14, after: after, as: "appear")
    }
    // The line is thick at first: what changes is noticed from the corner of the eye.
    if !small {
      let thins = CABasicAnimation(keyPath: "borderWidth")
      (thins.fromValue, thins.toValue, thins.duration) = (6, line, 0.9)
      thins.timingFunction = CAMediaTimingFunction(name: .easeIn)
      layer?.add(thins, forKey: "line")
    }
    layer?.add(Spring.grow(frame.size, from: out, by: 0.9), forKey: "grow")
    // Its shadow was made while it was a little smaller.
    DispatchQueue.main.asyncAfter(deadline: .now() + Spring.time) { [weak self] in self?.panel.invalidateShadow() }
  }
  private func stay(for time: Double) {
    timer?.invalidate()
    awake = awake ?? ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "A reply is shown")
    let timer = Timer(timeInterval: time, repeats: false) { [weak self] _ in
      guard let self else { return }
      // With the pointer on it somebody still reads it. And as long as nothing was touched since it
      // came, perhaps nobody has seen it yet.
      let up = self.now - self.cameAt, unseen = !self.small && up < Self.patience && Self.idle() > up
      if unseen || self.panel.frame.contains(Composer.pointer()) { self.stay(for: 1) } else { self.close() }
    }
    RunLoop.main.add(timer, forMode: .common)
    self.timer = timer
  }
  private func leave() {
    panel.orderOut(nil)
    if let awake { ProcessInfo.processInfo.endActivity(awake) }
    awake = nil
  }

  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func hitTest(_ point: NSPoint) -> NSView? {
    guard let hit = super.hitTest(point) else { return nil }
    guard let showButton else { return self }
    return hit === showButton || hit.isDescendant(of: showButton) ? hit : self
  }
  @objc private func revealFile() { showFile?(); close() }
  override func mouseDown(with event: NSEvent) {
    if event.modifierFlags.contains(.control) { rightMouseDown(with: event); return }
    // On the picture: the next one, or at its left edge the one before.
    let at = convert(event.locationInWindow, from: nil)
    if drawing != nil, canvas.frame.insetBy(dx: -20, dy: -20).contains(at), turn(by: at.x < canvas.frame.minX + canvas.frame.width / 4 ? -1 : 1) { return }
    close()
  }
  @objc func copyWords() {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(words.stringValue, forType: .string)
  }

  /// Time to notice and to read it, and a minute to answer a question. A notice is only glanced at.
  static func time(_ text: String, asked: Bool = false, small: Bool = false) -> Double {
    if asked { return 60 }
    var count = 0
    text.enumerateSubstrings(in: text.startIndex..., options: [.byWords, .substringNotRequired]) { _, _, _, _ in count += 1 }
    return small ? min(14, max(2.5, 0.5 + 0.33 * Double(count))) : min(30, max(5, 2.5 + 0.33 * Double(count)))
  }

  /// The reply without its last part, " · 3 steps verified · 2.5s": that is for the log.
  static func words(_ message: String) -> String {
    message.replacingOccurrences(of: #"( ?· \d+( steps?)? verified(, \d+ not)?)?( ?· \d+(\.\d+)?s)?$"#, with: "", options: .regularExpression)
      .trimmingCharacters(in: .whitespacesAndNewlines)
  }
  /// Does it end with a question? What comes after that, such as a smiley, has no letters.
  static func asks(_ message: String) -> Bool {
    let words = words(message)
    guard let mark = words.lastIndex(where: { "?？؟".contains($0) }) else { return false }
    return !words[mark...].contains { $0.isLetter || $0.isNumber }
  }

  /// Beside the window in front, on the side with more room. When it fills the screen: at the right
  /// edge, or at the left one while the pointer is over there. A fifth down from the top, never
  /// over the island or near the pointer, and always whole.
  static func place(_ size: NSSize, in screen: NSRect, beside window: NSRect?, pointer: NSPoint, island: NSRect) -> NSPoint {
    let inside = screen.insetBy(dx: 16, dy: 16), window = window ?? screen
    let room = (left: max(0, window.minX - screen.minX), right: max(0, screen.maxX - window.maxX))
    let left = room.left < 60 ? inside.minX : max(inside.minX, window.minX - 16 - size.width)
    let right = room.right < 60 ? inside.maxX - size.width : min(inside.maxX - size.width, window.maxX + 16)
    let fills = max(room.left, room.right) < 60 || room.left == room.right
    let atRight = fills ? pointer.x < screen.minX + screen.width * 2 / 3 : room.right > room.left
    let level = screen.maxY - screen.height * 0.22 - size.height
    let near = NSRect(x: pointer.x - 60, y: pointer.y - 60, width: 120, height: 120)
    for x in atRight ? [right, left] : [left, right] {
      // Where it belongs, or else below the pointer, or above it.
      for y in [level, near.minY - size.height, near.maxY] {
        let spot = NSRect(origin: NSPoint(x: x.rounded(), y: y == near.maxY ? y.rounded(.up) : y.rounded(.down)), size: size)
        if inside.contains(spot), !spot.intersects(near), !spot.intersects(island.insetBy(dx: -8, dy: -8)) { return spot.origin }
      }
    }
    return NSPoint(x: atRight ? right : left, y: max(inside.minY, level))
  }
}

/// What the bar says, and where.
extension Composer {
  /// A word from the bar itself, right under the island. An empty one takes all bubbles away.
  func show(_ text: String) {
    guard !text.isEmpty, !away else { notice.close(); bubble.close(); return }
    let text = String(text.prefix(600))
    notice.say(text, for: Bubble.time(text, small: true)) { [panel] size in
      NSPoint(x: (panel.frame.midX - size.width / 2).rounded(), y: panel.frame.minY - 8 - size.height)
    }
  }
  /// What a task ended with, beside the window the person looks at. A question waits for its answer.
  func reply(_ text: String, about: String = "", from site: String = "", drawn: Drawing? = nil, asked: Bool = false, for time: Double? = nil) {
    guard !away else { return }
    let text = String(text.prefix(600))
    notice.close()
    bubble.say(text, about: about, from: site, drawn: drawn, for: time ?? Bubble.time(text, asked: asked)) { [weak self] size in
      guard let self, let own = self.barScreen else { return .zero }
      let window = Self.front()
      // The screen with most of that window, which need not be the one with the island.
      func shared(_ screen: NSScreen) -> CGFloat { window.map { $0.intersection(screen.frame) }.map { $0.width * $0.height } ?? 0 }
      let screen = NSScreen.screens.filter { shared($0) > 0 }.max { shared($0) < shared($1) } ?? own
      // The island as wide as it can get: it may grow while the reply is there.
      let island = NSRect(x: self.panel.frame.midX - Island.most / 2, y: self.panel.frame.minY, width: Island.most, height: Island.height)
      return Bubble.place(size, in: screen.visibleFrame, beside: window, pointer: Self.pointer(), island: island)
    }
  }
  /// The window in front that is not ours. Its frame and owner are all that is asked for, which
  /// needs no permission.
  static func front() -> NSRect? {
    guard let top = NSScreen.screens.first?.frame.maxY,
      let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else { return nil }
    for window in windows where window[kCGWindowLayer as String] as? Int == 0 && window[kCGWindowOwnerPID as String] as? Int32 != getpid() {
      if let bounds = window[kCGWindowBounds as String] as? [String: Any], let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary),
        rect.width >= 200, rect.height >= 150 { return NSRect(x: rect.minX, y: top - rect.maxY, width: rect.width, height: rect.height) }
    }
    return nil
  }
}
