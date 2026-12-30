import AVFoundation
import AppKit

/// What the person says to a question. Only a plain yes is a yes; whatever is not plain leaves the
/// step undone.
enum Answer: Equatable {
  /// `softly`: a word that people also say while they only listen to someone.
  case yes(softly: Bool), all, no
  /// It was about the question, but nobody can be sure what it meant.
  case unclear

  static func words(_ text: String) -> [String] { Ear.words(text.replacingOccurrences(of: "’", with: "'")) }

  /// Reads an answer to the question `asked`; nil when the words are about something else, or say
  /// more than yes or no. With `echo` it may still be the question itself, from the loudspeakers:
  /// then the question's own words are none of theirs.
  static func of(_ said: String, _ asked: String, echo: Bool = false) -> Answer? {
    let own = words(asked), question = " " + own.joined(separator: " ") + " ", mine = Set(own)
    var rest = words(Ear.bare(said))
    // "Yes. Yes, yes." is one word. Nobody says yes in a long sentence.
    rest = rest.enumerated().filter { $0.offset == 0 || rest[$0.offset - 1] != $0.element }.map(\.element)
    guard !rest.isEmpty, rest.count <= 12 else { return nil }
    let deal = own.contains(where: buys.contains)
    var (yes, soft, no, all, other) = (0, 0, 0, false, 0), at = 0
    while at < rest.count {
      var length = 0
      for n in stride(from: min(5, rest.count - at), through: 1, by: -1) {
        let part = rest[at..<at + n].joined(separator: " ")
        if echo, question.contains(" " + part + " ") { continue }
        if every.contains(part) { all = true } else if directNo.contains(part) || nos.contains(part) { no += 1 } else if directYes.contains(part) || yeses.contains(part) { yes += 1 } else if softer.contains(part) { soft += 1 } else { continue }
        length = n
        break
      }
      if length == 0, !small.contains(rest[at]), !mine.contains(rest[at]), !(deal && buys.contains(rest[at])) { other += 1 }
      at += max(1, length)
    }
    if other > 0 { return nil }
    if no > 0 { return yes + soft > 0 || all ? .unclear : .no }
    if all { return .all }
    if yes > 0 || !echo && names(rest, own, question) { return .yes(softly: false) }
    return soft > 0 ? .yes(softly: true) : nil
  }
  /// "Order it" to "Place this order?": the deed itself, in words that the question does not have.
  /// Never while it may be the question that is heard, or it would answer itself.
  private static func names(_ said: [String], _ own: [String], _ question: String) -> Bool {
    // "Cancel it" may as well be meant for the task: that stops it, and does nothing.
    let asks = Set(own.filter { $0 != "cancel" && (Ear.verbs.contains($0) || deeds.contains($0)) })
    guard let at = said.firstIndex(where: { !small.contains($0) }), at + 1 < said.count, ["it", "them", "that", "the", "all", "now", "please"].contains(said[at + 1]) else { return false }
    return (asks.contains(said[at]) || buys.contains(said[at]) && !asks.isDisjoint(with: buys)) && !question.contains(" " + said[at] + " " + said[at + 1] + " ")
      && said.filter { own.contains($0) && !small.contains($0) }.count <= 2
  }
  /// "Hmm", "one second": they need a moment.
  static func thinks(_ said: [String]) -> Bool {
    let said = said.joined(separator: " ")
    return Ear.fillers.contains(said) || ["mm hmm", "wait", "hold on", "one second", "one sec", "one moment", "one minute", "a second", "just wait", "let's see", "let me", "ek minute", "ek second", "moment", "un momento", "attends", "warte"].contains(said)
  }
  /// The sentence after a yes or no in front: "yes, but make it two".
  static func goesOn(_ said: String) -> String? {
    let bare = Ear.bare(said)
    guard let r = bare.range(of: #"^((yes|yeah|yep|no|nope|nah|wait|okay|ok|sure|haan|nahi|nahin)\b[\s,.]*)+(?=[\p{L}\p{N}])"#, options: [.regularExpression, .caseInsensitive]) else { return nil }
    return String(bare[r.upperBound...])
  }
  /// Nearly nothing but the question's own words.
  static func echoes(_ said: String, _ asked: String) -> Bool {
    let own = Set(words(asked)), said = words(said).filter { !small.contains($0) }, same = said.filter(own.contains)
    return !same.isEmpty && Double(same.count) >= 0.75 * Double(said.count)
  }
  /// What was said besides the question's own words.
  static func besides(_ heard: String, _ asked: String) -> String {
    let own = Set(words(asked))
    return words(heard).filter { !own.contains($0) }.joined(separator: " ")
  }
  static func leaveRunning(_ said: String, _ count: Int) -> Bool {
    let words = Ear.words(Ear.bare(said))
    return (words.contains("stop") && Ear.negatedStop(said)) || (count > 1 && Ear.isStop(Ear.bare(said)))
  }
  static func stopsTask(_ heard: String, _ asked: String, _ count: Int) -> Bool {
    guard count == 1, !Ear.negatedStop(heard) else { return false }
    let extra = besides(heard, asked)
    return Ear.isStop(extra)
  }
  /// While the question is still being spoken: does an answer end what was heard? Its own words are none.
  static func interrupts(_ heard: String, _ asked: String) -> Bool {
    let own = Set(words(asked))
    return words(heard).suffix(3).contains { !own.contains($0) && (early.contains($0) || directNo.contains($0) || directYes.contains($0)) }
  }

  private static let buys: Set<String> = ["order", "buy", "pay", "book", "place", "purchase"]
  // In the languages that people speak to it, as speech recognition writes them.
  private static let early: Set<String> = ["yes", "yeah", "yep", "no", "nope", "stop", "cancel", "wait", "don't", "haan", "nahi", "nahin", "हाँ", "हां", "नहीं", "sí", "oui", "non", "ja", "nein", "nee", "sim", "não",
    "да", "нет", "はい", "いいえ", "是", "不", "네", "아니요", "نعم", "لا", "evet", "hayır", "tak", "nie", "nej"]
  static let directYes: Set<String> = ["yes", "sí", "oui", "ja", "sim", "हाँ", "हां", "haan"]
  static let directNo: Set<String> = ["no", "non", "nein", "não", "nao", "नहीं", "नही", "nahi", "nahin"]
  static let yeses: Set<String> = ["yes", "yeah", "yep", "yup", "yea", "yes please", "yes sir", "sure thing", "go ahead", "go for it", "do it", "do that", "do so", "of course", "please do", "confirm", "confirmed",
    "i confirm", "approve", "approved", "i approve", "proceed", "absolutely", "definitely", "affirmative", "allow", "allowed", "i do", "let's do it", "let's go", "you can", "you may", "be my guest",
    // As Indian English recognition writes "haan ji", "ji haan", "theek hai", "kar do", "bilkul".
    "haan", "haan ji", "haanji", "haji", "ji haan", "ji han", "ha ji", "theek hai", "thik hai", "theek", "kar do", "kardo", "kar de", "kar dijiye", "karo", "bilkul", "zaroor",
    "हाँ", "हां", "हाँ जी", "हां जी", "जी", "जी हाँ", "जी हां", "ठीक है", "कर दो", "करो", "कर दीजिए", "बिल्कुल", "ज़रूर", "हो", "হ্যাঁ", "ঠিক আছে", "ஆம்", "ஆமா", "சரி", "అవును", "సరే", "હા", "ਹਾਂ", "ಹೌದು", "ಸರಿ", "അതെ", "ശരി", "ہاں", "جی",
    "sí", "si", "claro", "dale", "vale", "adelante", "hazlo", "por supuesto", "de acuerdo", "oui", "ouais", "d'accord", "vas y", "allez y", "bien sûr", "ja", "ja bitte", "jawohl", "klar", "na klar", "gerne", "mach das", "mach es", "einverstanden",
    "sim", "pode", "pode ser", "faz isso", "está bem", "sì", "certo", "va bene", "fallo", "d'accordo", "jawel", "doe maar", "is goed", "да", "давай", "давайте", "конечно", "подтверждаю", "так", "tak", "jasne", "pewnie", "evet", "olur", "onayla",
    "نعم", "أيوه", "ايوه", "موافق", "أكيد", "כן", "בסדר", "ya", "iya", "boleh", "setuju", "lanjut", "có", "vâng", "đồng ý", "ใช่", "ได้", "ตกลง", "japp", "gärna", "visst",
    "はい", "はいお願いします", "お願いします", "いいよ", "いいです", "いいですよ", "ええ", "うん", "進めて", "やって", "是", "是的", "好", "好的", "可以", "行", "对", "没问题", "确认", "当然", "同意", "네", "예", "응", "그래", "좋아", "좋아요", "해줘", "해 줘"]
  /// People also say these while they only listen to someone.
  static let softer: Set<String> = ["okay", "ok", "sure", "fine", "good", "sounds good", "looks good", "alright", "all right", "correct", "that's right", "that's fine", "that's okay", "that's good", "it's fine", "it's okay", "go on", "continue",
    "no problem", "no worries", "not a problem", "why not", "perfect", "great", "oke", "oké", "tamam", "تمام", "хорошо", "ладно", "dobrze", "in ordnung", "tá bom", "prima", "accha", "acha", "अच्छा"]
  static let nos: Set<String> = ["no", "nope", "nah", "no no", "no thanks", "no thank you", "don't", "do not", "don't do it", "don't do that", "do not do it", "do not do that", "please don't", "not now", "not yet", "not really", "never", "not",
    "leave it", "leave that", "leave that out", "skip", "skip it", "skip that", "forget it", "no way", "of course not", "better not", "rather not", "i don't", "i don't want to", "i don't want that", "reject", "deny", "decline", "denied", "negative",
    "nahi", "nahin", "nehi", "nahi ji", "nahin ji", "mat karo", "mad karo", "mat kar", "mat karna", "nahi karo", "nahi karna", "nahin karna", "nahi chahiye", "nahin chahiye", "nahi chahi", "rehne do", "rahne do", "chhodo", "chodo",
    "नहीं", "नही", "ना", "मत करो", "मत करना", "रहने दो", "नहीं चाहिए", "नहीं करना", "छोड़ो", "नको", "না", "இல்லை", "வேண்டாம்", "లేదు", "వద్దు", "ના", "ਨਹੀਂ", "ಬೇಡ", "ಇಲ್ಲ", "വേണ്ട", "نہیں",
    "no gracias", "mejor no", "déjalo", "todavía no", "non", "non merci", "laisse", "pas maintenant", "nein", "nein danke", "nö", "lieber nicht", "lass das", "lass es", "nicht", "não", "nao", "não obrigado", "deixa", "no grazie", "lascia stare", "nee",
    "nee bedankt", "laat maar", "нет", "не надо", "не нужно", "ні", "не треба", "nie", "nie trzeba", "hayır", "olmaz", "istemiyorum", "لا", "لا شكرا", "לא", "tidak", "jangan", "nggak", "không", "ไม่", "ไม่เอา", "nej", "nei", "nej tack",
    "いいえ", "いや", "だめ", "ダメ", "しないで", "いらない", "結構です", "不", "不要", "不用", "不行", "别", "算了", "아니", "아니요", "아니오", "안돼", "안 돼", "하지마", "하지 마", "싫어"]
  static let every: Set<String> = ["yes to all", "yes for all", "yes to everything", "yes to all of them", "yes for all of them", "yes all", "yes all of them", "approve all", "approve them all", "all of them", "all of these", "them all", "do them all", "do all of them",
    "for all of them", "allow all", "always allow", "don't ask again", "do not ask again", "don't ask me again", "don't ask", "stop asking", "stop asking me", "sab", "sab kar do", "सब", "सब कर दो", "todo", "todos", "tous", "alle", "tutti"]
  private static let small: Set<String> = ["it", "that", "that's", "this", "the", "them", "these", "one", "please", "just", "now", "then", "for", "me", "to", "all", "do", "i", "i'm", "i've", "want", "wanna", "said", "told", "already", "you", "can", "may", "should", "will", "would",
    "is", "are", "am", "of", "and", "so", "um", "uh", "er", "hm", "hmm", "oh", "ah", "well", "hey", "openfall", "my", "like", "really", "with", "in", "on", "a", "an", "thanks", "thank", "again", "rupees", "rupee", "dollars", "euros", "pounds", "na", "ji", "yaar", "bhai", "bitte", "danke", "gracias",
    "por", "favor", "s'il", "te", "vous", "plaît", "merci", "per", "favore", "grazie"]
  private static let deeds: Set<String> = ["place", "pay", "approve", "allow", "accept", "confirm", "submit", "run", "sign", "leave", "end", "overwrite", "purchase", "shut", "throw", "follow", "deploy", "log", "erase", "reset", "trash", "discard"]
}

/// Openfall's voice. It asks its few questions with it and says nothing else.
final class Speaker: NSObject, AVSpeechSynthesizerDelegate {
  private lazy var voice: AVSpeechSynthesizer = { let voice = AVSpeechSynthesizer(); voice.delegate = self; return voice }()
  private var then: (() -> Void)?, turn = 0
  /// It speaks just now, and the microphone hears it.
  var on: Bool { then != nil }

  #if CHECK_UI
  var lastSpoken = ""
  #endif
  func say(_ text: String, then: @escaping () -> Void) {
    #if CHECK_UI
    lastSpoken = text
    #endif
    stop()
    self.then = then
    turn += 1
    #if !CHECK_UI
    let words = AVSpeechUtterance(string: text)
    words.voice = Self.best
    voice.speak(words)
    // The answer is waited for in any case, should the voice never say that it is through.
    DispatchQueue.main.asyncAfter(deadline: .now() + 6 + 0.13 * Double(text.count)) { [weak self, turn] in if self?.turn == turn { self?.done() } }
    #endif
  }
  func stop() {
    guard on else { return }
    then = nil
    #if !CHECK_UI
    voice.stopSpeaking(at: .immediate)
    #endif
  }
  /// It is through. Some loudspeakers are behind with it.
  private func ended() {
    let late = SoundUse.late
    if late == 0 { done() } else { DispatchQueue.main.asyncAfter(deadline: .now() + late) { [weak self, turn] in if self?.turn == turn { self?.done() } } }
  }
  func done() {
    let then = then
    self.then = nil
    then?()
  }
  func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
    DispatchQueue.main.async { [weak self, turn] in if self?.turn == turn { self?.ended() } }
  }
  /// The questions are in English: the voice the person has for it, a better one if they got one.
  static let best: AVSpeechSynthesisVoice? = {
    let here = Locale.current.language.region.map { "en-" + $0.identifier }
    let plain = [here, Optional("en-US")].compactMap { $0 }.lazy.compactMap { AVSpeechSynthesisVoice(language: $0) }.first
    let good = AVSpeechSynthesisVoice.speechVoices().filter { $0.language.hasPrefix("en") && $0.quality != .default }
    return good.first { $0.language == here } ?? good.first ?? plain
  }()
}

/// A step that only the person can allow, while it waits for their word.
struct Asking {
  let id = UUID()
  let n: Int, question: String
  /// From then on they can answer. What was heard before is not about it.
  var since = Double.infinity
  /// How often it was asked.
  var times = 1
  /// A yes already on its way may belong to “For me?”.
  var offerUntil = -Double.infinity
}

extension Composer {
  static let yesOrNo = "Yes or no?", yesByName = "Say “Openfall, yes” or “no”", yesTyped = "Type yes or no…"

  /// A step needs the person's word: the question is shown, and spoken when they talk with Openfall.
  func wonder(_ json: String) {
    guard let v = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any], let n = v["n"] as? Int, let raw = v["question"] as? String else { return }
    let question = running.count > 1 || owner?.group != nil ? owner.map { $0.label + ". " + raw } ?? raw : raw
    let until = offered ? max(heardAt + ListeningCues.lifetime, now + 2) : now - lastOfferEnd <= 2 ? now + 2 : -Double.infinity
    leaveOffer()
    asking = Asking(n: n, question: raw, offerUntil: until)
    // They can type it as well.
    field.isEnabled = true
    field.stringValue = ""
    ear?.whole = { Answer.of($0, raw) != nil }
    placeholder(ear == nil ? Self.yesTyped : moment.aside ? Self.yesByName : Self.yesOrNo)
    reply(question, about: v["about"] as? String ?? "", for: Self.patience)
    stayAwake()
    log("asked a question")
    ask(question)
  }
  /// As long as the engine waits, and a little more: it takes the question back itself.
  static let patience = 190.0

  /// Says it aloud, but never into someone's sentence, nor into a call: the others would hear it.
  private func ask(_ words: String, _ tries: Int = 0) {
    guard let q = asking else { return }
    guard let ear, !sounds.call, !SoundUse.muted, !NSWorkspace.shared.isVoiceOverEnabled else { asking?.since = now + 0.7; return }
    if tries < 8, !ear.text.isEmpty || now - ear.voiceAt < 0.4 && ear.busy < 0.8 {
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in if self?.asking?.id == q.id { self?.ask(words, tries + 1) } }
      return
    }
    if ear.text.isEmpty { ear.drop() }
    speaker.say(words) { [weak self] in
      guard self?.asking?.id == q.id else { return }
      let all = self?.ear?.sentence() ?? []
      self?.listenForIt(keeping: 0.15)
      self?.lookBack(all.dropLast(Int(0.15 * Sound.rate)))
    }
  }
  /// Who answers while the last word is still being spoken can only be heard together with it.
  private func lookBack(_ before: ArraySlice<Float>, _ tries: Int = 0) {
    guard let q = asking, !before.isEmpty else { return }
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
      guard let self, let ear = self.ear, let open = self.asking, open.id == q.id, open.since == q.since else { return }
      if self.now - ear.voiceAt < 0.7 { if tries < 5 { self.lookBack(before, tries + 1) }; return }
      _ = ear.hearAgain(before + ear.sentence()) { [weak self] heard in
        guard let self, let open = self.asking, open.id == q.id, open.since == q.since, !self.moment.aside, !self.isVoiceShortcut(Ear.bare(heard.text)), let answer = Answer.of(heard.text, q.question, echo: true) else { return }
        // How sure it was of the answer, not of the question.
        let sure = heard.words.filter { !Answer.besides($0.word, q.question).isEmpty }.map(\.sure).min() ?? 0
        if answer != .unclear, sure >= 0.6 { self.decide(answer) }
      }
    }
  }
  private func listenForIt(keeping seconds: Double) {
    guard asking != nil else { return }
    ear?.drop(keeping: seconds)
    asking?.since = now
  }
  /// While it speaks it hears itself. An answer in the middle of the question ends the question.
  func interrupted(_ text: String) {
    guard let q = asking, !Answer.leaveRunning(text, running.count), Answer.interrupts(text, q.question) else { return }
    speaker.stop()
    listenForIt(keeping: 1.2)
    if !cancelled, Answer.stopsTask(text, q.question, running.count) { ear?.drop(keeping: 0.2); stopRun() }
  }

  /// A finished sentence while a question is open. True when it was about that.
  func answered(_ said: String, _ others: [String], _ sure: Double?) -> Bool {
    if speaker.on { return true }
    guard let q = asking, now >= q.since else { return false }
    if ([said] + others).contains(where: { isVoiceShortcut(Ear.bare($0)) }) { return true }
    if Destination.words(Ear.bare(said)).first == "stop" && running.count + backlog.count > 1 { return false }
    if Answer.leaveRunning(said, running.count) { return true }
    if ["meanwhile","separately"].contains(Destination.words(Ear.bare(said)).first ?? "") { return false }
    let age = now - q.since, named = ([said] + others).contains(where: Ear.named), busy = moment.busy
    // In a call or a film a yes is for someone else, unless it has the name in front.
    if moment.aside, !named { return false }
    let ways = ([said] + others).map { Answer.of($0, q.question, echo: age < 2) }, rest = ways.dropFirst().compactMap { $0 }
    var answer: Answer
    if let first = ways[0] { answer = first } else {
      if age < 2, Answer.echoes(said, q.question) { return true }
      // They need a moment, and are at it.
      let few = Ear.words(said)
      if Answer.thinks(few) { if rest.isEmpty, age < 30 { asking?.since = now }; if rest.isEmpty { return true } }
      // "Yes, but make it two" goes on with the task, and the engine takes the question back.
      if let more = Answer.goesOn(said), named || age < 30 && Ear.likely(more, near: true) >= 0.3 || age < 10 && more.lowercased().hasPrefix("but ") {
        if let owner { work = owner }
        add(Ear.bare(said), others)
        return true
      }
      // Another hearing of a word or two has an answer in it, or it came at once and nobody can say
      // what it was: better ask than guess.
      let lost = few.count <= 2 && age < 5 && !busy && Ear.meaning(said, moment) == .ignore
      guard age < 10, few.count <= 3, !rest.isEmpty || lost else { return false }
      answer = .unclear
    }
    func agrees(_ a: Answer) -> Bool { a != .unclear && (a == .no) == (answer == .no) }
    if !rest.allSatisfy(agrees) || sure ?? 1 < (answer == .no ? 0.35 : 0.55) { answer = .unclear }
    // After a while, or while others talk here, a word like that may be meant for someone else.
    let fresh = answer == .yes(softly: true) ? 10.0 : answer == .no ? 60 : 30
    if !named, age > (busy ? fresh / 3 : fresh) {
      if busy { return false }
      answer = .unclear
    }
    if answer == .unclear { again() } else { decide(answer) }
    return true
  }
  /// It was not plain. It asks twice more; after that the question only stays where it can be read.
  private func again() {
    guard let q = asking, q.times < 3 else { return }
    asking?.times += 1
    asking?.since = .infinity
    log("asked again")
    ask(q.times == 1 ? "Sorry, say that again?" : q.question)
  }
  /// Written into the field while a question is open. Other words go on with the task.
  func typedAnswer(_ text: String) {
    guard let q = asking, !text.isEmpty else { return }
    field.stringValue = ""
    guard !isVoiceShortcut(Ear.bare(text)) else { return }
    if Destination.words(Ear.bare(text)).first == "stop" { route(Ear.bare(text), spoken: false); return }
    switch Answer.of(text, q.question) {
    case .unclear?: break
    case let answer?: decide(answer, typed: true)
    case nil:
      let previous = work
      defer { work = previous }
      if let owner { work = owner }
      add(text, [])
      settled(q.n)
    }
  }
  private func decide(_ answer: Answer, typed: Bool = false) {
    guard let q = asking else { return }
    if !typed && answer != .no && now < q.offerUntil {
      asking?.offerUntil = -Double.infinity
      again()
      return
    }
    answerOwner(answer == .no ? "no \(q.n)" : "yes \(q.n)" + (answer == .all ? " all" : ""))
    log("the question was answered")
    settled(q.n)
  }
  /// The question is over: answered, taken back, or the task has ended.
  func settled(_ n: Int? = nil) {
    guard let q = asking, n == nil || q.n == n else { return }
    asking = nil
    owner = nil
    DispatchQueue.main.async { [weak self] in self?.nextQuestion() }
    speaker.stop()
    ear?.whole = { _ in false }
    bubble.close()
    guard run != nil, !cancelled else { return }
    field.stringValue = ""
    field.isEnabled = true
    stopTyping()
    if [Self.yesOrNo, Self.yesByName, Self.yesTyped].contains(field.placeholderAttributedString?.string) { placeholder(progress, filler: true) }
  }
}
