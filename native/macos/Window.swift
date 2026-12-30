import AppKit
import AVFoundation
import Charts
import ServiceManagement
import SwiftUI

/// The window of Openfall: what it did lately, and every setting. The menu keeps only what is needed at once.
/// Nothing is kept here: each page shows what the bar and the engine hold, and every switch calls the bar.
final class Board: ObservableObject {
  enum Page: String, CaseIterable, Identifiable {
    case activity = "Activity", agent = "Agent", voice = "Voice", look = "Shortcut and look"
    case tasks = "Tasks", memory = "Memory", tools = "Connections", system = "Permissions and updates"
    var id: String { rawValue }
    var symbol: String {
      switch self {
      case .activity: "chart.bar"
      case .agent: "person.crop.circle"
      case .voice: "waveform"
      case .look: "keyboard"
      case .tasks: "checklist"
      case .memory: "brain"
      case .tools: "puzzlepiece.extension"
      case .system: "lock.shield"
      }
    }
  }
  /// One task of the log, as the engine tells it.
  struct Done: Decodable, Identifiable, Equatable {
    let id, day, time, how, agent, asked, end, said: String
    let seconds: Double?
    var well: Bool { end == "done" }
    var word: String {
      switch end {
      case "done": "Done"
      case "not done": "Not done"
      case "stopped": "Stopped"
      case "left out": "Left out"
      default: "No end noted"
      }
    }
  }
  struct Cost: Decodable, Equatable { let day: String, requests: Int, usd: Double, tokens: Int, unknown: Bool }
  private struct Told: Decodable { let tasks: [Done], days: [Cost] }

  let bar: Composer
  @Published var page = Page.activity
  @Published var tasks: [Done] = []
  @Published var days: [Cost] = []
  @Published var facts: [String] = []
  @Published var phrases: [String] = []
  @Published var wishes = ""
  @Published var loaded = false
  /// What was just switched, until the engine has said how it stands.
  @Published var hoped: [String: Bool] = [:]
  private(set) var savedWishes = ""
  private var clock: Timer?, wasBusy = false, loading = false
  init(_ bar: Composer) { self.bar = bar }

  func changed() { hoped = [:] }
  /// The bar changes by itself too: by voice, by a task that ends. While the window is seen it looks once a second.
  func watch(_ on: Bool) {
    clock?.invalidate()
    clock = on ? Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.look() } : nil
  }
  private func look() {
    let busy = bar.run != nil
    if wasBusy && !busy { load() }
    wasBusy = busy
    objectWillChange.send()
  }
  func load() {
    guard !loading else { return }
    loading = true
    DispatchQueue.global(qos: .userInitiated).async { [self] in
      let told = try? JSONDecoder().decode(Told.self, from: Data(bar.engine(["--overview"]).utf8))
      let facts = (try? JSONDecoder().decode([String].self, from: Data(bar.engine(["memory", "facts"]).utf8))) ?? []
      let list = (try? JSONSerialization.jsonObject(with: Data(bar.engine(["memory", "shortcuts"]).utf8))) as? [[String: Any]] ?? []
      let wishes = bar.engine(["instructions", "show"])
      DispatchQueue.main.async { [self] in
        loading = false
        take(told?.tasks ?? [], told?.days ?? [], facts, list.compactMap { $0["phrase"] as? String }, wishes)
      }
    }
  }
  func take(_ tasks: [Done], _ days: [Cost], _ facts: [String], _ phrases: [String], _ wishes: String) {
    (self.tasks, self.days, self.facts, self.phrases) = (tasks, days, facts, phrases)
    // What is being written is never overwritten.
    if self.wishes == savedWishes { self.wishes = wishes }
    savedWishes = wishes
    loaded = true
  }

  /// Do what the menu did for this row.
  func press(_ action: Selector, _ value: String? = nil, title: String = "", on: Bool = false) {
    let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
    item.representedObject = value
    item.state = on ? .on : .off
    _ = bar.perform(action, with: item)
    objectWillChange.send()
  }
  func tell(_ arguments: [String], input: String? = nil) {
    DispatchQueue.global(qos: .userInitiated).async { [self] in
      bar.engine(arguments, input: input)
      DispatchQueue.main.async { [self] in
        if bar.listening { bar.refreshVoiceShortcuts() }
        bar.refreshMenuState()
        load()
      }
    }
  }
  static func clipped(_ text: String) -> String { String(text.trimmingCharacters(in: .whitespacesAndNewlines).prefix(1500)) }
  func saveWishes() {
    let text = Self.clipped(wishes)
    (wishes, savedWishes) = (text, text)
    tell(["instructions", "set"], input: text)
  }
  /// A task needs the app the person was in, not this window.
  func start(_ action: Selector, _ value: String) {
    bar.stepAside()
    press(action, value)
  }

  // What the pages ask for.
  var state: [String: Any] { bar.menuState ?? [:] }
  var busy: Bool { bar.run != nil || bar.captureID != nil || bar.recording || bar.dragHelp != nil || bar.settingUp }
  var remembers: Bool { state["memory"] as? Bool ?? true }

  // MARK: Numbers of the last two weeks

  static let dayFormat: DateFormatter = {
    let f = DateFormatter()
    (f.locale, f.dateFormat) = (Locale(identifier: "en_US_POSIX"), "yyyy-MM-dd")
    return f
  }()
  struct Column: Identifiable, Equatable {
    let day: Date, done: Int, rest: Int
    var id: Date { day }
  }
  var columns: [Column] {
    let of = Dictionary(grouping: tasks, by: \.day)
    return days.compactMap { d in
      guard let day = Self.dayFormat.date(from: d.day) else { return nil }
      let all = of[d.day] ?? [], well = all.filter(\.well).count
      return Column(day: day, done: well, rest: all.count - well)
    }
  }
  /// Half of the finished tasks were faster than this.
  static func usual(_ tasks: [Done]) -> Double? {
    let all = tasks.filter(\.well).compactMap(\.seconds).sorted()
    guard !all.isEmpty else { return nil }
    return all.count % 2 == 1 ? all[all.count / 2] : (all[all.count / 2 - 1] + all[all.count / 2]) / 2
  }
  static func span(_ seconds: Double) -> String {
    if seconds < 9.95 { return String(format: "%.1f s", seconds) }
    let s = Int(seconds.rounded())
    return s < 60 ? "\(s) s" : s < 3600 ? "\(s / 60) min \(s % 60) s" : "\(s / 3600) h \(s % 3600 / 60) min"
  }
  static func money(_ usd: Double, unknown: Bool) -> String {
    let text = usd > 0 && usd < 0.01 ? "under $0.01" : String(format: "$%.2f", usd)
    return unknown ? "at least " + text : text
  }
}

// MARK: - The window

final class BoardWindow: NSWindow {
  /// There is no menu bar of our own, so the usual keys are answered here.
  override func performKeyEquivalent(with event: NSEvent) -> Bool {
    if super.performKeyEquivalent(with: event) { return true }
    let flags = event.modifierFlags.intersection([.command, .shift, .option, .control])
    let key = event.charactersIgnoringModifiers?.lowercased() ?? ""
    if flags == [.command, .shift], key == "z" { return NSApp.sendAction(Selector(("redo:")), to: nil, from: self) }
    guard flags == .command else { return false }
    switch key {
    case "w": performClose(nil); return true
    case "m": miniaturize(nil); return true
    case "c": return NSApp.sendAction(#selector(NSText.copy(_:)), to: nil, from: self)
    case "v": return NSApp.sendAction(#selector(NSText.paste(_:)), to: nil, from: self)
    case "x": return NSApp.sendAction(#selector(NSText.cut(_:)), to: nil, from: self)
    case "a": return NSApp.sendAction(#selector(NSResponder.selectAll(_:)), to: nil, from: self)
    case "z": return NSApp.sendAction(Selector(("undo:")), to: nil, from: self)
    default: return false
    }
  }
}

extension Composer {
  /// The representedObject may name the page to open.
  @objc func openWindow(_ item: NSMenuItem) { openBoard((item.representedObject as? String).flatMap(Board.Page.init) ?? board?.page ?? .activity) }
  func openBoard(_ page: Board.Page) {
    let board = self.board ?? Board(self)
    self.board = board
    board.page = page
    if boardWindow == nil {
      let window = BoardWindow(contentRect: NSRect(x: 0, y: 0, width: 820, height: 600), styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
      window.title = "Openfall"
      window.isReleasedWhenClosed = false
      window.contentViewController = NSHostingController(rootView: BoardView(board: board))
      window.setContentSize(NSSize(width: 820, height: 600))
      window.contentMinSize = NSSize(width: 680, height: 440)
      window.delegate = self
      window.center()
      window.setFrameAutosaveName("openfall.window")
      boardWindow = window
    }
    board.watch(true)
    board.load()
    refreshMenuState()
    #if !CHECK_UI
    NSApp.activate(ignoringOtherApps: true)
    #endif
    boardWindow?.makeKeyAndOrderFront(nil)
  }
  func windowWillClose(_ notification: Notification) {
    guard notification.object as? NSWindow === boardWindow, boardWindow != nil else { return }
    board?.watch(false)
    giveFront()
  }
  func windowDidBecomeKey(_ notification: Notification) {
    if notification.object as? NSWindow === boardWindow, boardWindow != nil { board?.load() }
  }
  /// The app the person was in comes to the front again; the window stays open behind it.
  func stepAside() { if boardWindow?.isVisible == true { giveFront() } }
  private func giveFront() {
    guard NSApp.isActive, accessPanel == nil, let before, !before.isTerminated else { return }
    NSApp.yieldActivation(to: before)
    before.activate(from: .current)
  }

  private static let windowWords: Set<String> = ["settings", "setting", "preferences", "options", "activity", "history", "dashboard", "window"]
  /// "Open Openfall settings", "show my Openfall activity": the page that is meant, when the sentence says nothing else.
  static func boardWish(_ said: String) -> Board.Page? {
    let polite: Set<String> = ["please", "now", "the", "me", "hey", "hi", "ok", "okay", "can", "could", "you", "open", "show", "your", "my", "openfall", "openfall's", "of", "in", "and", "to", "go"]
    let words = Ear.words(said.replacingOccurrences(of: "’", with: "'"))
    // Settings of what? Only Openfall's own open this window.
    guard words.count <= 10, words.contains(where: { ["openfall", "openfall's"].contains($0) }), words.contains(where: { ["open", "show", "go"].contains($0) }) else { return nil }
    let rest = words.filter { !polite.contains($0) }
    guard !rest.isEmpty, rest.allSatisfy(windowWords.contains) else { return nil }
    return rest.contains(where: ["settings", "setting", "preferences", "options"].contains) ? .agent : .activity
  }
}

// MARK: - Pages

struct BoardView: View {
  @ObservedObject var board: Board
  var body: some View {
    NavigationSplitView {
      List(Board.Page.allCases, selection: Binding(get: { board.page }, set: { if let page = $0 { board.page = page } })) { page in
        Label(page.rawValue, systemImage: page.symbol).tag(page)
      }
      .navigationSplitViewColumnWidth(min: 200, ideal: 214, max: 260)
    } detail: {
      BoardDetail(board: board).navigationTitle(board.page.rawValue)
    }
  }
}

struct BoardDetail: View {
  @ObservedObject var board: Board
  var body: some View {
    switch board.page {
    case .activity: ActivityPage(board: board)
    case .agent: AgentPage(board: board)
    case .voice: VoicePage(board: board)
    case .look: LookPage(board: board)
    case .tasks: TasksPage(board: board)
    case .memory: MemoryPage(board: board)
    case .tools: ToolsPage(board: board)
    case .system: SystemPage(board: board)
    }
  }
}

/// A switch with one line on what it does.
private struct Switch: View {
  @ObservedObject var board: Board
  let title: String, about: String, on: Bool
  /// The engine keeps it, so its answer takes a moment.
  var slow = false
  let flip: () -> Void
  var body: some View {
    Toggle(isOn: Binding(get: { board.hoped[title] ?? on }, set: { want in
      guard want != (board.hoped[title] ?? on) else { return }
      if slow { board.hoped[title] = want }
      flip()
    })) { Words(title, about) }
  }
}
private struct Words: View {
  let title: String, about: String
  init(_ title: String, _ about: String) { (self.title, self.about) = (title, about) }
  var body: some View {
    VStack(alignment: .leading, spacing: 2) {
      Text(title)
      if !about.isEmpty { Text(about).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
    }
  }
}
/// Something that does not work, and what helps.
private struct Trouble: View {
  let text: String
  var body: some View { Label { Text(text).fixedSize(horizontal: false, vertical: true) } icon: { Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange) } }
}

struct ActivityPage: View {
  @ObservedObject var board: Board
  @State private var over: Date?
  @State private var asksClear = false
  @State private var open: String?
  @State private var steps = ""
  private static let done = Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? NSColor(srgbRed: 0.36, green: 0.62, blue: 0.98, alpha: 1) : NSColor(srgbRed: 0.16, green: 0.47, blue: 0.84, alpha: 1) })
  private static let rest = Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? NSColor(white: 0.45, alpha: 1) : NSColor(white: 0.70, alpha: 1) })

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 24) {
        if !board.loaded {
          Text("Reading the log…").foregroundStyle(.secondary)
        } else if !board.remembers {
          empty("The log is off", "It is off while Openfall remembers nothing between tasks. Turn that on under Memory.")
        } else if board.tasks.isEmpty {
          empty("Nothing yet", "What you ask Openfall shows up here: how it ended, how long it took and what it cost.")
        } else {
          figures
          chart
          list
        }
      }
      .padding(24)
      .frame(maxWidth: 760, alignment: .leading)
      .frame(maxWidth: .infinity)
    }
    .confirmationDialog("Clear the log?", isPresented: $asksClear) {
      Button("Clear", role: .destructive) { (open, steps) = (nil, ""); board.tell(["log", "clear"]) }
    } message: { Text("Everything Openfall wrote down about your last tasks is deleted. What it remembers stays.") }
  }

  private func empty(_ title: String, _ about: String) -> some View {
    ContentUnavailableView(title, systemImage: "chart.bar", description: Text(about)).frame(maxWidth: .infinity, minHeight: 320)
  }
  private var figures: some View {
    let well = board.tasks.filter(\.well).count, spent = board.days.reduce(0) { $0 + $1.usd }
    return HStack(alignment: .top, spacing: 40) {
      figure("\(well) of \(board.tasks.count)", "tasks finished")
      if let usual = Board.usual(board.tasks) { figure(Board.span(usual), "usual time") }
      figure(Board.money(spent, unknown: board.days.contains(where: \.unknown)), "spent with API keys")
      Spacer(minLength: 0)
    }
  }
  private func figure(_ value: String, _ name: String) -> some View {
    VStack(alignment: .leading, spacing: 2) {
      Text(value).font(.title.weight(.semibold)).lineLimit(1)
      Text(name).foregroundStyle(.secondary)
    }.accessibilityElement(children: .combine)
  }

  private var chart: some View {
    let columns = board.columns, most = max(columns.map { $0.done + $0.rest }.max() ?? 0, 4)
    return VStack(alignment: .leading, spacing: 10) {
      HStack(spacing: 14) {
        Text(caption(columns)).contentTransition(.identity)
        Spacer()
        key("Finished", Self.done)
        key("Not finished", Self.rest)
      }.font(.callout).foregroundStyle(.secondary)
      Chart(columns) { c in column(c, gap: Double(most) * 0.015) }
      .chartYScale(domain: 0...most)
      .chartYAxis { AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { AxisGridLine(stroke: StrokeStyle(lineWidth: 0.5)); AxisValueLabel() } }
      .chartXAxis { AxisMarks(values: .stride(by: .day, count: 2)) { AxisValueLabel(format: .dateTime.day().month(.abbreviated), centered: true) } }
      .chartOverlay { chart in
        GeometryReader { place in
          Rectangle().fill(.clear).contentShape(Rectangle()).onContinuousHover { phase in
            guard case .active(let at) = phase, let plot = chart.plotFrame, let day: Date = chart.value(atX: at.x - place[plot].origin.x) else { over = nil; return }
            over = Calendar.current.startOfDay(for: day)
          }
        }
      }
      .frame(height: 150)
      .accessibilityLabel("Tasks of the last \(columns.count) days")
    }
  }
  /// Each column stands on the line, with a gap between its two parts.
  @ChartContentBuilder private func column(_ c: Board.Column, gap: Double) -> some ChartContent {
    let done = Double(c.done), from = c.done > 0 ? done + gap : 0
    if c.done > 0 {
      BarMark(x: .value("Day", c.day, unit: .day), yStart: .value("From", 0.0), yEnd: .value("Finished", done), width: .fixed(18)).foregroundStyle(Self.done).cornerRadius(3)
    }
    if c.rest > 0 {
      BarMark(x: .value("Day", c.day, unit: .day), yStart: .value("From", from), yEnd: .value("All", Double(c.done + c.rest)), width: .fixed(18)).foregroundStyle(Self.rest).cornerRadius(3)
    }
  }
  private func caption(_ columns: [Board.Column]) -> String {
    guard let over, let c = columns.first(where: { $0.day == over }) else { return "Tasks in the last \(columns.count) days" }
    let cost = board.days.first { $0.day == Board.dayFormat.string(from: over) }
    let all = c.done + c.rest, day = over.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated))
    let money = cost.map { $0.usd > 0 ? ", " + Board.money($0.usd, unknown: $0.unknown) : "" } ?? ""
    return all == 0 ? day + ": no tasks" + money : "\(day): \(c.done) of \(all) finished" + money
  }
  private func key(_ name: String, _ colour: Color) -> some View {
    HStack(spacing: 5) { RoundedRectangle(cornerRadius: 2).fill(colour).frame(width: 9, height: 9); Text(name) }
  }

  private var list: some View {
    LazyVStack(alignment: .leading, spacing: 0) {
      HStack {
        Text("Lately").font(.headline)
        Spacer()
        Button("Clear…") { asksClear = true }.disabled(board.busy)
      }.padding(.bottom, 6)
      ForEach(board.tasks) { task in
        Divider()
        row(task)
      }
      Text("Kept on this Mac for 14 days, at most 100 tasks.").font(.callout).foregroundStyle(.secondary).padding(.top, 14)
    }
  }
  private func row(_ task: Board.Done) -> some View {
    VStack(alignment: .leading, spacing: 8) {
      Button { show(task) } label: {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
          Image(systemName: task.well ? "checkmark.circle.fill" : task.end == "not done" ? "exclamationmark.circle" : "minus.circle")
            .foregroundStyle(task.well ? AnyShapeStyle(.green) : AnyShapeStyle(.secondary)).accessibilityHidden(true)
          VStack(alignment: .leading, spacing: 2) {
            Text(task.asked.isEmpty ? "A task" : task.asked).lineLimit(open == task.id ? nil : 1)
            if !task.said.isEmpty, open == task.id || !task.well { Text(task.said).font(.callout).foregroundStyle(.secondary).lineLimit(open == task.id ? nil : 1) }
          }
          Spacer(minLength: 12)
          Text(when(task)).foregroundStyle(.secondary).monospacedDigit().layoutPriority(1)
          Text(task.seconds.map(Board.span) ?? "").foregroundStyle(.secondary).monospacedDigit().frame(width: 84, alignment: .trailing)
        }.contentShape(Rectangle())
      }
      .buttonStyle(.plain)
      .accessibilityLabel("\(task.asked), \(task.word), \(when(task))")
      .accessibilityHint("Shows each step")
      if open == task.id {
        VStack(alignment: .leading, spacing: 8) {
          Text(steps.isEmpty ? "Reading…" : steps).font(.system(size: 11, design: .monospaced)).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
          Button("Copy") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(steps, forType: .string) }.disabled(steps.isEmpty)
        }.padding(12).background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 8)).padding(.leading, 26)
      }
    }.padding(.vertical, 9)
  }
  private func when(_ task: Board.Done) -> String {
    guard let day = Board.dayFormat.date(from: task.day) else { return task.time }
    return (Calendar.current.isDateInToday(day) ? "Today" : Calendar.current.isDateInYesterday(day) ? "Yesterday" : day.formatted(.dateTime.day().month(.abbreviated))) + " " + task.time
  }
  private func show(_ task: Board.Done) {
    if open == task.id { open = nil; return }
    (open, steps) = (task.id, "")
    DispatchQueue.global(qos: .userInitiated).async {
      let text = board.bar.engine(["--overview", task.id])
      DispatchQueue.main.async { if open == task.id { steps = text.isEmpty ? "This one is no longer in the log." : text } }
    }
  }
}

struct AgentPage: View {
  @ObservedObject var board: Board
  private var bar: Composer { board.bar }
  private func has(_ id: String) -> Bool { bar.agents.contains { $0.id == id && $0.available } }
  private func knows(_ id: String) -> Bool { bar.agents.contains { $0.id == id } }
  var body: some View {
    let locked = board.busy || bar.selection != nil
    Form {
      Section {
        Picker(selection: Binding(get: { bar.autoAgent ? "auto" : bar.agent }, set: { $0 == "auto" ? board.press(#selector(Composer.chooseAuto)) : board.press(#selector(Composer.chooseAgent(_:)), $0) })) {
          Text("Auto").tag("auto")
          Divider()
          ForEach(bar.agents.filter(\.available), id: \.id) { Text($0.name).tag($0.id) }
          // One that was chosen and is gone still has to show.
          if !bar.autoAgent, !has(bar.agent) { Text(bar.currentAgent?.name ?? bar.agent).tag(bar.agent) }
        } label: { Words("Agent", bar.autoAgent ? "Auto takes the fastest one you have: \(bar.currentAgent?.name ?? "none yet")." : bar.currentAgent?.hint ?? "") }
        if let choices = bar.currentAgent?.models, !choices.isEmpty {
          Picker("Model", selection: Binding(get: { bar.model }, set: { board.press(#selector(Composer.chooseModel(_:)), $0) })) {
            ForEach((bar.agent == "ollama" ? [] : [""]) + choices, id: \.self) { Text(bar.modelName($0)).tag($0) }
          }
        }
      }.disabled(locked)
      Section("Add another") {
        LabeledContent("API key" + (knows("openfall") ? " or licence" : "")) { Button("Add…") { board.press(#selector(Composer.addKey)) } }
        if knows("chatgpt") {
          LabeledContent("ChatGPT") {
            if has("chatgpt") {
              Button("Usage…") { board.press(#selector(Composer.openUsage)) }
              Button("Sign out") { board.press(#selector(Composer.signOutOfChatGPT)) }
            } else { Button("Sign in…") { board.press(#selector(Composer.signInFrom(_:)), "chatgpt") } }
          }
        }
        ForEach([("openrouter", "OpenRouter"), ("claude", "Claude Code"), ("codex", "Codex")], id: \.0) { id, name in
          LabeledContent(name) {
            if has(id) { Text("Ready").foregroundStyle(.secondary) }
            Button(has(id) ? "Sign in again…" : "Sign in…") { board.press(#selector(Composer.signInFrom(_:)), id) }
          }
        }
        LabeledContent { Button("Set up…") { board.press(#selector(Composer.localSetup)) }.disabled(locked || bar.setupProgress != nil) } label: { Words("Model on this Mac", bar.setupProgress ?? "Free and private, but slower") }
        LabeledContent("Something new installed or started?") { Button("Look again") { board.press(#selector(Composer.refreshAgents)) } }
      }
      Section("Cost") {
        LabeledContent { Button("Daily limit…") { board.press(#selector(Composer.setSpendingLimit)) } } label: { Words("API keys today", board.state["spending"] as? String ?? "") }
        if has("openfall") { LabeledContent("Your plan") { Button("Open…") { board.press(#selector(Composer.openPlan)) } } }
      }
      Section("What it works on") {
        Picker("Next request", selection: Binding(get: { bar.browserTarget != nil ? "page" : bar.selection != nil ? "share" : "" }, set: { want in
          if want.isEmpty { board.press(#selector(Composer.resetTarget)) } else if want == "page", bar.browserTarget == nil { board.press(#selector(Composer.toggleBrowser)) }
        })) {
          Text("The app you’re using").tag("")
          if bar.agent != "agy", let browser = bar.defaultBrowser() { Text("The page in \(browser.localizedName ?? "your browser"), once").tag("page") }
          if bar.selection != nil { Text("The shared picture").tag("share") }
        }.disabled(board.busy)
        if bar.agent == "codex" { LabeledContent("Share one window or display") { Button("Choose…") { board.press(#selector(Composer.chooseShare)) }.disabled(board.busy || bar.browserTarget != nil) } }
        LabeledContent { Button("Show…") { bar.stepAside(); board.press(#selector(Composer.preview)) }.disabled(board.busy) } label: { Words("What the agent sees", "Nothing is sent anywhere for this") }
        Switch(board: board, title: "Check uncertain actions with AI", about: "A second look when a click may have missed", on: bar.checksEnabled) { board.press(#selector(Composer.toggleChecks)) }
      }
    }.formStyle(.grouped)
  }
}

struct VoicePage: View {
  @ObservedObject var board: Board
  private var bar: Composer { board.bar }
  var body: some View {
    Form {
      Section {
        Switch(board: board, title: "Keep listening", about: "Talk on after a request. Say “stop listening” to end. Speech becomes text on this Mac.", on: bar.voiceMode) { board.press(#selector(Composer.toggleVoiceMode)) }.disabled(board.busy || bar.selection != nil)
        Switch(board: board, title: "Shortcut opens the microphone", about: "Speak right after you press \(bar.shortcut.name == "Off" ? "the shortcut" : bar.shortcut.name)", on: bar.shortcutMic) { board.press(#selector(Composer.toggleShortcutMic)) }
        LabeledContent {
          if bar.voiceEnrollment != nil { Button("Cancel") { board.press(#selector(Composer.cancelVoicePrint)) } }
          else if bar.voicePrint != nil { Button("Remove") { board.press(#selector(Composer.removeVoicePrint)) } }
          else { Button("Set up…") { board.press(#selector(Composer.setupVoicePrint)) } }
        } label: { Words("Only my voice", bar.voiceEnrollment != nil ? "Listening to you now…" : bar.voicePrint != nil ? "On. Other voices are ignored." : "Off. Your voice print would stay on this Mac.") }.disabled(board.busy)
      }
      Section("Type by voice") {
        Switch(board: board, title: "Type by voice", about: "Hold \(SummonShortcut.typing) in any text field and speak", on: bar.shortcut.dictation) { board.press(#selector(Composer.toggleTypingKey)) }
        if bar.shortcut.dictation, let problem = bar.typingKeyProblem { Trouble(text: problem) }
        Switch(board: board, title: "Tidy up long dictation", about: "Over 40 words, the chosen model adds the punctuation", on: bar.setupDefaults.bool(forKey: "openfall.typing.tidy")) { board.press(#selector(Composer.toggleTidy)) }
      }
    }.formStyle(.grouped)
  }
}

struct LookPage: View {
  @ObservedObject var board: Board
  private var bar: Composer { board.bar }
  var body: some View {
    Form {
      Section("Shortcut") {
        Picker("Open Openfall with", selection: Binding(get: { bar.shortcut.name }, set: { board.press(#selector(Composer.setShortcut(_:)), title: $0) })) {
          ForEach(SummonShortcut.choices, id: \.0) { Text($0.0).tag($0.0) }
        }
        if bar.shortcut.failed { Trouble(text: bar.shortcut.warning) }
        Switch(board: board, title: "Works after quitting", about: "The shortcut starts Openfall again", on: bar.afterQuit) { board.press(#selector(Composer.toggleAfterQuit)) }
        if bar.afterQuit, bar.shortcutService.status == .requiresApproval { Trouble(text: "macOS has paused this. Allow Openfall in System Settings → General → Login Items.") }
        else if let problem = bar.agentProblem { Trouble(text: problem) }
        Switch(board: board, title: "Open at login", about: "Starts out of sight, so the shortcut works right away", on: SMAppService.mainApp.status == .enabled) { board.press(#selector(Composer.toggleLogin)) }
      }
      Section("Cursor and drawings") {
        LabeledContent("Colour") {
          HStack(spacing: 8) {
            ForEach(Composer.lookColors, id: \.id) { c in
              Button { board.press(#selector(Composer.pickLookColor(_:)), c.id) } label: {
                Circle().fill(Color(red: c.rgb.0, green: c.rgb.1, blue: c.rgb.2)).frame(width: 18, height: 18)
                  .overlay { if bar.lookColor == c.id { Circle().strokeBorder(.primary, lineWidth: 2).padding(-4) } }.padding(4).contentShape(Circle())
              }.buttonStyle(.plain).help(c.title).accessibilityLabel(c.title).accessibilityAddTraits(bar.lookColor == c.id ? .isSelected : [])
            }
          }
        }
        Picker("Words on screen", selection: Binding(get: { bar.lookSize }, set: { board.press(#selector(Composer.pickLookSize(_:)), $0) })) { ForEach(Composer.lookSizes, id: \.id) { Text($0.title).tag($0.id) } }.pickerStyle(.segmented)
        Picker("Cursor speed", selection: Binding(get: { bar.lookSpeed }, set: { board.press(#selector(Composer.pickLookSpeed(_:)), $0) })) { ForEach(Composer.lookSpeeds, id: \.id) { Text($0.title).tag($0.id) } }.pickerStyle(.segmented)
      }
      let screens = NSScreen.screens.compactMap { s in bar.displayID(s).map { ($0, s.localizedName) } }
      if screens.count > 1 {
        Section { Picker("Show the bar on", selection: Binding(get: { bar.barScreen.flatMap(bar.displayID) ?? "" }, set: { board.press(#selector(Composer.chooseMonitor(_:)), $0) })) { ForEach(screens, id: \.0) { Text($0.1).tag($0.0) } } }
      }
    }.formStyle(.grouped)
  }
}

struct TasksPage: View {
  @ObservedObject var board: Board
  @State private var forgets: String?
  private var bar: Composer { board.bar }
  var body: some View {
    let routines = (board.state["routines"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }
    let flows = (board.state["workflows"] as? [[String: Any]] ?? []).compactMap { f in (f["name"] as? String).map { ($0, f["params"] as? [String] ?? []) } }
    let able = bar.warmable.contains(bar.agent), mode = board.state["mode"] as? String ?? "run"
    Form {
      Section {
        Switch(board: board, title: "Auto mode", about: able ? "Asks nothing, not even before it orders, pays or deletes what you asked for" : "Not with this agent: it asks as ever", on: bar.auto) { board.press(#selector(Composer.toggleAuto)) }.disabled(!able)
        Picker(selection: Binding(get: { mode }, set: { board.press(#selector(Composer.setRunMode(_:)), $0) })) {
          Text("Does it").tag("run")
          Text("Only says what it would do").tag("preview")
          Text("Shows me how").tag("guide")
        } label: { Text("On a request, Openfall") }
      }
      Section("Later") {
        Switch(board: board, title: "Automatic tasks", about: "At a time, or when a file or message comes in. Try “every Monday at 9, open my report”.", on: bar.automatic) { board.press(#selector(Composer.toggleAutomatic)) }.disabled(!bar.automatic && !able)
        ForEach(bar.clockEnabled ? bar.laterRows ?? [] : [], id: \.id) { due in
          LabeledContent { Button("Cancel") { board.press(#selector(Composer.cancelLater(_:)), String(due.id)) } } label: { Words(due.text, due.when) }
        }
      }
      Section("Shown once, done again") {
        Switch(board: board, title: "Learn by watching", about: "Say “watch me”, do it once, then ask for it by name", on: bar.learnByWatching) { board.press(#selector(Composer.toggleLearnByWatching)) }
        if bar.learnByWatching {
          LabeledContent(bar.watchRecorder != nil ? "Watching you now" : "New routine") {
            if bar.watchRecorder != nil { Button("Stop") { board.press(#selector(Composer.stopWatching)) } } else { Button("Start") { bar.stepAside(); board.press(#selector(Composer.startWatching)) } }
          }
          ForEach(routines, id: \.self) { name in
            LabeledContent(name) {
              Button("Run") { board.start(#selector(Composer.runRoutineFromMenu(_:)), name) }
              Button("Rename…") { board.press(#selector(Composer.renameRoutineFromMenu(_:)), name) }
              Button("Delete…") { board.press(#selector(Composer.deleteRoutineFromMenu(_:)), name) }
            }
          }
        }
      }
      Section("Saved workflows") {
        ForEach(flows, id: \.0) { name, params in
          LabeledContent {
            Button(params.isEmpty ? "Run" : "Run…") { board.start(#selector(Composer.runWorkflowFromMenu(_:)), ([name] + params).joined(separator: "\n")) }
            Button("Forget…") { forgets = name }
          } label: { Words(name, params.isEmpty ? "" : "Asks for " + params.joined(separator: ", ")) }
        }
        LabeledContent(flows.isEmpty ? "A request you make often, under a name" : "Another one") { Button("Save…") { board.press(#selector(Composer.saveWorkflowFromMenu)) } }
      }
    }.formStyle(.grouped)
    .confirmationDialog("Forget “\(forgets ?? "")”?", isPresented: Binding(get: { forgets != nil }, set: { if !$0 { forgets = nil } }), presenting: forgets) { name in
      Button("Forget", role: .destructive) { board.press(#selector(Composer.forgetWorkflowFromMenu(_:)), name) }
    }
  }
}

struct MemoryPage: View {
  @ObservedObject var board: Board
  @State private var asksOff = false
  @State private var asksForget = false
  var body: some View {
    let notes = board.state["notes"] as? [String: String] ?? [:]
    Form {
      Section {
        // Off empties the log, so that is asked first.
        Switch(board: board, title: "Remember between tasks", about: "What you told it and what it learned. It stays on this Mac.", on: board.remembers) {
          if board.remembers { asksOff = true } else { board.press(#selector(Composer.toggleMemory(_:)), on: false) }
        }
      }
      Section("My instructions") {
        TextEditor(text: $board.wishes).font(.body).frame(minHeight: 84).scrollContentBackground(.hidden).accessibilityLabel("My instructions")
        LabeledContent {
          Button("Save") { board.saveWishes() }.disabled(board.wishes == board.savedWishes || board.wishes.count > 1500)
        } label: { Text(board.wishes.count > 1500 ? "\(board.wishes.count) of 1,500 characters" : "Sent with every task, such as “answer in Hindi”").foregroundStyle(board.wishes.count > 1500 ? AnyShapeStyle(.red) : AnyShapeStyle(.secondary)) }
      }
      Section("For one app") {
        ForEach(notes.keys.sorted(), id: \.self) { app in
          LabeledContent {
            Button("Edit…") { board.press(#selector(Composer.editAppNote(_:)), app) }
            Button("Remove") { board.press(#selector(Composer.removeAppNote(_:)), app) }
          } label: { Words(app, notes[app] ?? "") }
        }
        LabeledContent(notes.isEmpty ? "A note that is sent only when that app is used" : "Another app") { Button("Add…") { board.press(#selector(Composer.addAppNote)) } }
      }
      Section("What it remembers") {
        if board.facts.isEmpty && board.phrases.isEmpty { Text("Nothing yet. Say “remember that I am vegetarian”.").foregroundStyle(.secondary) }
        ForEach(board.facts, id: \.self) { fact in LabeledContent(fact) { Button("Forget") { board.tell(["memory", "forget-fact"], input: fact) } } }
        ForEach(board.phrases, id: \.self) { phrase in LabeledContent { Button("Forget") { board.tell(["memory", "forget-shortcut"], input: phrase + "\n") } } label: { Words(phrase, "Voice shortcut") } }
        LabeledContent("Everything, with the log") { Button("Forget…") { asksForget = true } }
      }
      Section { LabeledContent { Button("Linked devices…") { board.press(#selector(Composer.linkedDevices)) } } label: { Words("Use it on your other devices", "Off until you link one") } }
    }.formStyle(.grouped)
    .confirmationDialog("Stop remembering?", isPresented: $asksOff) {
      Button("Turn off", role: .destructive) { board.press(#selector(Composer.toggleMemory(_:)), on: true); board.load() }
    } message: { Text("The log of your last tasks is deleted, and nothing new is remembered.") }
    .confirmationDialog("Forget everything?", isPresented: $asksForget) {
      Button("Forget everything", role: .destructive) { board.tell(["memory", "forget"]) }
    } message: { Text("What Openfall remembers and the log of your last tasks are deleted. Your instructions and app notes stay.") }
  }
}

struct ToolsPage: View {
  @ObservedObject var board: Board
  var body: some View {
    let ext = board.state["extension"] as? String ?? "off", linked = ext.hasPrefix("on")
    let tools = board.state["tools"] as? [String: Any], on = tools?["enabled"] as? Bool ?? false
    let servers = tools?["servers"] as? [[String: Any]] ?? []
    Form {
      Section("Browser extension") {
        Switch(board: board, title: "Use the extension", about: ext.contains("waiting") ? "Waiting for the pairing code in your browser" : ext.contains("connected") ? "Connected" : linked ? "Paired, but the browser is not open" : "Works in your own browser, with your open pages", on: linked, slow: true) { board.press(#selector(Composer.toggleExtension(_:)), on: linked) }
        if linked { LabeledContent("Pair again") { Button("New code…") { board.press(#selector(Composer.pairExtension)) } } }
      }
      Section("Tools from others (MCP)") {
        Switch(board: board, title: "Use external tools", about: "Programs and services you add yourself", on: on, slow: true) { board.press(#selector(Composer.toggleExternalTools(_:)), on: on) }
        ForEach(servers.compactMap { $0["name"] as? String }, id: \.self) { name in
          let s = servers.first { $0["name"] as? String == name } ?? [:], used = s["enabled"] as? Bool ?? false
          Switch(board: board, title: name, about: (s["kind"] as? String == "https" ? "Service on the web" : "Program on this Mac") + (s["read_only"] as? Bool == true ? ", only reads" : ""), on: used, slow: true) { board.press(#selector(Composer.toggleOneTool(_:)), name, on: used) }.disabled(!on)
        }
        LabeledContent("Another one") {
          Button("Show file") { board.press(#selector(Composer.openToolsSettings)) }
          Button("Add…") { board.press(#selector(Composer.addExternalTool)) }
        }
      }
    }.formStyle(.grouped)
  }
}

struct SystemPage: View {
  @ObservedObject var board: Board
  private var bar: Composer { board.bar }
  private static let why = ["Accessibility": "To click and type", "ScreenCapture": "To see what no app describes", "Microphone": "To hear you", "SpeechRecognition": "To turn speech into text on this Mac"]
  var body: some View {
    Form {
      Section("Permissions") {
        ForEach(bar.accessRows, id: \.1) { name, key, allowed in
          LabeledContent {
            if allowed { Label("Allowed", systemImage: "checkmark").foregroundStyle(.secondary) } else { Button("Allow…") { board.press(#selector(Composer.settings(_:)), key) }.disabled(board.busy || bar.selection != nil) }
          } label: { Words(name, Self.why[key] ?? "") }
        }
      }
      Section("Updates") {
        if let tag = bar.releaseURL?.lastPathComponent {
          LabeledContent(bar.updating ? "Updating… Openfall opens again by itself" : "Version \(tag.hasPrefix("v") ? String(tag.dropFirst()) : tag) is here") { Button("Update") { board.press(#selector(Composer.openRelease)) }.disabled(bar.updating || bar.run != nil) }
        }
        Switch(board: board, title: "Look for updates daily", about: "", on: bar.updatesEnabled) { board.press(#selector(Composer.toggleUpdates)) }
        LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "")
      }
      Section { LabeledContent("Quick tour") { Button("Start") { board.press(#selector(Composer.welcome)) }.disabled(board.busy || bar.selection != nil) } }
    }.formStyle(.grouped)
  }
}

extension Composer {
  /// Why the key for typing by voice does nothing, in words that help.
  var typingKeyProblem: String? { shortcut.dictationBound ? nil : "\(SummonShortcut.typing) is taken by macOS or another app." }
}
