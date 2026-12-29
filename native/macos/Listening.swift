import AVFoundation
import AppKit
import IOKit.pwr_mgt
import Speech

/// Listening all the time, between requests and during them. The person switches it on and off;
/// whatever else closes the microphone (a locked screen, a call, an error) is over by itself.
extension Composer {
  var now: Double { Ear.clock() }

  var shortcutMic: Bool { setupDefaults.object(forKey: ShortcutAgent.microphone) as? Bool ?? true }
  func listenFromShortcut() {
    guard run == nil, live == nil, !recording, selection == nil, captureID == nil, field.stringValue.isEmpty else { return }
    #if !CHECK_UI
    let stopped = setupDefaults.object(forKey: "openfall.listening") as? Bool == false
    if let why = ShortcutVoice.reason(enabled: shortcutMic && voiceMode, stopped: stopped,
      mic: AVCaptureDevice.authorizationStatus(for: .audio) == .authorized,
      speech: SFSpeechRecognizer.authorizationStatus() == .authorized,
      input: Mic.hasInput, busy: ear == nil ? SoundUse.busyForTask : SoundUse.now().call) {
      placeholder(why, shortcutHint: true)
      return
    }
    if listening { shortcutListening = true; clickedAt = now; tend(); rest(); return }
    if let why = Ear.impossible { placeholder(why, shortcutHint: true); return }
    shortcutListening = true
    beginListening()
    #endif
  }
  func endShortcutListening() {
    guard shortcutListening else { return }
    if fed && run == nil { dropWarm() }
    listening = false
    tend()
    if run == nil { rest() }
  }
  func listenOn() {
    if let why = Ear.impossible { show(why); return }
    beginListening()
  }
  private func beginListening() {
    refreshVoiceShortcuts()
    listening = true
    clickedAt = now
    asked = false
    log("on")
    tend()
    rest()
    // They are about to say something.
    standBy()
  }
  func refreshVoiceShortcuts() {
    // Read beside: opening the bar never waits for it.
    guard let path = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return }
    DispatchQueue.global(qos: .userInitiated).async { [weak self] in
      let p = Process(), pipe = Pipe()
      p.executableURL = path
      p.arguments = ["memory", "shortcut-phrases"]
      p.standardOutput = pipe
      p.standardError = FileHandle.nullDevice
      guard (try? p.run()) != nil else { return }
      let data = pipe.fileHandleForReading.readDataToEndOfFile()
      let phrases = Set((try? JSONDecoder().decode([String].self, from: data)) ?? [])
      DispatchQueue.main.async { self?.voiceShortcutPhrases = phrases }
    }
  }
  func isVoiceShortcut(_ text: String) -> Bool {
    guard !voiceShortcutPhrases.isEmpty else { return false }
    var edges = CharacterSet.whitespacesAndNewlines
    for byte in Array(33...47) + Array(58...64) + Array(91...96) + Array(123...126) {
      if let scalar = Unicode.Scalar(byte) { edges.insert(scalar) }
    }
    edges.insert(charactersIn: "“”‘’«»„‟。！？،؛؟।")
    let key = text.trimmingCharacters(in: edges).split(whereSeparator: \.isWhitespace).joined(separator: " ").lowercased()
    return voiceShortcutPhrases.contains(key)
  }
  func listenOff(_ why: String) {
    guard listening else { return }
    leaveOffer()
    voiceEnrollment = nil
    if shortcutListening { setupDefaults.set(false, forKey: ShortcutAgent.microphone) }
    shortcutListening = false
    listening = false
    log("off: " + why)
    tend()
    if run == nil { dropWarm(); rest() }
  }
  /// As it was when Openfall was last used.
  func listenAgain() {
    guard voiceMode, !listening, setupDefaults.bool(forKey: "openfall.listening") else { return }
    guard Self.allowed() else {
      // Soon after a start speech recognition may not be there yet.
      #if !CHECK_UI
      if tries < 20 { tries += 1; DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in self?.listenAgain() } }
      #endif
      return
    }
    listening = true
    tend()
    rest()
  }

  static var allowed = {
    SFSpeechRecognizer.authorizationStatus() == .authorized && AVCaptureDevice.authorizationStatus(for: .audio) == .authorized && Ear.impossible == nil
  }
  /// Nobody at the desk: never listen to an empty room or in someone else's session.
  static var attended = {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
    return session["CGSSessionScreenIsLocked"] as? Bool != true && session["kCGSSessionOnConsoleKey"] as? Bool != false
      && CGDisplayIsAsleep(CGMainDisplayID()) == 0
  }
  /// Cadence and tolerance for `tender`. It never stops while listening is on: the message about an
  /// unlocked screen can come before the screen counts as unlocked, and nothing else would open the
  /// microphone again.
  static func tenderCadence(attended: Bool, lowPower: Bool) -> (interval: Double, tolerance: Double) {
    if !attended { return (5, 2) }
    return lowPower ? (2, 0.5) : (1, 0.3)
  }
  private func scheduleTender(attended: Bool) {
    guard listening else { return }
    let spec = Self.tenderCadence(attended: attended, lowPower: Ear.lowPower())
    if let existing = tender, existing.timeInterval == spec.interval { return }
    tender?.invalidate()
    let timer = Timer(timeInterval: spec.interval, repeats: true) { [weak self] _ in self?.tend() }
    timer.tolerance = spec.tolerance
    RunLoop.main.add(timer, forMode: .common)
    tender = timer
  }
  /// While listening is on, and whenever something changes: open or close the microphone to fit.
  /// It looks at how things are, so no missed message leaves it closed.
  func tend() {
    let attended = Self.attended()
    scheduleTender(attended: attended && !away)
    if listening, watchers.isEmpty {
      let center = NSWorkspace.shared.notificationCenter
      func watch(_ center: NotificationCenter, _ names: [Notification.Name], _ act: @escaping (Notification) -> Void) {
        for name in names { watchers.append((center, center.addObserver(forName: name, object: nil, queue: .main, using: act))) }
      }
      watch(center, [NSWorkspace.screensDidSleepNotification, NSWorkspace.willSleepNotification, NSWorkspace.sessionDidResignActiveNotification,
                     NSWorkspace.screensDidWakeNotification, NSWorkspace.didWakeNotification, NSWorkspace.sessionDidBecomeActiveNotification]) { [weak self] _ in self?.tend() }
      watch(DistributedNotificationCenter.default(), [.init("com.apple.screenIsLocked"), .init("com.apple.screenIsUnlocked")]) { [weak self] _ in self?.tend() }
      watch(NotificationCenter.default, [.NSProcessInfoPowerStateDidChange]) { [weak self] _ in self?.tend() }
      watch(center, [NSWorkspace.didActivateApplicationNotification]) { [weak self] n in
        self?.noteApp(n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication)
      }
      noteApp(NSWorkspace.shared.frontmostApplication)
    } else if !listening {
      tender?.invalidate()
      tender = nil
      watchers.forEach { $0.0.removeObserver($0.1) }
      watchers = []
      recentApps = []
    }
    #if !CHECK_UI
    if shortcutListening && !ShortcutAgent.availableHere {
      endShortcutListening()
      if typing { placeholder("Microphone unavailable", shortcutHint: true) }
      return
    }
    #endif
    let open = listening && !away && live == nil && !recording && attended
    if open, ear == nil {
      openEar()
      log("microphone open")
    } else if !open, let ear {
      ear.stop()
      self.ear = nil
      trouble = nil
      if listening { log("microphone closed: " + (away ? "put away" : attended ? "used by dictation" : "nobody at the desk")) }
    }
    if let ear {
      let before = moment.aside
      minePlayback(ear)
      if shortcutListening && sounds.call {
        endShortcutListening()
        if typing { placeholder("Microphone in use", shortcutHint: true) }
        return
      }
      if moment.aside != before, run == nil { rest() }
    }
  }
  private func openEar() {
    let ear = Ear()
    self.ear = ear
    ear.voicePrint = voicePrint
    ear.enrolling = voiceEnrollment != nil
    ear.onVoiceSample = { [weak self] in self?.enrollVoice($0, $1) }
    ear.onVoiceNotice = { [weak self] in self?.show($0) }
    ear.onVoiceStart = { [weak self] in
      guard let self, self.run == nil, self.warm == nil, self.moment.together else { return }
      self.prewarm()
    }
    // To look for the voice takes a moment, which nobody should wait for later.
    DispatchQueue.global(qos: .utility).async { _ = Speaker.best }
    ear.onWords = { [weak self] in self?.heardSoFar($0) }
    ear.onPause = { [weak self] in
      guard let self else { return }
      if Ear.meaning($0, self.moment) == .stop { self.heardSoFar($0) } else { self.mayBeAll($0, sure: $1) }
    }
    ear.onOpening = { [weak self] in self?.heardSoFar($0 + " and") }
    ear.onSaid = { [weak self] in self?.heard($0, also: $1, sure: $2) }
    ear.onLevel = { [weak self, weak ear] level in
      guard let self, let ear, self.ear === ear else { return }
      if self.shortcutListening, ear.receivedSound, self.field.placeholderAttributedString?.string == ShortcutVoice.starting, self.run == nil { self.rest() }
      self.mic.hear(level)
    }
    ear.onTrouble = { [weak self] why in
      guard let self else { return }
      self.trouble = why
      self.log(why ?? "hearing again")
      if self.run == nil { self.rest() }
    }
    #if !CHECK_UI
    ear.start()
    #endif
    if let front = NSWorkspace.shared.frontmostApplication, front != .current { expect(front.processIdentifier) }
  }
  /// A song from the loudspeakers must not drown the person or give orders. Its sound is taken out
  /// of the microphone's while someone is talking with Openfall, or when Openfall started it; and
  /// not otherwise, because that makes playback a little softer. During a call it never is: the
  /// other app would hear almost nothing.
  private func minePlayback(_ ear: Ear) {
    sounds = SoundUse.now()
    // A click or a chime is over before it could drown anything. A game with sounds, a song and a film
    // are not, nor when they pause for a while: every change costs a word of what is said meanwhile.
    if song.isEmpty { songFrom = 0 } else { (songFrom, songAt) = (songFrom == 0 ? now : songFrom, now) }
    let plays = ear.cancelling ? now - songAt < Self.quiet : songFrom > 0 && now - songFrom >= 1.5
    // A program that does not say whether it plays is believed when the room is never quiet.
    if !ear.cancelling, !sounds.aloud.isEmpty, ear.busy > 0.5 { steadyAt = now }
    let recent = run != nil || now - lastExchange < 10
    ours = ours.intersection(song).union(recent ? song.subtracting(songBefore) : [])
    let wanted = plays && !sounds.call && (run != nil || now - lastExchange < Ear.Moment.session || !ours.isEmpty)
    guard wanted != ear.cancelling else { changeAt = 0; return }
    // Changing over costs a word: between two sentences, if one of them ends soon.
    if changeAt == 0 { changeAt = now }
    guard ear.text.isEmpty && now - ear.voiceAt > 0.6 || now - changeAt > 4 else { return }
    changeAt = 0
    ear.cancelling = wanted
    log(wanted ? "taking the Mac's own sound out" : "hearing the room as it is")
  }
  /// How long nothing may have played before the microphone hears the room as it is again.
  static let quiet = 30.0
  /// Programs that are to be heard from the loudspeakers, not only have a way to them open.
  var song: Set<pid_t> { now - steadyAt < 300 ? sounds.aloud : sounds.playing }
  var moment: Ear.Moment {
    // Judged by words, not by loudness: a fan is not a conversation.
    let busy = talk.filter { now - $0 < 60 }.count > 2
    // While a task is stopping, it is as if it had just ended.
    let stopping = run != nil && cancelled
    return Ear.Moment(running: run != nil && !stopping, stands: stands, since: stopping ? 0 : now - max(lastExchange, clickedAt), asked: asked, first: now - clickedAt < 15, called: now - calledAt < 6, busy: busy,
                      aside: sounds.call || busy && !song.isEmpty && ear?.cancelling == false, about: task + " " + question, playing: !song.isEmpty)
  }
  /// When listening went on and off, and why; for each sentence only how many words it had and how
  /// much it sounded like a request. Never the words.
  func log(_ what: String) {
    #if !CHECK_UI
    guard let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?.appendingPathComponent("Openfall") else { return }
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    let file = folder.appendingPathComponent("listening.log")
    let old = ((try? String(contentsOf: file, encoding: .utf8)) ?? "").split(separator: "\n").suffix(299).joined(separator: "\n")
    var style = Date.ISO8601FormatStyle(dateTimeSeparator: .space).year().month().day().time(includingFractionalSeconds: false)
    style.timeZone = .current
    let line = Date().formatted(style) + "  " + what
    try? ((old.isEmpty ? "" : old + "\n") + line + "\n").write(to: file, atomically: true, encoding: .utf8)
    try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    #endif
  }

  func noteApp(_ app: NSRunningApplication?) {
    guard let app, app != .current else { return }
    expect(app.processIdentifier)
    guard run == nil, let name = app.localizedName, recentApps.last != name else { return }
    recentApps = (recentApps + [name]).suffix(4)
  }
  /// Listen for the names this app shows. Read again after a task: the page is another one.
  func expect(_ pid: pid_t) {
    #if !CHECK_UI
    guard ear != nil, AXIsProcessTrusted() else { return }
    Vocabulary.onScreen(pid) { [weak self] names, rare in
      Vocabulary.note(names.filter { $0.split(separator: " ").contains { Vocabulary.rare(String($0)) } } + rare)
      self?.ear?.learned()
      // An app that tells nothing keeps the names of the one before.
      if !names.isEmpty || !rare.isEmpty { self?.ear?.names = Array(names.prefix(30)) + rare.prefix(20) + names.dropFirst(30) }
    }
    #endif
  }
  /// What the bar shows when no task runs.
  func rest() {
    (heardAt, offered, perhaps) = (0, false, nil)
    let aside = listening && moment.aside
    if !aside { told = "" }
    let ready = !shortcutListening || ear?.receivedSound == true
    placeholder(!listening ? Self.idle : ShortcutVoice.status(ready: ready, trouble: trouble, active: aside ? Self.byName : Self.hearing))
    if let samples = voiceEnrollment { placeholder("Say short sentence \(samples.count + 1) of 3.") }
    mic.turn(listening ? .hears : .mic, listening ? "Stop listening" : "Dictate on this Mac")
    // A call can be long: it is enough to be told once.
    if aside, told.isEmpty {
      DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self] in
        guard let self, self.listening, self.moment.aside else { return }
        self.told = Self.byName
        self.layout()
      }
    }
  }

  func stopCurrent() {
    try? pipe?.fileHandleForWriting.close()
    cancelled = true
    if owner === work || owner == nil { settled() }
    added = []
    placeholder("Stopping…")
    // It ends within a second or two. If not, it is ended here: else the bar would say this, and
    // take no request, for as long as the task hangs.
    guard let stopped = run else { return }
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.stopping) { [weak self] in
      guard let self, let job = self.running.first(where: { $0.run === stopped && $0.cancelled }) else { return }
      self.work = job
      self.log("the task did not stop by itself")
      if stopped.isRunning { stopped.terminate() }
      self.ended("Stopped.", 1)
    }
  }
  /// Someone who talks with it is there, though they touch nothing: the screen must not go to
  /// sleep, because the microphone closes with it.
  func stayAwake() {
    #if !CHECK_UI
    var id = IOPMAssertionID(0)
    IOPMAssertionDeclareUserActivity("Talking with Openfall" as CFString, kIOPMUserActiveLocal, &id)
    #endif
  }
  /// How long a task may take to stop.
  static var stopping = 4.0
  /// A message to the running task. Agents that read only one request get nothing; what was
  /// added becomes the next request.
  func tell(_ message: String) {
    #if CHECK_UI
    testTold.append(message)
    #else
    guard run != nil, warmable.contains(agent) else { return }
    try? pipe?.fileHandleForWriting.write(contentsOf: Data(("\u{1}" + message + "\n").utf8))
    #endif
  }
  /// Words of a sentence that is still being said.
  func heardSoFar(_ text: String) {
    dropCheck()
    guard selection == nil, captureID == nil, live == nil else { return }
    if speaker.on { interrupted(text); return }
    let moment = self.moment
    if offered {
      guard Ear.meaning(text, moment) == .stop else { return }
      leaveOffer()
    }
    if running.count == 1 && !cancelled && !held && (Ear.stepsIn(text) || now - startedAt < 3) {
      held = true
      tell("hold")
    }
    // Whoever is at work with it may be about to ask for something: the agent gets ready while they speak.
    if run == nil, warm == nil, moment.together || Ear.named(text) { prewarm() }
    let meaning = Ear.meaning(text, moment)
    if case .request(let words) = meaning { follow(text, words) }
    switch meaning {
    case .stop where Ear.halfway.contains(Ear.words(text).joined(separator: " ")): break
    case .stop:
      // With several tasks, wait for the name after “stop”.
      guard running.count <= 1 && backlog.isEmpty else { return }
      ear?.drop(keeping: 0.6)
      if fed { dropWarm() }
      if !cancelled { stopRun() }
    case .request(let words) where run == nil && warmable.contains(agent) && browserTarget == nil:
      guard Destination.split(words).count == 1 else { return }
      if warm == nil { prewarm() }
      // The waiting engine acts only on parts that are complete and certain ("open notes and …"), and on none of a
      // sentence of which nobody knows yet whether it is for it: that is for the agent to find out.
      if let w = warm, w.process.isRunning, words.utf8.count <= 4000, !words.contains(where: { $0.isNewline }), !doubts(text, words, moment) {
        // With another thing to do behind it, the first one is begun as well where that takes a model.
        let begins = words.range(of: " and | then |, ", options: .regularExpression) != nil && surelyMine(text, words)
        if !fed { tellEdit(w.input) }
        if begins { tellPlaces(w.input) }
        try? w.input.fileHandleForWriting.write(contentsOf: Data(("\u{1}" + (begins ? "begin " : "early ") + words + "\n").utf8))
        (begun, fed) = (begun || begins, true)
      }
    default: break
    }
  }
  /// What it takes for itself is on the island word by word: the person sees at once that they are
  /// heard, and how. A sentence that never ends does not stay there.
  private func follow(_ text: String, _ words: String) {
    guard run == nil, heardAt > 0 || asked || moment.first || surelyMine(text, words) || moment.together && Ear.words(words).count > 1 else { return }
    let at = now
    heardAt = at
    offered = false
    placeholder(words.count > 30 ? "…" + words.suffix(29) : words)
    DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self] in
      if let self, self.run == nil, self.heardAt == at { self.rest() }
    }
  }
  /// It may have been said to someone else: only the agent finds that out.
  private func doubts(_ text: String, _ words: String, _ moment: Ear.Moment) -> Bool {
    !Ear.named(text) && !(asked && !moment.running && moment.since < 30) && !moment.first && !moment.called
      && (Ear.likely(words, near: moment.near) < 0.75 || moment.sure ?? 1 < Ear.Moment.clear)
  }
  /// Plainly a new request to Openfall, and no answer to its question.
  private func surelyMine(_ text: String, _ words: String) -> Bool {
    !asked && (Ear.named(text) || Ear.likely(words, near: moment.first) >= 0.75)
  }
  private func tellEdit(_ input: Pipe) {
    if let edit = work.edit { try? input.fileHandleForWriting.write(contentsOf: Data(("\u{1}edit " + edit + "\n").utf8)) }
  }
  private func tellPlaces(_ input: Pipe) {
    guard !begun, recentApps.count > 1 else { return }
    try? input.fileHandleForWriting.write(contentsOf: Data(("\u{1}seen " + recentApps.joined(separator: " > ") + "\n").utf8))
  }
  /// The voice paused as it does at the end of a sentence. Until that is certain the waiting engine
  /// thinks about it already, and does nothing.
  func mayBeAll(_ text: String, sure: Double? = nil) {
    guard !offered, selection == nil, captureID == nil, live == nil, run == nil, browserTarget == nil, let ear, ear.sureOfEnd, sure ?? 1 >= Ear.Moment.clear,
      case .request(let words) = Ear.meaning(text, moment), Ear.words(words).count >= 3, !Ear.unfinished(text, 1), !Ear.bareOpen(text),
      warmable.contains(agent), surelyMine(text, words) else { return }
    if warm == nil { prewarm() }
    guard let w = warm, w.process.isRunning, words.utf8.count <= 4000, !words.contains(where: { $0.isNewline }) else { return }
    if !fed { tellEdit(w.input) }
    tellPlaces(w.input)
    let also = Ear.different(words, [Ear.bare(ear.text)]).map(Self.oneLine)
    try? w.input.fileHandleForWriting.write(contentsOf: Data(("\u{1}pause " + ([words] + also).joined(separator: "\u{1f}") + "\n").utf8))
    (begun, fed) = (true, true)
  }
  static func oneLine(_ s: String) -> String { oneLine(s, 400) }
  static func oneLine(_ s: String, _ most: Int) -> String { String(s.split(whereSeparator: { $0.isNewline }).joined(separator: " ").prefix(most)) }
  /// A finished sentence, the other ways it was written down, and how sure recognition was of it.
  func heard(_ said: String, also others: [String] = [], sure: Double? = nil, fromOffer: Bool = false) {
    dropCheck()
    guard selection == nil, captureID == nil, live == nil else { return }
    defer { held = false }
    if asking != nil, Answer.leaveRunning(said, running.count) {
      if held { tell("go") }
      return
    }
    // To end auto mode one hearing of it is enough, whoever may be meant.
    if auto, ([said] + others).contains(where: { Self.autoWish($0) == false }) { if held { tell("go") }; if run == nil { rest() }; _ = switches("auto mode off"); return }
    if offered, let p = perhaps {
      if moment.busy || moment.aside || moment.playing || !sounds.aloud.isEmpty || asking != nil {
        leaveOffer()
        if !Ear.named(said), ListeningCues.reply(said, to: p.said, age: 0, sure: sure) == .take {
          if held { tell("go") }
          return
        }
      } else {
        switch ListeningCues.reply(said, to: p.said, age: now - p.at, sure: sure, others: others) {
        case .wait: if held { tell("go") }; return
        case .take: _ = takesUp(voice: true); return
        case .leave: if held { tell("go") }; leaveOffer(declined: true); return
        case .other: leaveOffer(declined: true)
        }
      }
    }
    if !moment.aside && !speaker.on && (sure ?? 1) >= 0.55 && !running.isEmpty {
      let line = Ear.bare(said)
      let meaning = Ear.meaning(said, moment)
      if meaning == .stop { stopRun(); return }
      if Destination.words(line).first == "stop", meaning != .ignore && meaning != .sleep && meaning != .stop {
        if held { tell("go") }
        route(line, spoken: true)
        return
      }
      if choice != nil && asking == nil {
        if held { tell("go") }
        route(line, spoken: true)
        return
      }
    }
    if checkpointOffer != nil, !moment.aside, !speaker.on, (sure ?? 1) >= 0.8, checkpointReply(Ear.bare(said)) { return }
    let phrase = Ear.bare(said)
    let alias = isVoiceShortcut(phrase)
    let lower = phrase.lowercased()
    let definition = lower.hasPrefix("when i say ") || lower.hasPrefix("whenever i say ") || Ear.namesShortcut(lower)
    if asking == nil, run == nil, !speaker.on, !typing, field.stringValue.isEmpty,
      !moment.aside, Ear.named(said) || moment.first || moment.called,
      (sure ?? 1) >= Ear.Moment.clear, alias || definition {
      unsure = false
      asked = false
      hearings = []
      sendRequest(phrase, spoken: true)
      return
    }
    if answered(said, others, sure) {
      if held { tell("go") }
      return
    }
    var moment = self.moment
    moment.sure = sure
    let (text, rest) = fromOffer ? (said, others) : Ear.best(said, others, moment)
    let meaning = fromOffer ? Ear.Meaning.request(Ear.bare(text)) : Ear.meaning(text, moment)
    if !fromOffer && Ear.named(text) { cues.addressed() }
    log("heard \(Ear.words(text).count) words, \(String(format: "%.2f", Ear.likely(Ear.bare(text), near: moment.near)))"
      + (sure.map { String(format: ", %.2f clear", $0) } ?? "") + ": " + (meaning == .ignore ? "left alone" : meaning == .unclear ? "not understood" : "taken")
      + (moment.running ? ", during a task" : "") + (moment.aside ? ", only its name counts" : ""))
    if meaning != .ignore {
      stayAwake()
      if !away && !settingUp { unhide() }
    }
    if heardAt > 0, run == nil { self.rest() }
    // What was begun on its first words was not for Openfall after all.
    if fed, run == nil { if case .request = meaning {} else { dropWarm() } }
    switch meaning {
    case .ignore:
      if Ear.talk(text) || moment.sure ?? 1 < 0.55 && Ear.words(text).count > 2 { talk = talk.suffix(9) + [now] }
      if held { tell("go") }
      // Give them a moment to say it was for us.
      if run == nil || watches, sounds.aloud.isEmpty, currentAgent?.route != "mcp", !typing, field.stringValue.isEmpty,
        Ear.perhaps(text, moment, minimum: cues.minimum(now)) {
        perhaps = (text, rest, now)
        offer(Ear.bare(text), clear: true)
      }
    case .unclear:
      // They can say it once more just like that.
      if moment.first { clickedAt = now }
      let missed = "I didn’t catch that. Say it again?"
      if typing || !field.stringValue.isEmpty { show(missed) }
      placeholder(missed)
      cue(text)
      let at = now
      heardAt = at
      DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self] in
        guard let self, self.heardAt == at else { return }
        if self.run == nil { self.rest() } else { self.heardAt = 0; if !self.cancelled { self.placeholder(self.progress) } }
      }
    case .wake:
      let at = now
      if !moment.aside { clickedAt = at }
      calledAt = at
      if running.count == 1, !cancelled { tell("hold") }
      if run == nil || !cancelled { placeholder("Yes?") }
      DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self] in
        guard let self, self.calledAt == at else { return }
        if self.run == nil { self.rest() } else if !self.cancelled { self.placeholder(self.progress) }
      }
    case .sleep:
      listenOff("asked to")
      island.mark.tick()
      Bubble.announce("Stopped listening.")
    case .stop: stopRun()
    case .request(let words):
      // Even a very short task or a dismissal by the model gets a visible acknowledgement.
      defer {
        if run != nil && !cancelled && asking == nil && mentionedAt < now - Self.mention {
          mention(doubted || unsure ? Self.quoted(words) : "Starting…")
        }
      }
      if !fromOffer && switches(words) { log("handled by auto switch"); if held { tell("go") }; clickedAt = -100; calledAt = -100; return }
      // The agent sees the screen and decides; it does nothing about what was not for it. Who has just
      // clicked the microphone or said the name talks with Openfall.
      unsure = fromOffer || doubts(text, words, moment)
      if !unsure { cues.addressed() }
      clickedAt = -100
      calledAt = -100
      perhaps = nil
      let line = String(words.split(whereSeparator: { $0.isNewline }).joined(separator: " ").prefix(1000))
      let also = Ear.different(line, rest.map(Ear.bare))
      if run == nil {
        // They are writing: talk in the room does not wipe that away.
        if unsure, typing || !field.stringValue.isEmpty || currentAgent?.route == "mcp" {
          log("doubtful speech left alone: typing or external agent")
          unsure = false
          hearings = []
          dropWarm()
          return
        }
        startedAt = now
        // It began to think about the first words as a request. Now nobody knows whether it is one.
        if unsure, fed { dropWarm() }
        hearings = also
        sendRequest(line, spoken: true)
        return
      }
      let perhaps = fromOffer || unsure
      if perhaps, Ear.talk(words) { talk = talk.suffix(9) + [now] }
      if !perhaps {
        if held && Destination.route(line, [lastText]) != .more(0) { tell("go") }
        route(line, spoken: true)
      } else {
        let jobs = running.filter { !$0.cancelled }
        let destination = Destination.route(line, jobs.map(\.lastText))
        if case .more(let index) = destination {
          work = jobs[index]
          add(line, also, perhaps: true)
        } else if destination == .start && !jobs.isEmpty && jobs.count < 3 && warmable.contains(agent) {
          if held { tell("go") }
          startTask(Work(), line, true)
        } else if held { tell("go") }
      }
      // They see that they were heard. Whether it was meant for the task is found out by the agent.
      if perhaps, moment.sure ?? 1 >= Ear.Moment.clear, !cancelled { mention(Self.quoted(line)) }
      unsure = false
    }
  }
  /// A sentence as it stands on the island.
  static func quoted(_ text: String, _ most: Int = 30) -> String { "“" + (text.count > most ? text.prefix(most - 1).trimmingCharacters(in: .whitespaces) + "…" : text) + "”" }
  func cue(_ text: String) {
    #if CHECK_UI
    let delay = 0.0
    #else
    let delay = SoundUse.late
    #endif
    guard !away, !speaker.on, cues.take(text, now, muted: SoundUse.muted, aside: moment.aside, playing: moment.playing || !sounds.aloud.isEmpty, delay: delay) else { return }
    #if CHECK_UI
    testCues += 1
    #else
    guard let pop = NSSound(named: "Pop") else { return }
    pop.volume = 0.16
    ear?.skipCue(until: now + 0.27 + delay)
    pop.play()
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) { pop.stop() }
    #endif
  }
  func offer(_ text: String, clear: Bool) {
    guard asking == nil else { perhaps = nil; return }
    let at = now
    (heardAt, offered) = (at, true)
    let prompt = Self.quoted(text, 26) + " For me?"
    if typing || !field.stringValue.isEmpty { show(prompt) }
    placeholder(prompt)
    if ListeningCues.audible(text, clear: clear) { cue(text) }
    DispatchQueue.main.asyncAfter(deadline: .now() + ListeningCues.lifetime) { [weak self] in
      if let self, self.heardAt == at { self.leaveOffer(declined: true) }
    }
  }
  func leaveOffer(declined: Bool = false) {
    guard offered else { return }
    if declined { cues.decline(now) }
    (offered, perhaps, heardAt) = (false, nil, 0)
    if notice.text.hasSuffix(" For me?") { notice.close() }
    if run == nil { rest() } else if asking == nil { placeholder(progress) }
  }
  func takesUp(voice: Bool = false) -> Bool {
    guard offered, let p = perhaps, asking == nil, run == nil || watches, listening else { return false }
    let expired = now - p.at >= ListeningCues.lifetime
    leaveOffer(declined: expired)
    guard !expired else { return false }
    if !voice { clickedAt = now }
    heard(p.said, also: p.others, fromOffer: voice)
    return true
  }
  /// Goes on with the running task, or comes after it when that is stopping.
  func add(_ line: String, _ others: [String], perhaps: Bool = false) {
    let line = Self.oneLine(line, 1000), also = Ear.different(line, others.map(Ear.bare)).map { Self.oneLine($0) }
    added.append((line, perhaps))
    // Say so at once: the person must see that they were heard. Not about what may have been talk.
    if !perhaps { mention("Got it"); doubted = false }
    if !cancelled { tell((perhaps ? "perhaps " : "more ") + ([line] + also).joined(separator: "\u{1f}")) }
  }
}
