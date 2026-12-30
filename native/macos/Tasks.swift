import AppKit

struct TaskPower {
  enum Change { case hold, release, warn }
  private var mains: Bool?
  mutating func update(running: Bool, plugged: Bool) -> Change? {
    let next = running ? plugged : nil
    guard mains != next else { return nil }
    mains = next
    guard running else { return .release }
    return plugged ? .hold : .warn
  }
}

final class Work {
  var plan: PartsPlan?
  var group: PartsRun?
  var part = 0
  var colour = 0
  var tint: NSColor {
    let rgb = [0x64D9FF, 0xFFB45F, 0xCBABFF][colour]
    return NSColor(srgbRed: CGFloat(rgb >> 16)/255, green: CGFloat((rgb >> 8) & 255)/255, blue: CGFloat(rgb & 255)/255, alpha: 1)
  }
  var shortLabel: String {
    if group != nil || label == "Private task" { return label }
    let words = label.split(separator:" ").drop(while: { ["check","find","search","open","make","the","a","an","my"].contains($0.lowercased()) })
    return words.isEmpty ? "Task \(colour + 1)" : words.prefix(2).joined(separator:" ")
  }
  var phoneID: String?
  var phoneQuestion: Int?
  let id = UUID().uuidString.replacingOccurrences(of: "-", with: "")
  var edit: String?
  private var editTimer: Timer?
  func rememberEdit(_ data: String?) {
    editTimer?.invalidate()
    edit = nil
    guard let data, let expires = Double(data.prefix(while: { $0 != " " })) else { return }
    let remaining = expires / 1000 - Date().timeIntervalSince1970
    guard remaining > 0 else { return }
    edit = data
    editTimer = Timer.scheduledTimer(withTimeInterval: min(180, remaining), repeats: false) { [weak self] _ in self?.edit = nil }
  }
  var automatic = false
  var run: Process?, pipe: Pipe?
  var started = 0.0, startedAt = -100.0, lastExchange = -1000.0
  var cancelled = false, spokenRun = false, asked = false, doubted = false
  var asks = false, plain = false, overheard = false, source = "", picture = ""
  var stands = false, watches = false, sentEarly = false, writeFailed = false
  var task = "", question = "", lastText = "", progress = "Thinking…"
  var added: [(line: String, unsure: Bool)] = []
  var repeatRequest: ((String) -> Void)?
  /// The AI has to be set right first; and whether nothing was done yet, so that all of it can be asked again.
  var needsAI: Bool?
  var recovered = Set<String>()
  var confirmation: String?
  var shared = false
  var acted = 0.0, mentionedAt = -100.0
  var pendingSince = Date.distantPast
  func share() throws {
    #if !CHECK_UI
    guard !shared else { return }
    guard let dir = run?.currentDirectoryURL else { throw CocoaError(.fileNoSuchFile) }
    try Data().write(to: dir.appendingPathComponent("shared"), options: .atomic)
    shared = true
    #endif
  }
  var label: String {
    if let group { return group.plan.parts[part].label }
    let lower = lastText.lowercased()
    if ["incognito","private","inprivate"].contains(where: lower.contains) { return "Private task" }
    let words = lastText.split(whereSeparator: \.isWhitespace).drop(while: { ["also","meanwhile"].contains($0.lowercased()) })
    let safe = words.prefix(3).prefix(while: { $0.allSatisfy { $0.isLetter || $0 == "-" } })
    return safe.isEmpty ? "Task " + String(id.prefix(3)) : String(safe.joined(separator: " ").prefix(23))
  }
}

enum Destination: Equatable {
  case start, all, stop(Int), more(Int), which

  static func split(_ line: String) -> [String] {
    guard line.lowercased().contains("keep "), line.range(of: #"^\s*keep\s+[^"“]+?\s+and\s+keep\s+"#, options: [.regularExpression, .caseInsensitive]) != nil,
      let join = line.range(of: #"\s+and\s+(?=keep\s+)"#, options: [.regularExpression, .caseInsensitive]) else { return [line] }
    return [String(line[..<join.lowerBound])] + split(String(line[join.upperBound...]))
  }

  static func words(_ line: String) -> [String] {
    line.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
  }
  static func matches(_ line: String, _ jobs: [String]) -> [Int] {
    let skip = Set(words("a an the in on at to of it that one this my for please and keep stop with from open search find write say send start do more"))
    func tags(_ s: String) -> Set<String> {
      Set(words(s).map {
        switch $0 {
        case "play", "playing", "games", "game": return "game"
        case "chatting", "chat", "chats": return "chat"
        case "scrolling": return "scroll"
        default: return $0.count > 4 && $0.hasSuffix("s") && !$0.hasSuffix("ss") ? String($0.dropLast()) : $0
        }
      }).subtracting(skip)
    }
    let want = tags(line)
    return jobs.indices.filter { !tags(jobs[$0]).isDisjoint(with: want) }
  }
  /// "Open an article in the background": a page for later in their own browser, no errand out of sight.
  static func opensBehind(_ line: String) -> Bool {
    var s = line.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: " .!"))
    for p in ["please ", "can you ", "could you ", "also "] where s.hasPrefix(p) { s.removeFirst(p.count) }
    if s.hasSuffix(" please") { s.removeLast(7) }
    guard let v = ["open up ", "open ", "load ", "pull up ", "bring up "].first(where: s.hasPrefix) else { return false }
    s.removeFirst(v.count)
    guard let e = [" in the background", " in background", " in a background tab", " in the bg"].first(where: s.hasSuffix) else { return false }
    s.removeLast(e.count)
    return ![" and ", " then ", ", ", ". "].contains(where: s.contains)
  }
  /// "What time is it in Tokyo?" while a game is played: a question of its own, answered beside it.
  /// Anything that may be about the task goes to the task.
  static func asksAside(_ line: String, _ jobs: [String]) -> Bool {
    var raw = line.split { !$0.isLetter && !$0.isNumber && $0 != "'" && $0 != "’" }.map(String.init)
    for lead in [["please"], ["hey"], ["and"], ["by", "the", "way"], ["can", "you", "tell", "me"], ["tell", "me"]] where raw.prefix(lead.count).map({ $0.lowercased() }) == lead { raw.removeFirst(lead.count) }
    let w = raw.map { $0.lowercased() }
    guard w.count > 2, ["what","what's","what’s","whats","when","where","who","who's","who’s","why","how"].contains(w[0]) else { return false }
    let own = Set("win winning won lose losing lost score move moves turn round level stuck doing going progress left done far status next last this that these those them there here he she they his her their another other you your cart total page tab window about if instead openfall".split(separator: " ").map(String.init))
    guard own.isDisjoint(with: w), matches(line, jobs).isEmpty else { return false }
    let s = " " + w.joined(separator: " ") + " "
    if [" what time is it ", " what day is ", " what date is ", " weather ", " the capital of ", " the meaning of ", " who invented ", " who wrote ", " who discovered "].contains(where: s.contains) { return true }
    if w.contains("it") { return false }
    // A name or a number says what it is about.
    return raw.dropFirst().contains { $0 != "I" && !$0.hasPrefix("I'") && !$0.hasPrefix("I’") && ($0.first!.isUppercase || $0.first!.isNumber) }
  }
  static func isBackgroundText(_ line: String) -> Bool {
    let words = line.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
    // Music that plays in the background and things in the background of a picture are not web errands.
    let other: Set<String> = ["play","listen","put","remove","blur","change","replace","erase","crop","set","make","add","keep","leave","edit","draw"]
    if words.prefix(4).contains(where: other.contains) { return false }
    if opensBehind(line) { return false }
    let padded = " " + words.joined(separator: " ") + " "
    return padded.contains(" in the background ")
      || padded.contains(" in background ")
      || padded.contains(" background research ")
      || padded.contains(" in the bg ")
  }

  // Newest action first. Never break a tie between two named tasks by recency.
  static func route(_ line: String, _ jobs: [String]) -> Destination {
    var w = words(line)
    if w.first == "please" { w.removeFirst() }
    let s = w.joined(separator: " ")
    if ["stop", "stop all", "stop everything", "please stop", "stop please"].contains(s) { return .all }
    guard let first = w.first, !jobs.isEmpty else { return .start }
    if ["meanwhile","separately"].contains(first) || isBackgroundText(line) { return .start }
    if asksAside(line, jobs) { return .start }
    if jobs.count == 1 && first != "stop" {
      if !["also","find","check","research","compare","calculate"].contains(first),
        isBackgroundText(jobs[0]), matches(line, jobs).isEmpty { return .start }
      return .more(0)
    }
    if first == "also" { return .start }
    let address = first == "in" ? w.prefix(while: { !["say","send","type","write","reply"].contains($0) }).joined(separator:" ") : line
    let hits = matches(address, jobs)
    if s == "stop both" || s == "stop them all" { return .all }
    if first == "stop" {
      return hits.count == 1 ? .stop(hits[0]) : .which
    }
    if first == "in" && address == "in" { return .which }
    if hits.count == 1 { return .more(hits[0]) }
    if hits.count > 1 || first == "in" { return .which }
    if ["faster", "slower"].contains(s) {
      let moves = jobs.indices.filter { !Set(words(jobs[$0])).isDisjoint(with: ["play","playing","game","scrolling","scroll","move","moving"]) }
      if moves.count == 1 { return .more(moves[0]) }
    }
    if ["faster","slower","the other one","again","a little more","more","keep going","do it again"].contains(s) || first == "scroll" { return .more(0) }
    let refers = !Set(w).isDisjoint(with: ["it","that","there","those","this","them","another","other"])
    if !refers, w.count > 1, ["open","find","search","show","start","play","keep","create","look","check","calculate","read","set","write","what","when","where","how"].contains(first) { return .start }
    return jobs.count == 1 ? .more(0) : .which
  }
}

extension Composer {
  var taskLine: String? {
    guard running.count > 1 else { return nil }
    return running.map { ($0.watches ? "◷ " : "• ") + $0.shortLabel }.joined(separator: "  ") + (backlog.isEmpty ? "" : " +\(backlog.count)")
  }

  func answerOwner(_ message: String) {
    let previous = work
    defer { work = previous }
    if let owner {
      guard owner.run != nil && !owner.cancelled else { return }
      work = owner
    }
    tell(message)
  }

  func resumeTasks() {
    while running.count < 3 && !backlog.isEmpty && (running.isEmpty || running.contains(where: { !$0.cancelled })) {
      guard let index = backlog.firstIndex(where: { $0.ready }) else { break }
      let next = backlog.remove(at: index)
      work = next
      startTask(next, next.lastText, next.spokenRun)
    }
    if let current = running.first {
      work = current
      if asking == nil { placeholder(progress, filler: true) }
    }
    nextQuestion()
  }

  func nextQuestion() {
    guard asking == nil, let job = running.first(where: { !$0.cancelled && $0.confirmation != nil }),
      let json = job.confirmation else { return }
    job.confirmation = nil
    choice = nil
    owner = job
    wonder(json)
    if asking == nil { owner = nil }
  }

  func stopRun() {
    if watchRecorder != nil {
      watchRecorder = nil
      island.watching = automatic && signals != nil
    }
    dropWarm()
    for job in running + backlog + unanswered { job.group?.stopped = true }
    for job in backlog { bgCards.ended(job.id) }
    backlog.removeAll()
    unanswered.removeAll()
    choice = nil
    for job in running { stop(job) }
  }

  func stop(_ job: Work) {
    if backlog.contains(where: { $0 === job }) { bgCards.ended(job.id) }
    backlog.removeAll { $0 === job }
    unanswered.removeAll { $0 === job }
    finishRecordingTask(job.id)
    guard job.run != nil else { job.cancelled = true; partEnded(job, "", ok: false); return }
    let before = work
    work = job
    stopCurrent()
    work = before.cancelled ? running.first(where: { !$0.cancelled }) ?? before : before
  }

  func deskAway(_ away: Bool) {
    guard away || Self.attended() else { return }
    if away { endTypingVoice(); clearTypingLine(); stopScreenRecording(); stopPhone(); dropWarm() }
    else {
      if listening { tend() }
      if let (path, message) = screenRecordingNotice {
        screenRecordingNotice = nil
        showRecording(path, message)
      }
    }
    for job in running where !job.cancelled {
      if let input = job.pipe { Self.write(away ? "\u{1}desk away" : "\u{1}desk back", to: input) }
    }
  }

  func offerCheckpoint() {
    guard running.isEmpty, asking == nil, !leaving, Self.attended() else { return }
    let answer = engine(["checkpoint", "offer"]).split(separator: " ", maxSplits: 1)
    guard answer.count == 2 else { return }
    checkpointOffer = (String(answer[0]), now + 15)
    show(String(answer[1]))
  }

  func resumeCheckpoint(_ id: String) {
    guard !leaving, live == nil, warmable.contains(agent), running.count < 3, Self.attended() else {
      show("The task is paused. Say “go on with the list” later.")
      return
    }
    dropWarm()
    recovering = id
    defer { recovering = nil }
    unsure = false
    hearings = []
    startTask(Work(), "Go on with the list", false)
  }

  func checkpointReply(_ line: String) -> Bool {
    guard running.isEmpty, asking == nil, unanswered.isEmpty, !asked else { checkpointOffer = nil; return false }
    let words = Destination.words(line).joined(separator: " ")
    defer { checkpointOffer = nil }
    if words == "go on with the list" {
      let id = checkpointOffer?.id ?? engine(["checkpoint", "latest"])
      if !id.isEmpty { resumeCheckpoint(id); return true }
    }
    guard let offer = checkpointOffer, now < offer.until else { return false }
    if words == "yes" { resumeCheckpoint(offer.id); return true }
    return words == "no"
  }

  func route(_ text: String, spoken: Bool) {
    if phoneWork != nil { stopPhone() }
    if !unsure, let withPath = recordingFollowup(text) {
      startTask(Work(), withPath, spoken)
      return
    }
    if !unsure && checkpointReply(text) { return }
    checkpointOffer = nil
    // "Next" while pictures explain something: the next picture. At the last one it means what it always means.
    if running.isEmpty, let step = ["next": 1, "next one": 1, "next picture": 1, "back": -1, "go back": -1, "previous": -1, "previous one": -1, "previous picture": -1][Ear.words(Ear.bare(text)).joined(separator: " ")], bubble.turn(by: step) { return }
    if (!running.isEmpty || watchRecorder != nil) && Ear.isStop(Ear.bare(text)) { stopRun(); return }
    if running.isEmpty && unanswered.isEmpty && choice == nil && !text.lowercased().contains("keep ") {
      launch(text, nil, spoken: spoken)
      return
    }
    let command = Destination.words(text).joined(separator: " ")
    if command == "what are you watching" || command == "stop all of them" || command.hasPrefix("stop watching ") {
      startTask(Work(), text, spoken)
      return
    }
    let parts = Destination.split(text)
    if parts.count > 1 && !unsure && choice == nil {
      if fed { dropWarm() }
      hearings = []
      route(parts[0], spoken: spoken)
      for part in parts.dropFirst() { startTask(Work(), part, spoken) }
      return
    }
    for job in unanswered where Date().timeIntervalSince(job.pendingSince) > 600 { partEnded(job, "", ok: false) }
    unanswered.removeAll { Date().timeIntervalSince($0.pendingSince) > 600 }
    let jobs = running.filter { !$0.cancelled }.sorted { $0.acted > $1.acted } + backlog + unanswered
    var line = text
    var target = Destination.route(text, jobs.map(\.lastText))
    let terms = Set(Destination.words(text))
    let byLabel = jobs.indices.filter { jobs[$0].group != nil && Set(Destination.words(jobs[$0].label)).isSubset(of: terms) }
    if byLabel.count == 1 && target == .which {
      target = terms.contains("stop") ? .stop(byLabel[0]) : .more(byLabel[0])
    }
    if target == .all { stopRun(); return }
    if jobs.isEmpty && choice == nil && running.isEmpty {
      launch(line, nil, spoken: spoken)
      return
    }
    if !running.isEmpty && running.allSatisfy(\.cancelled) && Destination.words(text).first != "stop" {
      startTask(Work(), text, spoken)
      return
    }
    if !running.isEmpty && jobs.isEmpty {
      return
    }
    if case .stop = target { choice = nil }
    if case .start = target, !jobs.isEmpty, Destination.words(text).count > 1 { choice = nil }
    if target == .which && unanswered.count == 1 && !running.isEmpty && ["yes","no","yeah","nope"].contains(text.lowercased()) {
      target = .more(jobs.count - 1)
    }
    if let pending = choice {
      choice = nil
      let reply = Destination.words(text).filter { !["the","one","task"].contains($0) }
      let ordinal = ["first", "second", "third"].firstIndex { reply == [$0] }
      let hits = ordinal.map { [$0] } ?? Destination.matches(text, pending.jobs.map(\.lastText))
      guard hits.count == 1, pending.jobs.indices.contains(hits[0]), let index = jobs.firstIndex(where: { $0 === pending.jobs[hits[0]] }) else {
        show("Please say the request again."); return
      }
      line = pending.line
      target = Destination.words(line).drop(while: { $0 == "please" }).first == "stop" ? .stop(index) : .more(index)
    }
    switch target {
    case .all: stopRun()
    case .stop(let n): stop(jobs[n])
    case .which:
      guard asking == nil else { mention("Name the task"); return }
      choice = (line, jobs)
      let prompt = "Which task? " + jobs.map(\.label).joined(separator: " or ") + "?"
      reply(prompt)
      if listening && !sounds.call && !SoundUse.muted { speaker.say(prompt) {} }
    case .more(let n):
      let job = jobs[n]
      if job.run != nil {
        work = job
        add(line, [])
      } else if backlog.contains(where: { $0 === job }) {
        job.lastText += ". " + line
      } else {
        unanswered.removeAll { $0 === job }
        startTask(job, line, spoken)
      }
    case .start:
      startTask(Work(), line, spoken)
    }
  }

  func startTask(_ job: Work, _ line: String, _ spoken: Bool) {
    job.lastText = line
    job.spokenRun = spoken
    job.confirmation = nil
    if running.count >= 3 || (!running.isEmpty && running.allSatisfy(\.cancelled)) {
      backlog.append(job)
      if Destination.isBackgroundText(line) {
        bgCards.addWaiting(id: job.id, title: job.label)
      }
      mention("Queued · \(backlog.count) waiting")
      return
    }
    do { for other in running { try other.share() } }
    catch { partEnded(job, "", ok: false); show("Couldn’t separate the tasks."); return }
    dropWarm()
    work = job
    launch(line, nil, spoken: spoken)
    if job.run == nil { partEnded(job, "", ok: false) }
    if run == nil, let current = running.first { work = current }
  }

  func takeOverBackground(_ id: String, url: String) {
    guard let job = running.first(where: { $0.id == id && !$0.cancelled }), let input = job.pipe else {
      // The task is over: the page simply opens in their own browser.
      if let page = URL(string: url), ["http","https"].contains(page.scheme?.lowercased() ?? "") { NSWorkspace.shared.open(page) }
      return
    }
    let clean = url.replacingOccurrences(of: "\n", with: " ").replacingOccurrences(of: "\r", with: " ")
    Self.write("\u{1}takeover " + clean, to: input)
  }

  func giveBackBackground(_ id: String) {
    guard let job = running.first(where: { $0.id == id && !$0.cancelled }), let input = job.pipe else { return }
    Self.write("\u{1}giveback", to: input)
  }
}

// A plan is delivered on the engine's private status pipe. Only the bar owns its queue.
struct PartsPlan: Decodable {
  struct Part: Decodable { let text, label: String; let needs: Int; let scope: [String] }
  let parts: [Part]
  let pool: String
}

final class PartsRun {
  let plan: PartsPlan
  var results: [String?]
  var failed = 0
  var stopped = false

  init(_ plan: PartsPlan) {
    self.plan = plan
    results = Array(repeating: nil, count: plan.parts.count)
  }

  deinit {
    #if !CHECK_UI
    let id = plan.pool
    guard !id.isEmpty, id.utf8.count <= 50, id.utf8.allSatisfy({ (48...57).contains($0) }) else { return }
    let path = "/tmp/openfall-\(geteuid())/parts-\(id).lock"
    let fd = Darwin.open(path, O_RDWR | O_NOFOLLOW)
    guard fd >= 0 else { return }
    defer { Darwin.close(fd) }
    if flock(fd, LOCK_EX | LOCK_NB) == 0 { unlink(path) }
    #endif
  }

  func needs(_ i: Int) -> [Int] {
    results.indices.filter { plan.parts[i].needs & (1 << $0) != 0 }
  }

  func finish(_ i: Int, _ message: String, ok: Bool) -> String? {
    guard results[i] == nil else { return nil }
    results[i] = String(message.prefix(300))
    if !ok { failed |= 1 << i }
    for n in results.indices where plan.parts[n].needs & failed != 0 {
      failed |= 1 << n
      results[n] = "skipped"
    }
    guard !stopped, !results.contains(nil) else { return nil }
    return results.indices.map { plan.parts[$0].label + " — " + String((results[$0] ?? "").prefix(120)) }.joined(separator: "\n")
  }
}

extension Work {
  var ready: Bool {
    guard let group else { return true }
    return group.needs(part).allSatisfy { group.results[$0] != nil }
  }
  func divisionWire() throws -> Data {
    guard let group else { return Data("\u{1}divide\n".utf8) }
    let lines = group.needs(part).map { group.plan.parts[$0].label + " — " + (group.results[$0] ?? "") }
    let data = try JSONSerialization.data(withJSONObject: [group.plan.pool, lines.joined(separator: "\n"), group.plan.parts[part].scope])
    return Data("\u{1}part ".utf8) + data + Data([10])
  }
}

extension Composer {
  func divide(_ job: Work, _ plan: PartsPlan, continuing: Bool = false) {
    let group = PartsRun(plan)
    for (i,part) in plan.parts.enumerated() {
      let next = continuing && i == 0 ? job : Work()
      next.group = group
      next.part = i
      next.lastText = part.text
      next.spokenRun = job.spokenRun
      if next !== job { backlog.append(next) }
    }
  }

  func partEnded(_ job: Work, _ message: String, ok: Bool) {
    guard let group = job.group else { return }
    let answer = group.finish(job.part, ok ? message : job.cancelled ? "stopped" : "failed", ok: ok)
    backlog.removeAll { $0.group === group && group.results[$0.part] != nil }
    job.group = nil
    if let answer {
      if owner == nil { reply(answer) } else { mention(answer) }
    }
  }
}
