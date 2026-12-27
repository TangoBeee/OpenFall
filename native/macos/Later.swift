import AppKit

/// What was asked for a later time: "after 5 hours send hi to Ana". The engine reads the time and keeps
/// it in one file on this Mac; here it is started when its time has come. Reminders are only shown.
extension Composer {
  struct Due: Equatable {
    var id = 0, at = 0.0, when = "", text = "", remind = false, late = 0.0
    /// Where it was asked, as the engine wrote it, for a task that speaks of "this" or "here".
    var place = ""
    init?(_ v: [String: Any]) {
      guard let id = v["id"] as? Int, let at = v["at"] as? Double, let text = v["text"] as? String, !text.isEmpty else { return nil }
      (self.id, self.at, self.text) = (id, at, Composer.oneLine(text, 700))
      (when, remind, late) = (v["when"] as? String ?? "", v["remind"] as? Bool ?? false, v["late"] as? Double ?? 0)
      if let there = v["place"] as? [String: Any], let json = try? JSONSerialization.data(withJSONObject: there) { place = String(decoding: json, as: UTF8.self) }
    }
  }
  /// After that much time it may not be wanted any more: the person is told, and says whether to do it.
  static let tooLate = 1800.0

  /// All that waits, soonest first.
  func waiting() -> [Due] {
    guard let all = try? JSONSerialization.jsonObject(with: Data(askLater(["list"]).utf8)) as? [[String: Any]] else { return [] }
    return all.compactMap(Due.init)
  }
  /// Look again when the next one is due. Called at the start, after each task, and when the Mac wakes.
  func planLater() {
    laterTimer?.invalidate()
    laterTimer = nil
    guard let next = waiting().map(\.at).min() else { return }
    // Not further ahead than some minutes: the clock may be set, and a sleeping Mac counts no time.
    wakeLater(in: min(max(next - Date().timeIntervalSince1970, 0.2), 300))
  }
  func wakeLater(in seconds: Double) {
    laterTimer?.invalidate()
    let timer = Timer(timeInterval: seconds, repeats: false) { [weak self] _ in self?.startLater() }
    RunLoop.main.add(timer, forMode: .common)
    laterTimer = timer
  }
  /// Nothing else is going on, and somebody could see it: a locked screen can be neither read nor used. A watch over
  /// a chat is nothing that has to be waited for: it can take hours.
  var freeForLater: Bool {
    (run == nil || watches) && live == nil && captureID == nil && asking == nil && !recording && !settingUp && dragHelp == nil
      && field.stringValue.isEmpty && heardAt == 0 && Self.attended()
  }
  func startLater() {
    guard freeForLater else { wakeLater(in: 3); return }
    let due = waiting().filter { $0.at <= Date().timeIntervalSince1970 }
    guard !due.isEmpty else { planLater(); return }
    // A reminder is only shown, and the watch goes on. For anything else it ends, and they are told.
    if watches, !due.allSatisfy(\.remind) { leftWatch = true; stopRun(); wakeLater(in: 0.5); return }
    // From here on it is crossed off: whatever happens, it is not done twice.
    guard let v = try? JSONSerialization.jsonObject(with: Data(askLater(["take"]).utf8)) as? [String: Any], let due = Due(v) else { wakeLater(in: 60); return }
    begin(due)
    if run == nil { wakeLater(in: 5) }
  }
  func begin(_ due: Due) {
    if away {
      // It was put away: it comes back for this, but not with an open microphone.
      listening = false
      setupDefaults.set(false, forKey: "openfall.listening")
      comeBack()
    }
    unhide()
    if due.remind {
      #if !CHECK_UI
      NSSound(named: "Glass")?.play()
      #endif
      let late = due.late > 120 ? " (this was for \(due.when))" : ""
      reply("⏰ " + due.text + late, for: 60)
      return
    }
    let short = String(due.text.prefix(120))
    // "This" and "here" are somewhere else by now, or the agent cannot be told where they were.
    if !due.place.isEmpty, due.late > Self.tooLate || !warmable.contains(agent) {
      reply("I could not do this at \(due.when) 😴 “\(short)”. Ask me again when you are there.", for: 60)
      return
    }
    // In auto mode nobody is asked: up to two hours late it is done all the same, and after that it is told.
    if autoWorks, due.late > 4 * Self.tooLate {
      reply("“\(short)” was for \(due.when), and I could not do it then 😴 Ask me again if you still want it.", for: 60)
      return
    }
    if !autoWorks, due.late > Self.tooLate {
      let said = "“\(short)” was for \(due.when), and I could not do it then 😴 Shall I do it now?"
      (task, question, asked, lastExchange) = (due.text, said, true, now)
      reply(said, asked: true)
      return
    }
    unsure = false
    hearings = []
    asked = false
    (laterPlace, laterStarts) = (due.place, true)
    launch(due.text, nil)
    (laterPlace, laterStarts) = ("", false)
    if run != nil { show("⏰ " + short + (leftWatch ? "\nI stopped watching the chat for this." : "")) }
    leftWatch = false
  }
  @objc func cancelLater(_ item: NSMenuItem) {
    guard let id = item.representedObject as? String else { return }
    _ = askLater(["cancel", id])
    planLater()
    show("Cancelled 👍")
  }
  /// The rows of the menu: one for each that waits, and a click cancels it.
  func laterMenu(_ all: [Due]) -> NSMenu {
    let menu = NSMenu()
    menu.autoenablesItems = false
    for due in all.prefix(20) {
      let item = add(menu, "\(due.when) · \(String(due.text.prefix(50)))", #selector(cancelLater(_:)), String(due.id))
      item.toolTip = "Cancel this reminder or task"
    }
    return menu
  }
}
