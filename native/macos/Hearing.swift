import AVFoundation
import ApplicationServices
import NaturalLanguage
import Speech

/// What the person is likely to say: the names in the window in front, well-known sites and the
/// apps on this Mac. Speech recognition is told about them, so an accent or a rare name is not
/// written down as some other word. All of it stays on this Mac. (A prepared language model of
/// commands was tried too: on sentences it had not seen it did no better than these hints alone.)
enum Vocabulary {
  /// Without these "Openfall, stop" came out as "Open phone" in four accents of six, and with them
  /// in none; "open Amazon" and the like stayed what they were in 300 recordings.
  static let own = ["Openfall", "Openfall stop", "Openfall, stop"]
  static let sites = [
    "YouTube", "Google", "Gmail", "Amazon", "Flipkart", "Swiggy", "Zomato", "Netflix", "Spotify", "WhatsApp", "Instagram", "Facebook",
    "LinkedIn", "Reddit", "GitHub", "ChatGPT", "Wikipedia", "Google Maps", "Google Docs", "Google Sheets", "Google Drive", "Google Calendar",
    "Uber", "Airbnb", "Booking.com", "eBay", "Etsy", "Walmart", "IKEA", "Myntra", "Blinkit", "Zepto", "MakeMyTrip", "chess.com", "Figma",
    "Notion", "Slack", "Discord", "Telegram", "Zoom", "Twitter", "X.com", "Pinterest", "Twitch", "Stack Overflow", "Canva", "Trello", "Jira",
  ]
  /// What recognition is told to expect: a hundred names are all it takes. Those in the window in
  /// front come first, then the apps this person uses, then the sites and the other apps.
  static func hints(_ names: [String]) -> [String] {
    var seen = Set<String>()
    return Array((own + Array(names.prefix(35)) + lately + common).filter { seen.insert($0.lowercased()).inserted }.prefix(100))
  }
  /// The apps used in the last month, the latest first.
  static let lately: [String] = {
    let since = Date(timeIntervalSinceNow: -30 * 86_400)
    return files().compactMap { file -> (name: String, at: Date)? in
      guard let item = MDItemCreate(nil, file as CFString), let at = MDItemCopyAttribute(item, kMDItemLastUsedDate) as? Date, at > since else { return nil }
      return (name(file: file), at)
    }.sorted { $0.at > $1.at }.prefix(25).map(\.name)
  }()
  /// The sites, then the apps on this Mac.
  static let common = sites + apps().filter { !sites.contains($0) }
  /// The same as they sound: "Whats App" is WhatsApp.
  static let known = Set(common.map(plain))
  static func plain(_ name: String) -> String { name.lowercased().filter { $0.isLetter || $0.isNumber } }
  static func apps() -> [String] {
    Set(files().map(name(file:))).sorted()
  }
  private static func name(file: String) -> String { String((file as NSString).lastPathComponent.dropLast(4)) }
  private static func files() -> [String] {
    ["/Applications", "/System/Applications", "/System/Applications/Utilities", "/Applications/Utilities", NSHomeDirectory() + "/Applications"].flatMap { dir in
      ((try? FileManager.default.contentsOfDirectory(atPath: dir)) ?? []).filter { $0.hasSuffix(".app") && $0.count < 36 && $0.lowercased() != "openfall.app" }.map { dir + "/" + $0 }
    }
  }

  /// No ordinary word: then recognition may not know it either.
  static func rare(_ word: String) -> Bool { word.count > 3 && ordinary?.contains(word.lowercased()) == false }
  private static let ordinary = NLEmbedding.wordEmbedding(for: NLLanguage(rawValue: Locale.current.language.languageCode?.identifier ?? "en")) ?? NLEmbedding.wordEmbedding(for: .english)
  /// What was on the screen since Openfall started and is no ordinary word, the latest last. Kept in
  /// memory only.
  private(set) static var seen: [String] = []
  static func note(_ words: [String]) {
    let new = Set(words.map { $0.lowercased() })
    seen = (seen.filter { !new.contains($0.lowercased()) } + words).suffix(500)
  }
  /// The names that may stand where recognition was unsure of a word. The person's own is one.
  static func names(_ front: [String]) -> [Name] {
    var known = Set<String>()
    let own = NSFullUserName().split(separator: " ").map(String.init) + [NSUserName()]
    return (own + front + seen.reversed() + lately + common).compactMap { name in
      let parts = name.split(separator: " ")
      guard parts.count < 4, parts.contains(where: { rare(plain(String($0))) }), known.insert(plain(name)).inserted, plain(name) != "openfall" else { return nil }
      if let made = made[name] { return made }
      if made.count > 2000 { made = [:] }
      made[name] = Name(name)
      return made[name]
    }
  }
  private static var made: [String: Name] = [:]

  /// Names in the front window: people in a chat list, songs, files. Short labels with a capital, and
  /// in the longer ones the words that are no ordinary words.
  /// Reads for a moment only; an app that shows nothing gives nothing.
  static func onScreen(_ pid: pid_t, _ done: @escaping (_ names: [String], _ rare: [String]) -> Void) {
    DispatchQueue.global(qos: .utility).async {
      let app = AXUIElementCreateApplication(pid)
      AXUIElementSetMessagingTimeout(app, 0.1)
      var window: CFTypeRef?
      AXUIElementCopyAttributeValue(app, kAXFocusedWindowAttribute as CFString, &window)
      var found: [String] = [], rare: [String] = []
      var seen = Set<String>()
      let end = Date().addingTimeInterval(0.4)
      var queue: [AXUIElement] = window.map { [$0 as! AXUIElement] } ?? []
      var at = 0
      let keys = [kAXRoleAttribute, kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute, kAXVisibleChildrenAttribute, kAXChildrenAttribute] as CFArray
      while at < queue.count, at < 1500, found.count < 90, Date() < end {
        var got: CFArray?
        let e = queue[at]
        at += 1
        guard AXUIElementCopyMultipleAttributeValues(e, keys, [], &got) == .success, let v = got as? [Any], v.count == 6 else { continue }
        let role = v[0] as? String ?? ""
        if role != "AXTextField" && role != "AXTextArea" && role != "AXSecureTextField" {
          for text in [v[1] as? String, v[2] as? String, role == "AXStaticText" ? v[3] as? String : nil] {
            if let name = text.flatMap(name) { if seen.insert(name.lowercased()).inserted { found.append(name) } }
            // "Akta | Dashboard", but nothing out of a page of code or a letter.
            else if let text, text.count < 120, rare.count < 90 {
              for word in text.split(whereSeparator: { !$0.isLetter }) where word.count < 20 && Self.rare(String(word)) && seen.insert(word.lowercased()).inserted { rare.append(String(word)) }
            }
          }
        }
        queue += (v[4] as? [AXUIElement]) ?? (v[5] as? [AXUIElement]) ?? []
      }
      DispatchQueue.main.async { done(found, rare) }
    }
  }
  /// One to three words, letters only, each with a capital: "Ayush", "Tum Hi Ho", "Design Team".
  static func name(_ label: String) -> String? {
    let parts = label.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: " ")
    guard (1...3).contains(parts.count), label.count < 40, label.lowercased() != "openfall",
      parts.allSatisfy({ $0.count > 1 && $0.first!.isUppercase && $0.allSatisfy { $0.isLetter || $0 == "'" || $0 == "-" } }) else { return nil }
    return parts.joined(separator: " ")
  }
}

/// What an engine wrote down, and how sure it was of each word, from 0 to 1.
struct Heard {
  var text = ""
  var words: [(word: String, sure: Double)] = []
  /// How sure it was of the sentence: the middle one of its words, so that one rare name among
  /// clear words changes nothing. In recordings of real people 99 of 100 requests reach 0.7 and
  /// 4 of 100 sentences in another language do. nil when it cannot say.
  var sure: Double? {
    let all = words.map(\.sure).sorted()
    return all.isEmpty ? nil : all.count % 2 == 1 ? all[all.count / 2] : (all[all.count / 2 - 1] + all[all.count / 2]) / 2
  }
}

/// Names that recognition does not know come out as something that sounds like them, "Akta" as
/// "actor". It is unsure of just these words, and there a known name that sounds the same counts.
extension Vocabulary {
  /// How a word sounds, roughly, and the same in every accent: vowels are all alike.
  static func sound(_ text: String) -> [Character] {
    var s = text.lowercased().folding(options: .diacriticInsensitive, locale: nil)
    for (a, b) in [("1", "van"), ("2", "tu"), ("4", "for"), ("8", "et"), ("ph", "f"), ("ck", "k"), ("sch", "s"), ("ch", "j"), ("sh", "s"), ("ce", "se"), ("ci", "si"), ("cy", "si"),
      ("x", "ks"), ("th", "t"), ("dh", "d"), ("bh", "b"), ("gh", "g"), ("kh", "k"), ("jh", "j"), ("wh", "v")] { s = s.replacingOccurrences(of: a, with: b) }
    let like: [Character: Character] = ["e": "a", "i": "a", "o": "a", "u": "a", "y": "a", "c": "k", "q": "k", "w": "v", "z": "s"]
    var out: [Character] = []
    for c in s where c.isLetter { let c = like[c] ?? c; if out.last != c { out.append(c) } }
    return out
  }
  /// 1 for the same sound, 0 for nothing in common.
  static func alike(_ a: [Character], _ b: [Character]) -> Double {
    guard !a.isEmpty, !b.isEmpty else { return 0 }
    var row = Array(0...b.count)
    for i in 1...a.count {
      var corner = row[0]
      row[0] = i
      for j in 1...b.count {
        let up = row[j]
        row[j] = min(up + 1, row[j - 1] + 1, corner + (a[i - 1] == b[j - 1] ? 0 : 1))
        corner = up
      }
    }
    return 1 - Double(row[b.count]) / Double(max(a.count, b.count))
  }
  /// A sentence with its names put right. `told` is what the first engine wrote, which mishears
  /// more but was told the names to expect.
  static func mended(_ heard: Heard, told: String = "", names: [Name]) -> String {
    var words = heard.words
    let first = told.split(separator: " ").map(String.init)
    // The first engine wrote one of these names.
    let there = Set(first.indices.flatMap { i in (1...3).filter { i + $0 <= first.count }.map { plain(first[i..<(i + $0)].joined()) } })
    // Every place where one of them may be; the best fit in the sentence goes first: "to Arav" is
    // close to Aarav too, but "Arav" is closer.
    var found: [(worth: Double, at: Range<Int>, name: String)] = []
    for i in words.indices {
      for n in 1...3 where i + n <= words.count {
        let part = words[i..<(i + n)], said = plain(part.map(\.word).joined()), sures = part.map(\.sure)
        guard said.count > 2 else { continue }
        let sound = sound(part.map(\.word).joined())
        for name in names where abs(name.sound.count - sound.count) < 3 {
          // Its own spelling stays when it is the name already.
          if name.plain == said { found.append((n > 1 ? 2 : 3, i..<(i + n), n > 1 ? name.name : "")); continue }
          // A word it was sure of is that word, and no part of a name.
          guard sures.max()! < 0.85, name.sound.count > 3 else { continue }
          let like = alike(sound, name.sound)
          // Two short words are easily alike; what both engines wrote is most likely so.
          if like >= (there.contains(name.plain) ? 0.6 : sures.min()! >= 0.7 ? 0.9 : name.sound.count > 6 ? 0.75 : 0.8) { found.append((like, i..<(i + n), name.name)) }
        }
      }
    }
    var taken: [(at: Range<Int>, name: String)] = []
    for one in found.sorted(by: { ($0.worth, $1.at.count) > ($1.worth, $0.at.count) }) where !taken.contains(where: { $0.at.overlaps(one.at) }) { taken.append((one.at, one.name)) }
    for one in taken.sorted(by: { $0.at.lowerBound > $1.at.lowerBound }) where !one.name.isEmpty {
      let end = words[one.at.upperBound - 1].word.reversed().prefix { ".,!?".contains($0) }.reversed()
      words.replaceSubrange(one.at, with: [(one.name + String(end), 0.85)])
    }
    // A name that the second engine left out altogether: "Search for on LinkedIn".
    for name in names where there.contains(name.plain) && !plain(words.map(\.word).joined()).contains(name.plain) {
      guard let at = first.indices.first(where: { plain(first[$0]) == name.plain }), at > 0, at + 1 < first.count,
        let to = words.indices.dropLast().first(where: { plain(words[$0].word) == plain(first[at - 1]) && plain(words[$0 + 1].word) == plain(first[at + 1]) }) else { continue }
      words.insert((name.name, 0.85), at: to + 1)
    }
    return words.map(\.word).joined(separator: " ")
  }
  /// A name with all that is needed to find it by its sound.
  struct Name {
    let name: String, plain: String, sound: [Character]
    init(_ name: String) { self.name = name; plain = Vocabulary.plain(name); sound = Vocabulary.sound(name) }
  }
}

/// The speech recognition of macOS, working on this Mac only.
final class Dictation: Writer {
  private static var recognizer: SFSpeechRecognizer?
  /// What the person has to do before anything can be recognised.
  static var why: String?
  /// For the language of this Mac. Where macOS has that only over the network, the same language as
  /// spoken elsewhere does, and then the other languages this person reads.
  static func best() -> SFSpeechRecognizer? {
    if let chosen { return SFSpeechRecognizer(locale: chosen) }
    let own = SFSpeechRecognizer()
    if own?.supportsOnDeviceRecognition == true { return own }
    let language = Locale.current.language.languageCode?.identifier ?? "en"
    let near = SFSpeechRecognizer.supportedLocales().map(\.identifier).filter { $0.hasPrefix(language + "-") || $0.hasPrefix(language + "_") }.sorted()
    let found = (near + Locale.preferredLanguages).lazy.compactMap { SFSpeechRecognizer(locale: Locale(identifier: $0)) }.first { $0.supportsOnDeviceRecognition }
    chosen = found?.locale
    return found ?? own
  }
  /// Another language than that of this Mac.
  private(set) static var chosen: Locale?
  private let request = SFSpeechAudioBufferRecognitionRequest()
  private var task: SFSpeechRecognitionTask?
  /// nil when it is not available just now. `fresh`: with a new connection to the service.
  init?(_ hints: [String], fresh: Bool, punctuation: Bool, _ told: @escaping (_ words: String?, _ others: [String], _ final: Bool, _ failed: Bool) -> Void) {
    if fresh || Self.recognizer == nil { Self.recognizer = Self.best() }
    guard let recognizer = Self.recognizer, recognizer.isAvailable else { return nil }
    request.requiresOnDeviceRecognition = true
    if punctuation { request.addsPunctuation = true }
    request.shouldReportPartialResults = true
    request.contextualStrings = hints
    task = recognizer.recognitionTask(with: request) { partial, error in
      let words = partial?.bestTranscription.formattedString, final = partial?.isFinal == true
      let others = final ? partial?.transcriptions.dropFirst().prefix(3).map(\.formattedString) ?? [] : []
      let code = (error as NSError?).flatMap { $0.domain == "kLSRErrorDomain" ? $0.code : nil }
      DispatchQueue.main.async {
        Self.why = code == 201 ? "Turn on Dictation in System Settings → Keyboard." : code == 102 ? "macOS is still loading speech recognition…" : nil
        told(words, others, final, error != nil)
      }
    }
  }
  func add(_ sound: AVAudioPCMBuffer) { request.append(sound) }
  func end() { request.endAudio() }
  func cancel() { task?.cancel() }
}

/// A second, different recognition engine of macOS 26 on the same sentence. In recordings of real
/// people it gets a third to a half as many words wrong as the first, and it says how sure it is of
/// each; but it cannot be told names, and hears a sentence only once it is there. It works for a
/// tenth of a second at a pause, never downloads anything, and is left out on small or hot Macs.
final class Second {
  private var ready = false
  private var locale: Locale?
  init() {
    guard #available(macOS 26, *), Self.affordable else { return }
    Task { [weak self] in
      guard SpeechTranscriber.isAvailable, let want = await SpeechTranscriber.supportedLocale(equivalentTo: Dictation.chosen ?? Locale.current),
        await SpeechTranscriber.installedLocales.contains(where: { $0.identifier(.bcp47) == want.identifier(.bcp47) }) else { return }
      await MainActor.run { self?.locale = want; self?.ready = true }
      // The first use loads the engine: do that before anyone waits for it.
      _ = await Self.write([Float](repeating: 0, count: 8000), want)
    }
  }
  static var affordable: Bool {
    let p = ProcessInfo.processInfo
    return p.physicalMemory >= 12 << 30 && !p.isLowPowerModeEnabled && p.thermalState.rawValue < ProcessInfo.ThermalState.serious.rawValue
  }
  /// False when it does not listen; else `done` is called, with nothing when it heard nothing.
  func hear(_ sound: [Float], _ done: @escaping (Heard) -> Void) -> Bool {
    guard #available(macOS 26, *), ready, let locale, Self.affordable, sound.count > 4000 else { return false }
    Task {
      let heard = await Self.write(sound, locale) ?? Heard()
      await MainActor.run { done(heard) }
    }
    return true
  }
  /// `sound`: 16 kHz, one channel.
  @available(macOS 26, *)
  static func write(_ sound: [Float], _ locale: Locale) async -> Heard? {
    guard let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: true),
      let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(sound.count)), let to = buffer.int16ChannelData?[0] else { return nil }
    buffer.frameLength = buffer.frameCapacity
    for (i, s) in sound.enumerated() { to[i] = Int16(max(-1, min(1, s)) * 32767) }
    let engine = SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [], attributeOptions: [.transcriptionConfidence])
    let analyzer = SpeechAnalyzer(modules: [engine])
    let words = Task { () -> Heard in
      var heard = Heard(), apart = true
      for try await part in engine.results where part.isFinal {
        heard.text += String(part.text.characters)
        for run in part.text.runs {
          // One word can come in two pieces.
          for c in part.text[run.range].characters {
            if c.isWhitespace { apart = true; continue }
            if apart { heard.words.append(("", 1)); apart = false }
            heard.words[heard.words.count - 1].word.append(c)
            heard.words[heard.words.count - 1].sure = min(heard.words.last!.sure, run.transcriptionConfidence ?? 1)
          }
        }
      }
      heard.text = heard.text.trimmingCharacters(in: .whitespacesAndNewlines)
      return heard
    }
    do {
      let input = AsyncStream<AnalyzerInput> { $0.yield(AnalyzerInput(buffer: buffer)); $0.finish() }
      if let end = try await analyzer.analyzeSequence(input) { try await analyzer.finalizeAndFinish(through: end) } else { await analyzer.cancelAndFinishNow() }
      return try await words.value
    } catch {
      words.cancel()
      return nil
    }
  }
}
