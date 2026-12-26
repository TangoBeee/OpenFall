import AppKit
import QuartzCore

/// The one movement of the island and its bubbles: there in a fifth of a second, and never past it.
enum Spring {
  static let time = 0.2
  /// How much of the way is left after so many seconds.
  static func left(_ seconds: Double, _ time: Double = time) -> CGFloat {
    let t = 8 / time * max(0, seconds)
    return seconds >= time ? 0 : (1 + t) * exp(-t)
  }
  static func move(_ path: String, _ from: Any, _ to: Any, _ time: Double = time) -> CASpringAnimation {
    let spring = CASpringAnimation(keyPath: path), speed = 8 / time
    spring.stiffness = speed * speed
    spring.damping = 2 * speed
    spring.fromValue = from
    spring.toValue = to
    spring.duration = time
    return spring
  }
  /// Comes from a little smaller, out of this point of a view: 0 is its left or lower edge, 1 the other.
  static func grow(_ size: NSSize, from point: CGPoint, by small: CGFloat = 0.94) -> CASpringAnimation {
    move("transform", NSValue(caTransform3D: shrunk(size, to: point, by: small)), NSValue(caTransform3D: CATransform3DIdentity))
  }
  /// So much smaller, towards this point. The layer of a view turns and grows about its lower left corner.
  static func shrunk(_ size: NSSize, to point: CGPoint, by small: CGFloat) -> CATransform3D {
    CATransform3DScale(CATransform3DMakeTranslation(size.width * point.x * (1 - small), size.height * point.y * (1 - small), 0), small, small, 1)
  }
}

extension CALayer {
  /// Changes at once, without the fade that a layer makes of every change.
  static func quiet(_ change: () -> Void) {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    change()
    CATransaction.commit()
  }
  /// Goes from one value to another, after a while, and shows the first one until then.
  func go(_ path: String, _ from: Any?, _ to: Any?, _ seconds: Double, after: Double = 0, _ pace: CAMediaTimingFunctionName = .easeOut, as key: String? = nil) {
    let way = CABasicAnimation(keyPath: path)
    (way.fromValue, way.toValue, way.duration) = (from, to, seconds)
    way.timingFunction = CAMediaTimingFunction(name: pace)
    play(way, after: after, as: key ?? path)
  }
  func play(_ way: CAAnimation, after: Double = 0, as key: String) {
    if after > 0 { way.beginTime = convertTime(CACurrentMediaTime(), from: nil) + after; way.fillMode = .backwards }
    add(way, forKey: key)
  }
  /// The same, and it stays like that: for what is thrown away afterwards. One that `follows` another leaves
  /// it alone until then.
  func stay(_ way: CAAnimation, after: Double = 0, follows: Bool = false, as key: String) {
    (way.fillMode, way.isRemovedOnCompletion) = (follows ? .forwards : .both, false)
    way.beginTime = convertTime(CACurrentMediaTime(), from: nil) + after
    add(way, forKey: key)
  }
}

/// Openfall's mark as a bird in two parts, so that it can beat its wing.
final class Bird: CALayer {
  private let hinge = CALayer(), wing = CAShapeLayer(), trunk = CAShapeLayer()

  init(_ side: CGFloat) {
    super.init()
    bounds = CGRect(x: 0, y: 0, width: side, height: side)
    // Drawn like site/brand/openfall.svg, which counts from the top in a square of 64.
    let k = side / 64, sharp = NSScreen.screens.map(\.backingScaleFactor).max() ?? 2
    func at(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * k, y: (64 - y) * k) }
    let body = CGMutablePath(), sail = CGMutablePath()
    body.move(to: at(62, 9))
    body.addCurve(to: at(32, 47), control1: at(58, 30), control2: at(49, 41))
    for (x, y) in [(13, 61), (19, 42), (10, 36)] as [(CGFloat, CGFloat)] { body.addLine(to: at(x, y)) }
    body.addCurve(to: at(43, 23), control1: at(24, 38), control2: at(34, 32))
    body.closeSubpath()
    sail.move(to: at(3, 4))
    sail.addCurve(to: at(40, 22), control1: at(21, 5), control2: at(33, 11))
    sail.addLine(to: at(29, 32))
    sail.addCurve(to: at(3, 4), control1: at(17, 28), control2: at(9, 19))
    // The wing turns about the line where it joins: that line is the hinge's own horizontal.
    let joint = at(34.5, 27), slope = atan2(10.0, 11.0)
    var lie = CGAffineTransform(rotationAngle: -slope).translatedBy(x: -joint.x, y: -joint.y)
    wing.path = sail.copy(using: &lie)
    wing.fillColor = NSColor(srgbRed: 0.725, green: 0.718, blue: 0.682, alpha: 1).cgColor
    hinge.position = joint
    hinge.setAffineTransform(CGAffineTransform(rotationAngle: slope))
    hinge.addSublayer(wing)
    trunk.path = body
    trunk.fillColor = NSColor.ivory.cgColor
    for part in [wing, trunk] { part.contentsScale = sharp }
    for part in [hinge, trunk] { addSublayer(part) }
  }
  override init(layer: Any) { super.init(layer: layer) }
  required init?(coder: NSCoder) { nil }

  /// Beat after beat on its way somewhere; at work two beats and a glide.
  enum Way { case calm, fast }
  func fly(_ way: Way?) {
    guard let way else {
      guard wing.animation(forKey: "flap") != nil else { return }
      let was = wing.presentation()?.value(forKeyPath: "transform.rotation.x")
      wing.removeAnimation(forKey: "flap")
      removeAnimation(forKey: "bob")
      wing.go("transform.rotation.x", was, 0, 0.15, as: "settle")
      return
    }
    guard wing.animation(forKey: "flap") == nil else { return }
    let calm = way == .calm, flap = CAKeyframeAnimation(keyPath: "transform.rotation.x"), bob = CAKeyframeAnimation(keyPath: "transform.translation.y")
    // Down until its tip shows under the body: a wing that only goes behind it looks as if it were lost.
    flap.values = calm ? [0, 2.75, 0, 2.75, 0, 0] : [0, 2.75, 0]
    flap.keyTimes = calm ? [0, 0.13, 0.26, 0.39, 0.52, 1] : [0, 0.45, 1]
    bob.values = calm ? [0, 1.4, 0] : [0, 1.5, 0]
    bob.keyTimes = calm ? [0, 0.46, 1] : [0, 0.4, 1]
    for way in [flap, bob] {
      way.duration = calm ? 1.6 : 0.28
      way.repeatCount = .infinity
      way.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeInEaseOut), count: way.values!.count - 1)
      // A small thing needs no more pictures a second than this, and a slow Mac notices the difference.
      if calm { way.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 60, preferred: 30) }
    }
    wing.add(flap, forKey: "flap")
    add(bob, forKey: "bob")
  }
  /// Two beats and a small hop: something went well.
  func cheer() {
    let flap = CAKeyframeAnimation(keyPath: "transform.rotation.x"), hop = CAKeyframeAnimation(keyPath: "transform.translation.y")
    (flap.values, flap.keyTimes, flap.duration) = ([0, 2.75, 0, 2.75, 0], [0, 0.22, 0.45, 0.7, 1], 0.75)
    (hop.values, hop.keyTimes, hop.duration) = ([0, bounds.height * 0.13, 0], [0, 0.42, 1], 0.75)
    for way in [flap, hop] { way.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeInEaseOut), count: way.values!.count - 1) }
    wing.add(flap, forKey: "flap")
    add(hop, forKey: "bob")
  }
  /// In a film of so many seconds that repeats: beat after beat on its way, and two beats and a glide at work.
  func beat(fast: ClosedRange<Double>, calm: ClosedRange<Double>, of long: Double, since: Double) {
    let flap = CAKeyframeAnimation(keyPath: "transform.rotation.x")
    var (values, times) = ([0.0], [0.0])
    func beats(_ within: ClosedRange<Double>, _ one: Double, rest: Double) {
      var (at, count) = (within.lowerBound, 0)
      while at + one <= within.upperBound {
        values += [0, 2.75, 0]
        times += [at, at + one * 0.45, at + one]
        count += 1
        at += one + (count % 2 == 0 ? rest : 0)
      }
    }
    beats(fast, 0.28, rest: 0)
    beats(calm, 0.42, rest: 0.76)
    (flap.values, flap.keyTimes, flap.duration) = (values + [0], (times + [long]).map { NSNumber(value: $0 / long) }, long)
    flap.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeInEaseOut), count: values.count)
    (flap.repeatCount, flap.beginTime) = (.infinity, since)
    wing.add(flap, forKey: "flap")
  }
  /// It shakes its head: that did not work.
  func shake() {
    let no = CAKeyframeAnimation(keyPath: "transform.rotation.z")
    no.values = [0, 0.3, -0.26, 0.2, -0.12, 0]
    no.duration = 0.5
    no.calculationMode = .cubic
    add(no, forKey: "shake")
  }
}

/// The island's edge. A light runs round it while it works; it glows while it waits for the person; and it
/// lights up once when something begins, is done, or went wrong.
final class Rim: CALayer {
  private let edge = CALayer(), ring = CALayer(), all = CALayer()
  /// The light on the edge itself, and the little of it that falls on the inside.
  private let spot = CAGradientLayer(), shine = CAGradientLayer()
  private var width: CGFloat = 0, colour = NSColor.ivory
  /// Since when the light runs, and how long it takes to go round.
  private var since = 0.0, lap = 0.0, turn = 0
  private(set) var runs = false
  /// What is as wide as the island.
  var parts: [CALayer] { [self, edge, ring] }

  override init() {
    super.init()
    for part in parts { (part.anchorPoint, part.cornerRadius) = (.zero, Island.height / 2) }
    masksToBounds = true
    (ring.borderWidth, ring.borderColor) = (1.75, .black)
    edge.mask = ring
    all.frame = CGRect(x: 0, y: 0, width: Island.most, height: Island.height)
    all.opacity = 0
    for (light, side, strength) in [(spot, 96, 1), (shine, 74, 0.22)] as [(CAGradientLayer, CGFloat, Float)] {
      light.type = .radial
      (light.startPoint, light.endPoint) = (CGPoint(x: 0.5, y: 0.5), CGPoint(x: 1, y: 1))
      light.bounds = CGRect(x: 0, y: 0, width: side, height: side)
      light.opacity = 0
      light.setValue(strength, forKey: "strength")
    }
    addSublayer(shine)
    addSublayer(edge)
    for light in [all, spot] { edge.addSublayer(light) }
    dye(.ivory)
  }
  override init(layer: Any) { super.init(layer: layer) }
  required init?(coder: NSCoder) { nil }

  func dye(_ to: NSColor) {
    colour = to
    CALayer.quiet {
      for light in [spot, shine] { light.colors = [1, 0.55, 0].map { to.withAlphaComponent($0).cgColor }; light.locations = [0, 0.35, 1] }
    }
  }
  /// The island has this width now.
  func fit(_ wide: CGFloat) {
    guard wide != width else { return }
    width = wide
    CALayer.quiet {
      for part in parts { part.bounds = CGRect(x: 0, y: 0, width: wide, height: Island.height) }
      for light in [spot, shine] { light.position = CGPoint(x: wide / 2, y: Island.height) }
    }
    if runs { round() }
  }
  /// The light runs, or goes out.
  func run(_ on: Bool) {
    guard on != runs else { return }
    runs = on
    turn += 1
    for light in [spot, shine] {
      let strength = light.value(forKey: "strength") as! Float, was = light.presentation()?.opacity ?? light.opacity
      CALayer.quiet { light.opacity = on ? strength : 0 }
      light.go("opacity", was, on ? strength : 0, 0.25)
    }
    if on { since = CACurrentMediaTime(); lap = 0; round(); return }
    // Unseen it need not run on.
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self, turn] in
      if let self, self.turn == turn { for light in [self.spot, self.shine] { light.removeAnimation(forKey: "lap") } }
    }
  }
  /// Once round, again and again, at about the same speed whatever the width. After a change of width it
  /// goes on from as far as it was.
  private func round() {
    let now = CACurrentMediaTime(), done = lap > 0 ? ((now - since) / lap).truncatingRemainder(dividingBy: 1) : 0
    lap = 1.1 + Double(2 * (width - Island.height) + .pi * Island.height) / 420
    since = now - done * lap
    let way = CAKeyframeAnimation(keyPath: "position")
    way.path = CGPath(roundedRect: CGRect(x: 0.5, y: 0.5, width: width - 1, height: Island.height - 1), cornerWidth: (Island.height - 1) / 2, cornerHeight: (Island.height - 1) / 2, transform: nil)
    way.calculationMode = .paced
    (way.duration, way.repeatCount) = (lap, .infinity)
    way.preferredFrameRateRange = CAFrameRateRange(minimum: 20, maximum: 60, preferred: 40)
    for light in [spot, shine] {
      way.beginTime = light.convertTime(since, from: nil)
      light.add(way, forKey: "lap")
    }
  }
  /// All of it glows, softly up and down where movement is welcome: it is the person's turn.
  func glow(_ on: Bool, _ still: Bool) {
    all.removeAnimation(forKey: "glow")
    CALayer.quiet { all.backgroundColor = colour.cgColor; all.opacity = on ? 1 : 0 }
    guard on, !still else { return }
    let pulse = CABasicAnimation(keyPath: "opacity")
    (pulse.fromValue, pulse.toValue, pulse.duration) = (1, 0.15, 0.8)
    (pulse.autoreverses, pulse.repeatCount) = (true, .infinity)
    pulse.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
    pulse.preferredFrameRateRange = CAFrameRateRange(minimum: 8, maximum: 30, preferred: 24)
    all.add(pulse, forKey: "glow")
  }
  /// It lights up and goes out again.
  func flash(_ with: NSColor? = nil) {
    guard all.opacity == 0 else { return }
    CALayer.quiet { all.backgroundColor = (with ?? colour).cgColor }
    all.go("opacity", 1, 0, 0.8, .easeIn, as: "flash")
  }
}

/// What is still seen of the island when it is gone, and the bird on its way to it. A window of its own that
/// lets every click through: the island itself is there, or away, at once.
final class Ghost {
  private(set) lazy var panel: NSPanel = {
    let panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    (panel.isOpaque, panel.backgroundColor, panel.hasShadow, panel.ignoresMouseEvents, panel.hidesOnDeactivate) = (false, .clear, false, true, false)
    // As high as Openfall's pointer: the engine knows that what is up there lets clicks through.
    panel.level = .screenSaver
    panel.sharingType = .none
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
    return panel
  }()
  private var turn = 0
  /// Folded up, and flown away.
  static let folds = 0.18, leaves = 0.72

  /// A clean stage over this part of the screen, in the screen's own points. It goes by itself.
  private func stage(_ rect: NSRect, _ seconds: Double, _ draw: (CALayer) -> Void) {
    turn += 1
    let view = NSView(frame: NSRect(origin: .zero, size: rect.size)), world = CALayer()
    view.wantsLayer = true
    world.anchorPoint = .zero
    world.bounds = rect
    CALayer.quiet {
      view.layer?.addSublayer(world)
      panel.contentView = view
      panel.setFrame(rect, display: false)
      draw(world)
    }
    panel.orderFrontRegardless()
    CATransaction.flush()
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self, turn] in
      if let self, self.turn == turn { self.clear() }
    }
  }
  func clear() {
    turn += 1
    panel.orderOut(nil)
    panel.contentView = nil
  }

  /// The island in this picture folds up round the bird. Then the bird flies off, or all goes up and out.
  func fold(_ picture: CGImage?, _ frame: NSRect, flies: Bool) {
    let middle = NSPoint(x: frame.midX, y: frame.midY)
    guard !Island.still() else {
      stage(frame, 0.16) { world in
        let last = CALayer()
        (last.frame, last.contents) = (frame, picture)
        world.addSublayer(last)
        last.stay(Self.fade(1, 0, 0.15), as: "fade")
      }
      return
    }
    let sky = flies ? NSRect(x: middle.x, y: middle.y - 60, width: 340, height: 140) : .null
    stage(frame.insetBy(dx: -8, dy: -12).union(sky), flies ? Self.leaves : Self.folds + 0.02) { world in
      let all = CALayer(), pill = CALayer(), stuff = CALayer(), bird = Bird(20)
      world.addSublayer(all)
      (pill.bounds, pill.position) = (CGRect(origin: .zero, size: frame.size), middle)
      (pill.backgroundColor, pill.cornerRadius, pill.masksToBounds) = (NSColor.night.cgColor, Island.height / 2, true)
      (pill.borderColor, pill.borderWidth) = (NSColor.ivory.withAlphaComponent(0.45).cgColor, 1)
      (stuff.frame, stuff.contents) = (pill.bounds, picture)
      pill.addSublayer(stuff)
      all.addSublayer(pill)
      all.addSublayer(bird)
      bird.position = middle
      pill.stay(Spring.move("bounds.size.width", frame.width, Island.height), as: "fold")
      bird.stay(Spring.move("position.x", frame.minX + 18, middle.x), as: "fold")
      stuff.stay(Self.fade(1, 0, 0.12), as: "fade")
      guard flies else {
        // The way it comes: from under the menu bar.
        all.stay(Spring.move("transform.translation.y", 0, 9), after: 0.05, as: "up")
        all.stay(Self.fade(1, 0, 0.12), after: 0.06, as: "fade")
        return
      }
      Self.outline(bird)
      bird.fly(.fast)
      let way = CGMutablePath(), up = CAKeyframeAnimation(keyPath: "position"), tilt = CAKeyframeAnimation(keyPath: "transform.rotation.z")
      way.move(to: middle)
      way.addCurve(to: NSPoint(x: middle.x + 300, y: middle.y + 62), control1: NSPoint(x: middle.x + 46, y: middle.y - 44), control2: NSPoint(x: middle.x + 150, y: middle.y - 26))
      (up.path, up.duration, up.calculationMode) = (way, Self.leaves - 0.17, .paced)
      up.timingFunction = CAMediaTimingFunction(controlPoints: 0.45, 0.1, 0.8, 0.75)
      (tilt.values, tilt.keyTimes, tilt.duration) = ([0, -0.5, 0.1, 0.25], [0, 0.25, 0.7, 1], up.duration)
      bird.stay(up, after: 0.15, follows: true, as: "way")
      bird.stay(tilt, after: 0.15, as: "tilt")
      bird.stay(Self.fade(1, 0, 0.12), after: Self.leaves - 0.14, as: "fade")
      pill.stay(Spring.move("transform.scale", 1, 0.4), after: 0.14, as: "small")
      pill.stay(Self.fade(1, 0, 0.12), after: 0.14, as: "fade")
    }
  }
  /// The bird flies from here to there. Says how long it takes.
  func fly(from start: NSPoint, to end: NSPoint) -> Double {
    let (dx, dy) = (end.x - start.x, end.y - start.y), seconds = min(0.75, 0.34 + hypot(dx, dy) / 1700)
    // Nearly straight up it swings to the right and back, with its beak up; from the side it dips and rises.
    let climb = max(0, atan2(dy, abs(dx)) / (.pi / 2)), swing = 70 * climb
    let first = NSPoint(x: start.x + dx * 0.35 + swing * 0.5, y: start.y + dy * 0.1 - 24), second = NSPoint(x: end.x - dx * 0.16 - 16 + swing, y: end.y - 48 - abs(dy) * 0.12)
    let xs = [start.x, end.x, first.x, second.x], ys = [start.y, end.y, first.y, second.y]
    let sky = NSRect(x: xs.min()! - 30, y: ys.min()! - 30, width: xs.max()! - xs.min()! + 60, height: ys.max()! - ys.min()! + 60)
    stage(sky, seconds + 0.1) { world in
      let bird = Bird(20), way = CGMutablePath(), fly = CAKeyframeAnimation(keyPath: "position"), tilt = CAKeyframeAnimation(keyPath: "transform.rotation.z")
      Self.outline(bird)
      bird.position = end
      world.addSublayer(bird)
      way.move(to: start)
      way.addCurve(to: end, control1: first, control2: second)
      (fly.path, fly.duration, fly.calculationMode) = (way, seconds, .paced)
      fly.timingFunction = CAMediaTimingFunction(controlPoints: 0.3, 0.4, 0.35, 1)
      (tilt.values, tilt.keyTimes, tilt.duration) = ([-0.35 + 0.35 * climb, -0.2 + 0.5 * climb, 0.3 + 0.6 * climb, 0], [0, 0.35, 0.75, 1], seconds)
      bird.fly(.fast)
      bird.stay(fly, as: "way")
      bird.stay(tilt, as: "tilt")
      bird.stay(Spring.move("transform.scale", 1.7, 1, seconds), as: "small")
      let shows = CAKeyframeAnimation(keyPath: "opacity")
      (shows.values, shows.keyTimes, shows.duration) = ([0, 1, 1, 0], [0, 0.1, NSNumber(value: seconds / (seconds + 0.08)), 1], seconds + 0.08)
      bird.stay(shows, as: "fade")
    }
    return seconds
  }
  /// Ivory on a white window would not be seen: the bird takes a little of its night along.
  private static func outline(_ bird: Bird) {
    (bird.shadowColor, bird.shadowOpacity, bird.shadowRadius, bird.shadowOffset) = (.black, 0.9, 2, .zero)
  }
  private static func fade(_ from: Double, _ to: Double, _ seconds: Double) -> CABasicAnimation {
    let fade = CABasicAnimation(keyPath: "opacity")
    (fade.fromValue, fade.toValue, fade.duration) = (from, to, seconds)
    return fade
  }
}
