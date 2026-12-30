import AppKit
import Network
import IOKit.ps

extension Composer {
  var automatic: Bool { setupDefaults.bool(forKey: "openfall.automatic") }

  @objc func toggleAutomatic() {
    guard !offers, running.isEmpty, run == nil, live == nil else { show("Finish the current task first."); return }
    if !automatic {
      guard warmable.contains(agent) else { show("Choose a built-in agent first."); return }
      offers = true
      defer { offers = false }
      let alert = NSAlert()
      alert.messageText = "Turn on Automatic tasks?"
      alert.informativeText = "Saved tasks can start while Openfall is open. I’ll still ask before risky steps, even in auto mode."
      alert.addButton(withTitle: "Turn On").keyEquivalent = ""
      alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
      guard Self.warns(alert), running.isEmpty, run == nil else { return }
    }
    dropWarm()
    setupDefaults.set(!automatic, forKey: "openfall.automatic")
    onAuto()
    resetAutomatic()
  }

  /// Enable automatic tasks after the person answered yes inside a running task or live session.
  /// Must only be called for our own running engine process on a request the bar sent itself.
  func enableAutomaticFromTask() {
    guard !automatic, warmable.contains(agent) else { return }
    dropWarm()
    setupDefaults.set(true, forKey: "openfall.automatic")
    onAuto()
    resetAutomatic()
    refreshMenuState()
  }

  func resetAutomatic() {
    laterTimer?.invalidate()
    laterTimer = nil
    signals = nil
    island.watching = false
    guard automatic else { timers = true; planLater(); return }
    guard askLater(["resume"]) == "Ready" else { show("Couldn’t resume automatic tasks."); return }
    signals = Signals()
    planLater()
  }

  static func quiet(_ typingAgo: Double, call: Bool, fullScreen: Bool) -> Bool {
    typingAgo >= 3 && !call && !fullScreen
  }

  static func presenting(_ options: NSApplication.PresentationOptions, captured: Bool) -> Bool {
    captured || !options.intersection([.fullScreen, .hideMenuBar, .hideDock]).isEmpty
  }

  var quietForTask: Bool {
    #if CHECK_UI
    return true
    #else
    return Self.quiet(CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .keyDown),
                      call: false, fullScreen: Self.presenting(NSApp.currentSystemPresentationOptions, captured: NSScreen.screens.contains {
                        guard let id = $0.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? UInt32 else { return false }
                        return CGDisplayIsInMirrorSet(id) != 0
                      }))
    #endif
  }
}

// One set of subscriptions for the current list. No event payload becomes a request.
final class Signals {
  struct Stamp: Equatable {
    let size, seconds, nanos: Int64
  }
  struct Hit: Equatable {
    let id: Int
    var inode: UInt64 = 0
    var stamp: Stamp?
    var at = Date().timeIntervalSince1970
  }
  private var current = [Int: (UInt64) -> Stamp?]()
  private var disarmed = Set<Int>()
  private weak var owner: Composer?
  func fired(_ row: Composer.Due) {
    if row.kind == "open" || row.kind == "quit" { disarmed.insert(row.id) }
  }
  func expire(_ time: Double) {
    pending.removeAll { time < $0.at || time - $0.at > 30 }
  }
  func valid(_ hit: Hit) -> Bool {
    hit.inode == 0 || current[hit.id]?(hit.inode) == hit.stamp
  }
  var pending = [Hit]()
  private var rows = [Composer.Due]()
  private var remove = [() -> Void]()
  private var receive: (Hit) -> Void = { _ in }
  private var plugged = false
  var level: Int?
  private var generation = 0
  deinit { for cancel in remove { cancel() } }

  func update(_ all: [Composer.Due], _ owner: Composer) {
    self.owner = owner
    let next = all.filter { !$0.kind.isEmpty && !$0.paused }
    pending.removeAll { hit in !next.contains { $0.id == hit.id } }
    guard rows.map(\.id) != next.map(\.id) else { return }
    rows = next
    current.removeAll()
    disarmed.formIntersection(rows.map(\.id))
    generation += 1
    for cancel in remove { cancel() }
    remove = []
    receive = { [weak owner, weak self] hit in
      guard let owner, let self, owner.signals === self, !owner.running.contains(where: { $0.automatic }),
        !owner.laterStarts, owner.now >= owner.suppressUntil, !self.disarmed.contains(hit.id),
        !self.pending.contains(where: { $0.id == hit.id && $0.inode == hit.inode }) else { return }
      // No more can start before the hits expire, even with three seconds between runs.
      guard self.pending.count < 10 else { return }
      self.pending.append(hit)
      if self.pending.count == 1 { owner.wakeLater(in: 0.2) }
    }
    #if !CHECK_UI
    let kinds = Set(rows.map(\.kind))
    for (kind, note) in [("open", NSWorkspace.didLaunchApplicationNotification), ("quit", NSWorkspace.didTerminateApplicationNotification)] where !kinds.isDisjoint(with: ["open", "quit"]) {
      observe(NSWorkspace.shared.notificationCenter, note) { [weak self] n in
        guard let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication, let name = app.localizedName else { return }
        self?.send(kind, name)
      }
    }
    if !kinds.isDisjoint(with: ["display", "undisplay"]) {
      var count = NSScreen.screens.count
      observe(.default, NSApplication.didChangeScreenParametersNotification) { [weak self] _ in
        let n = NSScreen.screens.count
        if n != count { self?.send(n > count ? "display" : "undisplay"); count = n }
      }
    }
    if !kinds.isDisjoint(with: ["online", "offline"]) {
      let monitor = NWPathMonitor()
      var last: Bool?
      monitor.pathUpdateHandler = { [weak self, generation] path in
        guard let self, generation == self.generation else { return }
        let up = path.status == .satisfied
        if let last, last != up { self.send(up ? "online" : "offline") }
        last = up
      }
      monitor.start(queue: .main)
      remove.append { monitor.cancel() }
    }
    if !kinds.isDisjoint(with: ["power", "battery", "battery_low"]) {
      plugged = Self.onPower()
      level = Self.battery()
      let callback: IOPowerSourceCallbackType = { ptr in
        guard let ptr else { return }
        let s = Unmanaged<Signals>.fromOpaque(ptr).takeUnretainedValue()
        let up = Signals.onPower()
        if up != s.plugged { s.plugged = up; s.send(up ? "power" : "battery") }
        s.drained(to: Signals.battery())
      }
      if let source = IOPSNotificationCreateRunLoopSource(callback, Unmanaged.passUnretained(self).toOpaque())?.takeRetainedValue() {
        CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
        remove.append { CFRunLoopSourceInvalidate(source) }
      }
    }
    for row in rows where row.kind == "file" {
      if !folder(row) { owner.show("Couldn’t watch that folder.") }
    }
    #endif
  }

  func send(_ kind: String, _ name: String = "") {
    guard let owner, !owner.running.contains(where: { $0.automatic }), !owner.laterStarts, owner.now >= owner.suppressUntil else { return }
    for row in rows where row.name.caseInsensitiveCompare(name) == .orderedSame {
      if row.kind == kind { receive(Hit(id: row.id)) }
      // Another launch needs an intervening quit, and conversely.
      else if kind == "open" && row.kind == "quit" || kind == "quit" && row.kind == "open" { disarmed.remove(row.id) }
    }
  }

  /// Only on the way down, once: 19 after 20, not 18 after 19.
  func drained(to now: Int?) {
    guard let now else { return }
    let was = level ?? now
    level = now
    for row in rows where row.kind == "battery_low" { if let limit = Int(row.name), was >= limit, now < limit { receive(Hit(id: row.id)) } }
  }
  static func battery() -> Int? {
    guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let all = IOPSCopyPowerSourcesList(info)?.takeRetainedValue() as? [CFTypeRef] else { return nil }
    for one in all {
      guard let d = IOPSGetPowerSourceDescription(info, one)?.takeUnretainedValue() as? [String: Any], d[kIOPSTypeKey] as? String == kIOPSInternalBatteryType,
        let now = d[kIOPSCurrentCapacityKey] as? Int, let full = d[kIOPSMaxCapacityKey] as? Int, full > 0 else { continue }
      return now * 100 / full
    }
    return nil
  }

  static func onPower() -> Bool {
    guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let type = IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() else { return false }
    return type as String == kIOPSACPowerValue
  }

  private func observe(_ center: NotificationCenter, _ name: Notification.Name, _ block: @escaping (Notification) -> Void) {
    let observer = center.addObserver(forName: name, object: nil, queue: .main, using: block)
    remove.append { center.removeObserver(observer) }
  }

  static func complete(_ names: [String], suffix: String) -> [String] {
    let partial = ["part", "crdownload", "download", "tmp"]
    let twins = Set(names.compactMap { name -> String? in
      guard partial.contains((name as NSString).pathExtension.lowercased()) else { return nil }
      return (name as NSString).deletingPathExtension.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "."))
    })
    return names.filter {
      let ext = ($0 as NSString).pathExtension.lowercased()
      return !$0.hasPrefix(".") && !partial.contains(ext) && !twins.contains($0.lowercased()) && (suffix.isEmpty || ext == suffix)
    }
  }

  struct Arrivals {
    var seen: Set<UInt64>
    var settling = [UInt64: (Stamp, Double)]()
    mutating func scan(_ files: [UInt64: Stamp], at time: Double) -> [UInt64] {
      var ready = [UInt64]()
      seen.formIntersection(files.keys)
      settling = settling.filter { files[$0.key] != nil }
      for (id, stamp) in files where !seen.contains(id) {
        if let (last, since) = settling[id], last == stamp {
          guard time - since >= 2 else { continue }
          seen.insert(id)
          settling[id] = nil
          ready.append(id)
        } else { settling[id] = (stamp, time) }
      }
      return ready
    }
  }

  // Only remember identities and metadata. Directory notifications need not accompany writes.
  private func folder(_ row: Composer.Due) -> Bool {
    guard !row.name.isEmpty, !row.name.hasPrefix("."), !row.name.contains("/") else { return false }
    let url = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(row.name)
    let fd = open(url.path, O_EVTONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
    guard fd >= 0 else { return false }
    func identities() -> [UInt64: Stamp]? {
      var old = stat(), current = stat()
      guard fstat(fd, &old) == 0, lstat(url.path, &current) == 0, old.st_dev == current.st_dev, old.st_ino == current.st_ino,
        let names = try? FileManager.default.contentsOfDirectory(atPath: url.path) else { return nil }
      var ids = [UInt64: Stamp]()
      for name in Self.complete(names, suffix: row.suffix) {
        var info = stat()
        if fstatat(fd, name, &info, AT_SYMLINK_NOFOLLOW) == 0, info.st_mode & S_IFMT == S_IFREG {
          ids[info.st_ino] = Stamp(size: info.st_size, seconds: Int64(info.st_mtimespec.tv_sec), nanos: Int64(info.st_mtimespec.tv_nsec))
        }
      }
      return ids
    }
    guard let initial = identities() else { close(fd); return false }
    current[row.id] = { identities()?[$0] }
    var arrivals = Arrivals(seen: Set(initial.keys))
    let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.write, .rename, .delete], queue: .main)
    let timer = DispatchSource.makeTimerSource(queue: .main)
    func scan(_ tick: Bool, _ signals: Signals) {
      guard let files = identities() else { return }
      let idle = arrivals.settling.isEmpty
      for id in arrivals.scan(files, at: ProcessInfo.processInfo.systemUptime) {
        signals.receive(Hit(id: row.id, inode: id, stamp: files[id]))
      }
      if !arrivals.settling.isEmpty && (idle || tick) { timer.schedule(deadline: .now() + 2) }
    }
    source.setEventHandler { [weak self, generation] in
      guard let self, generation == self.generation else { return }
      scan(false, self)
    }
    timer.setEventHandler { [weak self, generation] in
      guard let self, generation == self.generation else { return }
      scan(true, self)
    }
    timer.resume()
    source.setCancelHandler { close(fd) }
    remove.append { timer.cancel(); source.cancel() }
    source.resume()
    return true
  }
}
