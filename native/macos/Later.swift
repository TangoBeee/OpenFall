import AppKit

/// What was asked for a later time: "after 5 hours send hi to Ana". The engine reads the time and keeps
/// it in one file on this Mac; here it is started when its time has come. Reminders are only shown.
extension Composer {
  struct Due: Equatable {
    var id = 0, at = 0.0, when = "", text = "", remind = false, late = 0.0, job = false
    /// Where it was asked, as the engine wrote it, for a task that speaks of "this" or "here".
    var place = "", kind = "", name = "", suffix = "", paused = false
    init?(_ v: [String: Any]) {
      guard let id = v["id"] as? Int, let at = v["at"] as? Double, let text = v["text"] as? String, !text.isEmpty else { return nil }
      (self.id, self.at, self.text) = (id, at, Composer.oneLine(text, 700))
      (when, remind, late) = (v["when"] as? String ?? "", v["remind"] as? Bool ?? false, v["late"] as? Double ?? 0)
      paused = v["paused"] as? Bool ?? false
      job = v["job"] as? Bool ?? false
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
  enum WindowWatchAction: Equatable {
    case match
    case retry
    case cancel(String)
  }
  /// Pure decision: which window watches must be started and which stopped, capped at `limit`.
  static func windowWatchSync(rows: [Due], running: Set<Int>, pendingHits: Set<Int>, limit: Int = 3) -> (start: [Int], stop: [Int]) {
    let wanted = Array(rows.filter { $0.kind == "window" && !$0.paused }.map(\.id).prefix(limit))
    let wantedSet = Set(wanted)
    let stop = running.filter { !wantedSet.contains($0) }.sorted()
    let start = wanted.filter { !running.contains($0) && !pendingHits.contains($0) }
    return (start, stop)
  }
  /// Pure decision: what one output line (or unexpected exit) from `openfall later watch` leads to.
  static func windowWatchOutcome(line: String?, retries: Int) -> WindowWatchAction {
    let text = (line ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    if text == "matched" { return .match }
    if text == "closed" { return .cancel("That window was closed, so I stopped watching it.") }
    if text == "expired" { return .cancel("I stopped watching that window after 8 hours.") }
    if text.hasPrefix("refused") {
      let why = text.dropFirst("refused".count).trimmingCharacters(in: .whitespaces)
      return .cancel(why.isEmpty ? "I can’t watch that window, so I stopped." : why)
    }
    if retries < 1 { return .retry }
    return .cancel("The window watch stopped unexpectedly, so I cancelled it.")
  }
  func stopAllWindowWatches() {
    let stops = Array(windowWatches.values)
    windowWatches.removeAll()
    windowWatchRetries.removeAll()
    windowHits.removeAll()
    for stop in stops { stop() }
  }
  func syncWindowWatches(_ all: [Due]) {
    let active = Set(all.filter { !$0.paused }.map(\.id))
    windowHits.removeAll { !active.contains($0) }
    let (start, stop) = Self.windowWatchSync(rows: all, running: Set(windowWatches.keys), pendingHits: Set(windowHits))
    for id in stop {
      let end = windowWatches.removeValue(forKey: id)
      windowWatchRetries.removeValue(forKey: id)
      end?()
    }
    for id in start {
      if let end = startWindowWatch(id, { [weak self] line in self?.handleWindowWatchEnd(id: id, line: line) }) {
        windowWatches[id] = end
      }
    }
  }
  func handleWindowWatchEnd(id: Int, line: String?) {
    guard windowWatches.removeValue(forKey: id) != nil else { return }
    let retries = windowWatchRetries[id] ?? 0
    switch Self.windowWatchOutcome(line: line, retries: retries) {
    case .match:
      windowWatchRetries.removeValue(forKey: id)
      if !windowHits.contains(id) { windowHits.append(id) }
      wakeLater(in: 0.2)
    case .retry:
      windowWatchRetries[id] = retries + 1
      planLater()
    case .cancel(let message):
      windowWatchRetries.removeValue(forKey: id)
      _ = askLater(["cancel", String(id)])
      planLater()
      reply(message, for: 60)
    }
  }
  func spawnWindowWatch(_ id: Int, done: @escaping (String?) -> Void) -> (() -> Void)? {
    guard let path = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return nil }
    let p = Process(), out = Pipe(), feed = Pipe()
    p.executableURL = path
    var args = ["later", "watch", String(id), "--provider", agent]
    if !model.isEmpty { args += ["--model", model] }
    p.arguments = args
    p.standardOutput = out
    p.standardInput = feed
    _ = fcntl(feed.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    // Stop queues behind launch. A late exit must not remove a new watch with the same id.
    let queue = DispatchQueue(label: "Openfall.windowWatch")
    var cancelled = false
    let report: (String?) -> Void = { line in
      DispatchQueue.main.async { if !cancelled { done(line) } }
    }
    p.terminationHandler = { _ in
      let data = out.fileHandleForReading.readDataToEndOfFile()
      let text = String(decoding: data, as: UTF8.self)
      let line = text.split(whereSeparator: \.isNewline).first.map { String($0).trimmingCharacters(in: .whitespaces) }
      queue.async { try? feed.fileHandleForWriting.close() }
      report(line)
    }
    queue.async {
      do { try p.run() } catch { report(nil) }
    }
    return {
      cancelled = true
      queue.async {
        try? feed.fileHandleForWriting.close()
        if p.isRunning { p.terminate() }
      }
    }
  }

  func planLater() {
    laterTimer?.invalidate()
    laterTimer = nil
    stopCallWatch?(); stopCallWatch = nil
    guard clockEnabled else {
      stopAllWindowWatches()
      if laterRows != [] {
        laterRows = []
        refreshMenuState()
      }
      return
    }
    let all = waiting()
    if !automatic { timers = !all.isEmpty }
    if laterRows != all {
      laterRows = all
      refreshMenuState()
    }
    signals?.update(all, self)
    syncWindowWatches(all)
    island.watching = all.contains { !$0.paused }
    if signals?.pending.isEmpty == false || !windowHits.isEmpty { wakeLater(in: 0.2); return }
    guard let next = all.filter({ $0.kind.isEmpty && !$0.paused }).map(\.at).min() else { return }
    // Not further ahead than some minutes: the clock may be set, and a sleeping Mac counts no time.
    wakeLater(in: min(max(next - Date().timeIntervalSince1970, 0.2), 300))
  }
  func wakeLater(in seconds: Double) {
    laterTimer?.invalidate()
    guard clockEnabled else { return }
    let timer = Timer(timeInterval: seconds, repeats: false) { [weak self] _ in self?.startLater() }
    timer.tolerance = seconds > 10 ? 0.5 : 0.1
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
    if (signals?.pending.isEmpty == false || !windowHits.isEmpty), now < suppressUntil { wakeLater(in: suppressUntil - now); return }
    guard idleForLater else { wakeLater(in: 3); return }
    if let wid = windowHits.first {
      let due = waiting().filter { !$0.paused && $0.id == wid }
      guard !due.isEmpty else { windowHits.removeFirst(); planLater(); return }
      if run != nil, !due.allSatisfy(\.remind) {
        if watches && !cancelled { leftWatch = true; stop(work) }
        wakeLater(in: 3)
        return
      }
      windowHits.removeFirst()
      guard let v = try? JSONSerialization.jsonObject(with: Data(askLater(["event", String(wid)]).utf8)) as? [String: Any], let claimed = Due(v) else { planLater(); return }
      suppressUntil = now + 3
      begin(claimed)
      if run == nil { planLater() }
      return
    }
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
    // The next piece of a job is what the person asked for, not something that starts by itself.
    (laterPlace, laterStarts) = (due.place, !due.job)
    launch(due.text, nil)
    (laterPlace, laterStarts) = ("", false)
    if run != nil, !due.job { show("⏰ " + short + (leftWatch ? "\nI stopped watching the chat for this." : "")) }
    leftWatch = false
  }
  @objc func cancelLater(_ item: NSMenuItem) {
    guard let id = item.representedObject as? String else { return }
    let reply = askLater(["cancel", id])
    planLater()
    show(reply.hasPrefix("Nothing") ? reply : "Cancelled 👍")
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
