import AVFoundation
import AppKit
import Network
import ScreenCaptureKit
import Speech

final class Bar: NSPanel {
  override var canBecomeKey: Bool { true }
  override var canBecomeMain: Bool { false }
}
class Control: NSButton {
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

struct AgentChoice: Decodable, Equatable {
  let id: String
  let name: String
  /// "mcp" for an agent with a program of its own; the others run inside the engine.
  let route: String
  let available: Bool
  let models: [String]
  let hint: String?
  /// The model that is taken when the person picks none.
  let usual: String?
  static func isLive(_ id: String) -> Bool { id == "realtime" || id == "gemini-live" }
  var isLive: Bool { Self.isLive(id) }
}
final class Composer: NSObject, NSTextFieldDelegate {
  var isLiveAgent: Bool { AgentChoice.isLive(agent) }
  let panel = Bar(
    contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered,
    defer: false)
  let island = Island()
  let miniWindows = MiniWindows()
  /// What a task ended with, beside the window in use; and short notices, right under the island.
  let bubble = Bubble(small: false), notice = Bubble(small: true)
  /// What is seen of the island on its way out, and the bird on its way in.
  let ghost = Ghost()
  /// The field is open.
  var typing = false
  /// A line that was shown long enough.
  var told = ""
  /// The app the person was in, before a click in the Dock made Openfall the active one.
  var before: NSRunningApplication?
  let engine = AVAudioEngine()
  var speech: SFSpeechRecognitionTask?
  var audio: SFSpeechAudioBufferRecognitionRequest?
  var unsure = false
  var mentionedAt: Double { get { work.mentionedAt } set { work.mentionedAt = newValue } }
  var asked: Bool { get { work.asked } set { work.asked = newValue } }
  var source: String { get { work.source } set { work.source = newValue } }
  var picture: String { get { work.picture } set { work.picture = newValue } }
  var work = Work()
  var checkpointOffer: (id: String, until: Double)?
  var recovering: String?
  var crashed = Set<String>()
  var running = [Work](), backlog = [Work](), unanswered = [Work]()
  var choice: (line: String, jobs: [Work])?
  var owner: Work?
  var run: Process? {
    get { work.run }
    set {
      work.run = newValue
      running.removeAll { $0 === work }
      if newValue != nil {
        work.colour = (0..<3).first { c in !running.contains { $0.colour == c } } ?? 0
        running.insert(work, at: 0)
      }
      CursorOverlay.shared.tasks(running)
      if !running.isEmpty, light == nil {
        powerTimer = Timer.scheduledTimer(withTimeInterval: 20, repeats: true) { [weak self] _ in self?.checkTaskPower() }
        powerTimer?.tolerance = 5.0
        light = ProcessInfo.processInfo.beginActivity(options: [.idleDisplaySleepDisabled, .userInitiatedAllowingIdleSystemSleep], reason: "A task is running")
        pause()
      } else if running.isEmpty, let done = light {
        ProcessInfo.processInfo.endActivity(done)
        light = nil
        powerTimer?.invalidate()
        powerTimer = nil
        checkTaskPower()
        pause()
      }
    }
  }
  private var light: NSObjectProtocol?
  private var powerTimer: Timer?
  private var taskPower = TaskPower()
  private var awake: NSObjectProtocol?
  private func checkTaskPower() {
    let active = !running.isEmpty
    guard let change = taskPower.update(running: active, plugged: active && Signals.onPower()) else { return }
    if let awake { ProcessInfo.processInfo.endActivity(awake); self.awake = nil }
    switch change {
    case .hold:
      awake = ProcessInfo.processInfo.beginActivity(options: .idleSystemSleepDisabled, reason: "Finishing a desktop task on mains power")
    case .warn: show("Running on battery. This Mac may sleep during the task.")
    case .release: break
    }
  }
  var setupProgress: String?
  var releaseURL: URL?
  var updating = false
  /// The window of the first start: where it is, whether that is the whole way through or only the permissions,
  /// and which request of its last page is under way.
  var step = Step.hello, touring = false
  weak var tried: Trial?
  #if CHECK_UI
  let setupDefaults = UserDefaults(suiteName:"org.openfall.setup-check")!
  #else
  let setupDefaults = UserDefaults.standard
  #endif
  var accessPanel: NSPanel?
  var accessTimer: Timer?
  var dragHelp: PermissionDrag?
  #if CHECK_UI
  let checkMenu = NSMenu()
  #endif
  var statusItem: NSStatusItem?
  var browserTarget: NSRunningApplication?
  var selection: SCContentFilter?
  var captureID: UUID?
  var recordingIntent: UUID?
  var screenRecording: ScreenRecording?
  var screenRecordingSince: Double?, screenRecordingTimer: Timer?, screenRecordingTask: String?
  var screenRecordingStopping = false
  var quittingWithRecording = false
  var screenRecordingNotice: (URL, String?)?
  var lastScreenRecording: (URL, Double)?
  var agents: [AgentChoice] = []
  var agent = UserDefaults.standard.string(forKey:"openfall.agent").flatMap { $0 == "auto" ? nil : $0 } ?? "codex" {
    // Auto mode is not for every agent, and the island shows whether it is on.
    didSet { if agent != oldValue { layout() } }
  }
  /// Auto (the default) picks the best agent the person has set up; choosing one in the menu turns it off.
  var autoAgent = (UserDefaults.standard.string(forKey:"openfall.agent") ?? "auto") == "auto"
  var currentAgent: AgentChoice? {agents.first(where:{$0.id == agent})}
  var model = ""
  var runMode = ""
  var menuState: [String: Any]?
  var menuRefreshing = false
  var menuAgain = false
  var laterRows: [Due]?
  var receipts: [String] = []
  var started: TimeInterval { get { work.started } set { work.started = newValue } }

  var pipe: Pipe? { get { work.pipe } set { work.pipe = newValue } }
  var checking: (process: Process, input: Pipe)?
  func dropCheck() {
    if let checking { Launches.shared.stop(checking.process, pendingOnly: true) }
    try? checking?.input.fileHandleForWriting.close()
    checking = nil
  }
  func checkEvent(_ status: String, from process: Process, edit: () -> String? = { nil }) -> Bool {
    let parts = status.split(separator: " ", maxSplits: 1)
    guard parts.count == 2, parts[0] == "\u{1}beside" || parts[0] == "\u{1}corrected",
      let words = try? JSONDecoder().decode(String.self, from: Data(parts[1].utf8)) else { return false }
    if parts[0] == "\u{1}beside" {
      if run === process, !cancelled, let input = pipe {
        checking = (process, input)
        if !work.automatic { work.rememberEdit(edit()) }
        ended(words, 0)
      }
    } else if checking?.process === process, run == nil {
      reply(words)
    }
    return true
  }
  var token = UUID()
  var timer: Timer?
  var recording = false
  var voiceMode = UserDefaults.standard.object(forKey:"openfall.autoVoice") as? Bool ?? true
  /// The person wants Openfall to listen: from one click on the microphone to the next.
  var shortcutListening = false
  var listening = false {
    didSet {
      if !shortcutListening { setupDefaults.set(listening, forKey: "openfall.listening") }
      if !listening { shortcutListening = false }
    }
  }
  /// The open microphone; closed for a while when nobody is there.
  var ear: Ear?
  #if CHECK_UI
  var voicePrint: VoicePrint?
  #else
  lazy var voicePrint = VoicePrint.load()
  #endif
  var voiceEnrollment: [[Float]]?
  var tender: Timer?
  /// Why nothing can be heard just now.
  var trouble: String?
  /// What other programs do with sound; which of them played before the task, and since it.
  var sounds = SoundUse(), songBefore = Set<pid_t>(), ours = Set<pid_t>()
  /// When the room was last full of sound without a pause, and since when the microphone should
  /// change over.
  var steadyAt = -1000.0, changeAt = 0.0
  /// Since when something plays without a longer pause, and when it was last heard.
  var songFrom = 0.0, songAt = -1000.0
  /// When sentences were left alone lately: people are talking here, or a film is on.
  var talk: [Double] = []
  /// The microphone was clicked, or its name called: the next words are for Openfall.
  var clickedAt = -100.0
  /// When the last words came that are on the island while a sentence is being said; 0 without any.
  var heardAt = 0.0
  /// These words were left alone, and it asks whether they were for it.
  var lastOfferEnd = -Double.infinity
  var offered = false {
    didSet { if oldValue && !offered { lastOfferEnd = now } }
  }
  var cues = ListeningCues()
  #if CHECK_UI
  var testCues = 0
  #endif
  /// When its name was called, and how often listening again was tried after a start.
  var calledAt = -100.0, tries = 0
  var lastExchange: Double { get { work.lastExchange } set { work.lastExchange = newValue } }
  /// What the task that runs has said about its end: that it is a question, that what came of it is
  /// plain to see, that it was talk with someone else, and the site that the answer is from.
  var asks: Bool { get { work.asks } set { work.asks = newValue } }
  var plain: Bool { get { work.plain } set { work.plain = newValue } }
  var overheard: Bool { get { work.overheard } set { work.overheard = newValue } }
  /// The task is one that goes on: it has waited for somebody else to write. And it does that just now.
  var stands: Bool { get { work.stands } set { work.stands = newValue } }
  var watches: Bool { get { work.watches } set { work.watches = newValue } }
  /// The line only says what a task does just now: nobody misses it when the task is short.
  var filler = false
  /// What the task does now, in one of a few words; and since when something else stands there.
  var progress: String { get { work.progress } set { work.progress = newValue } }
  /// The request so far and the question it ended with, so an answer carries on with it.
  var task: String { get { work.task } set { work.task = newValue } }
  var question: String { get { work.question } set { work.question = newValue } }
  /// The sentence was not clearly meant for Openfall; the agent decides. Also of the running task.
  var doubted: Bool { get { work.doubted } set { work.doubted = newValue } }
  /// The task was asked to hold still while the person finishes a sentence.
  var held = false
  /// Who was told to hold is told to go on, whichever task is looked at by then.
  weak var holder: Work?
  /// A step waits for the person's yes, and what asks them for it.
  var asking: Asking?
  let speaker = Speaker()
  /// When the last spoken request started. Words right after it are the rest of that sentence.
  var startedAt: Double { get { work.startedAt } set { work.startedAt = newValue } }
  var endedAt = -100.0
  /// Said during a task and not yet taken up by it, and whether it may have been meant for someone else.
  var added: [(line: String, unsure: Bool)] { get { work.added } set { work.added = newValue } }
  /// Apps the person used while listening is on, oldest first.
  var recentApps: [String] = []
  var watchers: [(NotificationCenter, NSObjectProtocol)] = []
  #if CHECK_UI
  var testRecipient = ""
  var testVoiceSubmissions = [String](), testTold = [String]()
  #endif
  let shortcut = SummonShortcut()
  var voiceTyping: VoiceTyping?
  var typingTimer: Timer?
  var typingLine: String?
  var typingHide: DispatchWorkItem?
  var typingRaised = false
  var shortcutScreen: NSScreen?
  var shortcutHint = false
  var agentProblem: String?
  var leaving = false
  var readyForShortcut = false
  var conflictShown = false
  /// What waits for its time: when to look again, where the one that starts now was asked, and who tells.
  var signals: Signals?, suppressUntil = -1000.0
  var windowHits = [Int]()
  var windowWatches: [Int: () -> Void] = [:]
  var windowWatchRetries: [Int: Int] = [:]
  lazy var startWindowWatch: (Int, @escaping (String?) -> Void) -> (() -> Void)? = { [weak self] id, done in self?.spawnWindowWatch(id, done: done) }
  lazy var bgCards: BgCardController = BgCardController(
    onStop: { [weak self] id in
      guard let self else { return }
      self.bgCards.markStopped(id)
      if let job = self.running.first(where: { $0.id == id }) ?? self.backlog.first(where: { $0.id == id }) {
        self.stop(job)
      }
    },
    onTakeOver: { [weak self] id, url in self?.takeOverBackground(id, url: url) },
    onGiveBack: { [weak self] id in self?.giveBackBackground(id) }
  )
  var watchRecorder: WatchRecorder?
  var timers = false
  var laterFile = ""
  var laterTimer: Timer?
  var stopCallWatch: (() -> Void)?
  var laterPlace = "", laterStarts = false
  /// A watch over a chat was ended for a task whose time had come.
  var leftWatch = false
  lazy var askLater: ([String]) -> String = { [weak self] in self?.engine(["later"] + $0) ?? "" }
  /// Closed from the menu: nothing is on screen and nothing runs, only the shortcut still works.
  var away = false, setupOnReturn = false
  var spokenRun: Bool { get { work.spokenRun } set { work.spokenRun = newValue } }
  var cancelled: Bool { get { work.cancelled } set { work.cancelled = newValue } }
  var linkedListener: Process?
  var phoneWork: Work?
  var phonePanel: NSPanel?
  var linkedNetwork: NWPathMonitor?
  var pairing = false
  var lastTranscript = ""
  var base = ""

  func start() {
    panel.backgroundColor = .clear
    panel.isOpaque = false
    panel.hasShadow = false
    panel.level = .statusBar
    panel.hidesOnDeactivate = false
    panel.isMovable = false
    panel.becomesKeyOnlyIfNeeded = true
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    panel.contentView = island
    panel.delegate = self
    field.delegate = self
    field.target = self
    field.action = #selector(submit)
    mic.target = self
    mic.action = #selector(toggleMic)
    island.mark.target = self
    island.mark.action = #selector(pressMark)
    island.onPress = { [weak self] in if let self, !self.takesUp() { self.startTyping() } }
    island.onLeave = { [weak self] in self?.layout() }
    island.recordMark.target = self
    island.recordMark.action = #selector(stopScreenRecording)
    island.shut.target = self
    island.shut.action = #selector(dismiss)
    island.onNear = { [weak self] in if let self { self.island.shut.toolTip = "Close. " + self.closeHint } }
    before = NSWorkspace.shared.frontmostApplication
    NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] n in
      let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
      if app != .current { self?.before = app }
    }
    placeholder(Self.idle)
    mic.turn(.mic, "Dictate on this Mac")
    rehearse()
    #if !CHECK_UI
    let center = NSWorkspace.shared.notificationCenter
    for note in [NSWorkspace.didWakeNotification, NSWorkspace.screensDidWakeNotification, NSWorkspace.sessionDidBecomeActiveNotification] {
      center.addObserver(forName: note, object: nil, queue: .main) { [weak self] _ in self?.wokeLater(); self?.deskAway(false) }
    }
    DistributedNotificationCenter.default().addObserver(forName: .init("com.apple.screenIsUnlocked"), object: nil, queue: .main) { [weak self] _ in self?.wokeLater(); self?.deskAway(false) }
    resetAutomatic()
    for note in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification, NSWorkspace.sessionDidResignActiveNotification] {
      center.addObserver(forName: note, object: nil, queue: .main) { [weak self] _ in self?.deskAway(true) }
    }
    DistributedNotificationCenter.default().addObserver(forName: .init("com.apple.screenIsLocked"), object: nil, queue: .main) { [weak self] _ in self?.deskAway(true) }
    if !CommandLine.arguments.contains(ShortcutAgent.dictate) {
      DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self] in self?.offerCheckpoint() }
    }
    #endif
  }

  /// For a moment something else stands there than what the task does, such as that they were heard.
  static let mention = 1.5
  func mention(_ text: String) {
    mentionedAt = now
    placeholder(text)
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.mention + 0.05) { [weak self] in
      if let self, self.run != nil, !self.cancelled, self.now - self.mentionedAt >= Self.mention, self.field.placeholderAttributedString?.string == text { self.placeholder(self.progress, filler: true) }
    }
  }
  /// The window that asks about auto mode is open, and who wants to know when the switch changes.
  var offers = false, onAuto: () -> Void = {}
  /// The one line of text. The island shows it when it says something, and the open field while it is empty.
  func placeholder(_ text: String, filler: Bool = false, shortcutHint: Bool = false) {
    self.shortcutHint = shortcutHint
    self.filler = filler
    field.placeholderAttributedString = NSAttributedString(
      string: text,
      attributes: [.foregroundColor: NSColor.ivory.withAlphaComponent(0.6), .font: NSFont.systemFont(ofSize: 14, weight: .medium)])
    layout()
  }
  func displayID(_ screen: NSScreen) -> String? {
    (screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.stringValue
  }
  var barScreen: NSScreen? {
    if let shortcutScreen, NSScreen.screens.contains(shortcutScreen) { return shortcutScreen }
    let id = UserDefaults.standard.string(forKey: "bar-monitor")
    return NSScreen.screens.first { displayID($0) == id } ?? NSScreen.screens.first
  }
  func controlTextDidBeginEditing(_ obj: Notification) {
    endShortcutListening()
    dropCheck()
    notice.close()
    prewarm()
  }
  func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
    if selector == #selector(NSResponder.cancelOperation(_:)) {
      dropCheck()
      if live != nil { stopLive() } else if recording { endSpeech() }
      if asking == nil { show("") }
      field.stringValue = ""
      stopTyping()
      return true
    }
    return false
  }

  @objc func submit() {
    endShortcutListening()
    dropCheck()
    // Whatever goes on: this one is for the bar itself.
    if switches(field.stringValue) {
      field.stringValue = ""
      if asking == nil { stopTyping() }
      return
    }
    if asking != nil {
      if RecordingCommand.read(field.stringValue) == .stop, recordingRequest(field.stringValue, spoken: false) { return }
      let line = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
      guard line.utf8.count <= 4096 && !line.contains(where: { $0.isNewline }) && !line.contains("\u{1}") else { return }
      if Answer.leaveRunning(line, running.count) { field.stringValue = ""; return }
      if Ear.isStop(Ear.bare(line)) || ["stop","meanwhile","separately"].contains(Destination.words(line).first ?? "") { field.stringValue = ""; route(line, spoken: false) }
      else { typedAnswer(line) }
      return
    }
    guard captureID == nil else { return }
    if recording && live == nil {
      endSpeech()
      show("Dictation stopped. Nothing sent.")
      return
    }
    sendRequest(field.stringValue, spoken:false)
  }
  private func missed(_ why: String, _ message: String) {
    log("request: " + why)
    unsure = false
    hearings = []
    dropWarm()
    show(message)
  }
  func sendRequest(_ request:String, spoken:Bool) {
    guard captureID == nil else { missed("busy", "Still working. Try again."); return }
    let text = request.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !text.isEmpty else { missed("empty", "I didn’t catch that."); if spoken { cue(text) }; return }
    guard text.utf8.count <= 4096, !text.contains(where: { $0.isNewline }), !text.contains("\u{1}") else {
      missed("invalid line", "Use one line under 4096 bytes.")
      return
    }
    if !spoken { cues.addressed() }
    if recordingRequest(text, spoken: spoken) { return }
    if let filter = selection {
      capture(filter, text)
    } else {
      if settingUp { finishAccess() }
      if !spoken && run != nil { field.stringValue = ""; stopTyping() }
      route(text, spoken: spoken)
    }
  }
  // A runner started while the person types: the agent connects and the
  // target app is captured before Return, so the first step starts sooner.
  var voiceShortcutPhrases = Set<String>()
  var warm: (process: Process, input: Pipe, key: String, dir: URL)?
  var warmTimer: Timer?
  private var earlyEnd: (String, Int32, Bool)?
  var repeatRequest: ((String) -> Void)? { get { work.repeatRequest } set { work.repeatRequest = newValue } }
  var recovered: Set<String> { get { work.recovered } set { work.recovered = newValue } }
  var sentEarly: Bool { get { work.sentEarly } set { work.sentEarly = newValue } }
  var writeFailed: Bool { get { work.writeFailed } set { work.writeFailed = newValue } }
  /// What is wrong with the AI, and the request that goes on when that is set right.
  var brainTrouble: String?
  var afterBrain: (() -> Void)?
  var neededAccess: String?
  var afterAccess: (until: Date, resume: () -> Void)?
  func canResumeAccess(_ key: String, untouched: Bool) -> Bool {
    untouched && !(touring && accessPanel != nil) && !recovered.contains(key)
  }
  /// The waiting engine has begun with a sentence that is still being said.
  var begun = false
  /// It was told words of a sentence. If that was for nobody here, another engine takes the next request.
  var fed = false
  var lastText: String { get { work.lastText } set { work.lastText = newValue } }
  /// Other ways the sentence that starts the next task was written down.
  var hearings: [String] = []
  /// A sentence kept briefly for the person to take up.
  var perhaps: (said: String, others: [String], at: Double)?
  /// Agents inside the engine can be started before the request is there, also servers the person saved.
  var warmable: Set<String> { Set(agents.filter { $0.route != "mcp" }.map { $0.id }) }

  #if CHECK_UI
  /// A check never starts the real one.
  static var testEngine: (() -> (Process, Pipe, URL)?)? = { nil }
  #endif
  func spawn(_ snapshot: Data?, browser: pid_t? = nil) -> (Process, Pipe, URL)? {
    #if CHECK_UI
    if let stands = Self.testEngine { return stands() }
    #endif
    guard let resources = Bundle.main.executableURL?.deletingLastPathComponent() else { return nil }
    let p = Process()
    let input = Pipe()
    let output = Pipe()
    p.executableURL = resources.appendingPathComponent("openfall-runner")
    p.arguments = [
      resources.appendingPathComponent("openfall").path, snapshot == nil ? "--desktop" : "--image",
      model, agent,
    ]
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    do {
      try FileManager.default.createDirectory(
        at: dir, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
      work.shared = work.group != nil || !running.isEmpty
      if work.shared { try Data().write(to: dir.appendingPathComponent("shared"), options: .atomic) }
      try snapshot?.write(to: dir.appendingPathComponent("selection.jpg"), options: .atomic)
    } catch {
      try? FileManager.default.removeItem(at: dir)
      return nil
    }
    p.currentDirectoryURL = dir
    var env = ProcessInfo.processInfo.environment
    env.removeValue(forKey: "OPENFALL_BROWSER_PID")
    if let browser { env["OPENFALL_BROWSER_PID"] = String(browser) }
    env["OPENFALL_NEEDS_ACCESS"] = Self.trusted() ? nil : "1"
    env["PATH"] = commandPath
    env["OPENFALL_TASK"] = work.id
    env["OPENFALL_PROGRESS"] = recovering ?? UUID().uuidString.replacingOccurrences(of: "-", with: "")
    env["OPENFALL_RESUME"] = recovering
    env["OPENFALL_BAR_STATUS"] = "1"
    env["OPENFALL_CLAIM"] = dir.appendingPathComponent("claimed").path
    env["OPENFALL_BESIDE"] = checksEnabled ? "1" : "0"
    // What only the person can allow is asked here, and they answer in words.
    env["OPENFALL_ASKS"] = "voice"
    // Apps asked to describe their pages stay ready for the next request.
    env["OPENFALL_BAR_PID"] = String(ProcessInfo.processInfo.processIdentifier)
    releaseLater()
    // Pointer events go to the app's one overlay, so the pointer never disappears between tasks.
    env["OPENFALL_BAR_OVERLAY"] = "1"
    p.environment = env
    _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    p.standardInput = input
    p.standardOutput = output
    let errors = Pipe()
    p.standardError = errors
    let collected = StderrLines(), replied = StderrLines()
    collected.taskID = work.id
    // Something it started may hold these open for ever: a second after its own end is enough.
    p.terminationHandler = { _ in
      DispatchQueue.global().asyncAfter(deadline: .now() + 1) { collected.finish(); replied.finish() }
    }
    // Input can already go into the pipe while the runner starts.
    let launched = Launches.shared.start(p)
    // The first thing it hears. It believes this only from the bar that started it.
    if signals != nil, recovering == nil, automatic, !laterStarts, snapshot == nil { Self.write("\u{1}starts", to: input) }
    if learnByWatching, recovering == nil, !laterStarts, snapshot == nil { Self.write("\u{1}watch", to: input) }
    if autoWorks, recovering == nil, !laterStarts, snapshot == nil { Self.write("\u{1}auto on", to: input) }
    // Progress lines ("\u{1}status …") become the island's one line of text; everything else is kept for errors.
    errors.fileHandleForReading.readabilityHandler = { [weak self, process = p] h in
      let chunk = h.availableData
      if chunk.isEmpty { h.readabilityHandler = nil; collected.finish(); return }
      for status in collected.add(chunk) {
        DispatchQueue.main.async {
          guard let self else { return }
          let previous = self.work
          if let job = self.running.first(where: { $0.run === process }) { self.work = job }
          defer { if previous.run != nil { self.work = previous } }
          guard !self.checkEvent(status, from: process, edit: { collected.takeEdit() }), self.run === process, !self.cancelled else { return }
          if self.work.phoneID != nil && self.phoneStatus(status) { return }
          if status.hasPrefix("\u{1}took ") {
            self.added.removeFirst(min(self.added.count, Int(status.dropFirst(6)) ?? 0))
            return
          }
          if status == "\u{1}keep-out" || status == "\u{1}undo" { self.log("request: local " + String(status.dropFirst())); return }
          if status == "\u{1}linked-devices" { self.linkedDevices(); return }
          if status == "\u{1}timer" { self.timers = true; return }
          if status == "\u{1}automatic on" {
            if self.work.phoneID == nil && !self.work.automatic && self.warmable.contains(self.agent) {
              self.enableAutomaticFromTask()
            }
            return
          }
          if status == "\u{1}asks" { self.asks = true; return }
          if status.hasPrefix("\u{1}needs-ai") { self.work.needsAI = status.hasSuffix(" again"); return }
          if status == "\u{1}tick" { self.plain = true; return }
          if status == "\u{1}nothing" { self.overheard = true; return }
          // The agent says that it was meant for Openfall: it is a request like any other from here on.
          if status == "\u{1}meant" { if self.doubted { self.doubted = false; self.task = self.lastText; self.asked = false; self.show("") }; return }
          if status == "\u{1}awaits" { self.watch(true); return }
          if status == "\u{1}awaits over" { self.watch(false); return }
          if status == "\u{1}watch-start" { self.startWatching(); return }
          if status == "\u{1}watch-stop" { self.stopWatching(); return }
          if status.hasPrefix("\u{1}mini ") { self.miniWindows.wire(status, from: process, input: input); return }
          if status.hasPrefix("\u{1}continuing "), let plan = try? JSONDecoder().decode(PartsPlan.self, from: Data(status.dropFirst(12).utf8)) {
            self.divide(self.work, plan, continuing: true)
            self.resumeTasks()
            return
          }
          if status.hasPrefix("\u{1}bg ") { self.bgCards.handleWire(status, worker: self.work.group == nil ? nil : self.work); return }
          if status.hasPrefix("\u{1}explain ") { self.picture = String(status.dropFirst(9)); return }
          if status.hasPrefix("\u{1}from ") { self.source = String(status.dropFirst(6)); return }
          if status.hasPrefix("\u{1}confirm ") { self.work.confirmation = String(status.dropFirst(9)); self.nextQuestion(); return }
          if status.hasPrefix("\u{1}settled ") { self.work.confirmation = nil; if self.owner === self.work { self.settled(Int(status.dropFirst(9)) ?? 0) }; return }
          if status == "Taking turns during pauses" { self.mention(status); return }
          if status == "\u{1}acted" {
            self.work.acted = self.now
            if self.running.first !== self.work {
              self.running.removeAll { $0 === self.work }
              self.running.insert(self.work, at: 0)
              self.layout()
            }
            return
          }
          if status.hasPrefix("\u{1}") { return }
          // It waits for the person: they have to know that at once.
          let waits = ["Waiting ", "Paused", "Please"].contains { status.hasPrefix($0) }
          self.progress = status.hasSuffix("…") ? status : status + "…"
          guard self.asking == nil, self.running.first === self.work else { return }
          if waits { self.mentionedAt = -100 }
          if self.now - self.mentionedAt >= Self.mention { self.placeholder(self.progress, filler: !waits) }
        }
      }
    }
    output.fileHandleForReading.readabilityHandler = { h in
      let chunk = h.availableData
      if chunk.isEmpty { h.readabilityHandler = nil; replied.finish(); return }
      _ = replied.add(chunk)
    }
    let diagnostics = Task.detached { await collected.wait() }
    let response = Task.detached {
      guard await launched.value else {
        errors.fileHandleForReading.readabilityHandler = nil
        output.fileHandleForReading.readabilityHandler = nil
        collected.finish()
        replied.finish()
        try? FileManager.default.removeItem(at: dir)
        return (Data("Could not start openfall-runner. Reinstall Openfall or rebuild the app.".utf8), true, Int32(1))
      }
      let data = await replied.wait()
      p.waitUntilExit()
      // If the runner died first, even a child still alive cannot act after we claim the request.
      let fd = Darwin.open(dir.appendingPathComponent("claimed").path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
      if fd >= 0 { Darwin.close(fd) }
      try? FileManager.default.removeItem(at: dir)
      return (data, fd >= 0, p.terminationStatus)
    }
    Task { @MainActor [weak self, process = p] in
      let (stdout, untouched, exitCode) = await response.value
      let stderr = await diagnostics.value
      let data = stdout.isEmpty ? stderr : stdout
      let missed = collected.missedMark && exitCode == 0
      let message = missed ? "I couldn’t mark it on screen." : String(decoding: data, as: UTF8.self).trimmingCharacters(
        in: .whitespacesAndNewlines)
      guard let self = self else { return }
      self.miniWindows.end(process)
      let code: Int32 = missed ? 2 : exitCode
      if missed { self.log("request: overlay did not confirm drawing") }
      if self.checking?.process === process { self.checking = nil }
      if self.warm?.process === process {
        if self.fed { self.earlyEnd = (message, code, untouched) }
        else { self.warm = nil }
        return
      }
      guard let job = self.running.first(where: { $0.run === process }) else { return }
      self.work = job
      job.plan = collected.takePlan()
      let incomplete = self.sentEarly && !collected.received && !self.cancelled
      if code == 0 && !job.cancelled && !job.automatic && !incomplete { job.rememberEdit(collected.takeEdit()) }
      else { job.rememberEdit(nil) }
      if incomplete {
        self.log("request: ended before final line")
        self.writeFailed = true
        self.ended(code == 0 ? "Agent stopped before the sentence ended." : message, code == 0 ? 1 : code, untouched: untouched)
      } else { self.ended(message, code, untouched: untouched) }
    }
    return (p, input, dir)
  }
  /// The task is over, by itself or because it was stopped. Listening goes on as before.
  func ended(_ result: String, _ code: Int32, untouched: Bool = false) {
    let finished = work
    let plan = finished.plan
    finished.plan = nil
    if finished === phoneWork {
      endPhone(finished.cancelled ? "Stopped." : code == 0 ? (result.isEmpty ? "Done." : result) : "The task stopped. Check the computer.")
    }
    if listening, code == 0, result.hasPrefix("Saved shortcut:") || result.hasPrefix("Forgotten") {
      refreshVoiceShortcuts()
    }
    defer {
      if finished.run == nil {
        finishRecordingTask(finished.id)
        bgCards.ended(finished.id)
        if finished.asked && !finished.cancelled && (finished.group != nil || !running.isEmpty || !unanswered.isEmpty) {
          finished.pendingSince = Date()
          unanswered.append(finished)
        }
        resumeTasks()
      }
    }
    let checkpoint = run?.environment?["OPENFALL_PROGRESS"]
    let restart = finished.group == nil && finished.phoneID == nil && (code == 78 || code == 101) && !untouched && !cancelled && !leaving && added.isEmpty && !work.automatic
    if cancelled && !leaving, let checkpoint { engine(["checkpoint", "cancel", checkpoint]) }
    let retry = repeatRequest
    repeatRequest = nil
    let needsAI = finished.needsAI
    finished.needsAI = nil
    let failedWrite = writeFailed
    writeFailed = false
    let silent = result.isEmpty && code != 77 && !cancelled && !overheard
    let message = silent ? "Agent stopped without replying." : result
    let status: Int32 = silent ? 1 : code
    if !cancelled && (silent || status != 0 || overheard) {
      let why = silent ? "no reply" : overheard ? "room talk" : "failed"
      log("request: " + why + ", exit " + String(code))
    }
    record(status == 0 ? "Done" : "Stopped or failed")
    run = nil
    if owner === finished || owner == nil { settled() }
    calm()
    pipe = nil
    field.isEnabled = true
    if restart, let checkpoint {
      let position = engine(["checkpoint", "position", checkpoint])
      guard !position.isEmpty else { show("The engine stopped before I could save progress."); return }
      guard crashed.insert(checkpoint + position).inserted else { show("The engine stopped again. I left the task paused."); return }
      resumeCheckpoint(checkpoint)
      return
    }
    if (silent || failedWrite) && code != 77 {
      if finished.group == nil, !cancelled, untouched, added.isEmpty, !away, !recovered.contains("silent"), let retry {
        forget()
        retry("silent")
        return
      }
    }
    // "Stop" has emptied it: what is in it came later, and is a new request.
    let later = away ? [] : added
    added = []
    // Talk in the room was no exchange: the next words are not about it, and there is nothing to say.
    let nothing = overheard && status == 0
    if !nothing { lastExchange = now }
    // Twice within a minute, and people are talking here: then only what is plainly for it counts.
    if overheard { talk = talk.suffix(8) + [now, now] }
    endedAt = now
    releaseLater()
    // What they say next often follows at once.
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in self?.standBy() }
    if let front = NSWorkspace.shared.frontmostApplication, front != .current { expect(front.processIdentifier) }
    // The engine says when it ends with a question. Friendly words may well have a "?" in them.
    if !nothing {
      if doubted { task = lastText }
      asked = finished.phoneID == nil && !cancelled && status == 0 && (asks || Bubble.asks(message))
    }
    if let plan, status == 0, !cancelled, finished.group == nil, finished.phoneID == nil {
      divide(finished, plan)
      forget()
      return
    }
    if finished.group != nil && !asked {
      partEnded(finished, Bubble.words(message), ok: status == 0 && !cancelled && !nothing)
      forget()
      if running.isEmpty && backlog.isEmpty { rest() }
      return
    }
    if status == 0, !cancelled { tried?.done() }
    tried = nil
    let seen = plain && !asked && status == 0, site = source, drawn = status == 0 ? Drawing(picture) : nil
    forget()
    if !nothing { question = String(message.prefix(300)) }
    if running.isEmpty { rest() }
    if work.automatic { suppressUntil = now + 3; work.automatic = false }
    // It may have put something off, or something came due meanwhile.
    planLater()
    refreshMenuState()
    // The task got stuck on something only the window shows: ask for that permission here.
    if running.isEmpty, !cancelled, status == 77 || status != 0 && message.localizedCaseInsensitiveContains("Screen Recording") && !CGPreflightScreenCaptureAccess() {
      let key = status == 77 ? "Accessibility" : "ScreenCapture"
      neededAccess = key
      log(status == 77 ? "request: Accessibility off" : "request: Screen Recording off")
      if let retry, canResumeAccess(key, untouched: untouched), later.isEmpty {
        afterAccess = (Date().addingTimeInterval(120), { retry(key) })
      } else { afterAccess = nil }
      if !spokenRun { field.stringValue = lastText; typing = true }
      if setupAccess() { return }
      (neededAccess, afterAccess) = (nil, nil)
      let name = status == 77 ? "Accessibility" : "Screen Recording"
      reply("Turn on Openfall in System Settings → Privacy & Security → " + name + ".")
      return
    }
    // The AI cannot go on: the page where that is set right, and what was asked goes on from there.
    if running.isEmpty, owner == nil, !cancelled, !away, status != 0, later.isEmpty, finished.phoneID == nil, let needsAI {
      let text = finished.lastText, spoken = finished.spokenRun
      brainTrouble = message
      afterBrain = needsAI && !text.isEmpty ? { [weak self] in self?.route(text, spoken: spoken) } : nil
      if setupBrain() { return }
      (brainTrouble, afterBrain) = (nil, nil)
    }
    let words = Bubble.words(message)
    // Talk in the room takes nothing away: an answer that is being read stays, and so does a question.
    if nothing && later.isEmpty { return }
    // Stopped by the person: the button shows that. Only what was done before the stop is told.
    if owner != nil && !nothing && !cancelled {
      // Keep the other task’s approval open.
      if status == 0 { island.succeeded() } else { island.failed() }
    }
    if owner == nil {
      if cancelled { show(status == 0 ? words : ""); if status != 0 && !away { Bubble.announce("Stopped.") } }
      // They see what came of it. Only who cannot see it is told.
      else if !nothing && seen { island.done(); if !away { Bubble.announce(words) } }
      else if !nothing {
        let prefix = running.isEmpty && finished.group == nil ? "" : finished.label + ". "
        reply(prefix + (words.isEmpty ? "No response from agent." : words), from: site, drawn: drawn, asked: asked)
        if status != 0 { island.failed() } else if !asked { island.succeeded() }
      }
    }
    // Said while the task was ending: nothing took it up, so it is the next request. What may have
    // been talk is one only by itself.
    let mine = later.filter { !$0.unsure }
    guard let last = later.last else { return }
    unsure = mine.isEmpty
    launch(mine.isEmpty ? last.line : mine.map(\.line).joined(separator: ". "), nil, spoken: true)
  }

  // Live voice (OpenAI Realtime): stream the microphone to `openfall live`,
  // which listens, acts and reports back as JSON lines.
  var live: (process: Process, input: FileHandle, queue: DispatchQueue)?
  func startLive() {
    dropCheck()
    guard let resources = Bundle.main.executableURL?.deletingLastPathComponent() else { return }
    dropWarm()
    let current = UUID()
    token = current
    recording = true
    mic.turn(.stop, "Cancel live voice")
    AVCaptureDevice.requestAccess(for: .audio) { granted in
      DispatchQueue.main.async {
        guard self.token == current else { return }
        self.endSpeech()
        guard granted else { self.show("Microphone access is off. Allow Openfall in System Settings → Privacy & Security → Microphone."); return }
        self.beginLive(resources)
      }
    }
  }
  func beginLive(_ resources: URL) {
    let p = Process()
    let input = Pipe()
    let output = Pipe()
    p.executableURL = resources.appendingPathComponent("openfall")
    p.arguments = ["live", "--events"]
      + (agent == "realtime" ? [] : ["--provider", agent])
      + (model.isEmpty ? [] : ["--model", model])
    var env = ProcessInfo.processInfo.environment
    env["PATH"] = commandPath
    env.removeValue(forKey: "OPENFALL_BROWSER_PID")
    env["OPENFALL_BAR_OVERLAY"] = CursorOverlay.shared.alive ? "1" : nil
    env["OPENFALL_AUTOMATIC"] = automatic ? "on" : (warmable.contains(agent) ? "ask" : nil)
    p.environment = env
    _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    p.standardInput = input
    p.standardOutput = output
    p.standardError = FileHandle.nullDevice
    do { try p.run() } catch { show("Could not start live voice."); return }
    started = ProcessInfo.processInfo.systemUptime
    DispatchQueue.global().async { [weak self] in
      var pending = Data()
      while true {
        let chunk = output.fileHandleForReading.availableData
        if chunk.isEmpty { break }
        pending.append(chunk)
        while let nl = pending.firstIndex(of: 10) {
          let line = String(decoding: pending[pending.startIndex..<nl], as: UTF8.self)
          pending.removeSubrange(pending.startIndex...nl)
          DispatchQueue.main.async {
            guard let self, self.live?.process === p else { return }
            self.liveEvent(line)
          }
        }
      }
      p.waitUntilExit()
      DispatchQueue.main.async {
        guard let self, self.live?.process === p else { return }
        self.stopLive()
        if !self.bubble.isUp && !self.notice.isUp { self.show("Live voice ended.") }
      }
    }
    let writer = input.fileHandleForWriting
    let queue = DispatchQueue(label: "org.openfall.audio")
    spokenRun = true
    lastText = ""
    live = (p, writer, queue)
    let node = engine.inputNode
    let inFormat = node.outputFormat(forBus: 0)
    guard inFormat.sampleRate > 0, inFormat.channelCount > 0,
      let outFormat = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 24000, channels: 1, interleaved: true),
      let converter = AVAudioConverter(from: inFormat, to: outFormat)
    else { stopLive(); show("No microphone available."); return }
    let slot = DispatchSemaphore(value: 1)
    node.installTap(onBus: 0, bufferSize: 2048, format: inFormat) { buffer, _ in
      let capacity = AVAudioFrameCount(Double(buffer.frameLength) * 24000 / inFormat.sampleRate + 64)
      guard let out = AVAudioPCMBuffer(pcmFormat: outFormat, frameCapacity: capacity) else { return }
      var fed = false
      var error: NSError?
      converter.convert(to: out, error: &error) { _, status in
        if fed { status.pointee = .noDataNow; return nil }
        fed = true
        status.pointee = .haveData
        return buffer
      }
      guard out.frameLength > 0, let samples = out.int16ChannelData else { return }
      let pcm = Data(bytes: samples[0], count: Int(out.frameLength) * 2)
      guard slot.wait(timeout: .now()) == .success else { return }
      queue.async {
        defer { slot.signal() }
        try? writer.write(contentsOf: Data(("{\"audio\":\"" + pcm.base64EncodedString() + "\"}\n").utf8))
      }
    }
    recording = true
    do { try engine.start() } catch { stopLive(); show("Could not start the microphone."); return }
    field.isEditable = true
    field.stringValue = ""
    placeholder("Connecting…")
    mic.turn(.stop, "End live voice")
    show("")
  }
  func liveEvent(_ line: String) {
    guard let data = line.data(using: .utf8),
      let v = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      let ev = v["ev"] as? String
    else {
      // Ignore malformed events.
      return
    }
    if ["aim", "at", "click", "step", "state", "draw", "clear", "end"].contains(ev) { CursorOverlay.shared.send(line); return }
    let text = v["text"] as? String ?? ""
    switch ev {
    case "timer": timers = true; planLater()
    case "automatic": enableAutomaticFromTask()
    case "ready", "listening":
      CursorOverlay.shared.state("listening")
      spokenRun = true
      lastText = ""
      notice.close()
      placeholder(Self.hearing)
    case "heard":
      lastText = text
      placeholder("Thinking…")
    case "done", "stopped", "error":
      if ev == "done" && v["ok"] as? Bool == true && automatic {
        planLater()
      }
      placeholder(Self.hearing)
      reply(text.isEmpty ? "No response from agent." : Bubble.words(text))
      record(ev == "done" && v["ok"] as? Bool == true ? "Done" : "Stopped or failed")
      started = ProcessInfo.processInfo.systemUptime
    case "status": placeholder(text.isEmpty ? "Thinking…" : text)
    default: break
    }
  }
  func sendLive(_ text: String) {
    guard let live,
      let json = try? JSONSerialization.data(withJSONObject: ["text": text])
    else { return }
    spokenRun = false
    lastText = text
    live.queue.async {
      do { try live.input.write(contentsOf: json + Data("\n".utf8)) }
      catch {
        DispatchQueue.main.async {
          if self.live?.process === live.process { self.show("Could not send the request.") }
        }
      }
    }
    field.stringValue = ""
  }
  func stopLive() {
    if let l = live {
      engine.stop()
      if recording { engine.inputNode.removeTap(onBus: 0) }
      try? l.input.close()
      let p = l.process
      DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { if p.isRunning { p.terminate() } }
    }
    live = nil
    recording = false
    field.isEditable = true
    placeholder(Self.idle)
    mic.turn(.mic, "Dictate on this Mac")
  }

  /// Apps no longer need to describe their pages: nothing was asked for a while, or the bar goes.
  func releaseApps() {
    idleTimer?.invalidate()
    guard run == nil, let tool = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return }
    let p = Process()
    p.executableURL = tool
    p.arguments = ["--release-apps", String(ProcessInfo.processInfo.processIdentifier)]
    p.standardOutput = FileHandle.nullDevice
    p.standardError = FileHandle.nullDevice
    try? p.run()
  }
  var idleTimer: Timer?
  /// Ten minutes after the last engine was started or ended. One that stands ready then still counts on them.
  private func releaseLater(_ seconds: Double = 600) {
    idleTimer?.invalidate()
    idleTimer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in
      guard let self else { return }
      if self.run == nil && self.warm == nil { self.releaseApps() } else { self.releaseLater(130) }
    }
    idleTimer?.tolerance = min(60, seconds * 0.1)
  }

  static var trusted = { AXIsProcessTrusted() }
  /// Agents that are a program of their own. Asked right after they were started, their first answer takes about
  /// three seconds; after some seconds of standing ready it takes one.
  static let programs: Set<String> = ["codex", "claude"]
  /// While it listens the next request can come at any moment, and mostly soon after the one before. The other
  /// agents are ready before a sentence is over.
  func standBy() {
    if listening, !away, !Ear.lowPower(), Self.programs.contains(agent) { prewarm() }
  }
  func prewarm() {
    guard live == nil, !recording, run == nil, warm == nil, selection == nil, browserTarget == nil,
      warmable.contains(agent), Self.trusted() else { return }
    guard let (p, input, dir) = spawn(nil) else { return }
    (begun, fed) = (false, false)
    warm = (p, input, agent + "|" + model, dir)
    warmTimer?.invalidate()
    giveUp(in: 120)
  }
  /// Nobody asked for anything. Not in the middle of a sentence of which it has the beginning already.
  private func giveUp(in seconds: Double) {
    warmTimer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in
      guard let self else { return }
      if self.fed, self.ear?.text.isEmpty == false { self.giveUp(in: 10) } else { self.dropWarm() }
    }
    warmTimer?.tolerance = min(10, seconds * 0.1)
  }
  func dropWarm() {
    (begun, fed) = (false, false)
    warmTimer?.invalidate()
    if let w = warm {
      try? w.input.fileHandleForWriting.close()
      Launches.shared.stop(w.process)
    }
    if warm != nil { calm() }
    warm = nil
    earlyEnd = nil
  }
  /// An engine that was ended by force could not tell the pointer that the work is over.
  func calm() {
    DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self] in
      if let self, self.run == nil, self.live == nil { CursorOverlay.shared.state("idle") }
    }
  }

  func launch(_ text: String, _ snapshot: Data?, spoken:Bool = false, recovered: Set<String> = []) {
    dropCheck()
    #if CHECK_UI
    if spoken || laterStarts { testVoiceSubmissions.append(laterPlace + text); return }
    #endif
    spokenRun = spoken
    cancelled = false
    if live != nil && snapshot == nil {
      sendLive(text)
      stopTyping()
      return
    }
    lastText = text
    let before = (task, question, asked, lastExchange, unsure, hearings)
    self.recovered = recovered
    let key = agent + "|" + model
    work.automatic = laterStarts
    let canRepeat = work.group == nil && work.phoneID == nil && recovering == nil && !laterStarts && snapshot == nil && browserTarget == nil && laterPlace.isEmpty && warmable.contains(agent)
    repeatRequest = canRepeat ? { [weak self, job = work] reason in
      guard let self, job.run == nil else { return }
      guard self.running.count < 3 else { self.backlog.append(job); return }
      self.work = job
      guard key == self.agent + "|" + self.model else { self.missed("agent changed", "Agent changed. Try again."); return }
      (self.task, self.question, self.asked, self.lastExchange, self.unsure, self.hearings) = before
      self.dropWarm()
      self.launch(text, nil, spoken: spoken, recovered: recovered.union([reason]))
      if reason == "silent", self.run != nil {
        self.mention("No reply. Trying again…")
        self.cue(text)
      }
    } : nil
    if browserTarget != nil || snapshot != nil || warm?.key != agent + "|" + model || warm != nil && !Self.trusted() && !fed { dropWarm() }
    var browserPid: pid_t? = nil
    if let browser = browserTarget {
      guard snapshot == nil, !browser.isTerminated,
        defaultBrowser()?.processIdentifier == browser.processIdentifier else {
        browserTarget = nil
        missed("browser changed", "Browser changed. Select it again.")
        return
      }
      browserPid = browser.processIdentifier
      browserTarget = nil
    }
    sentEarly = fed
    let fresh: (Process, Pipe)?
    if let w = warm, fed || w.process.isRunning && warmTimer?.fireDate.timeIntervalSinceNow ?? 0 > 0 {
      fresh = (w.process, w.input)
      warm = nil
      (begun, fed) = (false, false)
      warmTimer?.invalidate()
    } else {
      dropWarm()
      fresh = spawn(snapshot, browser: browserPid).map { ($0.0, $0.1) }
    }
    guard let (p, input) = fresh else {
      log("request: launch failed")
      if let retry = repeatRequest, !recovered.contains("silent") { retry("silent") }
      else { repeatRequest = nil; missed("unavailable", "Could not start openfall-runner. Reinstall Openfall or rebuild the app.") }
      return
    }
    started = ProcessInfo.processInfo.systemUptime
    work.acted = 0
    run = p
    pipe = input
    forget()
    doubted = unsure
    if let (message, status, untouched) = earlyEnd {
      earlyEnd = nil
      unsure = false
      hearings = []
      log("request: early exit")
      writeFailed = true
      ended(status == 0 ? "Agent stopped before the sentence ended." : message, status == 0 ? 1 : status, untouched: untouched)
      return
    }
    do {
      if warmable.contains(agent), work.phoneID == nil, snapshot == nil, !laterStarts, recovering == nil, !unsure {
        if !automatic {
          try input.fileHandleForWriting.write(contentsOf: Data("\u{1}starts-ask\n".utf8))
        }
        try input.fileHandleForWriting.write(contentsOf: work.divisionWire())
      }
      if let edit = work.edit, !laterStarts, snapshot == nil, warmable.contains(agent), !sentEarly {
        try input.fileHandleForWriting.write(contentsOf: Data(("\u{1}edit " + edit + "\n").utf8))
      }
      work.rememberEdit(nil)
      if laterStarts {
        try input.fileHandleForWriting.write(contentsOf: Data(("\u{1}fired" + laterFile + "\n").utf8))
      }
      if running.count == 1, warmable.contains(agent), snapshot == nil, recentApps.count > 1 {
        try input.fileHandleForWriting.write(contentsOf: Data(("\u{1}seen " + recentApps.joined(separator: " > ") + "\n").utf8))
      }
      if warmable.contains(agent), snapshot == nil, !laterPlace.isEmpty {
        try input.fileHandleForWriting.write(contentsOf: Data(("\u{1}place " + laterPlace + "\n").utf8))
      }
      // What may have been said to someone else is no answer: the question stays open.
      let answers = asked && !unsure && now - lastExchange < 600
      if warmable.contains(agent), snapshot == nil {
        if answers, let json = try? JSONSerialization.data(withJSONObject: ["task": String(task.prefix(900)), "question": question]) {
          try input.fileHandleForWriting.write(contentsOf: Data("\u{1}asked ".utf8) + json + Data("\n".utf8))
        } else if unsure {
          try input.fileHandleForWriting.write(contentsOf: Data((Self.inDoubt(now - lastExchange) + "\n").utf8))
        }
      }
      if warmable.contains(agent), snapshot == nil, spoken {
        try input.fileHandleForWriting.write(contentsOf: Data(("\u{1}also " + hearings.map(Self.oneLine).joined(separator: "\u{1f}") + "\n").utf8))
      }
      hearings = []
      if !unsure { (task, asked) = (answers ? task + ". Then: " + text : text, false) }
      unsure = false
      songBefore = song
      try input.fileHandleForWriting.write(contentsOf: Data((text + "\n").utf8))
    } catch {
      log("request: pipe closed")
      writeFailed = true
      unsure = false
      hearings = []
      try? input.fileHandleForWriting.close()
      Launches.shared.stop(p)
    }
    field.stringValue = ""
    field.isEnabled = true
    stopTyping()
    (progress, mentionedAt) = ("Thinking…", -100)
    if asking == nil { placeholder(progress, filler: true) }
    mic.turn(.stop, "Stop request")
    if !doubted && asking == nil { show("") }
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.short) { [weak self] in
      if let self, self.run === p { self.layout() }
    }
  }
  /// What the engine is told before words of which nobody knows whether they are for it, and how long ago
  /// the last thing was asked, as long as they may go on from there.
  static func inDoubt(_ since: Double) -> String { "\u{1}heard" + (since < Ear.Moment.session ? " \(Int(since))" : "") }
  private func forget() { (asks, plain, overheard, source, picture, stands, watches) = (false, false, false, "", "", false, false) }
  /// The task waits for a message of somebody else now, or goes on since one came. They have just talked with
  /// Openfall when it begins to; after that the room is not taken to be talking with it.
  func watch(_ on: Bool) {
    if on, !stands { (stands, lastExchange) = (true, now) }
    watches = on
    layout()
  }
  /// A close leaves the menu here.
  @objc func dismiss() {
    endShortcutListening()
    endTypingVoice()
    clearTypingLine()
    stopScreenRecording()
    let home = panel.isVisible ? nest : nil
    vanish(flies: true)
    stopLive()
    endSpeech()
    if run != nil { stopRun() }
    if accessPanel != nil { endSetup() }
    dropWarm()
    show("")
    stopTyping()
    layout()
    island.near(false)
    CursorOverlay.shared.shutdown(into: home.map(global))
    away = true
    tend()
    NSApp.setActivationPolicy(.accessory)
  }
  func comeBack(summoned: Bool = false) {
    guard away else { return }
    away = false
    if summoned {
      // Resume only after checking the switch, permissions and calls.
      if listening { shortcutListening = true; endShortcutListening() }
    } else if listening { tend(); rest() }
    else { listenAgain() }
    NSApp.setActivationPolicy(.regular)
    if setupOnReturn {
      setupOnReturn = false
      restoreSetup()
    } else if missingAccess { setupAccess() }
    // From the island, as soon as that is there.
    DispatchQueue.main.async { [weak self] in if let self, !self.away { self.startPointer() } }
  }
  var closeHint: String {
    "Stops everything. \(shortcut.name == "Off" ? "This menu" : shortcut.name) brings it back."
  }
  @objc func quit() {
    leaving = true
    // All of it ends now. Only the bird still has to leave.
    let home = panel.isVisible ? nest : nil
    vanish(flies: true)
    speaker.stop()
    ear?.stop()
    stopLive()
    endSpeech()
    show("")
    stopRun()
    bgCards.closeAll()
    stopAllWindowWatches()
    CursorOverlay.shared.shutdown(into: home.map(global))
    guard home != nil, !Island.still() else { NSApp.terminate(nil); return }
    DispatchQueue.main.asyncAfter(deadline: .now() + Ghost.leaves) { NSApp.terminate(nil) }
  }
  @objc func toggleMic() {
    if voiceTyping != nil { endTypingVoice(); return }
    dropCheck()
    if live != nil {
      stopLive()
      show("Live voice stopped.")
      return
    }
    if captureID != nil {
      clearShare()
      return
    }
    if run != nil {
      stopRun()
      return
    }
    if listening {
      // Until a moment ago this button stopped the task that has just ended by itself.
      if now - endedAt < 1.5 { return }
      listenOff("clicked")
      Bubble.announce("Stopped listening.")
      return
    }
    if recording {
      endSpeech()
      show("Stopped. Nothing sent.")
      return
    }
    if settingUp { finishAccess() }
    // What was written and left does not count: the field is closed.
    let written = typing ? field.stringValue : ""
    // Dictation hears words while they are spoken, so certain parts ("open chrome and …")
    // start before the sentence ends. Live voice only hears a request once it is over.
    if isLiveAgent && selection == nil && browserTarget == nil && written.isEmpty && voiceMode
      && UserDefaults.standard.bool(forKey:"openfall.liveVoice") {
      if voicePrint == nil { startLive(); return }
      show(VoicePrint.unavailable)
    }
    if voiceMode && selection == nil && written.isEmpty { prewarm() }
    let current = UUID()
    token = current
    recording = true
    field.isEditable = false
    base = field.stringValue
    let handsFree = voiceMode && selection == nil && written.isEmpty
    lastTranscript = ""
    show("")
    // The words go into the field: it opens to show them.
    if !handsFree { typing = true }
    mic.turn(handsFree ? .hears : .stop, handsFree ? "Stop listening" : "Stop dictation")
    placeholder(Self.hearing)
    SFSpeechRecognizer.requestAuthorization { status in
      DispatchQueue.main.async {
        guard self.token == current else { return }
        guard status == .authorized else {
          self.endSpeech()
          self.show("Speech Recognition is off. Allow Openfall in System Settings → Privacy & Security → Speech Recognition.")
          return
        }
        AVCaptureDevice.requestAccess(for: .audio) { granted in
          DispatchQueue.main.async {
            guard self.token == current else { return }
            guard granted else {
              self.endSpeech()
              self.show("Microphone access is off. Allow Openfall in System Settings → Privacy & Security → Microphone.")
              return
            }
            if handsFree { self.endSpeech(); self.listenOn() } else { self.listen(current) }
          }
        }
      }
    }
  }
  func listen(_ current: UUID) {
    guard let recognizer = SFSpeechRecognizer(), recognizer.supportsOnDeviceRecognition,
      recognizer.isAvailable
    else {
      endSpeech()
      show("On-device dictation is unavailable for this language.")
      return
    }
    let request = SFSpeechAudioBufferRecognitionRequest()
    request.requiresOnDeviceRecognition = true
    request.shouldReportPartialResults = true
    let node = engine.inputNode
    let format = node.outputFormat(forBus: 0)
    guard format.sampleRate > 0 && format.channelCount > 0 else {
      endSpeech()
      show("No microphone available.")
      return
    }
    audio = request
    let capture = voicePrint == nil ? nil : VoicePrintCapture(format)
    node.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
      capture?.add(buffer)
      request.append(buffer)
    }
    speech = recognizer.recognitionTask(with: request) { partial, error in
      DispatchQueue.main.async {
        guard self.token == current else { return }
        self.receiveSpeech(partial?.bestTranscription.formattedString,
                           final:partial?.isFinal == true, failed:error != nil, current:current, capture:capture)
      }
    }
    do { try engine.start() } catch {
      endSpeech()
      show("Could not start the microphone.")
      return
    }
    placeholder(Self.hearing)
    field.isEditable = false
    timer = Timer.scheduledTimer(withTimeInterval: 45, repeats: false) { [weak self] _ in
      self?.endSpeech()
      self?.show("Dictation ended.")
    }
  }
  /// Dictation into the field: the words are shown for the person to check and send.
  func receiveSpeech(_ text:String?, final:Bool, failed:Bool, current:UUID, capture:VoicePrintCapture? = nil) {
    guard recording, current == token else {return}
    if let text, !text.isEmpty { dropCheck(); lastTranscript = text }
    guard failed || final else {return}
    var unsure = false
    if final && !failed && !lastTranscript.isEmpty {
      if let voicePrint {
        let (bands, frames) = capture?.features() ?? ([Float](repeating: 0, count: 8), 0)
        let match = voicePrint.match(bands, frames)
        if match < 0 { endSpeech(); show(VoicePrint.different); return }
        unsure = match == 0
      }
      field.stringValue = (base.isEmpty ? "" : base + " ") + lastTranscript
    }
    endSpeech()
    if field.stringValue == base { show("No speech recognized. Try again."); return }
    // With the cursor in it, so that Return sends it.
    startTyping()
    if unsure { show(VoicePrint.uncertain) }
    Bubble.announce("Check the text and press Return.")
  }

  func endSpeech() {
    token = UUID()
    timer?.invalidate()
    if audio != nil {
      engine.stop()
      engine.inputNode.removeTap(onBus: 0)
      audio?.endAudio()
    }
    audio = nil
    speech?.cancel()
    speech = nil
    recording = false
    field.isEditable = true
    // It was open only for the words, and there are none.
    if field.stringValue.isEmpty, !Self.hasKeyboard(panel) { stopTyping() }
    placeholder(Self.idle)
    mic.turn(.mic, "Dictate on this Mac")
  }
}

if CommandLine.arguments == [CommandLine.arguments[0], "--mini-js"] { MiniJavaScript.serve(); exit(0) }

let app = NSApplication.shared
if CommandLine.arguments.contains(ShortcutAgent.dictate) { app.setActivationPolicy(.accessory) }
else { app.setActivationPolicy(.regular) }
#if !CHECK_UI
// A second copy must not stop work in the first one.
if let other = NSRunningApplication.runningApplications(withBundleIdentifier: ShortcutAgent.domain).first(where: {
  $0 != .current && $0.executableURL?.lastPathComponent == "OpenfallUI" && !$0.isTerminated && ($0.isFinishedLaunching || $0.processIdentifier < getpid())
}), let url = other.bundleURL {
  NSWorkspace.shared.openApplication(at: url, configuration: .init()) { _, _ in exit(0) }
  dispatchMain()
}
#endif
let composer = Composer()
composer.start()
app.delegate = composer
composer.installMenu()
#if CHECK_UI
  // Where the pointer really is changes nothing in a check, and nothing is read out.
  Composer.pointer = { .zero }
  Bubble.announce = { _ in }
  if CommandLine.arguments.contains("--check-voice") {
    setbuf(stdout, nil)
    checkVoiceTyping()
    checkSentences()
    checkMeaning()
    checkNames()
    checkAnswers()
    checkListening()
    composer.checkVoice()
    print("Voice: sentences, meaning, hours of listening and the bar passed")
    exit(0)
  }
  if let at = CommandLine.arguments.firstIndex(of: "--check-turn") {
    checkTurn(Array(CommandLine.arguments[(at + 1)...]))
    exit(0)
  }
  if CommandLine.arguments.contains("--check-save") {
    composer.finishAccess()
    composer.welcome()
    composer.nextSetup()
    precondition(composer.step == .access && composer.touring && composer.accessPanel != nil)
    print("Saved permission step")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-resume") {
    composer.checkResume()
    print("Restored permissions, 40 stable polls, revoke and regrant passed")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-away") {
    composer.panel.orderFrontRegardless()
    for _ in 0..<3 {
      composer.dismiss()
      precondition(composer.away && !composer.panel.isVisible && NSApp.activationPolicy() == .accessory)
      composer.summon()
      precondition(!composer.away && composer.panel.isVisible && NSApp.activationPolicy() == .regular)
    }
    composer.dismiss()
    _ = composer.applicationShouldHandleReopen(app, hasVisibleWindows: false)
    precondition(composer.panel.isVisible, "opening the app again brings it back too")
    let choice = composer.setupDefaults.object(forKey: "openfall.shortcut")
    let off = NSMenuItem()
    off.title = "Off"
    composer.setShortcut(off)
    precondition(composer.setupDefaults.string(forKey: "openfall.shortcut") == "Off")
    composer.setupDefaults.set(choice, forKey: "openfall.shortcut")
    for (name, keys) in SummonShortcut.choices {
      composer.shortcut.name = name
      precondition(composer.shortcut.wanted == keys, name)
    }
    composer.placeholder("Microphone off", shortcutHint: true)
    composer.shortcutScreen = composer.barScreen
    composer.hide()
    composer.togglePanel()
    precondition(composer.panel.isVisible && composer.shortcutScreen == nil && composer.line.isEmpty)
    composer.dismiss()
    composer.setupDefaults.set(Step.access.rawValue, forKey: "openfall.setup.step")
    composer.setupOnReturn = composer.unfinishedSetup
    composer.togglePanel()
    precondition(composer.step == .access && composer.settingUp && !composer.panel.isVisible)
    composer.endSetup()
    print("Closed, came back by shortcut and by opening, all shortcut choices match")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-island") {
    composer.checkIsland()
    print("Island: widths, typing, shortcut, Dock, hiding, listening and rest passed")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-bubble") {
    composer.checkBubble()
    print("Bubbles: time, size, places, replacing, closing and hiding passed")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-later") {
    composer.checkLater()
    print("Later: due, busy, reminders, too late, put away and the menu passed")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-auto") {
    composer.checkAuto()
    print("Auto mode: the window, its words, every engine, off at any time and late tasks passed")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-welcome") {
    composer.checkWelcome()
    print("Welcome: every page and back, skipping, trying, a missing permission, new AIs, auto mode and closing passed")
    exit(0)
  }
  if CommandLine.arguments.contains("--check-film") {
    try composer.checkFilm()
    exit(0)
  }
  if CommandLine.arguments.contains("--check-tour") {
    try composer.checkTour()
    exit(0)
  }
  if CommandLine.arguments.contains("--check-look") {
    try composer.checkLook()
    exit(0)
  }
  if CommandLine.arguments.contains("--check-finished") {
    composer.restoreSetup()
    precondition(composer.panel.isVisible && composer.accessPanel == nil)
    print("Finished setup stayed closed")
    exit(0)
  }
  let menu = composer.checkMenu
  composer.menuNeedsUpdate(menu)
  precondition(composer.agents.contains { $0.id == "local" && $0.available })
  print(menu.items.map { $0.title })
  print(composer.agents.filter { $0.available }.map { $0.name })
  if let browser = composer.defaultBrowser(), composer.agent != "agy" {
    precondition(menu.items.compactMap { $0.submenu }.flatMap { $0.items }.contains { $0.title.hasPrefix("Current") })
    print("Available browser target",browser.localizedName ?? "unknown")
  } else {print("No single running default browser")}

  precondition(menu.items.contains { $0.title == "Permissions" && $0.submenu?.items.count == 6 })
  precondition(menu.items.contains { $0.title.hasPrefix("Target") })
  precondition(["Show Openfall", "Close Openfall", "Quit Openfall"].allSatisfy { title in menu.items.contains { $0.title == title } })
  precondition(NSApp.activationPolicy() == .regular)
  composer.finishAccess()
  let help = PermissionDrag(key:"Accessibility") {}
  func renderDrag(_ file:String) throws {
    let view = help.panel.contentView!
    view.layoutSubtreeIfNeeded()
    let shot = view.bitmapImageRepForCachingDisplay(in:view.bounds)!
    view.cacheDisplay(in:view.bounds,to:shot)
    try shot.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:"build/"+file+".png"))
  }
  precondition(!help.source.isHidden)
  try renderDrag("before-drop")
  help.source.onDrop?()
  try renderDrag("after-drop")
  precondition(help.source.hitTest(NSPoint(x:20,y:20)) == nil)
  precondition(help.source.isHidden)
  let screen = NSRect(x:0,y:0,width:1440,height:900)
  for y in [0,180,350] {
    let origin = PermissionDrag.position(NSRect(x:60,y:y,width:700,height:550),visible:screen,size:help.panel.frame.size)
    precondition(screen.contains(NSRect(origin:origin,size:help.panel.frame.size)))
  }
  if Bundle.main.bundleURL.pathExtension == "app" {
    precondition(help.source.dragURL == Bundle.main.bundleURL as NSURL)
  }
  let view = composer.panel.contentView!

  let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
  view.cacheDisplay(in: view.bounds, to: rep)
  try rep.representation(using: .png, properties: [:])!.write(
    to: URL(fileURLWithPath: "build/composer.png"))
  precondition(composer.panel.styleMask.contains(.nonactivatingPanel))
  precondition(composer.field.isEditable && composer.mic.image != nil)
  precondition(!composer.recording && composer.run == nil)
  composer.field.stringValue = "Test input"
  composer.show("Result")
  precondition(composer.notice.isUp && composer.panel.frame.height == 36)
  composer.show("")
  precondition(!composer.notice.isUp)
#else
  app.run()
#endif

/// Splits a child's stderr into progress lines and the rest (kept for error messages).
final class StderrLines: @unchecked Sendable {
  private let lock = NSLock()
  private(set) var missedMark = false, received = false
  var taskID = ""
  var draw: (String) -> Bool = { CursorOverlay.shared.draw($0) }
  private var pending = Data()
  private var rest = Data()
  private var plan: PartsPlan?
  func takePlan() -> PartsPlan? { lock.lock(); defer { lock.unlock() }; return plan }
  private var edit: String?
  private var done = false
  private var waiters: [CheckedContinuation<Data, Never>] = []
  func takeEdit() -> String? { lock.lock(); defer { lock.unlock() }; defer { edit = nil }; return edit }
  func add(_ chunk: Data) -> [String] {
    lock.lock(); defer { lock.unlock() }
    pending.append(chunk)
    var statuses: [String] = []
    while let nl = pending.firstIndex(of: 10) {
      let line = pending[pending.startIndex..<nl]
      pending.removeSubrange(pending.startIndex...nl)
      if line.first == 1, let text = String(data: line.dropFirst(), encoding: .utf8), text.hasPrefix("status ") {
        statuses.append(String(text.dropFirst(7)))
      } else if line.first == 1, let text = String(data: line.dropFirst(), encoding: .utf8), text.hasPrefix("overlay ") {
        let json = String(text.dropFirst(8))
        if json.contains(#""ev":"draw""#) {
          lock.unlock()
          let marked = draw(json)
          lock.lock()
          missedMark = !marked
        }
        else {
          if json.contains(#""ev":"aim""#) || json.contains(#""ev":"click""#) || json.contains(#""ev":"at""#) || json.contains(#""ev":"step""#) {
            statuses.append("\u{1}acted")
          }
          CursorOverlay.shared.send(json, task: taskID)
        }
      } else if line.first == 1, let text = String(data: line.dropFirst(), encoding: .utf8) {
        if text.hasPrefix("parts ") { plan = try? JSONDecoder().decode(PartsPlan.self, from: Data(text.dropFirst(6).utf8)) }
        else if text == "received" { received = true }
        else if text.hasPrefix("edit ") { edit = String(text.dropFirst(5)) }
        else { statuses.append("\u{1}" + text) }
      } else {
        rest.append(line); rest.append(10)
      }
    }
    return statuses
  }
  func finish() {
    lock.lock()
    if pending.first != 1 { rest.append(pending) }
    pending.removeAll(); done = true
    let w = waiters; waiters.removeAll(); let r = rest
    lock.unlock()
    w.forEach { $0.resume(returning: r) }
  }
  func wait() async -> Data {
    await withCheckedContinuation { c in
      lock.lock()
      if done { let r = rest; lock.unlock(); c.resume(returning: r) } else { waiters.append(c); lock.unlock() }
    }
  }
}
