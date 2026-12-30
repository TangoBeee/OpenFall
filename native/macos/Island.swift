import AppKit
import QuartzCore

extension NSColor {
  /// Openfall's mark and words, and the black they stand on.
  static let ivory = NSColor(srgbRed: 1, green: 0.992, blue: 0.949, alpha: 1)
  static let night = NSColor(srgbRed: 0.045, green: 0.045, blue: 0.042, alpha: 1)
  /// The tick.
  static let leaf = NSColor(srgbRed: 0.56, green: 0.88, blue: 0.62, alpha: 1)
  /// Auto mode, and something that went wrong.
  static let amber = NSColor(srgbRed: 1, green: 0.71, blue: 0.24, alpha: 1)
  static let ember = NSColor(srgbRed: 1, green: 0.43, blue: 0.36, alpha: 1)
}

/// Only a picture, and it acts at the press, not at the release: that is when it gives way a little.
class Picture: Control {
  override init(frame: NSRect) {
    super.init(frame: frame)
    title = ""
    isBordered = false
    focusRingType = .none
    wantsLayer = true
    sendAction(on: .leftMouseDown)
  }
  required init?(coder: NSCoder) { nil }
  override func sendAction(_ action: Selector?, to target: Any?) -> Bool {
    pop(0.82)
    return super.sendAction(action, to: target)
  }
  /// Comes back from a little smaller.
  func pop(_ small: CGFloat) {
    if !Island.still() { layer?.add(Spring.grow(bounds.size, from: CGPoint(x: 0.5, y: 0.5), by: small), forKey: "pop") }
  }
}

/// Openfall's mark. A click on it opens the field.
final class Mark: Picture {
  private let bird = Bird(20), check = CAShapeLayer()
  private var turn = 0
  /// The tick stands there just now, and the bird is away.
  private(set) var ticks = false
  /// The mark as a picture, for the menu bar.
  static let face: NSImage? = {
    #if CHECK_UI
      let url: URL? = URL(fileURLWithPath: "site/brand/openfall.svg")
    #else
      let url = Bundle.main.url(forResource: "openfall", withExtension: "svg")
    #endif
    return url.flatMap { NSImage(contentsOf: $0) }
  }()
  override var isFlipped: Bool { false }

  override init(frame: NSRect) {
    super.init(frame: frame)
    let path = CGMutablePath()
    path.addLines(between: [CGPoint(x: 8, y: 13.6), CGPoint(x: 12.2, y: 9.4), CGPoint(x: 20, y: 18.8)])
    (check.path, check.fillColor, check.strokeColor, check.lineWidth, check.lineCap, check.lineJoin, check.opacity) = (path, nil, NSColor.leaf.cgColor, 2.6, .round, .round, 0)
    (check.contentsScale, bird.position) = (NSScreen.screens.map(\.backingScaleFactor).max() ?? 2, CGPoint(x: 14, y: 14))
    for part in [bird, check] { layer?.addSublayer(part) }
    toolTip = "Type a request"
    setAccessibilityLabel("Ask Openfall")
  }
  required init?(coder: NSCoder) { nil }

  /// It is done, and plain to see: a tick for a moment, and no words.
  func tick() {
    wear(true)
    DispatchQueue.main.asyncAfter(deadline: .now() + 1.6) { [weak self, turn] in
      if let self, self.turn == turn { self.untick() }
    }
  }
  func untick() { if ticks { wear(false) } }
  /// The bird flies up out of the way, the tick is drawn; then it comes down again.
  private func wear(_ tick: Bool) {
    turn += 1
    guard tick != ticks else { return }
    ticks = tick
    CALayer.quiet { (check.opacity, bird.opacity) = tick ? (1, 0) : (0, 1) }
    bird.go("opacity", tick ? 1 : 0, tick ? 0 : 1, 0.15)
    check.go("opacity", tick ? 0 : 1, tick ? 1 : 0, 0.12)
    guard !Island.still() else { return }
    bird.add(Spring.move("transform.translation.y", tick ? 0 : 9, tick ? 9 : 0), forKey: "lift")
    if tick { check.go("strokeEnd", 0, 1, 0.26, after: 0.06, .easeInEaseOut) }
  }

  /// A sign of life while it works: it flies. Who wants fewer movements sees it fade a little and come back.
  func work(_ on: Bool) {
    let still = Island.still()
    bird.fly(on && !still ? .calm : nil)
    guard on, still else { layer?.removeAnimation(forKey: "breathe"); return }
    guard layer?.animation(forKey: "breathe") == nil else { return }
    let breath = CABasicAnimation(keyPath: "opacity")
    (breath.fromValue, breath.toValue, breath.duration) = (1, 0.35, 0.75)
    (breath.autoreverses, breath.repeatCount) = (true, .infinity)
    breath.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
    // Few pictures a second are enough for this, and a slow Mac notices the difference.
    breath.preferredFrameRateRange = CAFrameRateRange(minimum: 8, maximum: 30, preferred: 24)
    layer?.add(breath, forKey: "breathe")
  }
  func shake() { if !Island.still() { bird.shake() } }
}

/// The small way out, at the island's upper left corner. It is there while the pointer is over the island.
final class Shut: Picture {
  static let size: CGFloat = 15

  override init(frame: NSRect) {
    super.init(frame: frame)
    // At the release: whoever pressed it by mistake can still move away from it.
    sendAction(on: .leftMouseUp)
    image = NSImage(systemSymbolName: "xmark", accessibilityDescription: "Close")?.withSymbolConfiguration(.init(pointSize: 7, weight: .heavy))
    layer?.cornerRadius = Self.size / 2
    // A thin dark ring keeps it apart from the island and from whatever is behind.
    layer?.borderColor = NSColor.night.cgColor
    layer?.borderWidth = 1
    setAccessibilityLabel("Close Openfall")
    addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseEnteredAndExited], owner: self))
    light(false)
    isHidden = true
  }
  required init?(coder: NSCoder) { nil }

  /// Bright as soon as a click would close: like the way to stop.
  func light(_ on: Bool) {
    contentTintColor = on ? .night : .ivory
    layer?.backgroundColor = (on ? NSColor.ivory : NSColor(white: 0.36, alpha: 1)).cgColor
  }
  override func mouseEntered(with event: NSEvent) { light(true) }
  override func mouseExited(with event: NSEvent) { light(false) }
}

/// The round button at the right end: the microphone, the voice it hears, or a way to stop.
final class Knob: Picture {
  enum Face { case mic, hears, stop }
  private(set) var face: Face?
  private let bars = (0..<4).map { _ in CALayer() }
  /// The last moments of sound, newest first, from 0 to 1.
  private(set) var heard: [CGFloat] = [0, 0, 0, 0]
  /// Quiet, the bars are a small wave that stands still; the voice makes it grow and light up. How
  /// high each one stands by itself, and which of those moments it shows.
  private static let wave: [(rest: CGFloat, moment: Int)] = [(5, 1), (9, 0), (7, 2), (4, 3)]

  override init(frame: NSRect) {
    super.init(frame: frame)
    layer?.cornerRadius = 14
    for (i, bar) in bars.enumerated() {
      bar.backgroundColor = NSColor.ivory.cgColor
      bar.cornerRadius = 1.25
      bar.bounds.size = CGSize(width: 2.5, height: 3)
      bar.position = CGPoint(x: 14 + (CGFloat(i) - 1.5) * 4.5, y: 14)
      layer?.addSublayer(bar)
    }
  }
  required init?(coder: NSCoder) { nil }

  func turn(_ to: Face, _ hint: String) {
    toolTip = hint
    setAccessibilityLabel(hint)
    heard = [0, 0, 0, 0]
    guard to != face else { draw(); return }
    if face != nil {
      let change = CATransition()
      change.duration = 0.16
      layer?.add(change, forKey: "turn")
      pop(0.8)
    }
    face = to
    let name = to == .stop ? "stop.fill" : to == .mic ? "mic.fill" : nil
    image = name.flatMap {
      NSImage(systemSymbolName: $0, accessibilityDescription: hint)?
        .withSymbolConfiguration(.init(pointSize: 13, weight: .semibold))
    }
    contentTintColor = to == .stop ? .night : .ivory
    // Only the way to stop is bright: it is the one thing to find in a hurry.
    layer?.backgroundColor = (to == .stop ? NSColor.ivory : NSColor(white: 0.17, alpha: 1)).cgColor
    CALayer.quiet {
      bars.forEach { $0.isHidden = to != .hears }
      draw()
    }
  }
  /// How loud the voice is, from 0 to 1. It comes with every piece of sound: silence draws nothing.
  func hear(_ level: Double) {
    guard face == .hears else { return }
    let now = max(CGFloat(level), heard[0] > 0.05 ? heard[0] * 0.6 : 0), next = [now] + heard.dropLast()
    guard next != heard else { return }
    heard = next
    draw()
  }
  private func draw() {
    CATransaction.begin()
    CATransaction.setAnimationDuration(0.09)
    for (bar, (rest, moment)) in zip(bars, Self.wave) {
      let loud = heard[moment]
      bar.bounds.size.height = rest + (Island.still() ? 0 : (16 - rest) * loud)
      bar.opacity = Float(0.55 + 0.45 * min(1, 3 * loud))
    }
    CATransaction.commit()
  }
}

final class Entry: NSTextField {
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

/// The black island at the top centre: Openfall's mark, one line that says what it does now, and
/// one button. It is only as wide as what it shows. Core Animation moves it, and nothing in it
/// moves while it rests. In auto mode its edge is amber, and a small bolt stands in it.
final class Island: NSView {
  /// Resting or listening; with a line of text; with the field open.
  enum Form { case small, line, open }
  /// Nothing to do, at work, waiting for the person, or only on the watch for something that is still to come.
  enum Mood { case rests, works, waits, watches }
  static let height: CGFloat = 36, most: CGFloat = 440
  /// The person wants fewer movements, or Low Power Mode is on: things fade instead.
  static var still = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion || ProcessInfo.processInfo.isLowPowerModeEnabled }
  /// As wide as what it shows. In steps, so that a number that changes does not make it tremble.
  static func width(_ form: Form, text: CGFloat = 0) -> CGFloat {
    switch form {
    case .small: return 80
    case .line: return min(most, max(150, ((text + 82) / 4).rounded(.up) * 4))
    case .open: return 380
    }
  }

  let mark = Mark(), field = Entry(), mic = Knob(), shut = Shut()
  let recordMark = Control(title: "", target: nil, action: nil)
  private var watchMark: NSView?
  var watching: Bool {
    get { watchMark != nil }
    set {
      guard newValue != watching else { return }
      guard newValue else { watchMark?.removeFromSuperview(); watchMark = nil; return }
      let dot = NSView(frame: NSRect(x: 13, y: 3, width: 4, height: 4))
      dot.wantsLayer = true
      dot.layer?.backgroundColor = NSColor.leaf.cgColor
      dot.layer?.cornerRadius = 2
      dot.toolTip = "Automatic tasks waiting"
      body.addSubview(dot)
      watchMark = dot
    }
  }
  private let meter = NSView()
  private let modeTag = NSTextField(labelWithString: "")
  private(set) var runMode = ""
  private var modeGap: CGFloat { modeTag.isHidden ? 0 : ceil(modeTag.intrinsicContentSize.width) + 6 }
  func typingLevel(_ level: Double) { meter.frame.size.width = Self.still() ? 14 : 4 + 18 * level }
  func dictating(_ on: Bool) {
    guard meter.isHidden == on else { return }
    if on { near(false) }
    mark.isHidden = on
    mic.isHidden = on
    watchMark?.isHidden = on
    modeTag.isHidden = on || runMode.isEmpty
    meter.isHidden = !on
    line.lineBreakMode = on ? .byTruncatingHead : .byTruncatingTail
    if !on { line.stringValue = "" }
  }
  private let rim = Rim(), bolt = NSImageView()
  private let body = NSView(), middle = NSView(), line = NSTextField(labelWithString: "")
  /// The click between its buttons, and the pointer leaving it.
  var onPress: () -> Void = {}, onLeave: () -> Void = {}
  /// The pointer has come to it, and as long as it is there so is the way out.
  var onNear: () -> Void = {}
  private var close = false
  private(set) var mood = Mood.rests, auto = false
  /// The movements were left out when this mood began.
  private var calm = false
  private(set) var form = Form.small
  private(set) var width = Island.width(.small)
  /// The middle of its upper edge.
  private var top = NSPoint.zero
  /// The width it comes from, since when, and which change this is.
  private var from = Island.width(.small), since = 0.0, lasts = Spring.time, turn = 0
  var text: String { form == .line ? line.stringValue : "" }

  override init(frame: NSRect) {
    super.init(frame: frame)
    appearance = NSAppearance(named: .darkAqua)
    for view in [self, body, middle] { view.wantsLayer = true }
    body.layer?.backgroundColor = NSColor.night.cgColor
    body.layer?.cornerRadius = Self.height / 2
    // On a dark window only this line shows where it is.
    body.layer?.borderColor = Self.border(false)
    body.layer?.borderWidth = 1
    body.layer?.addSublayer(rim)
    bolt.image = NSImage(systemSymbolName: "bolt.fill", accessibilityDescription: "Auto mode")?.withSymbolConfiguration(.init(pointSize: 9, weight: .bold))
    bolt.contentTintColor = .amber
    bolt.wantsLayer = true
    bolt.isHidden = true
    middle.layer?.masksToBounds = true
    line.font = .systemFont(ofSize: 13, weight: .medium)
    line.textColor = .ivory
    line.lineBreakMode = .byTruncatingTail
    field.isBordered = false
    field.focusRingType = .none
    field.drawsBackground = false
    field.textColor = .ivory
    field.font = .systemFont(ofSize: 14, weight: .medium)
    field.usesSingleLineMode = true
    field.lineBreakMode = .byTruncatingTail
    (field.cell as? NSTextFieldCell)?.sendsActionOnEndEditing = false
    field.setAccessibilityLabel("Ask Openfall to control your computer")
    addSubview(body)
    meter.wantsLayer = true
    meter.layer?.backgroundColor = NSColor.white.cgColor
    meter.frame = NSRect(x: 11, y: 17, width: 4, height: 2)
    meter.isHidden = true
    modeTag.font = .systemFont(ofSize: 10, weight: .semibold)
    modeTag.isHidden = true
    for view in [middle, bolt, mark, modeTag, mic, meter, recordMark] { body.addSubview(view) }
    recordMark.isBordered = false
    recordMark.contentTintColor = .systemRed
    recordMark.font = .monospacedDigitSystemFont(ofSize: 12, weight: .semibold)
    recordMark.toolTip = "Stop screen recording"
    recordMark.setAccessibilityLabel("Stop screen recording")
    recordMark.isHidden = true
    // On top of it and not in it: the round end would cut off its corner.
    addSubview(shut)
    for view in [line, field] { view.isHidden = true; middle.addSubview(view) }
    addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseEnteredAndExited], owner: self))
    arrange(in: width)
  }
  required init?(coder: NSCoder) { nil }
  private static func border(_ auto: Bool) -> CGColor { auto ? NSColor.amber.withAlphaComponent(0.9).cgColor : NSColor.ivory.withAlphaComponent(0.45).cgColor }

  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func hitTest(_ point: NSPoint) -> NSView? {
    guard let hit = super.hitTest(point), hit !== self else { return nil }
    // Words that are being heard stand in the field too: a click on them opens it.
    return hit === mark || hit === mic || hit === recordMark || hit === shut && close || field.currentEditor() != nil && hit.isDescendant(of: field) ? hit : self
  }
  override func mouseDown(with event: NSEvent) { onPress() }
  override func mouseEntered(with event: NSEvent) { near(true) }
  override func mouseExited(with event: NSEvent) { near(false); onLeave() }

  /// Is the pointer over it? Then a small × comes to its upper left corner, and goes again with the pointer.
  func near(_ on: Bool) {
    guard on != close else { return }
    close = on
    guard on else {
      shut.light(false)
      guard window?.isVisible == true else { shut.isHidden = true; return }
      shut.layer?.stay(fade(1, 0, 0.12), as: "appear")
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.12) { [weak self] in if let self, !self.close { self.shut.isHidden = true } }
      return
    }
    onNear()
    shut.isHidden = false
    appear(shut, 0.12)
    shut.pop(0.4)
  }

  /// What it is about now. At work a light runs round its edge and the bird beats its wing. While it waits for
  /// the person all of its edge glows. For who wants fewer movements the edge only stays light. On the watch, which
  /// can take hours, nothing moves.
  func be(_ next: Mood) {
    let still = Self.still()
    guard next != mood || still != calm && next != .rests else { return }
    let began = mood == .rests && next == .works
    (mood, calm) = (next, still)
    mark.work(next == .works)
    rim.run(next == .works && !still)
    rim.glow(next == .waits, still)
    // They see at once that it has taken what they said.
    if began { rim.flash() }
  }
  /// It is done, or it did not work.
  func done() { mark.tick(); rim.flash(.leaf) }
  func failed() { mark.shake(); rim.flash(.ember) }
  func succeeded() { rim.flash(.leaf) }

  /// Auto mode shows all the time: nobody is asked then.
  func wear(auto on: Bool) {
    guard on != auto else { return }
    auto = on
    let was = body.layer?.presentation()?.borderColor ?? Self.border(!on)
    body.layer?.borderColor = Self.border(on)
    body.layer?.go("borderColor", was, Self.border(on), 0.4)
    rim.dye(on ? .amber : .ivory)
    toolTip = on ? "Auto mode: nothing is asked" : nil
    mark.setAccessibilityLabel(on ? "Ask Openfall. Auto mode is on" : "Ask Openfall")
    bolts()
    if on, mood == .rests { rim.flash() }
  }
  private func bolts() {
    let on = auto && form == .small
    guard bolt.isHidden == on else { return }
    bolt.isHidden = !on
    guard on else { return }
    appear(bolt, 0.15)
    if !Self.still() { bolt.layer?.add(Spring.grow(bolt.bounds.size, from: CGPoint(x: 0.5, y: 0.5), by: 0.3), forKey: "pop") }
  }

  func wear(mode: String) {
    let next = (mode == "preview" || mode == "guide") ? mode : ""
    guard next != runMode else { return }
    runMode = next
    let label = next == "preview" ? "Preview" : next == "guide" ? "Guide" : ""
    modeTag.stringValue = label
    modeTag.textColor = next == "preview" ? .amber : .leaf
    modeTag.isHidden = label.isEmpty || !meter.isHidden
    arrange(in: width)
  }

  /// Shows this, with the middle of its upper edge at `top`. Under the pointer it only gets wider:
  /// the stop button must not run away from a click.
  func take(_ next: Form, _ text: String, top at: NSPoint, pointer: NSPoint, jobs: [Work] = []) {
    guard let window else { return }
    let was = form, said = line.stringValue
    form = next
    if next == .line {
      line.stringValue = text
      if jobs.count > 1 {
        let styled = NSMutableAttributedString(string: text, attributes: [.foregroundColor: NSColor.ivory, .font: NSFont.systemFont(ofSize: 13, weight: .medium)])
        var start = 0
        for job in jobs {
          let length = (job.shortLabel as NSString).length + 2
          guard start + length <= styled.length else { break }
          styled.addAttribute(.foregroundColor, value: job.tint, range: NSRange(location:start,length:length))
          start += length + 2
        }
        line.attributedStringValue = styled
      }
    }
    let gap = modeGap
    var wide = Self.width(next, text: line.intrinsicContentSize.width) + recordingRoom + (next == .open ? 0 : gap)
    if was != .open, next != .open, window.isVisible, window.frame.contains(pointer) { wide = max(wide, width) }
    if next != was {
      line.isHidden = next != .line
      field.isHidden = next != .open
      if next != .small { appear(middle, 0.12) }
      bolts()
    } else if next == .line, text != said, window.isVisible {
      // New words push the old ones up and out.
      let turns = CATransition()
      if !Self.still() { (turns.type, turns.subtype) = (.push, .fromBottom) }
      turns.duration = 0.2
      turns.timingFunction = CAMediaTimingFunction(name: .easeOut)
      line.layer?.add(turns, forKey: "words")
    }
    // Its edge may have moved away from a pointer that stands still.
    defer { if close, !window.isVisible || !NSRect(x: at.x - wide / 2, y: at.y - Self.height, width: wide, height: Self.height).contains(pointer) { near(false) } }
    guard wide != width || at != top else {
      if middle.frame.width != max(0, width - 72 - recordingRoom - gap) { arrange(in: window.frame.width) }
      return
    }
    let moves = window.isVisible && at == top && !Self.still()
    // Whoever is at it already does not wait for the bird.
    if opensIn > 0 { for view in [body, mic, middle, bolt] { view.layer?.removeAnimation(forKey: "appear") } }
    from = moves ? now : wide
    since = CACurrentMediaTime()
    lasts = Spring.time
    turn += 1
    width = wide
    top = at
    // The same whole number of points on both sides of the middle, also when it was on its way.
    let room = (max(from, wide) / 2).rounded(.up) * 2
    fit(room)
    stretch(in: room)
    guard moves else { return }
    DispatchQueue.main.asyncAfter(deadline: .now() + Spring.time) { [weak self, turn] in
      if let self, self.turn == turn, self.window?.frame.width != self.width { self.fit(self.width) }
    }
  }
  /// How wide it is to the eye just now.
  private var now: CGFloat { width + (from - width) * Spring.left(CACurrentMediaTime() - since, lasts) }
  /// It is on the screen, but the bird has yet to come before it opens.
  var opensIn: Double { max(0, since - CACurrentMediaTime()) }

  /// The window has room for the island on its way, and is never wider than it once it is there:
  /// what the window covers, nobody can click. Both change in the same picture.
  private func fit(_ room: CGFloat) {
    NSAnimationContext.runAnimationGroup { context in
      context.duration = 0
      window?.setFrame(NSRect(x: (top.x - room / 2).rounded(), y: top.y - Self.height, width: room, height: Self.height), display: false)
      arrange(in: room)
    }
  }
  private var recordingRoom: CGFloat { recordMark.isHidden ? 0 : 55 }
  private func arrange(in room: CGFloat) {
    let tagW: CGFloat = modeTag.isHidden ? 0 : ceil(modeTag.intrinsicContentSize.width)
    let gap: CGFloat = tagW > 0 ? tagW + 6 : 0
    body.frame = NSRect(x: (room - width) / 2, y: 0, width: width, height: Self.height)
    rim.fit(width)
    bolt.frame = NSRect(x: tagW > 0 ? width - 48 - recordingRoom : width / 2 - 7, y: 11, width: 14, height: 14)
    mark.frame = NSRect(x: 4, y: 4, width: 28, height: 28)
    modeTag.frame = NSRect(x: 34, y: 12, width: tagW, height: 13)
    shut.frame = NSRect(x: body.frame.minX, y: Self.height - Shut.size, width: Shut.size, height: Shut.size)
    mic.frame = NSRect(x: width - 32, y: 4, width: 28, height: 28)
    recordMark.frame = NSRect(x: width - 86, y: 4, width: 52, height: 28)
    let free = width - 72 - recordingRoom - gap
    middle.frame = NSRect(x: 36 + gap, y: 0, width: max(0, free), height: Self.height)
    line.frame = NSRect(x: 0, y: 10, width: max(0, free - 6), height: 16)
    field.frame = NSRect(x: 0, y: 7, width: max(0, free - 4), height: 20)
  }
  /// From the width it had to the new one: the body, what is in it, and the button at its end.
  private func stretch(in room: CGFloat, after delay: Double = 0) {
    func move(_ layer: CALayer?, _ path: String, _ place: (CGFloat) -> CGFloat) {
      layer?.removeAnimation(forKey: path)
      if from != width { layer?.play(Spring.move(path, place(from), place(width), lasts), after: delay, as: path) }
    }
    // The layer of a view is placed by the corner it calls its anchor.
    func edge(_ view: NSView) -> CGFloat { view.layer?.anchorPoint.x ?? 0 }
    let gap = modeGap
    move(body.layer, "bounds.size.width") { $0 }
    move(body.layer, "position.x") { [a = edge(body)] in (room - $0) / 2 + a * $0 }
    move(middle.layer, "bounds.size.width") { max(0, $0 - 72 - recordingRoom - gap) }
    move(recordMark.layer, "position.x") { if recordMark.isHidden { return 0 }; return $0 - 60 }
    move(middle.layer, "position.x") { [a = edge(middle)] in 36 + gap + a * max(0, $0 - 72 - recordingRoom - gap) }
    move(mic.layer, "position.x") { [a = edge(mic)] in $0 - 32 + a * 28 }
    move(bolt.layer, "position.x") { [a = edge(bolt)] in (gap > 0 ? $0 - 48 - recordingRoom : $0 / 2 - 7) + a * 14 }
    move(shut.layer, "position.x") { [a = edge(shut)] in (room - $0) / 2 + a * Shut.size }
    for part in rim.parts { move(part, "bounds.size.width") { $0 } }
  }
  private func fade(_ from: Double, _ to: Double, _ seconds: Double) -> CABasicAnimation {
    let fade = CABasicAnimation(keyPath: "opacity")
    (fade.fromValue, fade.toValue, fade.duration) = (from, to, seconds)
    return fade
  }
  private func appear(_ view: NSView, _ seconds: Double, after delay: Double = 0) {
    view.layer?.play(fade(0, 1, seconds), after: delay, as: "appear")
  }
  /// It is back on the screen: round the bird it opens to both sides, as soon as the bird is there.
  func arrive(after delay: Double = 0) {
    appear(body, 0.1, after: delay)
    guard !Self.still(), width > Self.height else { return }
    (from, lasts, since) = (Self.height, 0.28, CACurrentMediaTime() + delay)
    turn += 1
    fit(width)
    stretch(in: width, after: delay)
    for view in [mic, middle, bolt] { appear(view, 0.14, after: delay + 0.08) }
    body.layer?.play(Spring.grow(body.bounds.size, from: CGPoint(x: 0.5, y: delay > 0 ? 0.5 : 1), by: delay > 0 ? 0.7 : 0.9), after: delay, as: "grow")
  }
  /// What it looks like just now.
  func picture() -> CGImage? {
    let sharp = window?.backingScaleFactor ?? 2, size = bounds.size
    guard let layer, let space = CGColorSpace(name: CGColorSpace.sRGB), let context = CGContext(data: nil, width: Int(size.width * sharp), height: Int(size.height * sharp), bitsPerComponent: 8, bytesPerRow: 0,
      space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    context.scaleBy(x: sharp, y: sharp)
    layer.render(in: context)
    return context.makeImage()
  }
}

/// What the island shows, and when it is there.
extension Composer {
  var field: Entry { island.field }
  var mic: Knob { island.mic }
  static var pointer = { NSEvent.mouseLocation }
  static var hasKeyboard = { (window: NSWindow) in window.isKeyWindow }
  static let idle = "Ask Openfall…", hearing = "Listening…", byName = "Say “Openfall” first…"

  /// A task, a picture of the screen or a live conversation is under way.
  var works: Bool { run != nil || captureID != nil || live != nil }
  /// Most things are done before anybody could read what they were.
  static let short = 0.85
  /// What it does now, or what it has to say while it waits. Resting and listening need no words, nor
  /// does a task that has only begun.
  var line: String {
    if let taskLine { return taskLine }
    let text = field.placeholderAttributedString?.string ?? ""
    // Until it is known that they were for it, the words themselves stand there.
    if works { return filler && ProcessInfo.processInfo.systemUptime - started < Self.short * (doubted ? 3 : 1) ? (doubted && !cancelled ? Self.quoted(lastText) : "") : text }
    return [Self.idle, Self.hearing, told].contains(text) ? "" : text
  }
  /// It cannot go on without the person.
  var waits: Bool { asking != nil || works && !watches && !filler && ["Waiting ", "Paused", "Please"].contains { line.hasPrefix($0) } }
  func layout() {
    guard let screen = barScreen else { return }
    // Below the menu bar; where that hides itself, below the camera.
    let top = min(screen.visibleFrame.maxY, screen.frame.maxY - screen.safeAreaInsets.top) - 6
    if let typingLine {
      panel.ignoresMouseEvents = !typing && island.recordMark.isHidden
      island.take(typing ? .open : .line, typingLine, top: NSPoint(x: screen.visibleFrame.midX.rounded(), y: top), pointer: .zero)
      return
    }
    let line = line
    island.wear(auto: autoWorks && live == nil)
    island.wear(mode: runMode)
    island.take(typing || heardAt > 0 && !works ? .open : line.isEmpty ? .small : .line, line,
                top: NSPoint(x: screen.visibleFrame.midX.rounded(), y: top), pointer: Self.pointer(), jobs: running)
    if works { island.mark.untick() }
    island.be(!works || !panel.isVisible ? .rests : waits ? .waits : watches ? .watches : .works)
  }

  /// The field opens and closes once before anybody can see it. The first time takes as long as
  /// two pictures on the screen, every other time less than one.
  func rehearse() {
    typing = true
    layout()
    panel.makeFirstResponder(field)
    island.display()
    CATransaction.flush()
    panel.makeFirstResponder(nil)
    typing = false
    layout()
    _ = ghost.panel
  }
  // The field stays enabled for a second request by clicking the body of the island.
  var runningWithoutInput: Bool { run != nil && asking == nil && !typing && field.stringValue.isEmpty }
  /// Opens the field with the cursor in it.
  func startTyping() {
    guard field.isEnabled else { return }
    typing = true
    layout()
    panel.makeKeyAndOrderFront(nil)
    if field.isEditable, field.currentEditor() == nil { panel.makeFirstResponder(field) }
    // On the screen first. Then connect to the agent, while the app you were in is still in front:
    // by the time you finish typing the connection is ready.
    CATransaction.flush()
    prewarm()
  }
  /// Leaves typing and gives the keyboard back. What was written stays for the next time.
  func stopTyping() {
    guard typing else { return }
    typing = false
    panel.makeFirstResponder(nil)
    if panel.isKeyWindow { panel.resignKey() }
    layout()
  }
  @objc func pressMark() { if !takesUp() && !runningWithoutInput { if typing { stopTyping() } else { startTyping() } } }
  /// The person went on somewhere else: an empty field closes, a half-written request stays.
  func windowDidResignKey(_ notification: Notification) {
    if notification.object as? NSWindow === panel, field.stringValue.isEmpty, !recording { stopTyping() }
  }

  /// Out of sight and nothing more: a running task goes on, listening goes on, and replies still come.
  func hide() {
    if screenRecordingSince != nil { stopTyping(); return }
    vanish()
    stopTyping()
    notice.close()
    bubble.tuck()
    layout()
  }
  /// The island is gone at once, and nothing waits for what is still seen of it: it folds up round the bird,
  /// which flies off when Openfall is closed.
  func vanish(flies: Bool = false) {
    guard panel.isVisible else { return }
    ghost.fold(island.picture(), panel.frame, flies: flies)
    panel.orderOut(nil)
    shortcutScreen = nil
    if shortcutHint && !works { rest() }
  }
  /// On the screen again, also for clicks and typing at once. At a start the bird flies in first, from here.
  func unhide(from start: NSPoint? = nil) {
    guard !panel.isVisible else { return }
    panel.orderFrontRegardless()
    layout()
    ghost.clear()
    island.arrive(after: start.map { Island.still() ? 0 : ghost.fly(from: $0, to: nest) } ?? 0)
    bubble.untuck()
    if !away, let (path, message) = screenRecordingNotice {
      screenRecordingNotice = nil
      showRecording(path, message)
    }
  }
  /// The middle of the island, and a place in the sky from where the bird comes.
  var nest: NSPoint { NSPoint(x: panel.frame.midX, y: panel.frame.midY) }
  var sky: NSPoint { NSPoint(x: nest.x - 430, y: nest.y - 30) }
}

extension Composer {
  func showTyping(_ text: String) {
    #if !CHECK_UI
    typingHide?.cancel()
    if typingLine == nil {
      typingRaised = !panel.isVisible
      island.dictating(true)
    }
    typingLine = text
    layout()
    if !panel.isVisible { panel.orderFrontRegardless(); island.arrive() }
    #endif
  }
  func flashTyping(_ text: String) { showTyping(text); hideTypingSoon() }
  func hideTypingSoon() {
    typingHide?.cancel()
    let hide = DispatchWorkItem { [weak self] in self?.clearTypingLine() }
    typingHide = hide
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.6, execute: hide)
  }
  func clearTypingLine() {
    typingHide?.cancel()
    typingHide = nil
    guard typingLine != nil else { return }
    typingLine = nil
    if typingRaised && !typing && island.recordMark.isHidden { panel.orderOut(nil) }
    panel.ignoresMouseEvents = false
    island.dictating(false)
    layout()
  }
}
