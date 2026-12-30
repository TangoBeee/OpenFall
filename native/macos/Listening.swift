import AVFoundation
import AppKit
import Carbon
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
    if voiceTyping != nil && (!attended || live != nil || recording) { endTypingVoice() }
    let open = voiceTyping != nil || listening && !away && live == nil && !recording && attended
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
    ear.onVoiceNotice = { [weak self] notice in
      guard let self else { return }
      if self.voiceTyping != nil { self.showTyping(notice) } else { self.show(notice) }
    }
    ear.onVoiceStart = { [weak self] in
      guard let self, self.voiceTyping == nil, self.run == nil, self.warm == nil, self.moment.together else { return }
      self.prewarm()
    }
    // To look for the voice takes a moment, which nobody should wait for later.
    DispatchQueue.global(qos: .utility).async { _ = Speaker.best }
    ear.onWords = { [weak self] in self?.heardSoFar($0) }
    ear.onPause = { [weak self] in
      guard let self, self.voiceTyping == nil else { return }
      if Ear.meaning($0, self.moment) == .stop { self.heardSoFar($0) } else { self.mayBeAll($0, sure: $1) }
    }
    ear.onOpening = { [weak self] text in
      guard let self, self.voiceTyping == nil, !VoiceCommand.starts(Ear.bare(text)) else { return }
      self.heardSoFar(text + " and")
    }
    ear.onSaid = { [weak self] in self?.heard($0, also: $1, sure: $2) }
    ear.onLevel = { [weak self, weak ear] level in
      guard let self, let ear, self.ear === ear else { return }
      if let mode = self.voiceTyping {
        if level > 0 { mode.lastSound = self.now }
        self.island.typingLevel(level)
        return
      }
      if self.shortcutListening, ear.receivedSound, self.field.placeholderAttributedString?.string == ShortcutVoice.starting, self.run == nil { self.rest() }
      self.mic.hear(level)
    }
    ear.onTrouble = { [weak self] why in
      guard let self else { return }
      if self.voiceTyping != nil { return }
      self.trouble = why
      self.log(why ?? "hearing again")
      if self.run == nil { self.rest() }
    }
    #if !CHECK_UI
    ear.typingHints = voiceTyping?.hints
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
    // A job waits then for “go on”. When the bar itself ends, or makes room, it goes on later.
    if let pipe, !leftWatch, !leaving { Self.write("\u{1}stop", to: pipe) }
    try? pipe?.fileHandleForWriting.close()
    cancelled = true
    if owner === work || owner == nil { settled() }
    added = []
    placeholder("Stopping…")
    // It ends within a second or two. If not, it is ended here: else the bar would say this, and
    // take no request, for as long as the task hangs.
    guard let stopped = run else { return }
    Launches.shared.stop(stopped, pendingOnly: true)
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.stopping) { [weak self] in
      guard let self, let job = self.running.first(where: { $0.run === stopped && $0.cancelled }) else { return }
      self.work = job
      self.log("the task did not stop by itself")
      Launches.shared.stop(stopped)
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
    if message == "hold" { holder = work }
    if message == "go", let first = holder, first !== work {
      let now = work
      work = first
      defer { work = now }
      holder = nil
      return tell(message)
    }
    #if CHECK_UI
    testTold.append(message)
    testRecipient = work.id
    #else
    guard run != nil, warmable.contains(agent) else { return }
    try? pipe?.fileHandleForWriting.write(contentsOf: Data(("\u{1}" + message + "\n").utf8))
    #endif
  }
  /// Words of a sentence that is still being said.
  func heardSoFar(_ text: String) {
    if let mode = voiceTyping {
      mode.lastSound = now
      if !mode.blocked { showTyping(text) }
      return
    }
    dropCheck()
    guard selection == nil, captureID == nil, live == nil else { return }
    if speaker.on { interrupted(text); return }
    if screenRecording != nil || recordingIntent != nil,
       "stop recording".hasPrefix(Ear.bare(text).lowercased()) { return }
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
    if shortcut.dictation && VoiceCommand.starts(Ear.bare(text)) { return }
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
    guard voiceTyping == nil, !shortcut.dictation || !VoiceCommand.starts(Ear.bare(text)), !offered, selection == nil, captureID == nil, live == nil, run == nil, browserTarget == nil, let ear, ear.sureOfEnd, sure ?? 1 >= Ear.Moment.clear,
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
    if let mode = voiceTyping {
      if screenRecording != nil, !screenRecordingStopping, RecordingCommand.read(Ear.bare(said)) == .stop {
        mode.lastSound = now
        stopScreenRecording()
      } else { writeVoice(said, mode) }
      return
    }
    if !fromOffer, VoiceCommand.parse(Ear.bare(said)) == .start {
      dropCheck()
      if held { tell("go"); held = false }
      if fed && run == nil { dropWarm() }
      guard shortcut.dictation else { return }
      typingKey(true)
      voiceTyping?.pressed = nil
      return
    }
    dropCheck()
    guard selection == nil, captureID == nil, live == nil else { return }
    defer { held = false }
    if screenRecording != nil || recordingIntent != nil || watchRecorder != nil, RecordingCommand.read(Ear.bare(said)) == .stop,
      !speaker.on, (sure ?? 1) >= Ear.Moment.clear, !moment.aside || Ear.named(said) {
      if held { tell("go") }
      _ = recordingRequest(Ear.bare(said), spoken: false)
      return
    }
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
      if RecordingCommand.read(line) != nil {
        if held { tell("go") }
        if unsure { if fed { dropWarm() }; unsure = false; return }
        _ = recordingRequest(line, spoken: true)
        return
      }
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

final class VoiceTyping {
  struct Field: Equatable {
    let value: String
    let selection: NSRange
    var offset = 0
    var opaque = false
    func matches(_ other: Field) -> Bool {
      guard offset + selection.location == other.offset + other.selection.location,
        selection.length == other.selection.length, opaque == other.opaque else { return false }
      let count = min(selection.location, other.selection.location) + selection.length
      return value.utf16.dropFirst(selection.location + selection.length - count).prefix(count)
        .elementsEqual(other.value.utf16.dropFirst(other.selection.location + selection.length - count).prefix(count))
    }
    func replacing(_ words: String) -> Field {
      Field(value: (value as NSString).replacingCharacters(in: selection, with: words),
            selection: NSRange(location: selection.location + words.utf16.count, length: 0), offset: offset, opaque: opaque)
    }
  }
  enum Focus { case here(Field), moved, forbidden, unavailable }
  enum Edit { case direct, pasted, failed }
  enum Outcome: Equatable { case wrote(String), copied, stop, failed, ignored }
  var waiting: [(UUID, String?)] = []
  var drained = false
  static func long(_ text: String) -> Bool {
    text.split(maxSplits: 41, whereSeparator: { $0.isWhitespace }).count > 40
  }
  var hints: [String] = []
  static func hints(_ data: Data) -> [String] {
    guard let memory = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      memory["off"] as? Bool != true, let facts = memory["facts"] as? [Any] else { return [] }
    return facts.reversed().compactMap { fact -> String? in
      guard let fact = fact as? String,
        let phrase = fact.range(of: #"(?i)\b(?:called|named)\s+"#, options: .regularExpression) else { return nil }
      let name = fact[phrase.upperBound...].trimmingCharacters(in: .punctuationCharacters.union(.whitespaces))
      return !name.isEmpty && name.count <= 64 && name.split(separator: " ").count <= 5 ? name : nil
    }.prefix(20).map { $0 }
  }
  var expected: Field
  var read: () -> Focus
  var replace: (Field, Field, String) -> Edit
  var copy: (String) -> Bool
  var pressed: Double?
  var lastSound: Double
  var finishing = false, blocked = false, pasted = false
  private var undo: (NSRange, String)?
  private var copied = ""
  init(_ field: Field, now: Double, read: @escaping () -> Focus,
       replace: @escaping (Field, Field, String) -> Edit, copy: @escaping (String) -> Bool) {
    expected = field
    lastSound = now
    self.read = read
    self.replace = replace
    self.copy = copy
  }
  func released(_ time: Double) -> Bool {
    guard let start = pressed else { return false }
    pressed = nil
    lastSound = time
    return time >= start + 0.3
  }
  func silent(_ time: Double) -> Bool { pressed == nil && time >= lastSound + 8 }
  static func format(_ said: String, after prefix: String) -> String {
    func joined(_ c: Character?) -> Bool {
      guard let n = c?.unicodeScalars.first?.value else { return false }
      return (0xe00...0xe7f).contains(n) || (0x3040...0x30ff).contains(n) ||
        (0x3400...0x9fff).contains(n) || (0x20000...0x323af).contains(n)
    }
    var text = "", space = false
    for part in said.split(omittingEmptySubsequences: false, whereSeparator: { $0.isNewline }).enumerated() {
      if part.offset > 0 { text += "\n"; space = false }
      for word in part.element.split(whereSeparator: { $0.isWhitespace }) {
        // "um" is also a word, in German and Portuguese: then no comma follows it.
        let bare = word.lowercased().trimmingCharacters(in: .punctuationCharacters)
        if ["uh","umm","uhh"].contains(bare) || bare == "um" && bare.count < word.count { continue }
        if space && !(joined(text.last) && joined(word.first)) { text += " " }
        text += word
        space = true
      }
    }
    guard let first = text.first, !text.unicodeScalars.contains(where: { $0 != "\n" && CharacterSet.controlCharacters.contains($0) }) else { return "" }
    let last = prefix.last { !$0.isWhitespace || $0.isNewline }
    if last == nil || last.map({ ".!?。！？।".contains($0) }) == true || last?.isNewline == true {
      text = first.uppercased() + text.dropFirst()
    }
    guard let prev = prefix.last, !prev.isWhitespace, !"([{‘“/—-".contains(prev),
      !".,?!:;)]}’。！？、，".contains(first) else { return text }
    if "。！？、，".contains(prev) { return text }
    if first.isNewline || joined(prev) || joined(first) { return text }
    return " " + text
  }
  var activity: () -> [UInt32] = { [] }
  private var stamp: [UInt32] = []
  func receive(_ said: String) -> Outcome {
    let command = VoiceCommand.parse(said)
    if command == .stop { return .stop }
    if blocked { return .ignored }
    let focus = read()
    let scratch = command == .scratch
    let input = activity()
    if case .here(let field) = focus, input != stamp || !(field.opaque && expected.opaque || field.matches(expected)) {
      undo = nil
      expected = field
    }
    let before = (expected.value as NSString).substring(to: expected.selection.location)
    let words: String
    var target = expected
    switch command {
    case .scratch:
      guard let (range, old) = undo, copied.isEmpty else { return .ignored }
      target = Field(value: expected.value, selection: range, offset: expected.offset, opaque: expected.opaque)
      words = old
    case .line: words = "\n"
    case .paragraph: words = "\n\n"
    default:
      words = Self.format(said, after: copied.isEmpty ? before : copied)
      if words.isEmpty { return .ignored }
    }
    switch focus {
    case .forbidden, .unavailable: return .failed
    case .here where copied.isEmpty:
      let edit = replace(expected, target, words)
      guard edit != .failed else { return .failed }
      let next = target.replacing(words)
      stamp = input
      pasted = edit == .pasted && !expected.opaque
      if edit == .direct {
        guard case .here(let actual) = read(), actual.matches(next) else { return .failed }
      }
      undo = scratch ? nil : (NSRange(location: target.selection.location, length: words.utf16.count),
                             (target.value as NSString).substring(with: target.selection))
      expected = next
      return .wrote(scratch ? "Removed" : words)
    case .moved, .here:
      guard !scratch else { return .ignored }
      copied += words
      return copy(copied) ? .copied : .failed
    }
  }
}

enum VoiceCommand: Int {
  case start, stop, line, paragraph, scratch
  private static let commands = [
    "type what I say|stop typing|new line|new paragraph|scratch that",
    "schreib was ich sage|hör auf zu schreiben|neue zeile|neuer absatz|streich das",
    "escribe lo que digo|deja de escribir|nueva línea|nuevo párrafo|borra eso",
    "écris ce que je dis|arrête d’écrire|nouvelle ligne|nouveau paragraphe|efface ça",
    "scrivi quello che dico|smetti di scrivere|nuova riga|nuovo paragrafo|cancella quello",
    "digite o que eu disser|pare de digitar|nova linha|novo parágrafo|apague isso",
    "typ wat ik zeg|stop met typen|nieuwe regel|nieuwe alinea|schrap dat",
    "skriv vad jag säger|sluta skriva|ny rad|nytt stycke|stryk det",
    "pisz co mówię|przestań pisać|nowa linia|nowy akapit|usuń to",
    "söylediklerimi yaz|yazmayı bırak|yeni satır|yeni paragraf|bunu sil",
    "пиши что я говорю|перестань печатать|новая строка|новый абзац|удали это",
    "пиши що я кажу|припини друкувати|новий рядок|новий абзац|видали це",
    "जो मैं बोलूं लिखो|लिखना बंद करो|नई लाइन|नया पैराग्राफ|इसे मिटाओ",
    "jo main bolun likho|likhna band karo|nayi line|naya paragraph|ise mitao",
    "আমি যা বলি লেখো|লেখা বন্ধ করো|নতুন লাইন|নতুন অনুচ্ছেদ|এটা মুছে দাও",
    "நான் சொல்வதை எழுது|எழுதுவதை நிறுத்து|புதிய வரி|புதிய பத்தி|அதை நீக்கு",
    "నేను చెప్పేది రాయి|రాయడం ఆపు|కొత్త పంక్తి|కొత్త పేరా|అది తొలగించు",
    "اكتب ما أقول|توقف عن الكتابة|سطر جديد|فقرة جديدة|احذف ذلك",
    "כתוב מה שאני אומר|הפסק להקליד|שורה חדשה|פסקה חדשה|מחק את זה",
    "私の言うことを入力して|入力をやめて|改行|新しい段落|今のを消して",
    "输入我说的话|停止输入|换行|新段落|删掉刚才的",
    "내가 하는 말을 입력해|입력 중지|줄 바꿈|새 단락|방금 말한 거 지워",
    "ketik apa yang saya katakan|berhenti mengetik|baris baru|paragraf baru|hapus itu",
    "gõ những gì tôi nói|dừng nhập|dòng mới|đoạn mới|xóa cái đó"
  ].reduce(into: [String: VoiceCommand]()) { table, row in
    for (i, phrase) in row.split(separator: "|").enumerated() { table[key(String(phrase))] = VoiceCommand(rawValue: i) }
  }
  private static func key(_ text: String) -> String {
    text.lowercased().replacingOccurrences(of: "’", with: "'")
      .split { $0.isWhitespace || ".,!?।。！？،".contains($0) }.joined(separator: " ")
  }
  static func starts(_ text: String) -> Bool {
    let prefix = key(text)
    return !prefix.isEmpty && commands.contains { $0.value == .start && ($0.key == prefix || $0.key.hasPrefix(prefix + " ")) }
  }
  static func parse(_ text: String) -> VoiceCommand? { commands[key(text)] }
}

enum TemporaryPaste {
  static func send<T>(_ snapshot: T, stage: () -> Int?, change: @escaping () -> Int,
                      restore: @escaping (T) -> Void, later: (@escaping () -> Void) -> Void,
                      post: () -> Bool) -> Bool {
    guard let own = stage() else { return false }
    let putBack = { if change() == own { restore(snapshot) } }
    guard change() == own, post() else { putBack(); return false }
    later(putBack)
    return true
  }
}

private enum TypingTarget {
  private static func pasteKey() -> CGKeyCode? {
    guard let source = TISCopyCurrentKeyboardLayoutInputSource()?.takeRetainedValue(),
      let raw = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return nil }
    let data = Unmanaged<CFData>.fromOpaque(raw).takeUnretainedValue()
    return withExtendedLifetime(source) {
      guard let bytes = CFDataGetBytePtr(data) else { return nil }
      let layout = UnsafeRawPointer(bytes).assumingMemoryBound(to: UCKeyboardLayout.self)
      for code: UInt16 in 0..<128 {
        var dead: UInt32 = 0, count = 0, letter: UniChar = 0
        if UCKeyTranslate(layout, code, UInt16(kUCKeyActionDisplay), UInt32(cmdKey >> 8), UInt32(LMGetKbdType()),
          OptionBits(kUCKeyTranslateNoDeadKeysMask), &dead, 1, &count, &letter) == noErr, count == 1,
          letter == 118 || letter == 86 { return code }
      }
      return nil
    }
  }
  private static var pending: (() -> Void)?
  private static func paste(_ words: String, post: () -> Bool) -> Bool {
    pending?()
    let board = NSPasteboard.general, before = board.changeCount
    let items = board.pasteboardItems ?? []
    guard !items.isEmpty || board.types?.isEmpty != false else { return false }
    var saved: [NSPasteboardItem] = []
    for item in items {
      let copy = NSPasteboardItem()
      for kind in item.types {
        guard let data = item.data(forType: kind), copy.setData(data, forType: kind) else { return false }
      }
      saved.append(copy)
    }
    func restore(_ items: [NSPasteboardItem]) {
      board.clearContents()
      if !items.isEmpty { board.writeObjects(items) }
    }
    return TemporaryPaste.send(saved, stage: {
      guard board.changeCount == before, ShortcutAgent.availableHere else { return nil }
      board.clearContents()
      guard board.setString(words, forType: .string) else { restore(saved); return nil }
      return board.changeCount
    }, change: { board.changeCount }, restore: restore, later: {
      pending = $0
      let own = board.changeCount
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
        if board.changeCount == own { pending?(); pending = nil }
      }
    }, post: post)
  }
  static func attribute(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, key as CFString, &value) == .success else { return nil }
    return value
  }
  static func focused(_ app: AXUIElement) -> AXUIElement? {
    guard let field = attribute(app, kAXFocusedUIElementAttribute), CFGetTypeID(field) == AXUIElementGetTypeID() else { return nil }
    return (field as! AXUIElement)
  }
  static func capture(_ now: Double) -> VoiceTyping? {
    guard ShortcutAgent.availableHere, AXIsProcessTrusted(),
      let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier, pid != getpid() else { return nil }
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 0.1)
    func window() -> AXUIElement? {
      guard let w = attribute(app, kAXFocusedWindowAttribute), CFGetTypeID(w) == AXUIElementGetTypeID() else { return nil }
      return (w as! AXUIElement)
    }
    guard let original = window() else { return nil }
    let field = focused(app) ?? original
    AXUIElementSetMessagingTimeout(field, 0.1)
    let opaque = VoiceTyping.Field(value: "", selection: NSRange(location: 0, length: 0), opaque: true)
    func read() -> VoiceTyping.Focus {
      guard ShortcutAgent.availableHere, Composer.attended() else { return .forbidden }
      guard let front = NSWorkspace.shared.frontmostApplication else { return .unavailable }
      guard front.processIdentifier == pid, let active = window(), CFEqual(active, original),
        CFEqual(focused(app) ?? active, field) else { return .moved }
      guard attribute(field, kAXRoleAttribute) as? String != "AXSecureTextField",
        attribute(field, kAXSubroleAttribute) as? String != "AXSecureTextField" else { return .forbidden }
      var range = CFRange()
      guard let selected = attribute(field, kAXSelectedTextRangeAttribute), CFGetTypeID(selected) == AXValueGetTypeID(),
        AXValueGetValue(selected as! AXValue, .cfRange, &range),
        range.location >= 0, range.length >= 0, range.length <= 8192 else { return .here(opaque) }
      let start = max(0, range.location - 32)
      var slice = CFRange(location: start, length: range.location - start + range.length)
      var raw: CFTypeRef?
      if let param = AXValueCreate(.cfRange, &slice),
        AXUIElementCopyParameterizedAttributeValue(field, kAXStringForRangeParameterizedAttribute as CFString, param, &raw) == .success,
        let text = raw as? String, text.utf16.count == slice.length {
        return .here(.init(value: text, selection: NSRange(location: range.location - start, length: range.length), offset: start))
      }
      guard let size = attribute(field, kAXNumberOfCharactersAttribute) as? Int, (0...8192).contains(size),
        let value = attribute(field, kAXValueAttribute) as? String, range.location <= value.utf16.count,
        range.length <= value.utf16.count - range.location else { return .here(opaque) }
      return .here(.init(value: value, selection: NSRange(location: range.location, length: range.length)))
    }
    func activity() -> [UInt32] {
      [CGEventType.keyDown, .leftMouseDown, .rightMouseDown, .otherMouseDown].map {
        CGEventSource.counterForEventType(.hidSystemState, eventType: $0)
      }
    }
    guard case .here(let initial) = read() else { return nil }
    var lastInput = activity()
    let mode = VoiceTyping(initial, now: now, read: read, replace: { expected, target, words in
      guard case .here(let current) = read(), expected.opaque ? current.opaque : current.matches(expected) else { return .failed }
      var writable = DarwinBoolean(false)
      if !expected.opaque { _ = AXUIElementIsAttributeSettable(field, kAXSelectedTextAttribute as CFString, &writable) }
      if !writable.boolValue && target.selection != expected.selection && words.isEmpty {
        let count = (target.value as NSString).substring(with: target.selection).count
        guard lastInput == activity(), words.isEmpty, let down = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(kVK_Delete), keyDown: true),
          let up = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(kVK_Delete), keyDown: false) else { return .failed }
        down.flags = []; up.flags = []
        for _ in 0..<count {
          guard lastInput == activity(), ShortcutAgent.availableHere,
            NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
            let active = window(), CFEqual(active, original), CFEqual(focused(app) ?? active, field) else { return .failed }
          down.postToPid(pid)
          up.postToPid(pid)
        }
        return .pasted
      }
      if expected.selection != target.selection {
        guard expected.selection.length == 0, expected.selection.location == NSMaxRange(target.selection) else { return .failed }
        var range = CFRange(location: target.offset + target.selection.location, length: target.selection.length)
        guard let raw = AXValueCreate(.cfRange, &range),
          AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute as CFString, raw) == .success,
          case .here(let selected) = read(), selected.matches(target) else { return .failed }
      }
      if !writable.boolValue {
        guard !words.isEmpty else { return .failed }
        func ready() -> Bool {
          guard case .here(let actual) = read() else { return false }
          return target.opaque ? actual.opaque : actual.matches(target)
        }
        if let key = pasteKey(),
          let down = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: true),
          let up = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: false) {
          let posted = paste(words) {
            guard ready() else { return false }
            lastInput = activity()
            down.flags = .maskCommand
            up.flags = .maskCommand
            down.postToPid(pid)
            up.postToPid(pid)
            return true
          }
          if posted { return .pasted }
        }
        // No paste event was posted. Some layouts have no Command-V.
        guard ready() else { return .failed }
        lastInput = activity()
        for letter in words {
          guard lastInput == activity(), ShortcutAgent.availableHere,
            NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
            let active = window(), CFEqual(active, original), CFEqual(focused(app) ?? active, field),
            let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true),
            let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) else { return .failed }
          let units = Array(letter.utf16)
          down.flags = []; up.flags = []
          down.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
          up.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
          down.postToPid(pid)
          up.postToPid(pid)
        }
        return .pasted
      }
      guard case .here(let final) = read(), final.matches(target) else { return .failed }
      lastInput = activity()
      return AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute as CFString, words as CFString) == .success ? .direct : .failed
    }, copy: { text in
      guard ShortcutAgent.availableHere, Composer.attended() else { return false }
      NSPasteboard.general.clearContents()
      return NSPasteboard.general.setString(text, forType: .string)
    })
    mode.activity = activity
    return mode
  }
}

extension Composer {
  func typingKey(_ down: Bool, at time: Double? = nil, launching: Bool = false) {
    if let mode = voiceTyping {
      if down || mode.released(time ?? now) { finishTypingVoice() }
      return
    }
    guard down, shortcut.dictation, (ear != nil || ShortcutAgent.availableHere), Self.attended(),
      live == nil, !recording, selection == nil, captureID == nil, voiceEnrollment == nil else { return }
    let start = time ?? now
    if launching {
      let age = now - start
      guard (0...10).contains(age), ![CGEventType.leftMouseDown, .rightMouseDown, .otherMouseDown, .keyDown].contains(where: {
        CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: $0) + 0.005 < age
      }) else { flashTyping("Focus changed"); return }
    }
    let mode: VoiceTyping
    if let target = TypingTarget.capture(now) { mode = target }
    else {
      guard ear != nil else { flashTyping("Typing unavailable"); return }
      mode = VoiceTyping(.init(value: "", selection: NSRange(location: 0, length: 0)), now: now,
        read: { .unavailable }, replace: { _, _, _ in .failed }, copy: { _ in false })
      mode.blocked = true
    }
    if ear == nil {
      guard AVCaptureDevice.authorizationStatus(for: .audio) == .authorized,
        SFSpeechRecognizer.authorizationStatus() == .authorized, Ear.impossible == nil,
        Mic.hasInput, !SoundUse.busyForTask else { flashTyping("Microphone unavailable"); return }
    }
    dropCheck()
    if held { tell("go"); held = false }
    if fed && run == nil { dropWarm() }
    mode.pressed = start
    voiceTyping = mode
    #if !CHECK_UI
    let root = ProcessInfo.processInfo.environment["OPENFALL_HOME"] ?? NSHomeDirectory() + "/Library/Application Support/Openfall"
    if let data = try? Data(contentsOf: URL(fileURLWithPath: root + "/memory.json")) {
      mode.hints = VoiceTyping.hints(data)
    }
    #endif
    if let ear { ear.typingHints = mode.hints; ear.drop() } else { openEar() }
    showTyping(mode.blocked ? "Typing unavailable" : "Listening…")
    let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self, weak mode] timer in
      guard let self, let mode, self.voiceTyping === mode else { timer.invalidate(); return }
      guard Self.attended(), self.ear != nil else { self.endTypingVoice(); return }
      if !mode.blocked && !ShortcutAgent.availableHere {
        mode.blocked = true
        self.showTyping("Typing unavailable")
      }
      if mode.finishing { return }
      if let pressed = mode.pressed, !CGEventSource.keyState(.combinedSessionState, key: CGKeyCode(kVK_Space)) {
        let up = self.now - CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .keyUp)
        if mode.released(up >= pressed ? up : self.now) { self.finishTypingVoice() }
      }
      if mode.silent(self.now) { self.finishTypingVoice() }
    }
    typingTimer = timer
    RunLoop.main.add(timer, forMode: .common)
  }
  private func finishTypingVoice() {
    guard let mode = voiceTyping, !mode.finishing else { return }
    mode.finishing = true
    ear?.finishTyping()
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self, weak mode] in
      guard let self, let mode, self.voiceTyping === mode else { return }
      mode.drained = true
      self.ear?.deliverTyping()
      if self.voiceTyping === mode && mode.waiting.isEmpty { self.endTypingVoice() }
    }
  }
  func endTypingVoice() {
    guard voiceTyping != nil else { return }
    typingTimer?.invalidate()
    typingTimer = nil
    voiceTyping = nil
    ear?.typingHints = nil
    if listening && !away { ear?.drop() }
    else { ear?.stop(); ear = nil }
    hideTypingSoon()
  }
  private func writeVoice(_ words: String, _ mode: VoiceTyping) {
    let id = UUID()
    #if !CHECK_UI
    if !mode.blocked, VoiceTyping.long(words), setupDefaults.bool(forKey: "openfall.typing.tidy"),
      case .here = mode.read() {
      mode.waiting.append((id,nil))
      let args = ["--tidy-dictation", agent, model]
      let deadline = DispatchTime.now() + 2
      func complete(_ answer: String) {
        guard self.voiceTyping === mode, let i = mode.waiting.firstIndex(where: { $0.0 == id }), mode.waiting[i].1 == nil else { return }
        mode.waiting[i].1 = answer.isEmpty || DispatchTime.now() > deadline ? words : answer
        self.drainVoice(mode)
      }
      DispatchQueue.main.asyncAfter(deadline: deadline) { complete("") }
      DispatchQueue.global(qos: .userInitiated).async { [weak self] in
        let text = self?.engine(args, input: words) ?? ""
        DispatchQueue.main.async { complete(text) }
      }
      return
    }
    #endif
    mode.waiting.append((id,words))
    drainVoice(mode)
  }
  private func drainVoice(_ mode: VoiceTyping) {
    while voiceTyping === mode, let words = mode.waiting.first?.1 {
      mode.waiting.removeFirst()
      insertVoice(words, mode)
    }
    if mode.drained && mode.waiting.isEmpty && voiceTyping === mode { endTypingVoice() }
  }
  private func insertVoice(_ words: String, _ mode: VoiceTyping) {
    switch mode.receive(words) {
    case .wrote(let text):
      showTyping(text)
      guard mode.pasted else { break }
      let expected = mode.expected
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) { [weak self] in
        guard let self, self.voiceTyping == nil || self.voiceTyping === mode, mode.expected == expected else { return }
        if case .here(let actual) = mode.read(), actual.matches(expected) { return }
        if self.voiceTyping === mode { mode.blocked = true }
        self.flashTyping("Couldn’t verify insertion")
      }
    case .copied: showTyping("Focus changed · Copied to clipboard")
    case .failed: mode.blocked = true; showTyping("Couldn’t verify insertion")
    case .stop: endTypingVoice()
    case .ignored: if VoiceCommand.parse(words) == .scratch { showTyping("Can’t undo") }
    }
  }
}
