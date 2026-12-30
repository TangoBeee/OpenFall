import AppKit

/// Auto mode: Openfall asks nothing any more, also not before what cannot be undone. Only the person can
/// switch it on, and each time a window says what that means; words alone never do it. Off is one word.
/// What a request does not cover is still left out: the engine holds each step against the words of it.
extension Composer {
  var auto: Bool { setupDefaults.bool(forKey: "openfall.auto") }
  /// Not for an agent that drives Openfall from outside: there nobody knows what the person said.
  var autoWorks: Bool { auto && warmable.contains(agent) }

  private static let autoOn: Set<String> = ["on", "turn", "switch", "enable", "start", "activate", "use", "go", "set", "begin", "chalu", "shuru", "karo", "kar", "do", "kardo", "karna"]
  private static let autoOff: Set<String> = ["off", "disable", "stop", "exit", "end", "leave", "deactivate", "quit", "no", "not", "don't", "cancel", "without", "band", "bandh", "hatao"]
  /// "Auto mode on", "please turn off auto mode": does the sentence switch it, and say nothing else?
  static func autoWish(_ said: String) -> Bool? {
    let polite: Set<String> = ["please", "now", "the", "a", "hey", "hi", "ok", "okay", "can", "could", "would", "will", "you", "just", "to", "into", "in", "your", "my", "openfall", "openfall's", "again", "thanks", "mode", "auto", "automode", "automatic", "i", "i'd", "want", "need", "like", "have", "let's", "lets", "it", "be", "put"]
    let words = Ear.words(said.replacingOccurrences(of: "’", with: "'").replacingOccurrences(of: "-", with: " "))
    guard words.count <= 12, words.contains("automode") || zip(words, words.dropFirst()).contains(where: { ["auto", "automatic"].contains($0) && $1 == "mode" }) else { return nil }
    let rest = words.filter { !polite.contains($0) }
    guard rest.allSatisfy({ autoOn.contains($0) || autoOff.contains($0) }) else { return nil }
    return !rest.contains(where: autoOff.contains)
  }
  /// True when these words were about auto mode or Look settings, and are dealt with.
  func switches(_ said: String) -> Bool {
    if let change = Self.lookWish(said) {
      if fed, run == nil { dropWarm() }
      applyLookWish(change)
      return true
    }
    if let page = Self.boardWish(said) {
      if fed, run == nil { dropWarm() }
      openBoard(page)
      return true
    }
    guard let on = Self.autoWish(said) else { return false }
    // What was begun on the first of them was no request.
    if fed, run == nil { dropWarm() }
    if on { offerAuto() } else { setAuto(false) }
    return true
  }

  // MARK: - Look settings (colour, word size, cursor speed)

  static let lookColors: [(id: String, title: String, rgb: (Double, Double, Double), lightInk: Bool)] = [
    ("usual", "Usual", (0.25, 0.55, 1.0), true),
    ("orange", "Orange", (1.0, 122.0 / 255.0, 69.0 / 255.0), false),
    ("blue", "Blue", (29.0 / 255.0, 100.0 / 255.0, 232.0 / 255.0), true),
    ("green", "Green", (46.0 / 255.0, 204.0 / 255.0, 89.0 / 255.0), false),
    ("red", "Red", (217.0 / 255.0, 45.0 / 255.0, 45.0 / 255.0), true),
    ("purple", "Purple", (138.0 / 255.0, 63.0 / 255.0, 214.0 / 255.0), true),
    ("teal", "Teal", (32.0 / 255.0, 196.0 / 255.0, 184.0 / 255.0), false),
    ("yellow", "Yellow", (245.0 / 255.0, 196.0 / 255.0, 30.0 / 255.0), false),
  ]
  static let lookSizes: [(id: String, title: String)] = [("small", "Small"), ("usual", "Usual"), ("large", "Large")]
  static let lookSpeeds: [(id: String, title: String)] = [("calm", "Calm"), ("usual", "Usual"), ("fast", "Fast")]

  var lookColor: String {
    let raw = setupDefaults.string(forKey: "openfall.look.color")?.lowercased() ?? ""
    return Self.lookColors.contains(where: { $0.id == raw }) ? raw : "usual"
  }
  var lookSize: String {
    let raw = setupDefaults.string(forKey: "openfall.look.size")?.lowercased() ?? ""
    return Self.lookSizes.contains(where: { $0.id == raw }) ? raw : "usual"
  }
  var lookSpeed: String {
    let raw = setupDefaults.string(forKey: "openfall.look.speed")?.lowercased() ?? ""
    return Self.lookSpeeds.contains(where: { $0.id == raw }) ? raw : "usual"
  }

  /// Visual flight duration in seconds: never exceeds a landing time; "calm" only slows flights without one.
  static func lookFlightDuration(base: Double, hasLand: Bool, speed: String) -> Double {
    let speedFactor: Double
    switch speed.lowercased() {
    case "calm": speedFactor = 1.8
    case "fast": speedFactor = 0.45
    default: speedFactor = 1.0
    }
    let clamped = min(2.0, max(0.03, base))
    let factor = hasLand ? min(1.0, speedFactor) : speedFactor
    return min(hasLand ? clamped : 2.0, max(0.03, clamped * factor))
  }

  static var sendLookOverlay: (String, String, String, Bool) -> Void = { c, s, sp, sample in
    CursorOverlay.shared.look(color: c, size: s, speed: sp, sample: sample)
  }
  private static let lookQueue = DispatchQueue(label: "app.openfall.look", qos: .utility)
  static var writeLookFile: (String, String, String) -> Void = { c, s, sp in
    lookQueue.async {
      guard let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else { return }
      let dir = support.appendingPathComponent("openfall")
      try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      let json = "{\"color\":\"\(c)\",\"size\":\"\(s)\",\"speed\":\"\(sp)\"}\n"
      let dest = dir.appendingPathComponent("look.json")
      try? Data(json.utf8).write(to: dest, options: .atomic)
    }
  }

  func setLook(color: String? = nil, size: String? = nil, speed: String? = nil, sample: Bool = true) {
    let c = color.flatMap { id in Self.lookColors.contains(where: { $0.id == id }) ? id : nil } ?? lookColor
    let s = size.flatMap { id in Self.lookSizes.contains(where: { $0.id == id }) ? id : nil } ?? lookSize
    let sp = speed.flatMap { id in Self.lookSpeeds.contains(where: { $0.id == id }) ? id : nil } ?? lookSpeed
    setupDefaults.set(c, forKey: "openfall.look.color")
    setupDefaults.set(s, forKey: "openfall.look.size")
    setupDefaults.set(sp, forKey: "openfall.look.speed")
    Self.writeLookFile(c, s, sp)
    Self.sendLookOverlay(c, s, sp, sample)
  }

  enum LookWish: Equatable { case color(String), size(String), speed(String) }

  static func lookWish(_ said: String) -> LookWish? {
    let polite: Set<String> = [
      "please", "now", "the", "a", "an", "hey", "hi", "ok", "okay", "can", "could", "would", "will",
      "you", "just", "to", "in", "into", "your", "openfall", "openfall's", "openfalls", "make", "change",
      "set", "switch", "use", "turn", "be", "bit", "little", "for", "me", "color", "colour", "size",
      "speed", "text", "words", "of", "on", "screen", "back", "reset", "down", "up",
    ]
    let forbidden: Set<String> = [
      "draw", "drawing", "circle", "arrow", "box", "line", "underline", "highlight", "sketch",
      "open", "close", "delete", "remove", "click", "move", "point", "search", "find", "take",
      "write", "edit", "save", "what", "why", "how", "explain", "is", "are", "and", "then",
      "button", "app", "word", "pages", "docs", "chrome", "safari", "firefox", "window",
    ]
    let colorMap: [String: String] = [
      "orange": "orange", "blue": "blue", "green": "green", "red": "red",
      "purple": "purple", "violet": "purple", "teal": "teal", "cyan": "teal", "turquoise": "teal",
      "yellow": "yellow", "gold": "yellow",
    ]
    let sizeMap: [String: String] = [
      "small": "small", "smaller": "small", "tiny": "small",
      "medium": "usual",
      "large": "large", "larger": "large", "big": "large", "bigger": "large",
    ]
    let speedMap: [String: String] = [
      "calm": "calm", "slow": "calm", "slower": "calm", "gentle": "calm",
      "fast": "fast", "faster": "fast", "quick": "fast", "quicker": "fast",
    ]
    let words = Ear.words(said.replacingOccurrences(of: "’", with: "'").replacingOccurrences(of: "-", with: " "))
    guard !words.isEmpty, words.count <= 10 else { return nil }
    if words.count == 2 && words[1] == "notes" {
      switch words[0] {
      case "bigger", "larger": return .size("large")
      case "smaller": return .size("small")
      case "normal": return .size("usual")
      default: return nil
      }
    }
    guard !words.contains(where: forbidden.contains) else { return nil }
    let hasCursor = words.contains(where: { ["cursor", "pointer"].contains($0) })
    let hasOwner = words.contains(where: { ["your", "openfall's", "openfalls"].contains($0) })
    let hasNotes = hasOwner && words.contains(where: { ["notes", "labels", "captions", "drawings"].contains($0) })
    let hasNoteSize = hasOwner && words.contains("note") && words.contains("size") && !words.contains("in")
    let hasWords = hasOwner && (hasNoteSize || words.contains(where: { ["words", "text", "labels", "captions", "notes"].contains($0) }))
    guard hasCursor || hasNotes || hasWords else { return nil }
    let hasSpeedWord = words.contains("speed") || words.contains(where: { speedMap[$0] != nil })
    let hasSizeWord = words.contains("size") || words.contains(where: { sizeMap[$0] != nil })
    var foundColor: String?
    var foundSize: String?
    var foundSpeed: String?
    for w in words {
      if ["cursor", "pointer", "notes", "labels", "captions", "drawings"].contains(w) || (hasNoteSize && w == "note") || polite.contains(w) { continue }
      if ["default", "usual", "normal"].contains(w) {
        if hasCursor && hasSpeedWord { foundSpeed = "usual" }
        else if hasWords && (hasSizeWord || !hasCursor) { foundSize = "usual" }
        else if hasCursor || hasNotes { foundColor = "usual" }
        else { return nil }
        continue
      }
      if (hasCursor || hasNotes) && foundColor == nil, let c = colorMap[w] { foundColor = c; continue }
      if hasWords && foundSize == nil, let sz = sizeMap[w] { foundSize = sz; continue }
      if hasCursor && foundSpeed == nil, let sp = speedMap[w] { foundSpeed = sp; continue }
      return nil
    }
    switch (foundColor, foundSize, foundSpeed) {
    case (let c?, nil, nil): return .color(c)
    case (nil, let s?, nil): return .size(s)
    case (nil, nil, let sp?): return .speed(sp)
    default: return nil
    }
  }

  func applyLookWish(_ change: LookWish) {
    switch change {
    case .color(let c):
      setLook(color: c, sample: true)
      show("Cursor and drawings are \(c) now.")
    case .size(let s):
      setLook(size: s, sample: true)
      show("Screen words are \(s) now.")
    case .speed(let sp):
      setLook(speed: sp, sample: true)
      show("Cursor speed is \(sp) now.")
    }
  }
  @objc func toggleAuto() { if auto { setAuto(false) } else { offerAuto() } }

  /// The one question before it: a click, and never a key that somebody may just be pressing.
  static var warns: (NSAlert) -> Bool = { $0.runModal() == .alertFirstButtonReturn }
  func offerAuto() {
    guard warmable.contains(agent) else { show("\(currentAgent?.name ?? "This agent") cannot use auto mode"); return }
    guard !auto else { show("Auto mode is on. Say “auto mode off” to end it"); return }
    guard !offers else { show("Waiting for your choice."); return }
    offers = true
    // Whoever called this goes on first: it may be the microphone, or the menu that closes.
    DispatchQueue.main.async { [self] in
      let alert = NSAlert()
      alert.messageText = "Turn on auto mode?"
      alert.informativeText = """
        Openfall will not ask you anything any more. When you say “order it”, “pay the bill”, “send it” or “delete it”, it does that at once, and some of it cannot be undone.

        It still does only what you asked for. It never types passwords, card numbers or codes, and never pays twice for one request.

        “Auto mode off” ends it, or the switch in the menu.
        """
      alert.icon = NSImage(systemSymbolName: "bolt.circle.fill", accessibilityDescription: nil)?
        .withSymbolConfiguration(.init(pointSize: 48, weight: .regular).applying(.init(paletteColors: [.night, .amber])))
      let turnOn = alert.addButton(withTitle: "Turn On"), cancel = alert.addButton(withTitle: "Cancel")
      (turnOn.keyEquivalent, cancel.keyEquivalent) = ("", "\u{1b}")
      #if !CHECK_UI
      NSApp.activate(ignoringOtherApps: true)
      #endif
      let yes = Self.warns(alert)
      offers = false
      giveBack()
      if yes { setAuto(true) } else { show("Auto mode stays off.") }
      onAuto()
    }
  }
  func setAuto(_ on: Bool) {
    guard on != auto else { if !on { show("Auto mode is off 👍") }; return }
    setupDefaults.set(on, forKey: "openfall.auto")
    let word = on ? "auto on" : "auto off"
    // Also in the middle of a task, and for the engine that waits for the next one.
    tell(word)
    if let warm { Self.write("\u{1}" + word, to: warm.input) }
    log(word)
    layout()
    show(on ? "Auto mode is on ⚡️ I won’t ask any more" : "Auto mode is off 👍 I ask before risky steps again")
    onAuto()
  }
  static func write(_ line: String, to pipe: Pipe) { try? pipe.fileHandleForWriting.write(contentsOf: Data((line + "\n").utf8)) }
}
