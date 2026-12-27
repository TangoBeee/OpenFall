import AppKit

/// What was asked for a later time: "after 5 hours send hi to Ana". The engine reads the time and keeps
/// it in one file on this Mac; here it is started when its time has come. Reminders are only shown.
extension Composer {
  struct Due: Equatable {
    var id = 0, at = 0.0, when = "", text = "", remind = false, late = 0.0
    /// Where it was asked, as the engine wrote it, for a task that speaks of "this" or "here".
    var place = "", kind = "", name = "", suffix = "", paused = false
    init?(_ v: [String: Any]) {
      guard let id = v["id"] as? Int, let at = v["at"] as? Double, let text = v["text"] as? String, !text.isEmpty else { return nil }
      (self.id, self.at, self.text) = (id, at, Composer.oneLine(text, 700))
      (when, remind, late) = (v["when"] as? String ?? "", v["remind"] as? Bool ?? false, v["late"] as? Double ?? 0)
      paused = v["paused"] as? Bool ?? false
      if let event = v["event"] as? [String: String] {
        (kind, name, suffix) = (event["kind"] ?? "", event["name"] ?? "", event["suffix"] ?? "")
      }
      if let there = v["place"] as? [String: Any], let json = try? JSONSerialization.data(withJSONObject: there) { place = String(decoding: json, as: UTF8.self) }
    }
  }
  /// After that much time it may not be wanted any more: the person is told, and says whether to do it.
  static let tooLate = 1800.0

  var clockEnabled: Bool { automatic ? signals != nil : timers }
  /// All that waits, soonest first.
  func waiting() -> [Due] {
    guard clockEnabled, let all = try? JSONSerialization.jsonObject(with: Data(askLater([automatic ? "list" : "timers"]).utf8)) as? [[String: Any]] else { return [] }
    return all.compactMap(Due.init)
  }
  func wokeLater() {
    suppressUntil = now + 3
    signals?.pending.removeAll()
    planLater()
  }
  func planLater() {
    laterTimer?.invalidate()
    laterTimer = nil
    stopCallWatch?(); stopCallWatch = nil
    guard clockEnabled else { return }
    let all = waiting()
    if !automatic { timers = !all.isEmpty }
    signals?.update(all, self)
    island.watching = all.contains { !$0.paused }
    if signals?.pending.isEmpty == false { wakeLater(in: 0.2); return }
    guard let next = all.filter({ $0.kind.isEmpty && !$0.paused }).map(\.at).min() else { return }
    // Not further ahead than some minutes: the clock may be set, and a sleeping Mac counts no time.
    wakeLater(in: min(max(next - Date().timeIntervalSince1970, 0.2), 300))
  }
  func wakeLater(in seconds: Double) {
    laterTimer?.invalidate()
    guard clockEnabled else { return }
    let timer = Timer(timeInterval: seconds, repeats: false) { [weak self] _ in self?.startLater() }
    RunLoop.main.add(timer, forMode: .common)
    laterTimer = timer
  }
  /// Nothing else is going on, and somebody could see it: a locked screen can be neither read nor used. A watch over
  /// a chat is nothing that has to be waited for: it can take hours.
  var freeForLater: Bool { Self.attended() && !SoundUse.busyForTask && idleForLater }
  private var idleForLater: Bool {
    (running.isEmpty && run == nil || running.count == 1 && running.first === work && watches && !work.automatic) && live == nil && captureID == nil && asking == nil && !recording && !settingUp && dragHelp == nil
      && field.stringValue.isEmpty && heardAt == 0 && quietForTask && browserTarget == nil && selection == nil && warmable.contains(agent)
  }
  func startLater() {
    guard clockEnabled else { return }
    laterTimer?.invalidate()
    laterTimer = nil
    guard Self.attended() else { return }
    if SoundUse.busyForTask {
      #if !CHECK_UI
      if stopCallWatch == nil {
        stopCallWatch = SoundUse.watchCall { [weak self] in self?.planLater() }
        if !SoundUse.busyForTask { planLater() }
      }
      #endif
      return
    }
    signals?.expire(Date().timeIntervalSince1970)
    if signals?.pending.isEmpty == false, now < suppressUntil { wakeLater(in: suppressUntil - now); return }
    guard idleForLater else { wakeLater(in: 3); return }
    if let signals {
      while let hit = signals.pending.first, !signals.valid(hit) { signals.pending.removeFirst() }
    }
    let hit = signals?.pending.first
    let due = waiting().filter { row in
      !row.paused && (hit.map { row.id == $0.id } ?? (row.kind.isEmpty && row.at <= Date().timeIntervalSince1970))
    }
    guard !due.isEmpty else { planLater(); return }
    // A reminder can be shown without interrupting an active task.
    if run != nil, !due.allSatisfy(\.remind) {
      if watches && !cancelled { leftWatch = true; stop(work) }
      wakeLater(in: 3)
      return
    }
    // From here on it is crossed off: whatever happens, it is not done twice.
    let args = hit.map { ["event", String($0.id)] } ?? [automatic ? "take" : "timer"]
    if hit != nil { signals?.pending.removeFirst() }
    guard let v = try? JSONSerialization.jsonObject(with: Data(askLater(args).utf8)) as? [String: Any], let due = Due(v) else { planLater(); return }
    if let hit, due.kind == "file", !due.remind {
      guard hit.inode != 0, let data = try? JSONSerialization.data(withJSONObject: [due.name, due.suffix, String(hit.inode)]) else { show("Couldn’t identify the new file."); planLater(); return }
      laterFile = " " + String(decoding: data, as: UTF8.self)
    }
    if hit != nil {
      suppressUntil = now + 3
      if !due.remind { signals?.fired(due) }
    }
    begin(due)
    laterFile = ""
    if run == nil { planLater() }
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
    // This is only about lateness. Every risky step still asks.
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
    dropWarm()
    work = Work()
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
    for due in all {
      let item = add(menu, "\(due.when) · \(String(due.text.prefix(50)))", #selector(cancelLater(_:)), String(due.id))
      item.toolTip = "Cancel this reminder or task"
    }
    return menu
  }
}
