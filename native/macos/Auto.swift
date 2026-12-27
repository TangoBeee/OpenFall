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
  /// True when these words were about auto mode, and are dealt with.
  func switches(_ said: String) -> Bool {
    guard let on = Self.autoWish(said) else { return false }
    // What was begun on the first of them was no request.
    if fed, run == nil { dropWarm() }
    if on { offerAuto() } else { setAuto(false) }
    return true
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

        “Auto mode off” ends it, or this menu.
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
