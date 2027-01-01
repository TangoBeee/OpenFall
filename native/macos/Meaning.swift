import Foundation

/// What the words of a sentence mean for Openfall.
extension Ear {
  static func words(_ text: String) -> [String] {
    text.replacingOccurrences(of: "’", with: "'").lowercased().split { !$0.isLetter && !$0.isNumber && $0 != "'" }.map(String.init)
  }
  /// The hearings that differ from the first in more than spelling marks.
  static func different(_ said: String, _ others: [String]) -> [String] {
    var seen: Set = [words(said).joined(separator: " ")]
    return others.filter { !words($0).isEmpty && seen.insert(words($0).joined(separator: " ")).inserted }.prefix(4).map { $0 }
  }

  // MARK: Is the sentence over?

  /// Seconds without new words before a sentence counts as finished. `finished` is what the
  /// voice says, when known. It is sometimes wrong, so it shortens or lengthens the wait only;
  /// words that plainly ask for more ("order a cable and") count more.
  static func patience(_ text: String, _ finished: Double? = nil) -> Double {
    if unfinished(text, finished) || bareOpen(text) { return 2.5 }
    if let finished {
      if finished >= 0.8 { return 0.35 }
      if finished < 0.2 { return 1.2 }
    }
    // A whole sentence starts at once. If more follows, it joins the task that just started.
    return words(text).count >= 3 ? 0.5 : 0.8
  }
  /// Does the last word ask for another one? "Up", "this" or "me" may do so ("pick up …") and end a
  /// sentence just as often ("volume up", "who is this"): there the voice decides.
  static func unfinished(_ text: String, _ finished: Double? = nil) -> Bool {
    let hanging: Set<String> = ["and", "then", "also", "or", "but", "to", "the", "a", "an", "for", "with", "of", "from",
                                "my", "under", "into", "by", "at", "open", "search", "find", "add", "buy", "order", "new", "some", "launch", "go"]
    let either: Set<String> = ["up", "this", "that", "me", "something"]
    guard let last = words(text).last else { return false }
    return hanging.contains(last) || either.contains(last) && finished ?? 0 < 0.8
  }
  /// Only "open something": people often pause here to watch it open, then go on.
  static func bareOpen(_ said: String) -> Bool {
    let text = bare(said)
    return text.range(of: #"^(hey |ok |okay |please |can you |could you |openfall,? )*(open|launch|go to) [^\s,]+( [^\s,]+){0,2}[.?!]?$"#,
               options: [.regularExpression, .caseInsensitive]) != nil
      && text.range(of: #"\b(and|then)\b"#, options: [.regularExpression, .caseInsensitive]) == nil
  }

  // MARK: Its name

  /// Its name, also the ways speech recognition writes it. Alone or before a request.
  /// With some accents it is written "Aapan phone" or "Up and fall"; "open phone" and "often fall"
  /// are the name only when a command or a question follows, and so is a doubled "open open".
  static let name = #"^(hey |hi |ok |okay |he |hey, )?((open|aapan|apan|aap|upon|up and|up) ?(fall|falls|fault|fold|foal|fowl|fal)\b|(aapan|apan) (phone|fone|full|for|fell|fault|call)\b|open (full|for|four|file|ball|fell)$|((open|aap|upon|up and) (phone|fone|full|call)|(often|i|top|top and) (fall|full|phone)),?(?= (open|close|click|search|find|add|remove|play|go to|send|message|reply|order|buy|book|write|type|create|scroll|show|turn|what|how|where|when|who|why|can you|please) \w| (stop|cancel|wait)\b)|open(?= open \w))[\s,.!?]*"#
  static func named(_ text: String) -> Bool { text.range(of: name, options: [.regularExpression, .caseInsensitive]) != nil }
  /// The sentence without its name in front.
  /// "Cuando diga …", "wenn ich … sage": a shortcut of one's own is told. The engine reads the rest.
  static func namesShortcut(_ low: String) -> Bool {
    if ["cuando diga ", "cuando digo ", "cuando yo diga ", "quand je dis ", "lorsque je dis ", "quando eu disser ", "quando eu digo ", "quando eu falar "].contains(where: low.hasPrefix) { return true }
    if low.hasPrefix("wenn ich ") { return low.split(whereSeparator: { " ,".contains($0) }).dropFirst(2).contains("sage") }
    return ["जब मैं ", "jab main ", "jab mai "].contains(where: low.hasPrefix)
      && low.split(whereSeparator: { " ,".contains($0) }).dropFirst(2).contains { ["कहूँ", "कहूं", "बोलूँ", "बोलूं", "kahun", "kahoon", "kahu", "bolun", "bolu", "boloon"].contains(String($0)) }
  }

  static func bare(_ text: String) -> String {
    let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
    guard let r = text.range(of: name, options: [.regularExpression, .caseInsensitive]) else { return text }
    return String(text[r.upperBound...])
  }

  // MARK: Is it for Openfall?

  /// The moment a sentence is said in.
  struct Moment {
    /// A task is under way.
    var running = false
    /// It is one that goes on, as "keep replying" does: most of the time it only waits for somebody else, for hours
    /// if need be. What is said in the room is judged then as it is between two tasks. "Stop" stops it all the same.
    var stands = false
    /// It is at work, and what is said now is most likely about that.
    private var works: Bool { running && !stands }
    /// Seconds since the last exchange ended.
    var since = Double.infinity
    /// Openfall asked something.
    var asked = false
    /// The person has just clicked the microphone.
    var first = false
    /// They have just said its name, and nothing else yet.
    var called = false
    /// People have been talking here for a while, or a film is on.
    var busy = false
    /// A call is going on, or the Mac itself is talking: only its name counts.
    var aside = false
    /// How sure recognition was of the words, where that is known.
    var sure: Double?
    /// What the task is about: the request, as it was said.
    var about = ""
    var playing = false
    var recent: Bool { !running && !aside && !playing && since < 90 && (sure ?? 0) >= Moment.clear }
    /// How long after an exchange a sentence may be about it.
    static let attention = 45.0
    var near: Bool { works || first || called || since < Moment.attention }
    /// And for how long the person is taken to be working with Openfall. Words alone do not tell then:
    /// "ask him how he is doing" is said to people as well. Its agent, which knows what was asked before
    /// and sees the screen, finds out whether a sentence was for it, unless it is plainly talk.
    static let session = 300.0
    var together: Bool { (works || since < Moment.session) && !busy && !aside }
    /// Below this it is plainly talk: 97 of 100 things people go on with are above.
    static let maybe = 0.15
    /// From here on the words are what was said. Another language pressed into English words, a
    /// voice from the next room or a film stay below.
    static let clear = 0.7
    /// "It's not our turn to draw", "why are you clicking there": a remark on what is being done just now. It sounds
    /// like talk between people, and it is what they most want to be heard. The agent finds out whether it was for it.
    func remark(_ words: [String]) -> Bool {
      // Remarks that were left alone make it look as if people were talking here: that must not silence the next one.
      guard works || recent, !aside, sure ?? 1 >= (busy ? 0.85 : 0.8), (3...60).contains(words.count) else { return false }
      let points: Set<String> = ["it's", "its", "that's", "you", "your", "you're", "our", "we", "we're", "my", "not", "don't", "isn't", "doesn't", "didn't", "wrong", "why", "instead", "should", "can", "could", "please", "now", "close", "leave", "exit", "stop", "play", "just", "try", "skip", "no", "let's"]
      guard words.contains(where: points.contains) else { return false }
      func root(_ w: String) -> String { String(w.prefix(4)) }
      let doing: Set<String> = ["clic", "draw", "gues", "type", "typi", "scro", "curs", "mous", "butt", "scre", "pres", "drag", "pain", "colo", "answ", "turn", "clos", "exit", "play", "word", "lett", "hint", "roun", "skip", "spel", "pict", "wind", "page"]
      let small: Set<String> = ["that", "this", "with", "have", "from", "what", "then", "them", "they", "when", "some", "your", "plea", "just", "like", "keep", "open", "make", "want", "will", "ther", "tell", "abou", "it's"]
      let said = Set(words.filter { $0.count > 3 }.map(root))
      return !said.isDisjoint(with: doing) || !said.subtracting(small).isDisjoint(with: Ear.words(about).filter { $0.count > 3 }.map(root))
    }
    /// How much a sentence has to sound like a request before it counts as one. Who has just had
    /// something done may go on in few words; with every second that passes it is more likely that
    /// they talk with someone else.
    func limit(_ text: String) -> Double {
      let limit = works ? (Ear.stepsIn(text) ? 0.3 : 0.5) : near ? min(0.75, 0.5 + max(0, since - 15) / 120) : busy ? 0.9 : 0.75
      guard let sure, sure < Moment.clear else { return limit }
      return sure < 0.55 ? 0.99 : max(limit, 0.85)
    }
  }
  enum Meaning: Equatable {
    case ignore, stop, sleep, wake
    /// Meant for it, but not understood.
    case unclear
    case request(String)
  }
  static let stops: Set<String> = ["stop", "stop it", "stop stop", "wait stop", "no stop", "please stop", "stop that", "stop now", "cancel", "cancel that", "cancel it", "never mind", "nevermind", "abort",
    "stopp", "halt", "anhalten", "aufhören", "hör auf", "abbrechen", "para", "para ya", "pare", "parar", "detente", "detén", "alto", "basta", "basta así", "cancela", "cancelar", "pará",
    "arrête", "arrêtez", "arrête toi", "arrête ça", "arrêtez ça", "stoppe", "annule", "annuler", "ferma", "fermati", "fermo", "annulla", "stoppen", "hou op", "annuleer", "stoppa", "sluta", "avbryt",
    "przestań", "zatrzymaj", "zatrzymaj się", "anuluj", "dur", "durdur", "iptal", "iptal et", "стоп", "остановись", "стой", "хватит", "отмена", "зупинись", "досить", "скасувати",
    "रुको", "रोको", "रुक जाओ", "रुकिए", "रोक दो", "बंद करो", "बस करो", "स्टॉप", "ruko", "roko", "rok do", "ruk jao", "band karo", "bas karo", "থামো", "நிறுத்து", "ఆపు",
    "توقف", "قف", "إلغاء", "עצור", "止めて", "とめて", "やめて", "停止", "ストップ", "キャンセル", "中止", "停", "停下", "停下来", "取消", "멈춰", "그만", "중지", "취소", "berhenti", "dừng lại"]
  /// These also begin a sentence ("para mañana …"): they stop only when nothing follows.
  static let halfway: Set<String> = ["para", "pare", "alto", "dur", "halt", "停", "取消", "cancelar", "annuler", "abbrechen", "إلغاء", "취소"]

  static let stopNegations: Set<String> = ["don't", "dont", "not", "never", "until", "till", "mat", "मत", "नहीं", "nahi", "nahin", "no", "ne", "pas", "nicht", "não", "nao"]
  static let stopClauses = ".,;!?।"
  static let stopSeparators = ".,;!?।-¡¿"

  static func stopWords(_ text: String) -> [String] {
    text.replacingOccurrences(of: "’", with: "'").lowercased()
      .split { $0.isWhitespace || stopSeparators.contains($0) }.map(String.init)
  }

  static func negatedStop(_ text: String) -> Bool {
    let plain = stopWords(text).joined(separator: " ")
    if stops.contains(plain) { return false }
    let clauses = text.split { stopClauses.contains($0) }.map { stopWords(String($0)) }.filter { !$0.isEmpty }
    return clauses.last.map { !Set($0).isDisjoint(with: stopNegations) } ?? false
  }

  static func isStop(_ text: String) -> Bool {
    let plain = stopWords(text).joined(separator: " ")
    if stops.contains(plain) { return true }
    let clauses = text.split { stopClauses.contains($0) }.map { stopWords(String($0)) }.filter { !$0.isEmpty }
    guard clauses.count == 2, !Set(clauses[0]).isDisjoint(with: stopNegations),
      stops.contains(clauses[0].filter { !stopNegations.contains($0) }.joined(separator: " ")) else { return false }
    return stops.contains(clauses[1].joined(separator: " "))
  }

  static func meaning(_ text: String, _ moment: Moment) -> Meaning {
    var rest = text.trimmingCharacters(in: .whitespacesAndNewlines)
    var called = false
    if let r = rest.range(of: name, options: [.regularExpression, .caseInsensitive]) {
      called = true
      rest = String(rest[r.upperBound...])
    }
    let all = words(rest)
    if all.isEmpty { return called ? .wake : .ignore }
    // "Open Amazon and …" is sometimes heard as "Openfall Amazon and …": a bare name first, then a joining word or the end.
    if called, let first = all.first, !verbs.contains(first), !text.contains("?"),
       let r = rest.range(of: #"^[a-z0-9.\-]+( [a-z0-9.\-]+)?(?=$|[.,]| and | then )"#, options: [.regularExpression, .caseInsensitive]),
       !isStop(rest), !["stop", "cancel", "wait", "yes", "no", "never", "please", "what", "how", "why", "can", "go", "mic"].contains(first), !rest[r].isEmpty {
      rest = "open " + rest
    }
    let plain = all.joined(separator: " ")
    // "Go to sleep" is also said to a child.
    if ["stop listening", "mic off", "microphone off"].contains(plain) && !moment.aside
      || ["stop listening", "go to sleep", "mic off", "microphone off"].contains(plain) && called { return .sleep }
    if moment.running, !called {
      // Its name alone, as it is often written: nobody opens the Phone app in the middle of a task.
      if plain.range(of: "^(open|aap|upon|up and|often|top|i) (phone|fone|full|fall|call)$", options: .regularExpression) != nil { return .wake }
      // "Open full stop": the name was lost, the word that counts was not.
      let few = all.count <= (["hey", "he", "ok", "okay"].contains(all[0]) ? 4 : 3)
      if few, all.last == "stop", all[0] == "open" || !verbs.contains(all[0]), !negatedStop(rest), Set(all).isDisjoint(with: ["bus", "non", "next", "last", "first"]) { return .stop }
    }
    if isStop(rest) {
      if moment.running { return .stop }
      // The task it was meant for has just ended. Later it is about something else, like a song.
      return called || moment.since > 3 && moment.near && !moment.aside ? .request(rest) : .ignore
    }
    if called { return .request(rest) }
    if moment.aside && !moment.called { return .ignore }
    // The answer to a question, and what is said right after a click on the microphone, can be anything.
    if moment.asked && !moment.running && moment.since < 30 || (moment.first || moment.called && !moment.aside) && (!fillers.contains(plain) || greetings.contains(plain)) {
      // Better ask again than do something with words that nobody said.
      return moment.sure ?? 1 < 0.45 && !certain(rest) ? .unclear : .request(rest)
    }
    // "Hello?": who has just been working with it wants to know whether it hears them.
    if greetings.contains(plain), moment.together, moment.sure ?? 1 >= 0.55 { return .request(rest) }
    if all.count == 1, all[0].allSatisfy(\.isASCII) { return moment.near && alone.contains(all[0]) ? .request(rest) : .ignore }
    let score = likely(rest, near: moment.near)
    if score >= 0.75 && score >= moment.limit(rest) { return .request(rest) }
    let near = moment.near || !moment.together ? score : likely(rest, near: true)
    if moment.together || moment.running && !moment.stands {
      // A low score by itself is common for a refinement. Personal conversation also
      // gets a boost from context, even when it has no connection to the task.
      if near < 0.75, all.count >= 4, all.contains("you") || all.contains("me"),
        !all.contains(where: verbs.contains), !["can", "could", "would", "will", "please"].contains(all[0]),
        !stepsIn(rest), likely(rest) < 0.1, !moment.remark(all) { return .ignore }
      if (moment.recent || moment.running && !moment.stands && !moment.busy && !moment.playing),
        moment.sure ?? 0 >= Moment.clear, !Set(all).isSubset(of: polite),
        near >= Moment.maybe || adjustment(all) { return .request(rest) }
    }
    if score >= moment.limit(rest) { return .request(rest) }
    // During a task most of what is said is about that. What is more likely for it than not, though it was heard badly, and
    // what was heard well and may be for it, goes to the agent as something in doubt: people who talk beside it change nothing.
    if moment.running, !moment.stands, !Set(all).isSubset(of: polite) {
      let sure = moment.sure ?? 1
      if sure >= Moment.clear && near >= 0.1 || sure >= 0.4 && near >= 0.6 && all.count > 1 { return .request(rest) }
    }
    return moment.together && moment.sure ?? 1 >= Moment.clear && !Set(all).isSubset(of: polite) && near >= Moment.maybe || moment.remark(all) ? .request(rest) : .ignore
  }
  private static func adjustment(_ words: [String]) -> Bool {
    guard let last = words.last, ["up", "down", "left", "right", "higher", "lower", "faster", "slower"].contains(last) else { return false }
    return words.count <= 6 && words.dropLast().allSatisfy { ["a", "little", "bit", "more", "much", "further", "farther", "slightly", "just", "please"].contains($0) }
  }

  /// 0 to 1: how much a sentence sounds like something said to a computer. Shortly after a
  /// request "the cheaper one" does too.
  static func likely(_ text: String, near: Bool = false) -> Double {
    // "Okay, so …" says nothing about who is meant.
    let text = text.replacingOccurrences(of: #"^((hey|hi|ok|okay|so|well|um|uh|now|and|then|please|also)\b[\s,]*)+(?=\S)"#, with: "", options: [.regularExpression, .caseInsensitive])
    if certain(text) { return 1 }
    guard let score = Meant.shared.score(text) else { return words(text).first.map(verbs.contains) == true ? 1 : near ? 0.4 : 0 }
    return near ? max(score, Meant.shared.score(text, after: true) ?? 0) : score
  }
  /// "Open …" and the like with an app of this Mac, a well-known site or a web address: there is
  /// nothing to guess.
  static func certain(_ text: String) -> Bool {
    guard let verb = text.range(of: #"^((can|could|would) you |please |just )*(open|launch|start|close|quit|switch to|go to|go back to|bring up|hide|minimi[sz]e) (up )?(the |my )?"#,
                                options: [.regularExpression, .caseInsensitive]) else { return false }
    let rest = text[verb.upperBound...].split(separator: " ")
    return (0..<min(4, rest.count)).contains { i in
      let last = rest[i], next = i + 1 < rest.count ? rest[i + 1].lowercased() : ""
      guard next.isEmpty || ",.!?".contains(last.last!) || ["and", "then", "in", "on", "app", "website", "window", "again", "now", "please"].contains(next) else { return false }
      return Vocabulary.known.contains(Vocabulary.plain(rest[...i].joined()))
        || i == 0 && last.range(of: #"^([a-z0-9-]+\.)+[a-z]{2,}[.,!?]*$"#, options: [.regularExpression, .caseInsensitive]) != nil
    }
  }
  /// Left alone as talk in the room, but it may have been meant for Openfall.
  static func perhaps(_ text: String, _ moment: Moment, minimum: Double = 0.33) -> Bool {
    guard minimum.isFinite, !moment.aside, !moment.playing, !moment.busy, moment.sure ?? 0 >= Moment.clear else { return false }
    let said = words(text).drop(while: { ["hey", "hi", "ok", "okay", "so", "well", "um", "uh", "now", "and", "then", "please", "also"].contains($0) })
    guard said.count > 1, !named(text), !talk(said.joined(separator: " ")), let first = said.first,
      verbs.contains(first) || ["where", "when", "how", "what", "which", "why"].contains(first) else { return false }
    let score = likely(text, near: moment.near)
    return score >= minimum && score < moment.limit(text) && meaning(text, moment) == .ignore
  }
  /// Plainly said to someone else. One word, or a request it did not hear well, is no sign of that.
  static func talk(_ text: String) -> Bool {
    let said = words(bare(text))
    return said.count >= 3 && !verbs.contains(said[0]) && likely(bare(text)) < 0.45
  }
  /// Does this sound like someone stepping in ("no, …", "wait", "why are you …")?
  static func stepsIn(_ text: String) -> Bool {
    ["no", "not", "don't", "wait", "hold", "actually", "instead", "stop", "why", "wrong", "hey", "openfall"].contains(words(text).first ?? "") || named(text)
  }
  /// Said while thinking, or to be polite.
  static let fillers: Set<String> = ["um", "uh", "er", "hm", "hmm", "mm", "mhm", "ah", "oh", "okay", "ok", "yeah", "yes", "yep", "no", "nope", "well", "so", "right", "hello", "hi", "hey", "thanks", "thank you"]
  static let greetings: Set<String> = ["hello", "hi", "hey", "hello hello", "hi there", "hey there", "hello there", "namaste", "नमस्ते", "हेलो", "हैलो", "can you hear me", "are you there", "do you hear me", "are you listening", "hello can you hear me"]
  /// Sentences of nothing but these ask for nothing: "yeah okay", "thank you so much".
  static let polite = fillers.union(["thank", "you", "i", "see", "very", "much", "nice", "good", "great", "cool", "wow", "haha", "it's", "that's", "is", "it", "that", "fine", "sure"])
  /// One word that says it all, when Openfall was just busy with something.
  static let alone: Set<String> = [
    "pause", "play", "resume", "continue", "next", "previous", "back", "skip", "mute", "unmute", "undo", "redo", "refresh", "reload", "louder", "quieter",
    "faster", "slower", "bigger", "smaller", "again", "submit", "enter", "send", "save", "wait", "wrong", "close", "scroll", "more", "less", "lower", "higher"]
  /// Words that begin a request.
  static let verbs: Set<String> = [
    "open", "close", "click", "press", "tap", "search", "find", "add", "remove", "delete", "buy", "order", "play", "pause", "type", "write",
    "send", "go", "scroll", "select", "choose", "pick", "show", "change", "set", "turn", "book", "create", "make", "copy", "paste", "save",
    "undo", "redo", "try", "skip", "launch", "start", "draw", "use", "fill", "switch", "move", "read", "reply", "download",
    "get", "give", "tell", "ask", "help", "check", "look", "continue", "do", "bring", "put", "watch", "listen", "call", "email", "message", "text",
    "remind", "translate", "summarize", "summarise", "explain", "compare", "describe", "calculate", "convert", "count", "list", "rename", "sort", "filter",
    "point", "circle", "where", "where's", "highlight", "insert", "replace", "edit", "fix", "format", "draft", "compose", "attach", "forward", "share", "post", "upload", "install",
    "uninstall", "update", "export", "import", "print", "merge", "drag", "resize", "crop", "rotate", "zoom", "archive", "clear", "empty", "pin", "unpin",
    "schedule", "reschedule", "cancel", "reserve", "track", "join", "subscribe", "unsubscribe", "mute", "unmute", "increase", "decrease", "raise", "lower",
    "enable", "disable", "connect", "disconnect", "hide", "minimize", "minimise", "maximize", "maximise", "quit", "restart", "refresh", "reload",
    "navigate", "visit", "browse", "google", "rewind", "stream"]

  /// The same sentence was written down in several ways, and an accent can make the first one
  /// nonsense: "I've been told open Amazon" was "Openfall, open Amazon". The one that sounds most
  /// like a request counts, the first one when they are about even. A "stop" in any of them stops.
  static func best(_ said: String, _ others: [String], _ moment: Moment) -> (String, [String]) {
    func worth(_ text: String) -> Double {
      switch meaning(text, moment) {
      case .stop: 3
      case .ignore, .unclear: 0
      // Its name alone is nothing to improve on.
      case .wake, .sleep: 2
      case .request(let rest): named(text) ? 2 : 1 + likely(rest, near: moment.near)
      }
    }
    let first = worth(said)
    guard let better = others.max(by: { worth($0) < worth($1) }), worth(better) > (first == 0 ? 0 : first + 0.15),
      // It is sure of the words: another hearing counts only when it has the name or a "stop" in it.
      moment.sure ?? 0 < Moment.clear || worth(better) >= 2 else { return (said, others) }
    return (better, [said] + others.filter { $0 != better })
  }
}

/// Only a whole answer belongs to the short question on the island.
struct ListeningCues {
  private var declined = 0
  private var until = -Double.infinity
  mutating func decline(_ now: Double) {
    declined = now < until ? declined + 1 : 1
    until = now + 600
  }
  mutating func addressed() { declined = 0 }
  func minimum(_ now: Double) -> Double {
    if now >= until || declined == 0 { return 0.33 }
    return declined == 1 ? 0.48 : .infinity
  }
  private var last = -Double.infinity
  private var recent: [String: Double] = [:]
  mutating func take(_ text: String, _ now: Double, muted: Bool = false, aside: Bool = false, playing: Bool = false, delay: Double = 0) -> Bool {
    guard delay <= 0.5, !muted, !aside, !playing, now - last >= 10 else { return false }
    recent = recent.filter { now - $0.value < 90 }
    let key = Ear.words(text).joined(separator: " ")
    guard recent[key] == nil else { return false }
    recent[key] = now
    last = now
    return true
  }
  static func audible(_ text: String, clear: Bool) -> Bool {
    guard clear, !Ear.talk(text) else { return false }
    let words = Ear.words(Ear.bare(text))
    return words.count >= 3 || words.first.map(Ear.verbs.contains) == true || Ear.likely(text, near: true) >= 0.45
  }
  static let lifetime = 6.0
  enum Reply { case take, leave, wait, other }
  static func reply(_ text: String, to kept: String, age: Double, sure: Double?, others: [String] = []) -> Reply {
    guard age < lifetime, let yes = answer(text, to: kept) else { return .other }
    guard sure ?? (Ear.named(text) ? 1 : 0) >= Ear.Moment.clear else { return .wait }
    return yes && !others.contains(where: { answer($0, to: kept) == false }) ? .take : .leave
  }
  private static func answer(_ text: String, to kept: String) -> Bool? {
    let words = Answer.words(Ear.bare(text)), line = words.joined(separator: " ")
    if words.isEmpty { return Ear.named(text) ? true : nil }
    if Answer.nos.contains(line) { return false }
    if words == Answer.words(Ear.bare(kept)) { return true }
    if words.count <= 3 && (Answer.yeses.contains(line) || ["ok", "okay", "sure"].contains(line)) { return true }
    return nil
  }
}
