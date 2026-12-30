#if CHECK_UI
import SwiftUI
import AVFoundation
import AppKit
import Metal

/// Checks of listening, without a microphone and without waiting: `OpenfallUI --check-voice`.
/// Time passes only when a check lets it, so hours of listening take a moment.

/// Speech recognition that writes what the check tells it to.
private final class Scripted: Writer {
  let fresh: Bool, tell: (String?, [String], Bool, Bool) -> Void
  var samples = 0, ended = false, cancelled = false
  init(_ fresh: Bool, _ tell: @escaping (String?, [String], Bool, Bool) -> Void) { self.fresh = fresh; self.tell = tell }
  func add(_ sound: AVAudioPCMBuffer) { samples += Int(sound.frameLength) }
  func end() { ended = true }
  func cancel() { cancelled = true }
  func write(_ words: String) { tell(words, [], false, false) }
  func finish(_ words: String?, _ others: [String] = []) { tell(words, others, true, false) }
  func fail() { tell(nil, [], false, true) }
}

/// A room with a listener in it.
private final class Room {
  let ear = Ear()
  private(set) var writers: [Scripted] = []
  var writer: Scripted { writers.last! }
  /// Recognition is there; without it none can be started.
  var works = true
  var said: [String] = [], others: [[String]] = [], sures: [Double?] = [], openings: [String] = [], troubles: [String?] = []
  var time = 5000.0
  /// What the second engine hears, and how finished the voice sounds.
  var again = "", sure = 0.95, finished: Double?
  /// It takes its time: what it hears comes when the check says so.
  var slowly = false, answer: ((Heard) -> Void)?
  func heardAgain() -> Heard { Heard(text: again, words: again.split(separator: " ").map { (String($0), sure) }) }

  init() {
    Ear.clock = { [unowned self] in time }
    ear.writer = { [unowned self] _, fresh, _, tell in
      guard works else { return nil }
      writers.append(Scripted(fresh, tell))
      return writer
    }
    ear.finished = { [unowned self] _ in finished }
    ear.hearAgain = { [unowned self] _, done in
      if slowly { answer = done; return true }
      if !again.isEmpty { done(heardAgain()) }
      return false
    }
    ear.onSaid = { [unowned self] words, also, clear in said.append(words); others.append(also); sures.append(clear) }
    ear.onOpening = { [unowned self] in openings.append($0) }
    ear.onTrouble = { [unowned self] in troubles.append($0) }
    ear.start(mic: false)
  }
  /// So many seconds go by with this much sound in the room. `each` is called at every step.
  func pass(_ seconds: Double, _ level: Float = 0.002, step: Double = 0.1, _ each: () -> Void = {}) {
    for _ in 0..<Int((seconds / step).rounded()) {
      time += step
      ear.hear(level, step)
      ear.tick()
      each()
    }
  }
  /// The same with sound that is kept, as from the microphone.
  func sound(_ seconds: Double, _ level: Float = 0.1) {
    for _ in 0..<Int((seconds * 10).rounded()) {
      time += 0.1
      let piece = AVAudioPCMBuffer(pcmFormat: Mic.format, frameCapacity: 1600)!
      piece.frameLength = 1600
      for i in 0..<1600 { piece.floatChannelData![0][i] = i % 2 == 0 ? level : -level }
      ear.take(piece)
      CFRunLoopRunInMode(.defaultMode, 0, false)
      ear.tick()
    }
  }
  /// Someone says a sentence; recognition writes it down as it is said, and its last words when asked.
  func say(_ words: String, _ final: String? = nil) {
    pass(1, 0.1)
    writer.write(words)
    let writing = writer
    pass(4) { if writing.ended, !writing.cancelled { writing.finish(final ?? words) } }
  }
}

/// Where a sentence ends.
func checkSentences() {
  func after(_ words: String, _ seconds: Double, voice: Float = 0.002, finished: Double? = nil) -> (ended: Bool, openings: [String]) {
    let room = Room()
    room.finished = finished
    room.pass(1, 0.1)
    room.writer.write(words)
    room.pass(seconds, voice)
    return (room.writers[0].ended, room.openings)
  }
  precondition(after("click save", 0.6).ended == false && after("click save", 1.1).ended)
  precondition(after("find a cheap cable", 0.7).ended, "a whole sentence starts sooner")
  // A pause after "open …" or in the middle of a sentence is not the end; nor is a voice still heard.
  let opening = after("open amazon", 1.7)
  precondition(!opening.ended && opening.openings == ["open amazon"])
  // Nothing opens while the voice still goes on: the rest may make it something else.
  precondition(after("open chess", 0.6, voice: 0.1).openings.isEmpty && after("open chess", 0.5).openings.isEmpty)
  let dot = Room()
  dot.pass(1, 0.1); dot.writer.write("open chess"); dot.pass(0.5, 0.1); dot.writer.write("open chess dot com"); dot.pass(0.9)
  precondition(dot.openings == ["open chess dot com"], "\(dot.openings)")
  precondition(!after("open amazon and search for", 1.7).ended)
  precondition(!after("click save", 1.7, voice: 0.1).ended)
  precondition(after("click save", 3.8, voice: 0.1).ended, "steady noise does not hold a request forever")
  // The voice shortens or lengthens the wait; words that ask for more win.
  precondition(!after("find a cheap cable", 0.9, finished: 0.05).ended && after("find a cheap cable", 1.4, finished: 0.05).ended)
  precondition(after("find a cheap cable", 0.5, finished: 0.95).ended && !after("find a cheap cable and", 1.7, finished: 0.95).ended)
  precondition(Ear.patience("एक सस्ता केबल ढूंढो", 0.95) < 0.4 && Ear.unfinished("open my"))
  precondition(Ear.bareOpen("Aapan fall open Amazon") && !Ear.bareOpen("Aapan fall open Amazon and search for pens"))
  precondition(Ear.namesShortcut("wenn ich feierabend sage, spiel musik") && Ear.namesShortcut("jab main kaam bolun to notes kholo") && !Ear.namesShortcut("wenn ich morgen komme"))
}

/// Who a sentence is for.
func checkListeningCues() {
  let kept = "find a purple lantern"
  func reply(_ said: String, _ age: Double = 1, _ sure: Double = 0.97, _ others: [String] = []) -> ListeningCues.Reply {
    ListeningCues.reply(said, to: kept, age: age, sure: sure, others: others)
  }
  for yes in ["Yes!", "yeah", "yes please", "sí", "oui", "Openfall", "Find a purple lantern."] {
    precondition(reply(yes, 5.9) == .take, yes)
  }
  precondition(reply("no") == .leave && reply("yes", 1, 0.95, ["no"]) == .leave)
  precondition(reply("yes", 1, 0.32) == .wait && reply("yes", 6) == .other)
  precondition(reply("yes we left it there") == .other && reply("open the blue folder") == .other)
  precondition(ListeningCues.reply("yes", to: kept, age: 1, sure: nil) == .wait)
  precondition(ListeningCues.audible(kept, clear: true) && !ListeningCues.audible(kept, clear: false))
  precondition(!ListeningCues.audible("she said it was fine", clear: true))
  var cues = ListeningCues()
  precondition(!cues.take(kept, 99, delay: 2.2))
  let usual = cues.minimum(99)
  cues.decline(100)
  precondition(cues.minimum(101) > usual)
  cues.decline(105)
  precondition(cues.minimum(704).isInfinite && cues.minimum(705) == usual)
  cues.addressed()
  precondition(cues.minimum(110) == usual)
  precondition(!cues.take(kept, 99, muted: true) && !cues.take(kept, 99, aside: true) && !cues.take(kept, 99, playing: true))
  precondition(cues.take(kept, 100) && !cues.take("something else", 109.9))
  precondition(!cues.take("Find a purple lantern!", 110) && cues.take("something else", 110))
  precondition(!cues.take(kept, 125) && cues.take(kept, 200))
}

func checkMeaning() {
  checkListeningCues()
  precondition(Meant.shared.score("open the calendar") != nil, "the model is in the app")
  func check(_ text: String, _ want: Ear.Meaning, running: Bool = false, since: Double = 900, asked: Bool = false, first: Bool = false, busy: Bool = false, aside: Bool = false) {
    let moment = Ear.Moment(running: running, since: since, asked: asked, first: first, busy: busy, aside: aside)
    let got = Ear.meaning(text, moment)
    if got != want { print("  \(text): \(got), not \(want); \(Ear.likely(text)) \(Ear.likely(text, near: true))"); failures += 1 }
  }
  var failures = 0
  var requests = 0
  func taken(_ all: [String], running: Bool = false, since: Double = 900, busy: Bool = false) {
    for t in all {
      check(t, .request(t), running: running, since: since, busy: busy)
      let m = Ear.Moment(running: running, since: since, busy: busy, sure: 0.98)
      precondition(Ear.meaning(t, m) == .request(t) && !Ear.perhaps(t, m), t)
      requests += 1
    }
  }
  func left(_ all: [String], running: Bool = false, since: Double = 900, busy: Bool = false, aside: Bool = false) {
    for t in all { check(t, .ignore, running: running, since: since, busy: busy, aside: aside) }
  }

  // Its name, also as recognition writes it in other accents; "open phone" alone is a real app.
  check("Openfall, open Amazon", .request("open Amazon"))
  check("hey open fall search for pens", .request("search for pens"))
  for name in ["Openfall", "hey open fall", "open for", "Open full"] { check(name, .wake) }
  check("open file menu", .request("open file menu"))
  // "Open Amazon" misheard as the name still opens Amazon.
  check("Openfall Amazon and order a cable", .request("open Amazon and order a cable"))
  check("Openfall Amazon", .request("open Amazon"))
  check("Openfall what is this", .request("what is this"))
  check("Openfall, ask Nandini", .request("ask Nandini"))
  for said in ["Aapan phone open Amazon", "Aapan fall open Amazon", "Open phone open Amazon", "Up and fall open Amazon", "Hey, open phone, open Amazon"] {
    check(said, .request("open Amazon"))
  }
  check("Aapan phone what is the time in Tokyo", .request("what is the time in Tokyo"))
  taken(["open phone", "open full screen", "open find my"])
  for said in ["Often fall open Amazon", "I fall open Amazon", "Open open Amazon", "Openfall open Amazon"] { check(said, .request("open Amazon")) }
  check("Top fall play some jazz", .request("play some jazz"))
  left(["I fall asleep on the sofa", "often fall ill in winter"])
  check("Hey, open phone, stop.", .stop, running: true)

  // No name is needed for what people ask of a computer, however long it has been quiet.
  taken(["open Amazon", "play some music", "show me the news", "search for a blue pen on Amazon", "please take a screenshot", "Rename this file to quarterly budget",
         "what is the weather in Delhi", "set a timer for ten minutes", "close this tab", "अमेज़न खोलो", "abre YouTube y pon música"])
  // Apps of this Mac, well-known sites and web addresses are certain.
  for app in Vocabulary.apps() { precondition(Ear.certain("open " + app) && Ear.certain("Close \(app)."), app) }
  taken(["open example.org", "quit Preview", "close whats app", "go to nytimes.com and read the news", "please open up Chat GPT", "switch to Slack, then reply"])
  precondition(!Ear.certain("open the door") && !Ear.certain("close your eyes and count") && !Ear.certain("did you open Amazon"))
  // Talk in the room is left alone, also when a task has just ended: that was what started tasks nobody asked for.
  let talk = ["did you see the game yesterday", "yes that works for me", "what are you doing for lunch", "hmm", "I see", "about 600", "up to 140 degrees",
              "take care of yourself", "I told him we would be late", "oh really, that is so nice", "she said it was fine", "yeah I think so too"]
  left(talk)
  // So are a song and a film. Soon after a task the words alone do not always tell: then its agent finds
  // out, and is told that nobody knows. Most of it stays here all the same.
  let film = ["I've been in love but I had a dream", "baby don't leave me now", "I'll be back in a minute", "we have to talk about this"]
  for since in [5.0, 60, 200] {
    let gone = (talk + film).filter { Ear.meaning($0, .init(since: since)) != .ignore }
    if gone.count > 4 || gone.contains(where: { Ear.likely($0, near: true) >= 0.75 }) { print("  \(since): \(gone.map { ($0, Ear.likely($0, near: true)) })"); failures += 1 }
  }
  left(talk + film, since: 400)
  let followups = [
    "keep going", "actually the second one", "only the ones from today", "in a new tab", "without the header",
    "same thing for Friday", "a bit faster", "one more like that", "please undo that", "not that one, the first one",
    "use the last one", "just the first paragraph", "a little smaller", "only the newest three", "with the dates too",
    "try the next one", "same as before", "now in Spanish", "make it a bit darker", "the other window",
    "go back one step", "leave out the last line", "sort by size", "a bit further down", "only the unread ones",
    "instead use the blue one", "the one on the left", "keep the title", "no, the next page", "and do the same for tomorrow"]
  let contexts = [Ear.Moment(since: 10, sure: 0.98), .init(since: 44, sure: 0.98), .init(since: 60, sure: 0.98),
                  .init(since: 89, sure: 0.98), .init(running: true, since: 30, sure: 0.98)]
  for m in contexts {
    for t in followups {
      precondition(Ear.meaning(t, m) == .request(t) && !Ear.perhaps(t, m), t)
    }
  }
  precondition(Ear.perhaps("please tell him I am late", .init(sure: 0.98)))
  var offered = 0, rooms = 0, takenRoom = 0
  for m in contexts + [Ear.Moment(since: 900, sure: 0.98), .init(since: 17, sure: 0.98), .init(since: 26, sure: 0.98),
            .init(since: 89, sure: 0.98), .init(running: true, since: 0, sure: 0.98)] {
    for t in talk + film {
      rooms += 1
      var partial = m
      partial.sure = nil
      precondition(Ear.meaning(t, partial) == .ignore, t)
      if Ear.meaning(t, m) != .ignore { takenRoom += 1 }
      else if Ear.perhaps(t, m) { offered += 1 }
    }
  }
  precondition(offered * 50 <= rooms && takenRoom == 0)
  // What goes on with the task is taken up without its name for some minutes, also where the same words could
  // be for somebody in the room. Not what was heard badly, or with sound from the Mac itself.
  let on = ["ask him how he is doing", "no, delete that one and write a new one", "reply to him also", "make the nose a bit bigger", "why did you stop", "now tell her that I am late", "that's not what I said",
            "if he writes again answer him", "you forgot the tail", "and the second one too", "it should be on the left"]
  for since in [5.0, 90, 250] { taken(on, since: since) }
  for t in on { for moment in [Ear.Moment(since: 90, sure: 0.5), .init(since: 90, aside: true)] where Ear.meaning(t, moment) != .ignore { print("  taken: \(t)"); failures += 1 } }
  // Soon after a task a follow-up needs no name; an answer to a question can be anything.
  taken(["and now add a coke", "the cheaper one", "make it bigger", "play some jazz instead", "no, the other one", "go back"], since: 5)
  check("the blue one", .request("the blue one"), since: 5, asked: true)
  check("yes", .request("yes"), since: 5, asked: true)
  // Right after a click on the microphone the next words are for Openfall.
  for said in ["something nice for my mother", "YouTube", "what about the weather"] { check(said, .request(said), first: true) }
  check("um", .ignore, first: true)
  // "Hello?": is it there at all? Right after the click, and while they work with it. Not to people in the room.
  for said in ["Hello", "hello?", "Can you hear me"] { check(said, .request(said), first: true); check(said, .request(said), since: 120) }
  for said in ["Hello", "hey"] { check(said, .ignore); check(said, .ignore, since: 60, aside: true) }

  // During a task: stop, corrections and additions, but not everything people say.
  for word in ["stop", "Cancel that", "Openfall stop", "wait, stop"] { check(word, .stop, running: true, since: 0) }
  // The name lost in an accent, and "stop" not. All of these were written down for "Openfall, stop".
  for said in ["Open full stop", "Often fall stop", "Top full stop", "Open phone stop", "Hey often full stop", "No, stop", "Openfall, stop.", "never mind", "Never mind."] { check(said, .stop, running: true, since: 0) }
  for said in ["Open fall", "Open phone", "Often fall"] { check(said, .wake, running: true, since: 0) }
  for said in ["don't stop", "Don’t stop", "dont stop", "do not stop", "don't stop until it's done", "never stop", "please don’t stop", "type a full stop", "the next stop"] { precondition(Ear.meaning(said, .init(running: true, since: 0)) != .stop, said) }
  precondition(!Ear.negatedStop("never mind"), "never mind must not be negated")
  precondition(!Ear.negatedStop("don't stop, stop now"), "trailing stop clause must not be negated")
  taken(["no the other one", "I wanted the cheaper one", "also add a coke", "not that, the blue one"], running: true, since: 0)
  left(["hmm", "mum is on the phone"], running: true, since: 0)
  // "Stop" said as the task ends was for the task; a little later it is for the song it started.
  check("stop", .ignore, since: 1)
  check("stop", .request("stop"), since: 20)
  check("stop", .ignore)
  check("pause", .request("pause"), since: 20)
  check("pause", .ignore)

  // In a call, or with sound from the Mac itself, only its name counts.
  left(["open the document", "stop", "search for the invoice", "stop listening"], since: 5, aside: true)
  check("Openfall, open the document", .request("open the document"), aside: true)
  // While people talk or a film is on, only what is plainly a request.
  taken(["open Amazon", "play some music"], busy: true)

  // Its name, a pause, then the request: that works there too. What others say then is still theirs.
  func called(_ text: String, _ want: Ear.Meaning) { precondition(Ear.meaning(text, .init(called: true, aside: true)) == want, text) }
  called("open the document", .request("open the document"))
  called("she said it was fine", .ignore)
  precondition(Ear.meaning("the blue one", .init(called: true)) == .request("the blue one"))

  // "Stop" in the languages people speak to it; one that also begins a sentence waits for its end.
  for said in ["Stopp!", "Hör auf", "Para", "Detente.", "Basta", "Arrête !", "Ferma", "Pare", "रुको", "रुक जाओ", "ruko", "стоп", "dur", "توقف", "止めて", "停止", "멈춰"] {
    check(said, .stop, running: true, since: 0)
    precondition(Ear.meaning(said, .init()) == .ignore, said)
  }
  precondition(Ear.meaning("para mañana compra leche", .init(running: true, since: 0)) != .stop)

  for said in ["mat roko", "मत रोको", "ne t’arrête pas", "não pare", "nicht stoppen"] {
    precondition(!Ear.isStop(said) && Ear.meaning(said, .init(running: true, since: 0)) != .stop, said)
  }
  for said in ["mat roko, ruko", "मत रोको। रुको।", "¡Para!", "arrête-toi"] {
    check(said, .stop, running: true, since: 0)
  }
  for said in Answer.directNo {
    precondition(Answer.of(said, "Send this?") == .no && Answer.interrupts(said, "Send this?"), said)
  }

  // A remark on what it does just now is for it to weigh up; talk about anything else is still talk.
  var play = Ear.Moment(running: true, since: 40, sure: 0.97, about: "Keep playing the game")
  for said in ["it's not our turn to draw", "why are you clicking there", "you are guessing the wrong word", "that's not the right colour", "we should guess first"] {
    if Ear.meaning(said, play) != .request(said) { print("  a remark left alone: \(said)"); failures += 1 }
  }
  // Many words are no sign of talk, and one that was heard badly may be a request all the same.
  for said in ["you are drawing it wrong because the word is umbrella and that has a handle so just add a handle at the bottom please", "can you please close the game now because I do not want to play it"] {
    if Ear.meaning(said, .init(running: true, since: 200, busy: true, sure: 0.97, about: "Keep playing")) != .request(said) { print("  a long remark left alone: \(said)"); failures += 1 }
  }
  if Ear.meaning("close the game now", .init(running: true, since: 200, busy: true, sure: 0.49, about: "Keep playing")) == .ignore { print("  badly heard request left alone"); failures += 1 }
  for said in ["she said it was fine", "are you coming to dinner tonight", "we leave at six I think", "he told me about his new car"] {
    if Ear.meaning(said, play) != .ignore { print("  talk taken: \(said)"); failures += 1 }
  }
  play.sure = 0.6; precondition(Ear.meaning("it's not our turn to draw", play) == .ignore)
  play = Ear.Moment(running: true, since: 40, busy: true, sure: 0.97); precondition(Ear.meaning("it's not our turn to draw", play) != .ignore)
  play.sure = 0.5; precondition(Ear.meaning("it's not our turn to draw", play) == .ignore)
  precondition(Ear.meaning("it's not our turn to draw", .init(since: 4000, sure: 0.97)) == .ignore)

  for (since, sure) in [(17.0, 0.99), (26.0, 0.98), (89.0, 0.91)] {
    var recent = Ear.Moment(since: since, sure: sure, about: "Draw a violet kite")
    let follow = "that's the wrong violet", room = "she said it was fine"
    precondition(Ear.meaning(follow, recent) == .request(follow))
    precondition(Ear.meaning(room, recent) == .ignore && !Ear.perhaps(room, recent))
    recent.playing = true
    precondition(!recent.recent && !Ear.perhaps(room, recent))
    recent.playing = false; recent.aside = true
    precondition(Ear.meaning(follow, recent) == .ignore && !Ear.perhaps(room, recent))
    recent.aside = false; recent.since = 91
    precondition(!recent.recent && !Ear.perhaps(room, recent))
  }
  // A task that only waits for somebody else, long after it was asked for: as between two tasks. "Stop" ends it.
  precondition(Ear.meaning("watch out", .init(since: 17, sure: 0.99)) == .ignore)
  let watch = Ear.Moment(running: true, stands: true, since: 4000, sure: 0.98)
  for (said, want) in [("see you at lunch then", Ear.Meaning.ignore), ("he said it was fine", .ignore), ("the blue one", .ignore), ("we should ask them again tomorrow", .ignore), ("stop", .stop), ("Openfall, stop", .stop),
                       ("stop replying", .request("stop replying")), ("Openfall, tell him I am late", .request("tell him I am late")), ("open youtube", .request("open youtube"))] {
    let got = Ear.meaning(said, watch)
    if got != want { print("  on the watch, \(said): \(got), not \(want)"); failures += 1 }
  }
  // This one could be for anybody in the room, and would send a message. It is shown, and asked about.
  precondition(Ear.meaning("tell him I am late", watch) == .ignore && Ear.perhaps("tell him I am late", watch))
  precondition(Ear.meaning("tell him I am late", .init(running: true, stands: true, since: 20)) == .request("tell him I am late"))

  for m in [Ear.Moment(busy: true, sure: 0.98), .init(aside: true, sure: 0.98), .init(sure: 0.98, playing: true), .init(sure: 0.5)] {
    precondition(!Ear.perhaps("tell him I am late", m))
  }
  precondition(!Ear.perhaps("tell him I am late", watch, minimum: 0.48))
  // Switched off by voice only when that is plainly meant.
  check("stop listening", .sleep)
  check("Openfall, go to sleep", .sleep)
  check("go to sleep", .ignore)

  // Another hearing of the same sentence helps when the first makes no sense, and only then.
  let later = Ear.Moment(since: 900), during = Ear.Moment(running: true, since: 0)
  func best(_ said: String, _ others: [String], _ moment: Ear.Moment, _ want: String) {
    let got = Ear.best(said, others, moment).0
    if got != want { print("  best of \(said) and \(others): \(got)"); failures += 1 }
  }
  best("Oru masala dosa from Swiggy", ["Order a masala dosa from Swiggy."], later, "Order a masala dosa from Swiggy.")
  best("open Amazon", ["order Amazon"], later, "open Amazon")
  best("did you see the game yesterday", ["did you see the game yes today"], later, "did you see the game yesterday")
  best("Open fall", ["Open phone", "Open folder"], during, "Open fall")
  best("Open fall", ["Openfall, stop"], during, "Openfall, stop")
  best("he falls start", ["Hey, open phone, stop.", "fall start"], during, "Hey, open phone, stop.")
  precondition(Ear.stepsIn("no use firefox") && !Ear.stepsIn("the blue one"))
  print("Requests taken without prompting \(requests), room offers \(offered) of \(rooms), room taken \(takenRoom)")
  precondition(failures == 0, "\(failures) sentences are taken the wrong way")
}

/// Names that recognition does not know are put right where it was unsure, and nowhere else.
func checkNames() {
  let known = ["Akta", "Aarav", "Zerodha", "Blinkit", "Razorpay", "Freshworks", "Jio Hotstar", "Groww", "Swiggy", "WhatsApp", "mangobee", "Ola Electric", "Arijit Singh"].map(Vocabulary.Name.init)
  func check(_ said: String, _ want: String, told: String = "") {
    // "word/0.5" is a word it was not sure of.
    let words = said.split(separator: " ").map { w -> (word: String, sure: Double) in
      let parts = w.split(separator: "/")
      return (String(parts[0]), parts.count > 1 ? Double(parts[1])! : 0.97)
    }
    let got = Vocabulary.mended(Heard(text: words.map(\.word).joined(separator: " "), words: words), told: told, names: known)
    precondition(got == want, "\(said): \(got)")
  }
  check("Do you know what is actor?/0.58", "Do you know what is Akta?")
  check("Ekta/0.6 not actor/0.6", "Akta not Akta")
  check("Send a message to Arav./0.54", "Send a message to Aarav.")
  check("Open Zerodhar/0.34 and check my holdings.", "Open Zerodha and check my holdings.")
  check("Open blinket./0.64", "Open Blinkit.")
  check("Open the Razope/0.62 dashboard.", "Open the Razorpay dashboard.")
  check("Email her about the Fresh/0.66 Works/0.65 meeting.", "Email her about the Freshworks meeting.")
  check("Open JioHotstar./0.58", "Open JioHotstar.")
  check("Open, grow,/0.33 and show my portfolio.", "Open, Groww, and show my portfolio.")
  check("Do you know mango/0.7 B?/0.6", "Do you know mangobee?")
  check("Tell me about Olar/0.41 Electric./0.72", "Tell me about Ola Electric.")
  // Spelled apart it is the same name, however sure it is. And a name that is right stays as it is.
  check("Send it on what's app", "Send it on WhatsApp")
  check("Open Swiggy/0.7 and order", "Open Swiggy and order")
  // An ordinary word it is sure of is that word.
  check("Who is your favourite actor", "Who is your favourite actor")
  check("Let it grow and show me", "Let it grow and show me")
  check("Go to the next/0.6 page", "Go to the next page")
  // Left out by one, written by the other, which was told the name.
  check("Search for on LinkedIn.", "Search for Akta on LinkedIn.", told: "Search for Akta on LinkedIn")
  // What both wrote is most likely so, also when it sounds less alike.
  check("Open Zeroda/0.8 now", "Open Zerodha now", told: "Open Zerodha now")
  precondition(Vocabulary.rare("akta") && Vocabulary.rare("Zerodha") && !Vocabulary.rare("actor") && !Vocabulary.rare("Notes") && !Vocabulary.rare("pen"))
  let names = Vocabulary.names(["Design Team", "Aarav Mehta"]).map(\.name)
  precondition(names.contains("Aarav Mehta") && !names.contains("Design Team") && names.contains("Swiggy") && !names.contains("Notes") && !names.contains("Openfall"), "\(names)")
  Vocabulary.note(["Akta"]); Vocabulary.note(["Kubernetes", "akta"])
  precondition(Vocabulary.seen == ["Kubernetes", "akta"] && Vocabulary.names([]).contains { $0.plain == "akta" })
  // The certainty of a sentence is that of the middle word.
  precondition(Heard(words: [("a", 0.9), ("b", 0.2), ("c", 1)]).sure == 0.9 && Heard().sure == nil)
}

/// The listener never gives up and loses nothing, whatever recognition does.
/// What counts as a yes to a question, and above all what does not.
func checkAnswers() {
  let order = "Place this order for ₹699?", send = "Send this to Anna?", wipe = "Delete “report.pdf”?", go = "This costs money. Go on?", cancel = "Cancel this order?"
  func check(_ said: String, _ want: Answer?, _ asked: String = "Place this order for ₹699?", echo: Bool = false) {
    let got = Answer.of(said, asked, echo: echo)
    precondition(got == want, "\"\(said)\" to \"\(asked)\" is \(got.map { "\($0)" } ?? "nothing"), not \(want.map { "\($0)" } ?? "nothing")")
  }
  let yes = Answer.yes(softly: false), softly = Answer.yes(softly: true)
  for said in ["Yes.", "yeah", "Yep", "yes please", "Yes, yes, yes.", "go ahead", "Do it.", "yes, go ahead", "yes order it", "yeah, do it", "um yes", "Openfall, yes", "Up and fall, yes.", "yes, place this order", "I said yes",
               "yes that's right", "of course", "order it", "place the order", "buy it", "haan", "Haan ji", "haan kar do", "theek hai", "ji haan", "हाँ", "ठीक है", "sí", "claro que sí".replacingOccurrences(of: "que ", with: ""), "oui", "d’accord", "ja, bitte", "да", "はい", "是的", "네", "نعم"] { check(said, yes) }
  for said in ["okay", "OK.", "sure", "alright", "sounds good", "why not", "no problem", "go on"] { check(said, softly) }
  for said in ["No.", "nope", "no thanks", "don't", "Don’t do it.", "no, don't do that", "not now", "leave it", "skip it", "please don't", "of course not", "nahi", "Nehi.", "mat karo", "rehne do", "नहीं", "non merci", "nein", "нет", "いいえ", "不要", "아니요"] { check(said, .no) }
  for said in ["yes to all", "yes, all of them", "all of them", "approve all", "yes, don't ask again", "don't ask again"] { check(said, .all) }
  for said in ["yes no", "no, yes", "yeah no", "no no go ahead", "yes, don't"] { check(said, .unclear) }
  // More than a yes or a no, or nothing to do with it.
  for said in ["yes but make it two", "no, the cheaper one", "yes I'll be there at five", "no he isn't here", "yes we had lunch already", "what does it cost", "hmm", "um", "wait", "", "order a pizza", "send it", "and", "699", "for six ninety nine",
               "he said that he would go ahead with it yes and that we do it all of course tomorrow", "yes or no", "not the second one", "yes tomorrow", "do it later"] { check(said, nil) }
  // The question itself, heard late or not quite right, is no yes to it.
  for heard in ["place this order for 699 rupees", "place the order for 699", "this order for 699", "order for 699", "order for", "place this order", "please this order for ₹699", "place this"] { check(heard, nil); check(heard, nil, echo: true) }
  for (heard, asked) in [("delete report pdf", wipe), ("delete the report PDF", "Delete “report.pdf” for good?"), ("send this to anna", send), ("run it", "This command can destroy something. Run it?")] { check(heard, nil, asked); check(heard, nil, asked, echo: true) }
  check("allow it", nil, "It says: “Really?” Allow it?", echo: true); check("allow it", yes, "It says: “Really?” Allow it?")
  check("send it", yes, send); check("send it to Anna", yes, send); check("yes, to Anna", yes, send); check("order it", nil, send); check("delete it", yes, wipe); check("delete the report", yes, wipe); check("to Bob", nil, send)
  check("send it to Bob", nil, send); check("yes, to Bob", nil, send)
  // "Cancel it" may be meant for the task.
  check("cancel it", nil, cancel); check("yes, cancel it", yes, cancel)
  // Its own voice is never an answer.
  for (heard, asked) in [("go on", go), ("this costs money go on", go), ("place this order for 699", order), ("order for ₹699", order), ("send this to Anna", send), ("delete report pdf", wipe), ("cancel this order", cancel), ("money. Go on?", go),
                         ("It says are you sure no files will be saved allow it", "It says: “Are you sure? No files will be saved” Allow it?")] { check(heard, nil, asked, echo: true) }
  check("go on yes", yes, go, echo: true); check("for 699. Yes.", yes, order, echo: true); check("no files will be saved no", nil, "It says: “No files will be saved” Allow it?", echo: true)
  precondition(Answer.leaveRunning("stop", 2))
  precondition(Answer.leaveRunning("don’t stop", 1))
  precondition(!Answer.leaveRunning("stop", 1))
  precondition(Answer.stopsTask("stop", order, 1))
  precondition(!Answer.stopsTask("stop", order, 2))
  precondition(!Answer.stopsTask("don't stop", "Don't proceed?", 1))
  for said in ["yes", "for 699 yes", "place this no", "stop", "order haan"] { precondition(Answer.interrupts(said, order), said) }
  for said in ["place this", "place this order for", "for 699", "order for six hundred"] { precondition(!Answer.interrupts(said, order), said) }
  precondition(!Answer.interrupts("no files will", "It says: “No files will be saved” Allow it?"))
  precondition(Answer.echoes("place this order for ₹699", order) && Answer.echoes("this order for", order) && !Answer.echoes("for", order) && !Answer.echoes("order a pizza too", order))
  precondition(Answer.goesOn("Yes, but make it two") == "but make it two" && Answer.goesOn("make it two") == nil && Answer.goesOn("Yes.") == nil)
  for word in Answer.yeses.union(Answer.softer).union(Answer.every).union(Answer.nos) {
    precondition(word == Answer.words(word).joined(separator: " "), "\(word) can never be found")
    precondition([Answer.yeses, Answer.softer, Answer.every, Answer.nos].filter { $0.contains(word) }.count == 1, "\(word) is two things")
  }
}

func checkListening() {
  let cue = Room()
  cue.ear.skipCue(until: cue.time + 0.27)
  cue.sound(0.2)
  precondition(cue.ear.sentence().isEmpty)
  cue.sound(0.2)
  precondition(!cue.ear.sentence().isEmpty)
  // Three hours of silence. Recognition ends without words every quarter of a minute, as it does.
  var room = Room()
  room.pass(3 * 3600, step: 0.5) { if room.time - 5000 > Double(room.writers.count) * 15 { room.writer.fail() } }
  precondition(room.troubles.isEmpty, "silence is not trouble")
  room.say("open Amazon and find a pen")
  precondition(room.said == ["open Amazon and find a pen"], "\(room.said)")
  // The same when it never ends by itself: one recognition is not left running for hours.
  room = Room()
  room.pass(3 * 3600, step: 0.5)
  precondition(room.writers.count > 100 && room.writers.dropLast().allSatisfy(\.cancelled))
  room.say("play some music")
  precondition(room.said == ["play some music"])

  // Recognition fails at once, every time, for ten minutes, then is gone for ten more. It is
  // tried again, but not without a pause; and when it is back, so is Openfall.
  room = Room()
  room.pass(600) { room.writer.fail() }
  precondition((100...200).contains(room.writers.count) && room.writer.fresh, "\(room.writers.count) tries in ten minutes")
  precondition(room.troubles == ["Waiting for speech recognition…"], "\(room.troubles)")
  room.works = false
  room.pass(600)
  room.works = true
  room.pass(6)
  room.say("open Amazon and find a pen")
  precondition(room.said == ["open Amazon and find a pen"] && room.troubles.last! == nil, "\(room.said) \(room.troubles)")

  // It hangs: a voice and never a word. A new one gets the last seconds of sound.
  room = Room()
  room.sound(2, 0.002)
  let hanging = room.writer
  room.sound(9)
  precondition(hanging.cancelled && room.writer.fresh && room.writer.samples >= 7 * 16_000, "\(room.writer.samples)")
  room.writer.write("open Amazon and find a pen")
  let second = room.writer
  room.pass(3) { if second.ended, !second.cancelled { second.finish("open Amazon and find a pen") } }
  precondition(room.said == ["open Amazon and find a pen"])
  // Music does the same for hours: it is not started afresh all the time.
  room = Room()
  room.pass(3600, 0.1, step: 0.2)
  precondition((50...150).contains(room.writers.count), "\(room.writers.count)")

  // It fails in the middle of a sentence, before the first word: the next one hears the sentence
  // from its start.
  room = Room()
  room.sound(3, 0.002)
  room.sound(1.5)
  room.writer.fail()
  room.sound(1)
  precondition(room.writers.count == 2 && room.writer.samples >= Int(2.8 * 16_000), "\(room.writer.samples)")
  // What is said while a sentence is being finished belongs to the next one.
  room = Room()
  room.sound(1)
  room.writer.write("open Amazon and find a pen")
  let first = room.writer
  while !first.ended { room.sound(0.1, 0.002) }
  room.sound(0.5)
  first.finish("open Amazon and find a pen")
  precondition(room.said.count == 1 && room.writer !== first && room.writer.samples == 8000, "\(room.writer.samples)")
  // Its last words never come: what was heard counts.
  room = Room()
  room.pass(1, 0.1)
  room.writer.write("play some music")
  room.pass(3)
  precondition(room.said == ["play some music"])
  // A short word that only the second engine heard.
  room = Room()
  room.again = "Stop."
  room.pass(0.6, 0.1)
  room.pass(2.5)
  precondition(room.said == ["Stop."], "\(room.said)")
  // The second engine hears people far better: what it wrote is the sentence, and how sure it was
  // goes with it. What the first wrote is another hearing.
  room = Room()
  room.again = "Play my workout playlist."
  room.say("lay my work out play list")
  precondition(room.said == ["Play my workout playlist."] && room.others == [["lay my work out play list"]] && room.sures == [0.95], "\(room.said) \(room.others)")
  // Sure of all of it, nobody waits for the last words of the first.
  room = Room()
  room.again = "Play my workout playlist."
  room.pass(1, 0.1)
  room.writer.write("play my workout")
  room.pass(1)
  precondition(room.said == ["Play my workout playlist."], "\(room.said)")
  // It is a moment late: it is waited for, but not long.
  for late in [false, true] {
    room = Room()
    (room.again, room.slowly) = ("Play my workout playlist.", true)
    room.pass(1, 0.1)
    room.writer.write("lay my workout playlist")
    let busy = room.writer
    while !busy.ended { room.pass(0.1) }
    busy.finish("lay my workout playlist")
    precondition(room.said.isEmpty)
    if late { room.pass(0.7) } else { room.pass(0.2); room.answer!(room.heardAgain()) }
    precondition(room.said == [late ? "lay my workout playlist" : "Play my workout playlist."] && (room.sures[0] == nil) == late, "\(room.said)")
  }
  // More was said after what it heard: that is not all of the sentence.
  room = Room()
  room.again = "Open Amazon."
  room.pass(1, 0.1)
  room.writer.write("open Amazon")
  room.pass(0.3)
  precondition(room.said.isEmpty)
  room.again = ""
  room.pass(1, 0.1)
  room.writer.write("open Amazon and find a pen")
  room.pass(3)
  precondition(room.said == ["open Amazon and find a pen"] && room.sures == [nil], "\(room.said)")
  // In a room that is never quiet it hears the sentence when that is over.
  room = Room()
  room.again = "Find a blue pen."
  room.pass(1, 0.1)
  room.writer.write("find a blue pan")
  room.pass(4, 0.1)
  precondition(room.said == ["Find a blue pen."], "\(room.said)")
  // It breaks off in the middle of the words: the sentence is heard once more, from its start. The
  // half of it is not acted on. When it breaks off again, what is there has to do.
  room = Room()
  room.sound(1)
  room.writer.write("delete the file")
  room.writer.fail()
  room.sound(0.6)
  precondition(room.said.isEmpty && room.writers.count == 2 && room.writer.samples >= Int(1.5 * 16_000), "\(room.said) \(room.writer.samples)")
  room.writer.write("delete the file called old")
  room.writer.fail()
  room.pass(1)
  precondition(room.said == ["delete the file called old"], "\(room.said)")
  // It fails again and again before the first word: the start of the sentence is not lost.
  room = Room()
  room.sound(1, 0.002)
  for i in 0..<20 { if [2, 5, 9].contains(i) { room.writer.fail() }; room.sound(0.1) }
  precondition(room.writer.samples >= Int(1.8 * 16_000), "\(room.writer.samples)")
  // It hangs, and there is only one short command now and then: found out after the first.
  room = Room()
  room.sound(1, 0.002)
  room.sound(1)
  let deafOne = room.writer
  room.sound(3, 0.002)
  precondition(deafOne.cancelled && room.writer.fresh && room.writer.samples >= 4 * 16_000, "\(room.writer.samples)")
  // The last word is late, on a slow Mac: "… a blue pen" and not "… a blue".
  room = Room()
  room.pass(1, 0.1)
  room.writer.write("find a blue")
  room.pass(0.3, 0.1)
  let slow = room.writer
  while !slow.ended { room.pass(0.1) }
  room.pass(1.2)
  slow.finish("find a blue pen")
  precondition(room.said == ["find a blue pen"], "\(room.said)")
  // Before macOS 26 a pause may begin a new transcript: both halves are one sentence.
  Ear.startsOver = true
  room = Room()
  room.pass(1, 0.1)
  room.writer.write("Open Amazon and")
  room.pass(1.5)
  room.pass(1, 0.1)
  let half = room.writer
  half.write("search for")
  half.write("search for a blue pen")
  room.pass(3) { if half.ended, !half.cancelled { half.finish("search for a blue pen.") } }
  precondition(room.said == ["Open Amazon and search for a blue pen."], "\(room.said)")
  Ear.startsOver = false
  // What is said right after "stop" is kept: words are written down a moment after they are said.
  room = Room()
  room.sound(1)
  room.ear.drop(keeping: 0.6)
  precondition(room.writer.samples == Int(0.6 * 16_000), "\(room.writer.samples)")
  // The names it is told to expect: at most a hundred, and the apps in use always among them.
  let many = (0..<90).map { "Name \($0)" }, hints = Vocabulary.hints(many)
  precondition(hints.count == 100 && Set(Vocabulary.lately).subtracting(hints).isEmpty && hints.contains("YouTube") && hints.contains("Name 20"), "\(hints)")

  // The microphone gives nothing, not even after it has started itself again: another one takes its
  // place, soon at first, then less often, for as long as it takes. Then all is as before.
  room = Room()
  var heardAt = room.time, new: [Double] = [], dead = true
  room.ear.deaf = { [unowned room] in room.time - heardAt }
  room.ear.renewMic = { [unowned room] in new.append(room.time); heardAt = room.time }
  room.pass(60) { heardAt = room.time }
  precondition(new.isEmpty && room.troubles.isEmpty)
  let died = room.time
  room.pass(3 * 3600) { if !dead { heardAt = room.time } }
  precondition(new[0] - died < 16 && new[1] - new[0] > 29 && (15...30).contains(new.count), "\(new.map { $0 - died })")
  precondition(room.troubles == ["Waiting for the microphone…"], "\(room.troubles)")
  dead = false
  room.pass(700) { heardAt = room.time }
  let renewals = new.count
  precondition(room.troubles.last! == nil && room.troubles.count == 2)
  room.pass(60) { heardAt = room.time }
  room.pass(17)
  precondition(new.count == renewals + 1, "and the next time it is quick again")
  // Taking a song out that leaves nothing but zeros is given up; a quiet moment is no reason.
  precondition(Mic.useless(clean: 0, zeros: 11, signal: 0) && Mic.useless(clean: 3, zeros: 3, signal: 0))
  precondition(!Mic.useless(clean: 0, zeros: 5, signal: 0) && !Mic.useless(clean: 0, zeros: 11, signal: 11))
  // A minute of talk without a pause is not kept in full.
  room = Room()
  room.sound(60)
  precondition(room.writer.samples <= 71 * 16_000)
  room.ear.stop()

  // Waiting in silence wakes rarely with wide tolerance; voice wakes fast without missing the first word.
  room = Room()
  precondition(room.ear.idle && room.ear.timerInterval >= 2.0 && room.ear.timerTolerance >= 1.0, "idle wake-ups: \(1.0 / max(room.ear.timerInterval, 0.001))/s")
  let idleWakeUpsPerSec = 1.0 / room.ear.timerInterval
  precondition(idleWakeUpsPerSec <= 0.5, "expected <= 0.5 idle wake-ups/s, got \(idleWakeUpsPerSec)")
  room.sound(0.2, 0.1)
  precondition(!room.ear.idle && room.ear.timerInterval == 0.1 && room.ear.timerTolerance <= 0.05)
  room.say("open Amazon and find a pen")
  precondition(room.said == ["open Amazon and find a pen"] && room.ear.idle && room.ear.timerInterval >= 2.0)
  room.ear.stop()

  // Quiet words after a long silence reach the recogniser from the first one on.
  room = Room()
  room.sound(10, 0.002)
  let heardBefore = room.writer.samples
  room.sound(1, 0.0035)
  precondition(room.writer.samples - heardBefore >= 16_000, "quiet words were kept from the recogniser")
  room.writer.write("open Notes and write hello")
  let afterSilence = room.writer
  room.pass(3) { if afterSilence.ended, !afterSilence.cancelled { afterSilence.finish("open Notes and write hello") } }
  precondition(room.said == ["open Notes and write hello"], "request straight after silence: \(room.said)")
  room.ear.stop()

  // Low power mode slows idle timers and watchdog polling.
  let savedLowPower = Ear.lowPower
  Ear.lowPower = { true }
  room = Room()
  precondition(room.ear.idle && room.ear.timerInterval >= 4.0 && room.ear.timerTolerance >= 2.0)
  room.ear.stop()
  Ear.lowPower = savedLowPower
  precondition(Mic.pollInterval(healthy: false, lowPower: false).interval == 0.1)
  precondition(Mic.pollInterval(healthy: true, lowPower: false) == (0.25, 0.05))
  precondition(Mic.pollInterval(healthy: true, lowPower: true) == (0.5, 0.1))
  precondition(Composer.tenderCadence(attended: false, lowPower: false) == (5, 2))
  precondition(Composer.tenderCadence(attended: true, lowPower: false) == (1, 0.3))
  precondition(Composer.tenderCadence(attended: true, lowPower: true) == (2, 0.5))
}

extension Composer {
  /// The bar: who switches listening off, and what does not.
  private func checkWorkers() {
    for line in ["also add milk","also send it to me","find a cheaper one","check the second result","compare the first two","find the red version","research another","calculate total"] {
      precondition(Destination.route(line, ["shop for groceries"]) == .more(0), line)
    }
    for _ in 0..<30 {
      let p = Process()
      p.executableURL = URL(fileURLWithPath: "/bin/sleep")
      p.arguments = ["5"]
      _ = Launches.shared.start(p)
      Launches.shared.stop(p)
      Launches.shared.drain()
      precondition(p.processIdentifier > 0)
      p.waitUntilExit()
      precondition(!p.isRunning && p.terminationReason == .uncaughtSignal)

      let cursor = CursorOverlay(), output = Pipe()
      cursor.testTool = URL(fileURLWithPath: "/bin/cat")
      cursor.testOutput = output.fileHandleForWriting
      cursor.start(home: nil) {}
      let child = cursor.child!
      cursor.send("first")
      cursor.send("second")
      let expected = Data("first\nsecond\n".utf8)
      let read = output.fileHandleForReading
      let ready = DispatchSemaphore(value: 0)
      DispatchQueue.global().async {
        let data = read.readData(ofLength: expected.count)
        precondition(data == expected)
        ready.signal()
      }
      precondition(ready.wait(timeout: .now()+3) == .success)
      cursor.shutdown()
      child.waitUntilExit()
      precondition(!child.isRunning)
      cursor.start(home: nil) {}
      let stopped = cursor.child!
      cursor.shutdown()
      Launches.shared.drain()
      stopped.waitUntilExit()
      precondition(!stopped.isRunning)
    }
  }

  func checkVoice() {
    checkWorkers()
    var time = 100_000.0, there = true, use = SoundUse()
    Ear.clock = { time }
    Composer.attended = { there }
    Composer.allowed = { true }
    SoundUse.now = { use }
    setupDefaults.removeObject(forKey: "openfall.listening")
    func later(_ seconds: Double) { time += seconds; tend() }
    var text: String { field.placeholderAttributedString!.string }
    func running(_ since: Double = 60) { run = Process(); cancelled = false; startedAt = time - since }

    listenAgain()
    precondition(!listening && ear == nil, "it does not listen before it is asked to")
    shortcutListening = true
    listenOn()
    precondition(text == ShortcutVoice.starting)
    ear!.hear(0, 0.1)
    precondition(text == ShortcutVoice.starting)
    ear!.hear(0.01, 0.1)
    precondition(text == Self.hearing)
    field.stringValue = "ñ"
    controlTextDidBeginEditing(Notification(name: NSControl.textDidBeginEditingNotification))
    precondition(!listening && ear == nil && field.stringValue == "ñ")
    precondition(setupDefaults.object(forKey: "openfall.listening") == nil)
    field.stringValue = ""
    listenOn()
    precondition(listening && ear != nil && text == "Listening…")

    var cursor = VoiceTyping.Field(value: "", selection: NSRange(location: 0, length: 0))
    let dictating = VoiceTyping(cursor, now: now, read: { .here(cursor) }, replace: { _, target, words in
      cursor = target.replacing(words)
      return .direct
    }, copy: { _ in preconditionFailure() })
    voiceTyping = dictating
    let originalEar = ear!
    originalEar.onWords("open the document")
    originalEar.onPause("open the document", 1)
    originalEar.onOpening("open the document")
    originalEar.onSaid("open the document", [], 1)
    precondition(cursor.value == "Open the document" && ear === originalEar && run == nil && !fed && !held)
    voiceTyping = nil

    // A task ends, by itself, with an error, or because someone said so: it still listens.
    for (message, status, stopped) in [("Opened Amazon.", Int32(0), false), ("", 1, false), ("Stopped.", 0, true)] {
      running()
      if stopped { heardSoFar("stop"); precondition(cancelled) }
      time += 5
      ended(message, status)
      precondition(listening && ear != nil && text == "Listening…", message)
      // The button was "stop the task" until a moment ago: a click that comes late changes nothing.
      time += 0.5
      checking = (Process(), Pipe())
      toggleMic()
      precondition(checking == nil && listening && ear != nil)
      time += 60
    }
    // "Stop" twice, the second time after it has stopped.
    running()
    heard("stop")
    ended("Stopped.", 0)
    time += 1
    heard("stop")
    precondition(listening && testVoiceSubmissions.isEmpty)

    // Hours without a word, a locked screen, a sleeping display, closed from the menu, a restart.
    for _ in 0..<200 { later(60) }
    precondition(ear != nil && tender?.timeInterval == 1)
    there = false; later(1)
    precondition(ear == nil && tender?.timeInterval == 5 && listening, "it never listens to an empty room, and still looks whether anybody is back")
    later(9 * 3600)
    there = true; later(1)
    precondition(ear != nil && tender?.timeInterval == 1)
    dismiss()
    precondition(ear == nil && listening)
    later(600)
    precondition(ear == nil)
    comeBack()
    precondition(ear != nil && text == "Listening…")
    ear?.stop(); ear = nil
    listening = false; setupDefaults.set(true, forKey: "openfall.listening")  // as after a restart
    listenAgain()
    precondition(listening && ear != nil)

    // Recognition is in trouble: it says so, keeps the microphone open and says when it is over.
    ear!.onTrouble("Waiting for the microphone…")
    precondition(text == "Waiting for the microphone…" && listening && ear != nil)
    ear!.onTrouble(nil)
    precondition(text == "Listening…")

    // Switched off on purpose it stays off, whatever happens.
    heard("stop listening")
    precondition(!listening && ear == nil && text == "Ask Openfall…")
    there = false; later(60); there = true; later(1)
    dismiss(); comeBack(); listenAgain()
    precondition(!listening && ear == nil && !setupDefaults.bool(forKey: "openfall.listening"))
    listenOn()
    time += 60
    toggleMic()
    precondition(!listening && ear == nil, "and so does the button")
    listenOn()

    // A request is sent, talk is not, also right after a task.
    time += 900
    heard("open example.org")
    precondition(testVoiceSubmissions == ["open example.org"], "\(testVoiceSubmissions) \(moment) \(Ear.likely("open example.org"))")
    running(); ended("Opened example.org.", 0)
    time += 4
    heard("up to 140 degrees"); heard("I see"); heard("about 600")
    precondition(testVoiceSubmissions.count == 1, "\(testVoiceSubmissions)")
    heard("now scroll down")
    precondition(testVoiceSubmissions.last == "now scroll down" && !unsure)
    // Minutes later it still goes on without the name. They see that they are heard while they speak, and the
    // agent is told where nobody knows whether it was for it.
    running(); ended("Wrote it. · 4.0s", 0); show("")
    time += 100
    let on = "ask him how he is doing", talks = "then we put the bags down there"
    heardSoFar("ask him how")
    precondition(text == "ask him how" && island.form == .open, text)
    heard(on, sure: 0.9)
    precondition(testVoiceSubmissions.last == on && unsure == (Ear.likely(on, near: false) < 0.75), "\(testVoiceSubmissions)")
    precondition([12.7, 0, 299.9, 300, .infinity].map(Self.inDoubt) == ["\u{1}heard 12", "\u{1}heard 0", "\u{1}heard 299", "\u{1}heard", "\u{1}heard"])
    // Until that is found out the words stand there, and afterwards nothing.
    running(); (lastText, doubted) = (on, true); placeholder("Thinking…", filler: true); started = ProcessInfo.processInfo.systemUptime
    precondition(line == "“ask him how he is doing”", line)
    lastText = "ask him how he is doing and what he wants to eat"
    precondition(line.count <= 32 && line.hasPrefix("“ask him") && line.hasSuffix("…”"), line)
    started -= 7
    precondition(line == "Thinking…", line)
    // Twice within a minute it was talk: people are talking here, and only what is plainly for it counts.
    var count = testVoiceSubmissions.count
    unsure = false
    for i in 1...2 {
      if run == nil { running() }
      doubted = true; overheard = true
      ended("Nothing to do. · 1.0s", 0)
      precondition(!bubble.isUp && moment.busy == (i == 2) && moment.since > 90, "\(moment)")
      time += 5
    }
    doubted = false
    heard(on, sure: 0.9)
    precondition(testVoiceSubmissions.count == count, "\(testVoiceSubmissions)")
    precondition(!offered && !text.contains("For me?"), text)
    talk = []
    heard("open the document"); count += 1
    precondition(testVoiceSubmissions.count == count, "\(testVoiceSubmissions)")
    // What is plainly talk is not asked about.
    time += 400; heard(talks, sure: 0.9)
    precondition(testVoiceSubmissions.count == count && !text.contains("For me?"), text)
    testVoiceSubmissions = Array(testVoiceSubmissions.prefix(2)); rest(); talk = []
    running(); ended("Done.", 0); show(""); time += 4
    // In a call only its name counts.
    use.call = true; later(1)
    precondition(text == "Say “Openfall” first…")
    heard("open the document")
    precondition(testVoiceSubmissions.count == 2)
    heard("Openfall, open the document")
    precondition(testVoiceSubmissions.last == "open the document")
    // Its name first, a pause, then the request. It shows that it heard its name.
    heard("Openfall")
    precondition(text == "Yes?")
    time += 2
    heard("open the document")
    precondition(testVoiceSubmissions.count == 4, "\(testVoiceSubmissions)")
    heard("open the document")
    heard("Openfall"); time += 8; heard("open the document")
    precondition(testVoiceSubmissions.count == 4)
    testVoiceSubmissions.removeLast()
    use.call = false; later(1); rest()
    precondition(text == "Listening…")
    // Saying it again because it was not understood does not make it stricter.
    talk = []
    for line in ["Oh", "write to Pria", "write Pria late", "right to pre"] { time += 3; heard(line) }
    precondition(talk.count < 2 && !moment.busy, "\(talk)")
    testVoiceSubmissions = Array(testVoiceSubmissions.prefix(3))
    // A program that only holds the loudspeakers open changes nothing, however much is said: not
    // the microphone, and nobody has to say the name first.
    use.aloud = [4242]
    let talked = ["he never came back from the war", "she said it was fine", "I told you not to come here"]
    running(); time += 5; ended("Opened example.org.", 0)
    for _ in 0..<40 { ear!.hear(0.03, 0.1); time += 0.1 }
    later(1)
    for line in talked { time += 5; heard(line) }
    later(1)
    precondition(!ear!.cancelling && !moment.aside && text == "Listening…")
    var before = testVoiceSubmissions.count
    heard("open the document")
    precondition(testVoiceSubmissions.count == before + 1)
    // Nor does a fan.
    later(900)
    for _ in 0..<600 { ear!.hear(0.03, 0.1) }
    later(1)
    precondition(!moment.aside && !moment.busy && song.isEmpty)
    // When it really plays, talk is taken for the film's: only the name counts.
    use.playing = [4242]
    for line in talked { time += 5; heard(line) }
    later(1)
    precondition(moment.aside && !ear!.cancelling && text == "Say “Openfall” first…")
    before = testVoiceSubmissions.count
    heard("open the document")
    precondition(testVoiceSubmissions.count == before)
    heard("Openfall, open the document")
    precondition(testVoiceSubmissions.count == before + 1)
    // While it talks with someone the film is taken out, but not in the middle of their sentence.
    running(); time += 5; ended("Opened the document.", 0)
    ear!.hear(0.002, 0.1); ear!.hear(0.03, 0.1); later(0.2)
    precondition(!ear!.cancelling)
    later(1)
    precondition(ear!.cancelling && !moment.aside)
    // The sounds of a game come and go. Each change costs a word, so there is none.
    for _ in 0..<12 { use.playing = []; later(2); precondition(ear!.cancelling); use.playing = [4242]; later(0.5) }
    precondition(ear!.cancelling)
    use.playing = []; later(20)
    precondition(ear!.cancelling)
    later(11)
    precondition(!ear!.cancelling, "paused: it hears the room again")
    for _ in 0..<12 { use.playing = [4242]; later(0.5); use.playing = []; later(2); precondition(!ear!.cancelling) }
    // One that says nothing about it: known by a room that is never quiet.
    later(900)
    running(); time += 5; ended("Playing.", 0)
    for i in 0..<250 { ear!.hear(i % 9 == 0 ? 0.002 : 0.03, 0.1); time += 0.1 }
    for _ in 0..<6 { ear!.hear(0.03, 0.1); later(1) }
    precondition(!song.isEmpty && ear!.cancelling)
    use.aloud = []; later(900)
    precondition(!moment.busy)

    // Going on with the sentence holds the task that just started; later only stepping in does.
    running(1)
    heardSoFar("for my kitchen")
    precondition(held)
    held = false
    startedAt = time - 60
    heardSoFar("for my kitchen")
    precondition(!held)
    // "Stop" does not wait until the first engine has it too.
    ear!.onPause("Stop.", nil)
    precondition(cancelled)
    ended("Stopped.", 0)
    running()
    ear!.onPause("shop for shoes", 0.9)
    precondition(!cancelled)
    // What is added waits for the running task, and "stop" takes it back.
    // That it was heard stands there for a moment, whatever the task tells meanwhile.
    heard("also add a coke")
    precondition(text == "Got it" && now - mentionedAt < Self.mention)
    heard("hmm")
    precondition(added.map(\.line) == ["also add a coke"])
    // What it did not hear well may have been talk: the agent is told so, and nothing changes on the island.
    testTold = []
    heard("the cheaper one", sure: 0.65)
    precondition(testTold.last == "perhaps the cheaper one" && added.map(\.unsure) == [false, true] && !unsure && text == "Got it", "\(testTold) \(added) \(text)")
    heardSoFar("stop")
    precondition(cancelled && added.isEmpty)
    ended("Stopped.", 0)
    // On the watch over a chat, which they have just asked for, and long after that. While it answers there, too.
    running(); watch(true)
    precondition(moment.stands && moment.since == 0 && moment.near)
    time += 2000; watch(false)
    precondition(moment.stands && !moment.near && !moment.together, "somebody wrote, but they did not speak")
    watch(true)
    heard("see you at lunch then")
    precondition(added.isEmpty)
    // It could be for anybody in the room: it is shown, and a click or the name takes it up.
    heard("tell him I am late", sure: 0.98)
    precondition(added.isEmpty && text.hasSuffix(" For me?") && perhaps != nil, text)
    precondition(takesUp() && added.map(\.line) == ["tell him I am late"] && !added[0].unsure && !cancelled && testTold.last == "more tell him I am late", "\(added) \(testTold)")
    time += 2000
    heard("ask him for the address")
    precondition(perhaps == nil, "no confidence and a low score")
    perhaps = ("find the green folder", [], now)
    offer("find the green folder", clear: false)
    for word in ["no", "wait"] {
      heardSoFar(word)
      precondition(!held && offered)
    }
    heardSoFar("stop")
    precondition(cancelled && !offered)
    ended("Stopped.", 0)
    precondition(!stands && !watches)
    // Said while it is still stopping: talk is left alone, a request comes right after.
    running()
    heard("stop")
    for line in ["stop", "he never came back from the war", "stop it"] { heard(line) }
    precondition(added.isEmpty && text == "Stopping…", "\(added)")
    heard("open example.org")
    precondition(backlog.last?.lastText == "open example.org" && run != nil)
    ended("Stopped.", 0)
    precondition(testVoiceSubmissions.last == "open example.org" && backlog.isEmpty)
    // Nothing took it up: then it comes next. Talk that nothing took up comes only by itself, and as what it is.
    func next(_ all: [(String, Bool)]) -> (said: [String], unsure: Bool) {
      if run == nil { running() }
      testVoiceSubmissions = []; added = all; ended("Done.", 0)
      defer { unsure = false }
      return (testVoiceSubmissions, unsure)
    }
    precondition(next([]) == ([], false) && next([("open example.org", false)]) == (["open example.org"], false))
    precondition(next([("add a coke", false), ("see you at lunch", true), ("and two pens", false)]) == (["add a coke. and two pens"], false))
    precondition(next([("we could open it", true), ("put it on the table", true)]) == (["put it on the table"], true))
    precondition(Self.short < 1.5)
    for code: Int32 in [0, 1, 2, 9] {
      running(); doubted = true
      ended("", code)
      precondition(bubble.isUp && bubble.text.contains("without replying"))
    }
    running(); doubted = true
    ended("Could not connect.", 1)
    precondition(bubble.text == "Could not connect.")
    // Talk that led to nothing: no words, and the next ones are not about it. An answer is shown.
    show("")
    running(); (doubted, overheard, lastExchange) = (true, true, -1000)
    ended("Nothing to do. · 0.6s", 0)
    precondition(!bubble.isUp && lastExchange == -1000 && !overheard)
    // It takes nothing away either: the answer they read stays, and so does a question, for as long as it is open.
    running(); ended("Your flight leaves at 14:20. Which seat do you want?", 0)
    precondition(asked && bubble.isUp)
    let (open, about) = (question, task)
    running(); (doubted, overheard) = (true, true)
    ended("Nothing to do. · 0.6s", 0)
    precondition(asked && question == open && task == about && bubble.text.hasPrefix("Your flight"), "\(asked) \(question) \(bubble.text)")
    // An answer comes soon after a question. Later on it may be talk like any other.
    for (after, want) in [(8.0, false), (90, true)] {
      (run, unsure, clickedAt, calledAt, testVoiceSubmissions, lastExchange) = (nil, false, -100, -100, [], time)
      time += after
      heard("ask him how he is doing", sure: 0.95)
      precondition(testVoiceSubmissions == ["ask him how he is doing"] && unsure == want && asked, "\(after): \(testVoiceSubmissions) \(unsure)")
    }
    // A draft survives doubtful speech.
    (unsure, testVoiceSubmissions, asked) = (false, [], false)
    field.stringValue = "find a hotel in"
    notice.close()
    heard("tell him I am late", sure: 0.95)
    precondition(!notice.isUp)
    precondition(testVoiceSubmissions.isEmpty && field.stringValue == "find a hotel in" && !unsure && perhaps == nil, "\(testVoiceSubmissions)")
    field.stringValue = ""
    (perhaps, offered, heardAt) = (nil, false, 0)
    // What is plainly for the task settles that the task was meant.
    running(); doubted = true
    heard("Openfall add milk to the cart")
    precondition(!doubted); added = []
    show("")
    running(); doubted = true
    ended("8,849 m 🏔️ · 0.6s", 0)
    precondition(bubble.text == "8,849 m 🏔️" && lastExchange == now, bubble.text)
    show(""); doubted = false
    running()
    // Who has just clicked the microphone means Openfall.
    let odd = "the thing with the blue lid"
    for (since, name, want) in [(1.0, -100.0, false), (-100, 1, false)] {
      run = nil; testVoiceSubmissions = []
      clickedAt = since < 0 ? since : time - since; calledAt = name < 0 ? name : time - name
      heard(odd, sure: 0.9)
      precondition(testVoiceSubmissions == [odd] && unsure == want, "\(testVoiceSubmissions) \(unsure)")
      unsure = false
    }
    running()
    // A task that does not stop is ended all the same: the bar is free for the next one.
    Composer.stopping = 0.05
    heard("stop"); stopRun()
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
    precondition(run == nil && listening && ear != nil && text == "Listening…", text)
    Composer.stopping = 4

    let clock = Ear.clock
    time = checkQuestion(time)
    (Ear.clock, SoundUse.now) = (clock, { use })

    // Escape twice is a "stop" too: what was added does not start by itself.
    running()
    testVoiceSubmissions = []
    heard("also add a coke")
    stopRun()
    precondition(cancelled && added.isEmpty)
    ended("Stopped.", 0)
    precondition(run == nil && testVoiceSubmissions.isEmpty)
    // "Keep listening" unticked: then it does not go on listening either.
    precondition(voiceMode && listening)
    toggleVoiceMode()
    precondition(!voiceMode && !listening && ear == nil)
    toggleVoiceMode()
    listenOn()

    // Perhaps it was for Openfall: its name afterwards takes the sentence up.
    time += 900
    testVoiceSubmissions = []
    talk = []
    let doubtful = "tell him I am late"
    heard(doubtful, sure: 0.98)
    precondition(testVoiceSubmissions.isEmpty && text.hasSuffix(" For me?") && perhaps != nil, text)
    heard("Openfall")
    precondition(testVoiceSubmissions == [doubtful] && perhaps == nil)
    time += 900
    talk = []; use = SoundUse(); tend()
    let kept = "tell him I am late"
    func keep(_ words: String, clear: Bool = true) {
      perhaps = (words, [], now)
      offer(words, clear: clear)
    }
    testVoiceSubmissions = []; testTold = []; testCues = 0; cues = ListeningCues()
    keep("find the purple lantern in the garden by the gate", clear: false)
    precondition(text.hasSuffix("…” For me?") && text.count < 40)
    keep(kept, clear: false)
    precondition(testCues == 0)
    keep(kept)
    precondition(testCues == 1 && text == "“tell him I am late” For me?")
    heardSoFar("yes")
    precondition(testVoiceSubmissions.isEmpty)
    heard("yes", sure: 0.98)
    precondition(testVoiceSubmissions == [kept] && testTold.isEmpty && !offered && unsure && !moment.first)
    for yes in ["yes", "ok", "sure"] {
      keep(kept); talk = [now, now, now]; heard(yes, sure: 0.99)
      precondition(!offered && testVoiceSubmissions == [kept])
      talk = []
    }
    time += 12
    keep(kept)
    heard("no", sure: 0.99)
    precondition(testCues == 1 && !offered && testVoiceSubmissions == [kept])
    keep(kept); time += 6.1
    precondition(!takesUp() && !offered && !text.contains("For me?") && cues.minimum(now).isInfinite)
    keep(kept); heard(kept, sure: 0.98)
    precondition(testVoiceSubmissions == [kept, kept] && cues.minimum(now).isInfinite)
    keep(kept); heard("Openfall, open the blue folder", sure: 0.99)
    precondition(testVoiceSubmissions.last == "open the blue folder" && !offered && cues.minimum(now).isFinite)
    if Ear.talk(talks) { keep(talks); leaveOffer(); precondition(testCues == 1) }
    use.call = true; later(2); cue("a call"); precondition(testCues == 1)
    use.call = false; use.aloud = [4242]; later(2)
    precondition(!moment.playing)
    var recent = moment
    recent.since = 10
    recent.sure = 0.98
    precondition(Ear.meaning("a bit further down", recent) == .request("a bit further down"))
    cue("a film"); precondition(testCues == 1)
    use = SoundUse(); later(2)
    clickedAt = now
    heard("muffled fragments", sure: 0.1)
    precondition(testCues == 2 && text.contains("didn’t catch"))
    rest(); clickedAt = -100
    checkStandBy(time)
    (Ear.clock, SoundUse.now) = (clock, { use })
    listenOff("checked")

    // Dictation into the field, where listening all the time is not wanted.
    func begin() -> UUID { recording = true; lastTranscript = ""; return token }
    let stopped = begin()
    endSpeech()
    receiveSpeech("cancelled", final: true, failed: false, current: stopped)
    receiveSpeech("error", final: true, failed: true, current: begin())
    receiveSpeech("draft", final: true, failed: false, current: begin())
    precondition(field.stringValue == "draft" && !recording)
    field.stringValue = ""
  }
}

extension Composer {
  /// An agent that starts slowly stands ready for the next request, and only while there may be one.
  fileprivate func checkStandBy(_ from: Double) {
    let before = (agents, agent, Composer.testEngine)
    var time = from + 900, started: [Process] = [], heard: [URL] = []
    Ear.clock = { time }
    SoundUse.now = { SoundUse() }
    agents = ["codex", "openai"].map { AgentChoice(id: $0, name: $0, route: "builtin", available: true, models: [], hint: nil, usual: nil) }
    agent = "codex"
    Composer.trusted = { true }
    Composer.testEngine = {
      // It writes down what it is told.
      let p = Process(), input = Pipe(), notes = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
      FileManager.default.createFile(atPath: notes.path, contents: nil)
      p.executableURL = URL(fileURLWithPath: "/bin/cat"); p.standardInput = input
      p.standardOutput = try! FileHandle(forWritingTo: notes)
      try! p.run()
      started.append(p); heard.append(notes)
      return (p, input, FileManager.default.temporaryDirectory)
    }
    func told(_ i: Int) -> String { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2)); return (try? String(contentsOf: heard[i], encoding: .utf8)) ?? "" }
    func done() { if run == nil { run = Process(); cancelled = false }; ended("Done.", 0); RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5)); show("") }
    talk = []; perhaps = nil; dropWarm()
    precondition(run == nil && listening && warm == nil)
    done()
    precondition(started.count == 1 && warm?.process === started[0] && !fed, "it is ready before anything is said")
    // The person goes on in another app. The engine finds out where they are when it is needed.
    noteApp(NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first)
    precondition(warm?.process === started[0] && recentApps.last == "Finder")
    // Nothing is done early about words that may be for someone else.
    let doubtful = "ask him how he is doing and what he wants"
    precondition(Ear.likely(doubtful, near: true) < 0.75 || { time += 100; return Ear.likely(doubtful, near: moment.near) < 0.75 }())
    heardSoFar(doubtful)
    precondition(!fed && warm?.process === started[0])
    heardSoFar("open example.org and")
    precondition(fed && told(0) == "\u{1}early open example.org and\n", told(0))
    shortcut.dictation = true
    heardSoFar("type what is on the list into the note")
    precondition(told(0).hasSuffix("early type what is on the list into the note\n"), told(0))
    // Words it was told, and then it was not for it: another one takes the next request.
    self.heard("I see")
    precondition(warm == nil && !fed && started.count == 1)
    heardSoFar("so")
    precondition(warm?.process === started[1], "they are at work with it: it gets ready at the first word")
    // What is asked next goes to the one that is ready.
    sendRequest("find a blue pen", spoken: false)
    precondition(run === started[1] && warm == nil && started.count == 2)
    precondition(told(1).hasSuffix("find a blue pen\n"), told(1))
    let soundsBefore = testCues
    ended("", 1, untouched: true)
    precondition(testCues == soundsBefore + 1)
    precondition(started.count == 3 && run === started[2] && told(2).hasSuffix("find a blue pen\n"))
    ended("", 1, untouched: true)
    precondition(run == nil && started.count == 3 && bubble.text.contains("without replying"))
    if started.last?.isRunning == true { started.last?.terminate() }
    started.removeLast().waitUntilExit()
    try? FileManager.default.removeItem(at: heard.removeLast())
    let engine = Composer.testEngine
    var attempts = 0
    Composer.testEngine = { attempts += 1; return nil }
    sendRequest("   ", spoken: false)
    precondition(attempts == 0 && notice.isUp)
    sendRequest("two\nlines", spoken: false)
    precondition(attempts == 0 && notice.isUp)
    sendRequest("find a blue pen", spoken: false)
    precondition(attempts == 2 && run == nil && notice.isUp)
    Composer.testEngine = engine
    // The others are quick enough to begin with the first words, and nothing is started for talk hours later.
    agent = "openai"
    done()
    precondition(warm == nil && started.count == 2)
    heardSoFar("so")
    precondition(started.count == 3)
    dropWarm(); time += 900
    heardSoFar("so")
    precondition(warm == nil && started.count == 3)
    heardSoFar("Openfall")
    precondition(started.count == 4)
    // Not listening, put away, or not allowed to work: nothing waits.
    agent = "codex"; dropWarm()
    listening = false; done(); listening = true
    away = true; done(); away = false
    Composer.trusted = { false }; done()
    precondition(warm == nil && started.count == 4)
    // It does not wait for ever, and none is left behind.
    Composer.trusted = { true }; done()
    precondition(started.count == 5 && (100...130).contains(warmTimer!.fireDate.timeIntervalSinceNow))
    warmTimer?.fire()
    precondition(warm == nil)
    started[1].terminate()
    started.forEach { $0.waitUntilExit() }
    heard.forEach { try? FileManager.default.removeItem(at: $0) }
    dropWarm(); idleTimer?.invalidate()
    (agents, agent, Composer.testEngine) = before
    Composer.trusted = { AXIsProcessTrusted() }
  }
  /// A step that needs a yes: the question, the voice, and what is taken for an answer.
  fileprivate func checkQuestion(_ from: Double) -> Double {
    var time = from, use = SoundUse()
    Ear.clock = { time }
    SoundUse.now = { use }
    var text: String { field.placeholderAttributedString!.string }
    var n = 0
    /// A task that asks. With `spoken` the voice has said it as well.
    func ask(_ question: String = "Place this order for ₹699?", spoken: Bool = true) {
      if run == nil { run = Process(); cancelled = false; startedAt = time - 60; field.isEnabled = false }
      talk = []; added = []; testTold = []
      n += 1
      time += 1
      wonder("{\"n\":\(n),\"question\":\"\(question)\",\"about\":\"Amazon\"}")
      precondition(asking?.n == n && bubble.text == question + "\nAmazon" && field.isEnabled, bubble.text)
      if spoken { precondition(speaker.on, "it speaks"); time += 2; speaker.done(); precondition(!speaker.on) }
    }
    func check(_ told: [String], _ open: Bool, _ why: String) {
      precondition(testTold.filter { !["hold", "go"].contains($0) } == told && (asking != nil) == open && bubble.isUp == open, "\(why): \(testTold) \(asking != nil)")
      if !open { precondition(!speaker.on && field.isEnabled || run == nil, why) }
    }
    use.call = false; tend()
    precondition(listening && ear != nil && run == nil)
    perhaps = ("find the red folder", [], now)
    offer("find the red folder", clear: false)
    ask()
    heard("yes", sure: 0.99)
    check([], true, "a yes for the island cannot allow a purchase")
    precondition(!offered && perhaps == nil && asking?.times == 2)
    speaker.done()
    time += 0.5
    heard("yes", sure: 0.99)
    check(["yes \(n)"], false, "a fresh answer to the repeated question")
    time += 10
    offer("find the red folder", clear: false)
    time += 6
    leaveOffer(declined: true)
    ask(spoken: false)
    speaker.done()
    time += 0.5
    heard("yes", sure: 0.99)
    check([], true, "the transcription finished after the island cleared")
    settled()
    time += 3
    // What it was told before the question is not about it.
    ask(spoken: false)
    precondition(text == "Yes or no?" && speaker.on)
    heard("yes", sure: 0.9)
    check([], true, "while it speaks it hears itself")
    heardSoFar("place this order"); precondition(speaker.on)
    speaker.done()
    heard("place this order for 699", sure: 0.9)
    check([], true, "its own voice, late")
    time += 0.8
    heard("place the order for 699 rupees", sure: 0.9)
    check([], true, "its own voice, not quite right")
    heard("Yes.", sure: 0.8)
    check(["yes \(n)"], false, "a yes")
    precondition(text == progress && ["Thinking…", "Working…"].contains(text), text)
    ask(); time += 1; heard("no thanks", sure: 0.9); check(["no \(n)"], false, "a no")
    ask(); time += 1; heard("yes to all", sure: 0.9); check(["yes \(n) all"], false, "all of them")
    ask(); time += 2.5; heard("order it"); check(["yes \(n)"], false, "the deed itself, from the first engine")
    // An answer in the middle of the question: it stops talking and listens to it again.
    ask(spoken: false); heardSoFar("place this order yes"); precondition(!speaker.on && asking != nil)
    time += 0.6; heard("order yes", sure: 0.8); check(["yes \(n)"], false, "said into the question")
    // An answer that began before the question was over is heard together with it.
    var hears: ((Heard) -> Void)?
    ear!.hearAgain = { _, done in hears = done; return true }
    for (said, sure, told) in [("Place this order for 699 rupees? Yes.", 0.8, true), ("Place this order for 699 rupees? Yes.", 0.4, false), ("Place this order for 699 rupees.", 0.9, false), ("Place this order for 699 rupees. Not same.", 0.9, false)] {
      ask(spoken: false)
      let sound = AVAudioPCMBuffer(pcmFormat: Mic.format, frameCapacity: 16_000)!
      sound.frameLength = 16_000
      ear!.take(sound); time += 1; speaker.done(); time += 1; hears = nil
      patient { hears != nil }
      hears!(Heard(text: said, words: said.split(separator: " ").map { (String($0), $0 == "Yes." ? sure : 0.9) }))
      check(told ? ["yes \(n)"] : [], !told, said)
      settled(n)
    }
    ear!.hearAgain = { _, _ in false }
    // Not plain: it asks again, twice at most.
    ask(); time += 1; heard("yes", also: ["no"], sure: 0.8)
    check([], true, "heard both ways"); precondition(speaker.on); speaker.done()
    time += 1; heard("yes", sure: 0.3); precondition(speaker.on); speaker.done()
    time += 1; heard("yeah no", sure: 0.9); precondition(!speaker.on); check([], true, "it does not go on asking")
    time += 1; heard("yes", sure: 0.8); check(["yes \(n)"], false, "and still takes a plain yes")
    ask(); time += 1; heard("guess", also: ["yes"], sure: 0.5); check([], true, "one hearing has it"); precondition(speaker.on); speaker.done(); time += 1; heard("nope"); check(["no \(n)"], false, "no")
    // A word that came at once and that nobody can make out: it asks again. Not while they think.
    ask(); time += 1; heard("Huh?", sure: 0.5); precondition(speaker.on); speaker.done(); time += 1; heard("Hmm", sure: 0.5); heard("one second", sure: 0.9); check([], true, "they think"); precondition(!speaker.on)
    time += 8; heard("Huh?", sure: 0.5); check([], true, "later it may be anybody"); precondition(!speaker.on); settled(n)
    // Talk in the room is no answer, and does not make it ask again.
    ask(); time += 3
    for line in ["yes we had lunch already", "he isn't here", "I don't think so", "about 600"] { heard(line, sure: 0.9) }
    check([], true, "talk"); precondition(!speaker.on)
    // After a while a yes may be for someone else: it asks once more. With the name it is not.
    time += 60; talk = []; heard("yes", sure: 0.9); check([], true, "a late yes"); precondition(speaker.on); speaker.done(); time += 1; heard("yes", sure: 0.9); check(["yes \(n)"], false, "said again")
    ask(); time += 100; heard("Openfall, yes", sure: 0.6); check(["yes \(n)"], false, "with its name")
    ask(); time += 15; heard("okay", sure: 0.9); check([], true, "a word people say while they listen"); speaker.stop(); time += 1; settled(n)
    ask(); time += 12; talk = [time, time, time]; heard("yes", sure: 0.9); check([], true, "others talk here"); precondition(!speaker.on); settled(n)
    // More than a yes goes on with the task, and the engine takes the question back.
    ask(); time += 1; heard("yes but make it two", sure: 0.9); check(["more yes but make it two"], true, "more than a yes"); settled(n + 7); check(["more yes but make it two"], true, "another question's end"); settled(n)
    precondition(asking == nil && text == "Got it", text)
    ask(); time += 1; heard("no the cheaper one", sure: 0.9); check(["more no the cheaper one"], true, "another wish"); settled(n)
    // In a call nothing is said aloud, and only its name counts.
    use.call = true; tend()
    ask(spoken: false); precondition(!speaker.on && text == Composer.yesByName, text)
    time += 2; heard("yes", sure: 0.9); heard("no", sure: 0.9); check([], true, "in a call"); heard("Openfall, yes", sure: 0.9); check(["yes \(n)"], false, "in a call, with its name")
    use.call = false; tend()
    // Typed, with the microphone on or off. It does not take the keyboard.
    ask(); field.stringValue = "yes"; submit(); check(["yes \(n)"], false, "typed")
    ask(); field.stringValue = "open the second link"; submit(); check(["more open the second link"], false, "typed follow-up")
    ask(); field.stringValue = "make it two"; submit(); check(["more make it two"], false, "typed, other words")
    listenOff("checked")
    ask(spoken: false); precondition(!speaker.on && text == Composer.yesTyped && !typing && !panel.isKeyWindow); time += 2; field.stringValue = " No "; submit(); check(["no \(n)"], false, "typed without a microphone")
    listenOn()
    // It ends with the task, however that ends.
    ask(spoken: false); heardSoFar("place this"); precondition(speaker.on); heardSoFar("place this stop"); precondition(cancelled && asking == nil && !speaker.on && !bubble.isUp); ended("Stopped.", 0)
    ask(); time += 1; heardSoFar("stop"); precondition(cancelled && asking == nil && !bubble.isUp); ended("Stopped.", 0)
    ask(spoken: false); ended("Stopped.", 1); precondition(asking == nil && !speaker.on && field.isEnabled)
    ask(); ended("Okay, I left that out 👍", 0); precondition(asking == nil && bubble.text == "Okay, I left that out 👍"); show("")
    ask(); wonder("nonsense"); precondition(asking?.n == n); ended("", 1)
    ask(spoken: false); dismiss(); precondition(asking == nil && !speaker.on && !bubble.isUp); ended("Stopped.", 1); comeBack()
    let saved = work
    let plan = PartsPlan(parts: ["Flights","Weather"].map { PartsPlan.Part(text: $0,label: $0,needs: 0,scope: []) },pool:"")
    for question in ["Pay 20 coins?","Send this message?","Delete this file?"] {
      time += 20
      held = false
      let first = Work(), other = Work()
      work = first
      run = Process()
      divide(first,plan,continuing:true)
      precondition(backlog.count == 1 && first.group === backlog[0].group)
      other.group = backlog.removeFirst().group
      other.part = 1
      work = other
      run = Process()
      first.confirmation = #"{"n":1,"question":"\#(question)"}"#
      nextQuestion()
      other.confirmation = first.confirmation ?? #"{"n":1,"question":"Send this message?"}"#
      precondition(owner === first && speaker.on && speaker.lastSpoken == "Flights. " + question)
      speaker.done()
      time += 2
      testTold = []
      heard("yes", sure: 0.99)
      precondition(testRecipient == first.id && testTold.filter { $0 == "yes 1" }.count == 1, question)
      precondition(other.confirmation != nil && asking == nil)
      work = first
      tell("hold")
      work = other
      tell("go")
      precondition(testRecipient == first.id && work === other, "go is for who was told to hold")
      run = nil
      work = first
      run = nil
    }
    for code:Int32 in [78,101] {
      work = Work()
      run = Process()
      divide(work,plan,continuing:true)
      let first = work, sibling = backlog.removeFirst()
      work = sibling
      run = Process()
      work = first
      repeatRequest = { _ in preconditionFailure("a crashed part must not retry") }
      ended("",code,untouched:true)
      precondition(running.count == 1 && running[0] === sibling && sibling.group?.results[0] == "failed")
      work = sibling
      ended("Clear",0)
      precondition(bubble.text.contains("Flights — failed") && bubble.text.contains("Clear"))
      show("")
    }
    work = saved
    // The way there: lines of the engine.
    let lines = StderrLines()
    lines.draw = { _ in false }
    let mark = Data("\u{1}overlay {\"ev\":\"draw\"}\n".utf8)
    precondition(lines.add(mark).isEmpty && lines.missedMark)
    lines.draw = { _ in
      precondition(lines.add(Data()).isEmpty, "drawing does not hold the reader lock")
      return true
    }
    precondition(lines.add(mark).isEmpty && !lines.missedMark)
    lines.draw = { _ in preconditionFailure("clear does not draw") }
    precondition(lines.add(Data("\u{1}overlay {\"ev\":\"clear\"}\n".utf8)).isEmpty && !lines.missedMark)
    let start = Date()
    precondition(!CursorOverlay().draw(#"{"ev":"draw"}"#) && Date().timeIntervalSince(start) < 0.5)
    precondition(lines.add(Data("\u{1}rece".utf8)).isEmpty && !lines.received)
    precondition(lines.add(Data("ived\n".utf8)).isEmpty && lines.received)
    precondition(lines.add(Data("\u{1}confirm {\"n\":1}\n\u{1}settled 1\nerror\n".utf8)) == ["\u{1}confirm {\"n\":1}", "\u{1}settled 1"])
    testTold = []
    return time
  }
}

/// Lets the windows and what moves in them catch up.
private func settle(_ seconds: Double = 0.3) { RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds)) }
/// Until nothing moves in it any more: on a busy Mac that takes longer.
private func untilStill(_ view: NSView) { patient { moving(view).isEmpty } }
private func patient(_ done: () -> Bool) { for _ in 0..<20 where !done() { settle(0.1) } }
/// What moves in a view just now. What has ended does not count: in a window nobody sees it stays on
/// the list until the next change.
private func moving(_ view: NSView) -> [String] {
  func all(_ layer: CALayer) -> [String] {
    (layer.animationKeys() ?? []).filter { key in
      layer.animation(forKey: key).map { $0.repeatCount > 0 || $0.beginTime == 0 || $0.beginTime + $0.duration > CACurrentMediaTime() } ?? false
    } + (layer.sublayers ?? []).flatMap(all)
  }
  return view.layer.map(all) ?? []
}
/// How long something keeps the app busy: until then nothing of it can be seen.
private func took(_ name: String, _ act: () -> Void) {
  let began = ProcessInfo.processInfo.systemUptime
  act()
  let seconds = ProcessInfo.processInfo.systemUptime - began
  print(name + ":", String(format: "%.1f ms", seconds * 1000))
  precondition(seconds < 0.1, name)
}

/// Draws what moves, moment by moment, without any screen.
final class Film {
  private let device = MTLCreateSystemDefaultDevice()!
  private let queue: MTLCommandQueue, texture: MTLTexture, renderer: CARenderer, size: NSSize
  /// Pictures taken so far, each with its time.
  private var taken: [(Double, NSImage)] = []
  private let layer: CALayer, world = CALayer(), spot: CGPoint
  /// `layer` shows itself at `place` on a stage of this size and colour.
  init(_ layer: CALayer, at place: NSPoint = .zero, on size: NSSize, _ colour: NSColor, sharp: CGFloat = 2) {
    (self.size, self.layer) = (size, layer)
    spot = CGPoint(x: place.x + layer.anchorPoint.x * layer.bounds.width, y: place.y + layer.anchorPoint.y * layer.bounds.height)
    let plan = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: Int(size.width * sharp), height: Int(size.height * sharp), mipmapped: false)
    (plan.usage, plan.storageMode) = ([.renderTarget, .shaderRead], .shared)
    queue = device.makeCommandQueue()!
    texture = device.makeTexture(descriptor: plan)!
    renderer = CARenderer(mtlTexture: texture, options: [kCARendererColorSpace: CGColorSpace(name: CGColorSpace.sRGB)!, kCARendererMetalCommandQueue: queue])
    let root = CALayer()
    CALayer.quiet {
      for l in [root, world] { l.anchorPoint = .zero }
      root.bounds = CGRect(x: 0, y: 0, width: size.width * sharp, height: size.height * sharp)
      root.backgroundColor = colour.cgColor
      world.setAffineTransform(CGAffineTransform(a: sharp, b: 0, c: 0, d: -sharp, tx: 0, ty: size.height * sharp))
      root.addSublayer(world)
      layer.position = spot
      world.addSublayer(layer)
      renderer.layer = root
      renderer.bounds = root.bounds
    }
    CATransaction.flush()
  }
  /// One more picture, `late` seconds after `start`.
  func take(from start: Double, _ late: Double) { taken.append((late, picture(at: start + late))) }
  func picture(at time: Double) -> NSImage {
    // AppKit takes the layer of a window's view back whenever the window is drawn.
    if layer.superlayer !== world {
      CALayer.quiet { layer.position = spot; world.addSublayer(layer) }
      CATransaction.flush()
    }
    renderer.beginFrame(atTime: time, timeStamp: nil)
    renderer.addUpdate(renderer.bounds)
    renderer.render()
    renderer.endFrame()
    let last = queue.makeCommandBuffer()!
    last.commit()
    last.waitUntilCompleted()
    var bytes = [UInt8](repeating: 0, count: texture.width * texture.height * 4)
    texture.getBytes(&bytes, bytesPerRow: texture.width * 4, from: MTLRegionMake2D(0, 0, texture.width, texture.height), mipmapLevel: 0)
    let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
    return NSImage(cgImage: CGImage(width: texture.width, height: texture.height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: texture.width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info,
      provider: CGDataProvider(data: Data(bytes) as CFData)!, decode: nil, shouldInterpolate: false, intent: .defaultIntent)!, size: size)
  }
  /// This one moment as a file.
  func keep(_ path: String, at time: Double) throws {
    try FileManager.default.createDirectory(atPath: "build/look", withIntermediateDirectories: true)
    let picture = picture(at: time).cgImage(forProposedRect: nil, context: nil, hints: nil)!
    try NSBitmapImageRep(cgImage: picture).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: path))
    print(path)
  }
  /// All moments on one sheet, each with its time in milliseconds, `across` in a row.
  func sheet(_ name: String, from start: Double, _ times: [Double], across: Int) throws {
    for time in times { take(from: start, time) }
    let gap: CGFloat = 4, down = (taken.count + across - 1) / across, wide = size.width + gap, high = size.height + gap + 12
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(wide * CGFloat(across) * 2), pixelsHigh: Int(high * CGFloat(down) * 2), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
      colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: wide * CGFloat(across), height: high * CGFloat(down))
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor(white: 0.5, alpha: 1).setFill()
    NSRect(origin: .zero, size: rep.size).fill()
    for (i, (time, picture)) in taken.enumerated() {
      let at = NSPoint(x: CGFloat(i % across) * wide, y: rep.size.height - CGFloat(i / across + 1) * high)
      picture.draw(at: at, from: .zero, operation: .copy, fraction: 1)
      ("\(Int((time * 1000).rounded()))" as NSString).draw(at: NSPoint(x: at.x + 3, y: at.y + size.height), withAttributes: [.font: NSFont.systemFont(ofSize: 9), .foregroundColor: NSColor.white])
    }
    NSGraphicsContext.restoreGraphicsState()
    try FileManager.default.createDirectory(atPath: "build/look", withIntermediateDirectories: true)
    try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "build/look/film-" + name + ".png"))
    print("build/look/film-" + name + ".png")
  }
}

extension Composer {
  /// The movements, each as a row of pictures in build/look: to be looked at, for no check can say how it feels.
  func checkFilm() throws {
    Island.still = { false }
    let light = NSColor(srgbRed: 0.86, green: 0.89, blue: 0.93, alpha: 1), dark = NSColor(srgbRed: 0.09, green: 0.10, blue: 0.14, alpha: 1)
    /// An island in a window of its own: first as it was, then something happens, and that is filmed.
    func film(_ name: String, _ colour: NSColor, _ times: [Double], across: Int = 5, wide: CGFloat = 170, first: (Island) -> Void = { _ in }, _ act: (Island) -> Void) throws {
      let window = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false), island = Island(), top = NSPoint(x: 400, y: 400)
      window.contentView = island
      window.orderFrontRegardless()
      island.mic.turn(.mic, "")
      island.take(.small, "", top: top, pointer: .zero)
      first(island)
      settle(0.9)
      island.display()
      // It is on the stage before anything happens: some movements begin with what was seen last.
      let size = NSSize(width: wide, height: 52), middle = NSPoint(x: size.width / 2, y: 8), film = Film(island.layer!, at: NSPoint(x: middle.x - window.frame.width / 2, y: middle.y), on: size, colour)
      _ = film.picture(at: CACurrentMediaTime())
      act(island)
      let start = CACurrentMediaTime()
      window.displayIfNeeded()
      CALayer.quiet { island.layer!.position = CGPoint(x: middle.x - window.frame.width / 2 + island.layer!.anchorPoint.x * window.frame.width, y: middle.y + island.layer!.anchorPoint.y * window.frame.height) }
      CATransaction.flush()
      try film.sheet(name, from: start, times, across: across)
      window.contentView = nil
      window.orderOut(nil)
    }
    func every(_ step: Double, _ count: Int, from: Double = 0) -> [Double] { (0..<count).map { from + Double($0) * step } }
    let top = NSPoint(x: 400, y: 400)
    try film("arrives", light, every(0.03, 15)) { $0.arrive() }
    try film("works", dark, every(0.1, 25)) { island in
      island.mic.turn(.stop, "")
      island.take(.line, "Working…", top: top, pointer: .zero)
      island.be(.works)
    }
    try film("flaps", dark, every(0.05, 32, from: 0.8), across: 8, wide: 100) { $0.be(.works) }
    try film("words", light, every(0.025, 12), first: { $0.take(.line, "Thinking…", top: top, pointer: .zero) }) { $0.take(.line, "Drawing…", top: top, pointer: .zero) }
    try film("done", dark, every(0.04, 15) + every(0.05, 10, from: 1.55), first: { $0.be(.works) }) { $0.be(.rests); $0.done() }
    try film("unticks", dark, every(0.025, 10), first: { $0.done() }) { $0.mark.untick() }
    try film("failed", light, every(0.05, 15)) { $0.failed() }
    try film("waits", dark, every(0.16, 10), first: { $0.take(.line, "Yes or no?", top: top, pointer: .zero) }) { $0.be(.waits) }
    try film("auto", light, every(0.05, 15)) { $0.wear(auto: true) }
    try film("near", light, every(0.02, 10)) { $0.near(true) }
    try film("types", light, every(0.025, 12), across: 3, wide: 400) { $0.take(.open, "", top: top, pointer: .zero) }
    // A reply and a notice, as they come and as they go.
    for (name, small, text) in [("reply", false, "You are free on Friday 🙂 Shall I put the dentist there?"), ("notice", true, "Auto mode is on ⚡️")] {
      let bubble = Bubble(small: small)
      func shot(_ name: String, _ times: [Double], _ act: () -> Void) throws {
        act()
        let start = CACurrentMediaTime(), size = NSSize(width: bubble.frame.width + 30, height: bubble.frame.height + 30)
        bubble.window!.displayIfNeeded()
        try Film(bubble.layer!, at: NSPoint(x: 15, y: 15), on: size, small ? light : dark).sheet(name, from: start, times, across: 5)
      }
      try shot(name, every(0.03, 10)) { bubble.say(text, for: 60) { _ in .zero } }
      try shot(name + "-goes", every(0.03, 5)) { bubble.close() }
    }
    // What the engine drew, as it is seen: build/look/scenes.json, one scene on each line.
    if let scenes = try? String(contentsOfFile: "build/look/scenes.json", encoding: .utf8) {
      for (i, line) in scenes.components(separatedBy: "\n").filter({ !$0.isEmpty }).enumerated() {
        guard let drawing = Drawing(line) else { preconditionFailure("scene \(i)") }
        for p in drawing.pages.indices {
          let bubble = Bubble(small: false)
          bubble.say(i == 0 ? "Nobody invented gravity: Newton explained it in 1687, and Einstein went deeper in 1915. 🍎" : "This is what it looks like. 🙂", from: "example.org", drawn: drawing, for: 60) { _ in .zero }
          for _ in 0..<p { bubble.turn(by: 1) }
          settle(1.6)
          bubble.window!.displayIfNeeded()
          let size = NSSize(width: bubble.frame.width + 30, height: bubble.frame.height + 30)
          try Film(bubble.layer!, at: NSPoint(x: 15, y: 15), on: size, light).keep("build/look/picture-\(i)-\(p).png", at: CACurrentMediaTime())
          bubble.close()
        }
      }
    }
    // The wing by itself, and larger.
    for way in [Bird.Way.calm, .fast] {
      let bird = Bird(100), start = CACurrentMediaTime()
      bird.fly(way)
      try Film(bird, at: NSPoint(x: 10, y: 10), on: NSSize(width: 120, height: 120), dark, sharp: 1).sheet(way == .calm ? "wing" : "wing-fast", from: start, every(way == .calm ? 0.03 : 0.02, 14), across: 7)
    }
    // What the ghost plays, on a piece of screen as large as it takes.
    for (name, flies, colour) in [("hides", false, light), ("closes", true, light), ("closes-dark", true, dark)] {
      placeholder("Looking for a pen…")
      unhide()
      settle(0.4)
      let start = CACurrentMediaTime()
      ghost.fold(island.picture(), panel.frame, flies: flies)
      let stage = ghost.panel.contentView!
      try Film(stage.layer!, on: stage.frame.size, colour).sheet(name, from: start, flies ? every(0.045, 16) : every(0.02, 10), across: flies ? 4 : 5)
      ghost.clear()
    }
    rest()
    let start = CACurrentMediaTime(), long = ghost.fly(from: sky, to: nest), stage = ghost.panel.contentView!
    try Film(stage.layer!, on: stage.frame.size, light).sheet("comes", from: start, every(long / 14, 16), across: 4)
    ghost.clear()
  }

  /// The window of the first start: its film, every page, and how one gives way to the next. To be looked at.
  func checkTour() throws {
    Island.still = { false }
    func every(_ step: Double, _ count: Int, from: Double = 0) -> [Double] { (0..<count).map { from + Double($0) * step } }
    let keys = ["OpenAI API", "ChatGPT", "Codex", "Claude Code", "Claude API", "Gemini"], ids = ["openai", "chatgpt", "codex", "claude", "anthropic", "gemini"]
    func some(_ ready: Set<String>) -> [AgentChoice] {
      zip(ids, keys).map { AgentChoice(id: $0, name: $1, route: "builtin", available: ready.contains($0), models: [], hint: nil, usual: nil) } + [AgentChoice(id: "local", name: "Direct commands only", route: "local", available: true, models: [], hint: nil, usual: nil)]
    }
    func none(_ on: Int) -> [(String, String, Bool)] { accessRows.enumerated().map { ($1.0, $1.1, $0 < on) } }
    /// The page as it is now, and how it came: the window's own layer is filmed, so a new one is taken each time.
    func shoot(_ name: String, from: Step?, _ to: Step, way: Bool = true, _ then: () -> Void = {}) throws {
      if accessPanel != nil { endSetup() }
      vanish()
      ghost.clear()
      touring = true
      if let from { present(from); settle(0.6) }
      let first = CACurrentMediaTime()
      if from == nil { present(to) }
      let guide = accessPanel!.contentView as! Guide
      accessTimer?.invalidate()
      guide.displayIfNeeded()
      let film = Film(guide.layer!, on: Guide.size, .black, sharp: 1)
      _ = film.picture(at: CACurrentMediaTime())
      let start = from == nil ? first : CACurrentMediaTime()
      if from != nil { present(to); accessTimer?.invalidate(); guide.displayIfNeeded(); CATransaction.flush() }
      if way { try film.sheet("tour-" + name, from: start, every(0.05, 10), across: 5) }
      settle(0.7)
      then()
      settle(0.7)
      guide.displayIfNeeded()
      CATransaction.flush()
      let sharp = Film(guide.layer!, on: Guide.size, .black)
      try sharp.keep("build/look/tour-" + name + "-page.png", at: CACurrentMediaTime())
    }
    let start = CACurrentMediaTime(), demo = Demo(.job)
    try Film(demo.layer!, on: demo.frame.size, .black, sharp: 1).sheet("demo", from: start, every(0.35, 30), across: 5)
    // From the window up to the island.
    let flown = CACurrentMediaTime(), long = ghost.fly(from: NSPoint(x: 756, y: 720), to: NSPoint(x: 756, y: 920)), stage = ghost.panel.contentView!
    try Film(stage.layer!, on: stage.frame.size, NSColor(srgbRed: 0.86, green: 0.89, blue: 0.93, alpha: 1)).sheet("tour-flight", from: flown, every(long / 14, 16), across: 8)
    ghost.clear()
    let looks = NSApp.appearance
    defer { NSApp.appearance = looks }
    know(some(["openai", "codex", "claude"]))
    NSApp.appearance = NSAppearance(named: .darkAqua)
    try shoot("hello-dark", from: nil, .hello, way: false) { settle(4.5) }
    try shoot("access-dark", from: .hello, .access, way: false) { renderAccess(none(1)) }
    try shoot("brain-dark", from: .access, .brain, way: false)
    try shoot("trial-dark", from: .brain, .trial, way: false)
    NSApp.appearance = NSAppearance(named: .aqua)
    try shoot("hello", from: nil, .hello) { settle(4.5) }
    try shoot("access", from: .hello, .access) { renderAccess(none(1)) }
    try shoot("brain", from: .access, .brain)
    try shoot("trial", from: .brain, .trial) { (accessPanel!.contentView as! Guide).page.trials.first?.done() }
    know(some([]))
    try shoot("no-brain", from: .trial, .brain, way: false)
    touring = false
    Self.lacks = true
    endSetup()
    setupAccess()
    settle(0.6)
    renderAccess(none(4).map { ($0.0, $0.1, $0.1 != "ScreenCapture") })
    settle(0.6)
    accessPanel!.contentView!.displayIfNeeded()
    try Film(accessPanel!.contentView!.layer!, on: Guide.size, .black).keep("build/look/tour-back-page.png", at: CACurrentMediaTime())
  }

  /// The island: how wide it is, when the field is open, what hides it, and that it can rest.
  func checkIsland() {
    var time = 100_000.0, at = NSPoint.zero, keyboard = false, use = SoundUse()
    Ear.clock = { time }
    Composer.attended = { true }
    Composer.allowed = { true }
    SoundUse.now = { use }
    Composer.pointer = { at }
    Composer.hasKeyboard = { _ in keyboard }
    Island.still = { false }
    let screen = barScreen!.visibleFrame
    /// Once all is calm the window is exactly as big as the island, in the middle below the menu bar.
    func settled(_ width: CGFloat) -> Bool {
      settle()
      let f = panel.frame
      return island.width == width && f.size == NSSize(width: width, height: 36) && abs(f.midX - screen.midX) <= 1 && (4...60).contains(screen.maxY - f.maxY)
    }
    func working() { run = Process(); cancelled = false; field.isEnabled = false; mic.turn(.stop, "Stop request") }
    func escape() { _ = control(field, textView: NSTextView(), doCommandBy: #selector(NSResponder.cancelOperation(_:))) }
    func leave() { keyboard = false; windowDidResignKey(Notification(name: NSWindow.didResignKeyNotification, object: panel)) }
    /// At work the bird beats its wing and the light goes round, and that is all, once what only begins or ends is over.
    let work: Set = ["flap", "bob", "lap"]
    func moves(_ only: Set<String>) -> Bool { patient { Set(moving(island)) == only }; return Set(moving(island)) == only }

    // As wide as what it shows, and never wider than 440.
    var last = Island.width(.line)
    precondition(Island.width(.small) == 80 && Island.width(.open) == 380 && last == 150)
    for text in stride(from: CGFloat(0), to: 3000, by: 0.5) {
      let width = Island.width(.line, text: text)
      precondition(width >= last && width <= 440 && (width == 440 || width >= text + 82), "\(text)")
      last = width
    }
    precondition(last == 440)
    // What is still seen of it when it goes, and before it comes, lets every click through.
    precondition(ghost.panel.ignoresMouseEvents && !ghost.panel.isVisible && ghost.panel.level == .screenSaver && !ghost.panel.canBecomeKey)
    took("Comes") { unhide() }
    precondition(settled(80) && island.form == .small && moves([]), "\(panel.frame) \(moving(island))")

    // A task: its step in one line, cut before the way to stop, which is always at the end.
    working()
    let steps: [(String, ClosedRange<CGFloat>)] = [
      ("Working…", 150...160), ("Looking for the cheapest blue pen…", 250...340), (String(repeating: "a long name ", count: 30) + "…", 440...440)]
    for (text, wide) in steps {
      placeholder(text)
      precondition(island.form == .line && island.text == text && wide.contains(island.width) && settled(island.width), "\(text) \(panel.frame)")
      let middle = field.superview!, line = middle.subviews.first { $0 !== field } as! NSTextField
      precondition(middle.frame.maxX <= mic.frame.minX && mic.frame.maxX == island.width - 4 && middle.subviews.allSatisfy { $0.frame.maxX <= middle.bounds.maxX })
      precondition(line.cell!.expansionFrame(withFrame: line.bounds, in: line).isEmpty == (island.width < 440), "only what is too long is cut: \(text)")
      precondition(moves(work), "only the bird and the light move: \(moving(island))")
    }
    // Under the pointer it only grows: the way to stop does not run away from a click.
    at = NSPoint(x: panel.frame.maxX - 18, y: panel.frame.midY)
    placeholder("Working…")
    precondition(settled(440))
    at = .zero
    island.onLeave()
    let short = island.width
    precondition(short <= 160 && settled(short))
    // Changed on its way it goes on from there, and always in whole points.
    for text in ["Looking for the cheapest blue pen…", "Working…", "Opening the calendar…", "Looking for the cheapest blue pen of all…"] {
      placeholder(text)
      let f = panel.frame
      precondition(f.width >= island.width && f.width.truncatingRemainder(dividingBy: 2) == 0 && f.minX == f.minX.rounded(), "\(f)")
      precondition(moving(island).contains("bounds.size.width"))
      settle(0.05)
    }
    precondition(settled(island.width) && moves(work))
    // There in a fifth of a second, and never past it.
    precondition(Spring.left(0) == 1 && Spring.left(Spring.time) == 0 && Spring.time <= 0.25)
    for i in 1...20 { precondition(Spring.left(Double(i) / 100) < Spring.left(Double(i - 1) / 100) && Spring.left(Double(i) / 100) >= 0) }
    // Someone who wants fewer movements gets none, only fades.
    Island.still = { true }
    placeholder("Working…")
    precondition(panel.frame.width == short && !moving(island).contains { $0.contains("bounds") || $0.contains("position") } && moves(["breathe"]), "\(moving(island))")
    placeholder("Waiting for you…")
    precondition(moves([]) && island.mood == .waits, "its edge is light, and stands still: \(moving(island))")
    Island.still = { false }
    // Whatever waits for the person pulls at their sleeve.
    placeholder("Waiting for you.")
    precondition(moves(["glow"]) && island.mood == .waits, "\(moving(island))")
    // What waits for somebody else does not: that can take hours, and nothing moves meanwhile.
    placeholder("Waiting for a new message…")
    watch(true)
    precondition(moves([]) && island.mood == .watches && island.text == "Waiting for a new message…", "\(moving(island))")
    watch(false)
    placeholder("Working…")
    precondition(moves(work) && island.mood == .works, "\(moving(island))")
    ended("Done! 🎉", 0)
    precondition(settled(80) && island.form == .small && moves([]) && bubble.text == "Done! 🎉" && !notice.isUp)

    // A small thing needs no words: the bird flies, and a tick says that it is done. Only somebody
    // who cannot see that is told.
    let announce = Bubble.announce
    var announced: [String] = []
    Bubble.announce = { announced.append($0) }
    show("")
    working()
    (started, plain, source) = (ProcessInfo.processInfo.systemUptime, true, "")
    placeholder("Opening Notes…", filler: true)
    precondition(island.form == .small && island.text.isEmpty && settled(80) && moves(work), "\(moving(island))")
    // What waits for the person is there at once.
    placeholder("Waiting for you…")
    precondition(island.text == "Waiting for you…")
    placeholder("Opening Notes…", filler: true)
    precondition(island.text.isEmpty)
    ended("Notes is open 👍 · 1 step verified · 0.4s", 0)
    precondition(island.mark.ticks && !bubble.isUp && !notice.isUp && announced == ["Notes is open 👍"] && settled(80))
    settle(1.7)
    precondition(!island.mark.ticks && moves([]))
    // The next request does not wait for the tick to go.
    working(); plain = true
    ended("Notes is open 👍", 0)
    working()
    placeholder("Working…", filler: true)
    precondition(!island.mark.ticks && !plain)
    // A question is asked, a failure is told, and "stop" gets its word, whatever was said before.
    for (message, status, asking, stopped) in [("Which one", Int32(0), true, false), ("Which one?", 0, false, false), ("Stopped: no progress.", 2, false, false), ("Stopped.", 0, false, true)] {
      working()
      (plain, asks, cancelled) = (true, asking, stopped)
      ended(message, status)
      precondition(!island.mark.ticks && (stopped ? notice.text : bubble.text) == message && asked == (status == 0 && !stopped), message)
    }
    asked = false
    Bubble.announce = announce
    let lines = StderrLines()
    let proof = String(Int(Date().timeIntervalSince1970 * 1000) + 180000) + " [1,2]"
    precondition(lines.add(Data("\u{1}status Opening Notes\n\u{1}edit \(proof)\n\u{1}tick\n\u{1}from a.example.org\n\u{1}asks\n\u{1}took 1\nno such file\n".utf8)) == ["Opening Notes", "\u{1}tick", "\u{1}from a.example.org", "\u{1}asks", "\u{1}took 1"])
    precondition(lines.takeEdit() == proof && lines.takeEdit() == nil)
    let firstJob = Work(), otherJob = Work()
    firstJob.rememberEdit(proof)
    otherJob.rememberEdit("0 [3]")
    precondition(firstJob.edit == proof && otherJob.edit == nil)
    firstJob.rememberEdit(nil)
    precondition(firstJob.edit == nil)
    let checkingTask = Process(), checkingInput = Pipe()
    let savedWork = self.work
    self.work = firstJob
    run = checkingTask
    pipe = checkingInput
    cancelled = false
    precondition(checkEvent("\u{1}beside \"Ready.\"", from: checkingTask, edit: { proof }))
    precondition(run == nil && checking?.process === checkingTask && firstJob.edit == proof && otherJob.edit == nil)
    firstJob.rememberEdit(nil)
    self.work = savedWork
    run = Process() // Keep editing from prewarming an engine.
    controlTextDidBeginEditing(Notification(name: NSControl.textDidBeginEditingNotification))
    run = nil
    precondition(checking == nil)
    checking = (checkingTask, Pipe())
    escape()
    precondition(checking == nil)
    precondition(checkEvent("\u{1}corrected \"Too late.\"", from: checkingTask))
    precondition(bubble.text != "Too late.")
    // Whatever else the engine marks is for the bar, and never part of an error.
    let more = StderrLines()
    precondition(more.add(Data("\u{1}awaits\n\u{1}awaits over\n\u{1}meant\n\u{1}nothing\nno such file\n".utf8)) == ["\u{1}awaits", "\u{1}awaits over", "\u{1}meant", "\u{1}nothing"])
    show("")

    // A click on the mark opens the field with the cursor in it; Escape closes and empties it.
    took("Click on the mark") { pressMark() }
    precondition(typing && island.form == .open && field.currentEditor() != nil && settled(380))
    precondition(island.hitTest(NSPoint(x: 100, y: 18))!.isDescendant(of: field))
    field.stringValue = "find a"
    escape()
    precondition(!typing && field.stringValue.isEmpty && field.currentEditor() == nil && settled(80) && !bubble.isUp)
    // So does a click between the buttons, which get their own.
    placeholder("I didn’t catch that. Say it again?")
    precondition(settled(island.width) && island.hitTest(NSPoint(x: 100, y: 18)) === island)
    precondition(island.hitTest(NSPoint(x: 18, y: 18)) === island.mark && island.hitTest(NSPoint(x: island.width - 18, y: 18)) === mic)
    island.onPress()
    precondition(typing)
    // The person goes on elsewhere: an empty field closes, a half-written request stays.
    leave()
    precondition(!typing)
    rest()
    startTyping()
    field.stringValue = "find a blue pen"
    leave()
    precondition(typing && settled(380))

    // The pointer anywhere over it brings a small ×, in its upper left corner, and takes it along again.
    // What it covers of the mark is a corner; the rest still opens the field, and nothing else moves.
    let out = island.shut, watched = island.trackingAreas.filter { $0.options.contains([.mouseEnteredAndExited, .inVisibleRect, .activeAlways]) && $0.owner === island }
    precondition(watched.count == 1 && out.isHidden && island.hitTest(NSPoint(x: 6, y: 30)) !== out, "all of the island is watched, and not only the mark")
    let crossing = NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: panel.windowNumber, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil)!
    func over(_ part: NSView?) {
      at = part.map { let r = panel.convertToScreen($0.convert($0.bounds, to: nil)); return NSPoint(x: r.midX, y: r.midY) } ?? .zero
      if part != nil { island.mouseEntered(with: crossing) } else { island.mouseExited(with: crossing) }
    }
    for (text, part) in [("", island.mark), ("", mic), ("Opening the calendar…", island), ("Opening the calendar…", mic)] as [(String, NSView)] {
      escape()
      placeholder(text)
      _ = settled(island.width)
      let wide = island.width
      over(part)
      precondition(!out.isHidden && settled(wide) && moves([]) && out.toolTip!.hasPrefix("Close. Stops everything."), "\(moving(island))")
      precondition(out.frame.minX == 0 && out.frame.maxY == 36 && out.frame.maxX < island.mark.frame.midX && out.frame.minY > island.mark.frame.midY)
      precondition(island.hitTest(NSPoint(x: 6, y: 30)) === out && island.hitTest(NSPoint(x: 20, y: 16)) === island.mark && island.hitTest(NSPoint(x: wide - 18, y: 18)) === mic)
      // Something new to say makes it wider and not smaller: it is still under the pointer, and so the × stays.
      if text.isEmpty { placeholder("Looking for the cheapest blue pen…"); precondition(settled(island.width) && island.width > wide && !out.isHidden) }
      over(nil)
      precondition(island.hitTest(NSPoint(x: 6, y: 30)) !== out, "at once a click there means the island again")
      settle(0.2)
      precondition(out.isHidden)
    }
    // It comes back while it is still going away.
    over(mic); over(nil); over(mic); settle(0.2)
    precondition(!out.isHidden && island.hitTest(NSPoint(x: 6, y: 30)) === out)
    over(nil)
    // The field closes, and its end moves away from a pointer that stands still.
    placeholder("")
    startTyping()
    _ = settled(380)
    over(mic)
    escape()
    precondition(settled(80) && out.isHidden)
    // While one types too, and a click on it closes: all stops, and the shortcut brings it back without the ×.
    startTyping()
    over(mic)
    precondition(!out.isHidden && settled(380) && typing)
    took("Click on ×") { out.performClick(nil) }
    precondition(away && !panel.isVisible && !typing && out.isHidden && run == nil && !listening)
    at = .zero
    summon()
    precondition(!away && panel.isVisible && typing && out.isHidden && settled(380))
    escape()
    placeholder("I didn’t catch that. Say it again?")
    startTyping()
    field.stringValue = "find a blue pen"
    leave()

    // It goes and comes at once. What is still seen of it goes by itself, and never lies over one that is back.
    for flies in [false, true] {
      settle()
      let was = panel.frame
      took(flies ? "Flies away" : "Goes") { vanish(flies: flies) }
      precondition(!panel.isVisible && ghost.panel.isVisible && ghost.panel.frame.contains(was))
      settle(Ghost.leaves + 0.15)
      precondition(!ghost.panel.isVisible && ghost.panel.contentView?.layer?.sublayers == nil)
      unhide(); vanish(flies: flies); unhide()
      precondition(panel.isVisible && !ghost.panel.isVisible)
    }
    // The bird comes first, and the island opens round it. Whoever wants to type does not wait for that.
    vanish()
    took("Comes with the bird") { unhide(from: sky) }
    precondition(panel.isVisible && ghost.panel.isVisible && (0.2...0.8).contains(island.opensIn), "\(island.opensIn)")
    settle(island.opensIn + 0.4)
    precondition(!ghost.panel.isVisible && moves([]) && settled(island.width))
    vanish(); escape(); unhide(from: sky)
    took("Types before it is there") { startTyping() }
    precondition(typing && island.opensIn == 0 && settled(380))
    field.stringValue = "find a blue pen"
    leave()
    Island.still = { true }
    vanish(); unhide(from: sky)
    precondition(panel.isVisible && !ghost.panel.isVisible && island.opensIn == 0)
    Island.still = { false }

    // The shortcut: back to a request that was left, away while one could type, there again to type.
    summon()
    precondition(panel.isVisible && typing)
    keyboard = true
    took("Shortcut, hides") { summon() }
    precondition(!panel.isVisible && !typing && field.stringValue == "find a blue pen")
    took("Shortcut, shows") { summon() }
    precondition(panel.isVisible && typing && field.stringValue == "find a blue pen" && settled(380))
    escape()
    keyboard = false
    summon()
    precondition(panel.isVisible && typing && field.stringValue.isEmpty)

    // Return: in the same moment the field is gone and the way to stop is there. Nobody answers here.
    let engine = Process(), input = Pipe()
    engine.executableURL = URL(fileURLWithPath: "/bin/cat")
    engine.standardInput = input
    engine.standardOutput = FileHandle.nullDevice
    try! engine.run()
    warm = (engine, input, agent + "|" + model, FileManager.default.temporaryDirectory)
    warmTimer = Timer.scheduledTimer(withTimeInterval: 60, repeats: false) { _ in }
    field.stringValue = "find a blue pen"
    took("Return") { submit() }
    precondition(run === engine && !typing && field.stringValue.isEmpty && island.form == .small && mic.face == .stop && settled(80))
    // There is nothing to type into now: the shortcut hides and shows, a click on the mark does nothing.
    summon()
    precondition(!panel.isVisible)
    summon()
    pressMark()
    precondition(panel.isVisible && !typing && settled(80))
    // It takes longer: now it says what it does, in one word.
    settle(Self.short)
    precondition(island.text == "Thinking…" && island.width <= 164 && settled(island.width), "\(island.text) \(island.width)")
    took("Stop") { toggleMic() }
    precondition(cancelled && island.text == "Stopping…")
    announced = []
    Bubble.announce = { announced.append($0) }
    ended("Cancelled or disconnected", 1)
    precondition(!notice.isUp && !bubble.isUp && settled(80) && announced == ["Stopped."], "the button shows it, and only who cannot see it is told")
    // The mic says it by itself too, and what was asked for by voice gets its tick.
    listenOn(); announced = []
    toggleMic()
    precondition(listening && announced.isEmpty, "a second click on Stop came too late to mean the microphone")
    endedAt -= 2
    toggleMic()
    precondition(!listening && !notice.isUp && !bubble.isUp && !island.mark.ticks && announced == ["Stopped listening."])
    listenOn(); announced = []
    heard("stop listening")
    precondition(!listening && !notice.isUp && !bubble.isUp && island.mark.ticks && announced == ["Stopped listening."])
    island.mark.untick()
    Bubble.announce = announce

    // Out of sight and nothing more: the task and listening go on, nothing moves, and its reply comes.
    listenOn()
    working()
    placeholder("Opening the calendar…")
    let task = run, hearing = ear
    hide()
    settle()
    precondition(!panel.isVisible && run === task && !cancelled && listening && ear === hearing && moves([]), "\(moving(island))")
    placeholder("Looking for Friday…")
    ended("You are free on Friday 🙂", 0)
    precondition(!panel.isVisible && listening && ear === hearing && bubble.isUp && bubble.text == "You are free on Friday 🙂")
    togglePanel()
    precondition(panel.isVisible && listening && ear === hearing)

    // The Dock puts away what is there. Opening Openfall in any other way shows it, also twice.
    precondition(Composer.hides(sender: 7, dock: 7, showing: true) && !Composer.hides(sender: 7, dock: 7, showing: false))
    for sender in [nil, 8] as [pid_t?] { precondition(!Composer.hides(sender: sender, dock: 7, showing: true) && !Composer.hides(sender: sender, dock: 7, showing: false)) }
    precondition(!Composer.hides(sender: nil, dock: nil, showing: true))
    for _ in 0..<2 { _ = applicationShouldHandleReopen(NSApp, hasVisibleWindows: true); precondition(panel.isVisible) }
    // The same as the system sends it: here Openfall itself plays the Dock.
    NSApp.finishLaunching()
    let click = NSAppleEventDescriptor(eventClass: AEEventClass(kCoreEventClass), eventID: AEEventID(kAEReopenApplication), targetDescriptor: .currentProcess(),
                                       returnID: AEReturnID(kAutoGenerateReturnID), transactionID: AETransactionID(kAnyTransactionID))
    func open(_ dock: pid_t) -> Bool {
      Composer.dock = { dock }
      _ = try! click.sendEvent(options: .noReply, timeout: 1)
      settle(0.05)
      return panel.isVisible
    }
    precondition(!open(getpid()) && open(getpid()) && !open(getpid()), "a click in the Dock hides it, and shows it again")
    precondition(open(1) && open(1), "opened from elsewhere it stays")
    menuNeedsUpdate(checkMenu)
    func has(_ title: String) -> Bool { checkMenu.items.contains { $0.title == title } }
    precondition(has("Hide Openfall") && has("Close Openfall") && has("Quit Openfall"))

    // One can see that it hears: the bars follow a voice and stand still without one.
    bubble.close()
    time += 60
    rest()
    precondition(mic.face == .hears && settled(80))
    func hear(_ level: Float, _ seconds: Double) { for _ in 0..<Int(seconds * 10) { time += 0.1; ear!.hear(level, 0.1) } }
    hear(0.002, 2)
    precondition(mic.heard.allSatisfy { $0 == 0 } && moves([]))
    hear(0.1, 0.3)
    precondition(mic.heard.prefix(3).allSatisfy { $0 > 0.5 }, "\(mic.heard)")
    hear(0.002, 2)
    precondition(mic.heard.allSatisfy { $0 == 0 })
    hear(0.03, 60)
    precondition(mic.heard.allSatisfy { $0 == 0 }, "a fan is no voice")
    precondition(settled(80) && moves([]), "it listens and rests: \(moving(island))")
    // The words of a request are there while they are said. Talk is not.
    heardSoFar("he never came back from the war")
    precondition(island.form == .small)
    heardSoFar("open the calendar")
    precondition(island.form == .open && !typing && field.placeholderAttributedString!.string == "open the calendar" && settled(380))
    precondition(island.hitTest(NSPoint(x: 100, y: 18)) === island, "a click on them opens the field")
    heard("open the calendar")
    precondition(testVoiceSubmissions == ["open the calendar"] && settled(80))
    // In a call it says how to be heard, once, and is small again.
    use.call = true; tend()
    precondition(island.text == Composer.byName)
    told = Composer.byName; layout(); rest()
    precondition(settled(80))
    use.call = false; tend()
    precondition(told.isEmpty)
    listenOff("checked")

    // A request that needed a permission first waits in the field.
    working()
    spokenRun = false
    lastText = "find a blue pen"
    ended("", 77)
    precondition(accessPanel != nil && !panel.isVisible)
    finishAccess()
    precondition(panel.isVisible && typing && field.stringValue == "find a blue pen")
    escape()
    for key in ["Accessibility", "ScreenCapture"] {
      var resumed = 0
      precondition(!canResumeAccess(key, untouched: false) && canResumeAccess(key, untouched: true))
      neededAccess = key
      afterAccess = (Date().addingTimeInterval(120), { resumed += 1 })
      setupAccess()
      renderAccess([("", key, false)])
      precondition(resumed == 0)
      renderAccess([("", key, true)])
      renderAccess([("", key, true)])
      precondition(resumed == 1 && afterAccess == nil && accessPanel == nil)
    }
    neededAccess = "Accessibility"
    afterAccess = (.distantPast, { preconditionFailure("expired") })
    setupAccess()
    let pageBefore = (accessPanel!.contentView as! Guide).page
    renderAccess([("", "Accessibility", true)])
    precondition(neededAccess == nil && afterAccess == nil)
    precondition((accessPanel!.contentView as! Guide).page === pageBefore && pageBefore.subtitle!.stringValue.contains("expired"))
    finishAccess()
    working(); recording = true; spokenRun = true
    ended("", 77, untouched: true)
    precondition(neededAccess == nil && afterAccess == nil && bubble.text.contains("Accessibility"))
    recording = false
    // Closed for good: nothing is on the screen, and nothing comes.
    reply("Which one?", asked: true)
    dismiss()
    reply("Done!"); show("Stopped.")
    settle()
    precondition(away && !panel.isVisible && !bubble.isUp && !notice.isUp && moves([]), "\(moving(island))")
    comeBack()
    precondition(!away)
  }

  /// The bubbles: where a reply goes, how long it stays, and what puts it away.
  func checkBubble() {
    var time = 100_000.0, at = NSPoint.zero, announced: [String] = []
    Ear.clock = { time }
    Composer.pointer = { at }
    var idle = 0.0
    Bubble.idle = { idle }
    Bubble.announce = { announced.append($0) }
    Island.still = { false }
    func words(_ count: Int) -> String { Array(repeating: "again", count: count).joined(separator: " ") }
    for (message, shown, question) in [
      ("Notes is open 👍 · 1 step verified · 0.4s", "Notes is open 👍", false), ("Done 👍 · 3 verified, 1 not · 12.0s", "Done 👍", false),
      ("It is 4·5 cm long · 2.5s", "It is 4·5 cm long", false), ("You won 🏆 · 45s", "You won 🏆", false), ("Which Priya? 🙂", "Which Priya? 🙂", true),
      ("“Ready?” is the title 🎬 · 1.0s", "“Ready?” is the title 🎬", false), ("", "", false), ("The race took 9.8s", "The race took 9.8s", false),
    ] {
      precondition(Bubble.words(message) == shown && Bubble.asks(message) == question, message)
    }

    // Time to read it: from five seconds to thirty, and a minute to answer a question.
    precondition(Bubble.time("Done! 🎉") == 5 && abs(Bubble.time(words(10)) - 5.8) < 0.001 && Bubble.time(words(200)) == 30)
    precondition(Bubble.time(words(200), asked: true) == 60 && Bubble.time("Stopped listening.", small: true) == 2.5)
    for n in 1..<60 { precondition(Bubble.time(words(n)) <= Bubble.time(words(n + 1)) && Bubble.time(words(n), small: true) <= Bubble.time(words(n))) }
    precondition(Bubble.time("मुझे दो लोग मिले। आप किससे बात करना चाहते हैं, प्रिया शर्मा या प्रिया वर्मा?") > 5)

    // At most 300 points of text and eight lines, and a little more for a long answer, however long it is.
    var high: CGFloat = 0
    for n in [1, 9, 20, 400] {
      bubble.say(words(n), for: 9) { _ in .zero }
      let size = bubble.frame.size
      precondition(size.width <= (n > 90 ? 424 : 334) && size.height > high && size.height < 220 && bubble.panel.frame.size == size, "\(n): \(size)")
      high = size.height
    }
    for text in [Array(repeating: "One line", count: 30).joined(separator: "\n"), "https://example.org/" + String(repeating: "a1b2", count: 60)] {
      bubble.say(text, for: 9) { _ in .zero }
      precondition(bubble.frame.width <= 424 && bubble.frame.height <= high, "\(bubble.frame.size)")
    }
    bubble.say("Done! 🎉", for: 9) { _ in .zero }
    precondition(bubble.frame.width < 120)
    bubble.say("Saved to Movies", for: 9, show: {}) { _ in .zero }
    precondition(bubble.subviews.filter { $0 is Control }.count == 1)
    bubble.say("Done! 🎉", for: 9) { _ in .zero }
    precondition(bubble.subviews.allSatisfy { $0 is NSTextField })
    // Under an answer stands the site it is from, small and whole, and not under the next one.
    let alone = bubble.frame.size
    bubble.say("Done! 🎉", from: "weather.example.org", for: 9) { _ in .zero }
    precondition(bubble.subviews.allSatisfy { $0 is NSTextField })
    let below = bubble.subviews.last as! NSTextField
    precondition(!below.isHidden && below.frame.maxY <= bubble.subviews[0].frame.minY && below.frame.maxX <= bubble.frame.width - 16 && below.cell!.cellSize.width <= below.frame.width + 1, "\(below.frame)")
    precondition(bubble.frame.height == alone.height + 20 && bubble.text == "Done! 🎉")
    bubble.say("Done! 🎉", for: 9) { _ in .zero }
    precondition(below.isHidden && bubble.frame.size == alone)
    // An answer with pictures: they stand above the words, inside the bubble, and one turns the pages.
    let shapes = ##"{"w":380,"pages":[{"h":120,"alt":"First","items":[["t",0,0,380,17,13,0,true,"#fffdf2ff","A title"],["c",50,60,20,"#4da3ff40","#4da3ffff"],["a",80,60,200,60,2,"#ffb53dff"]]},{"h":60,"alt":"Second","items":[["r",0,0,380,60,8,"#fffdf214",""]]}]}"##
    let two = Drawing(shapes)!
    precondition(Drawing("") == nil && Drawing("{}") == nil && Drawing(#"{"w":380,"pages":[]}"#) == nil && two.pages.count == 2)
    bubble.say("It pulls. 🍎", from: "example.org", drawn: two, for: 9) { _ in NSPoint(x: 300, y: 400) }
    let picture = bubble.subviews.first { $0 is DrawingView } as! DrawingView, first = bubble.panel.frame
    precondition(bubble.bounds.contains(picture.frame) && picture.frame.minY >= bubble.subviews[0].frame.maxY && picture.page?.alt == "First" && first.width == 418)
    precondition(!bubble.turn(by: -1) && bubble.turn(by: 1) && picture.page?.alt == "Second" && bubble.page == 1 && !bubble.turn(by: 1))
    precondition(bubble.panel.frame.height == first.height - 60 && bubble.panel.frame.maxY == first.maxY && bubble.text == "It pulls. 🍎")
    bubble.say("Done! 🎉", for: 9) { _ in .zero }
    precondition(bubble.subviews.allSatisfy { $0 is NSTextField } && bubble.frame.size == alone && !bubble.turn(by: 1))

    // Beside the window, where there is more room; at the edge when the window leaves none.
    let screen = NSRect(x: 0, y: 61, width: 1512, height: 888), size = NSSize(width: 300, height: 90)
    func top(_ screen: NSRect) -> NSRect { NSRect(x: screen.midX - 220, y: screen.maxY - 42, width: 440, height: 36) }
    func place(_ window: NSRect?, _ pointer: NSPoint = NSPoint(x: 700, y: 300)) -> NSRect {
      NSRect(origin: Bubble.place(size, in: screen, beside: window, pointer: pointer, island: top(screen)), size: size)
    }
    precondition(place(NSRect(x: 40, y: 100, width: 900, height: 700)).minX == 956, "window at the left: right of it")
    precondition(place(NSRect(x: 600, y: 100, width: 900, height: 700)).maxX == 584, "window at the right: left of it")
    precondition(place(NSRect(x: 0, y: 61, width: 1300, height: 888)).maxX == 1496, "little room: at the edge")
    for window in [screen, nil] {
      precondition(place(window).maxX == 1496 && place(window, NSPoint(x: 1200, y: 300)).minX == 16, "full screen: right, or left when the pointer is there")
    }
    precondition(abs(place(screen).maxY - (949 - 0.22 * 888)) <= 1)
    // Right where it would be, the pointer keeps its distance.
    precondition(!place(NSRect(x: 40, y: 100, width: 900, height: 700), NSPoint(x: 1100, y: 720)).insetBy(dx: -59, dy: -59).contains(NSPoint(x: 1100, y: 720)))
    // On small and large screens, also left of the first one or below it: whole, away from the
    // pointer, and never over the island.
    var places = 0
    let others = [NSRect(x: 0, y: 0, width: 1024, height: 640), NSRect(x: -2560, y: 240, width: 2560, height: 1415), NSRect(x: 1512, y: -500, width: 1280, height: 695)]
    for screen in [screen] + others {
      let (left, right) = screen.divided(atDistance: screen.width * 0.6, from: .minXEdge)
      let windows = [nil, screen, left, right, screen.insetBy(dx: screen.width / 4, dy: 80), screen.insetBy(dx: 30, dy: 30),
                     screen.offsetBy(dx: 200, dy: -200), screen.offsetBy(dx: -300, dy: 0)]
      for size in [NSSize(width: 70, height: 44), NSSize(width: 334, height: 80), NSSize(width: 424, height: 240)] {
        for window in windows {
          for i in 0...24 {
            for j in 0...16 {
              let pointer = NSPoint(x: screen.minX + screen.width * CGFloat(i) / 24, y: screen.minY + screen.height * CGFloat(j) / 16)
              let spot = NSRect(origin: Bubble.place(size, in: screen, beside: window, pointer: pointer, island: top(screen)), size: size)
              precondition(screen.contains(spot) && !spot.intersects(top(screen)) && !spot.insetBy(dx: -59, dy: -59).contains(pointer),
                           "\(screen) \(size) \(String(describing: window)) \(pointer) \(spot)")
              places += 1
            }
          }
        }
      }
    }
    print("Places tried:", places)

    // A reply is announced. A new one takes its place, and then nothing moves any more.
    announced = []
    unhide()
    took("Reply") { reply("Done! 🎉") }
    precondition(bubble.isUp && bubble.panel.isVisible && !bubble.panel.canBecomeKey && announced == ["Done! 🎉"])
    reply("Your pen comes tomorrow 📦")
    precondition(bubble.text == "Your pen comes tomorrow 📦" && announced.count == 2)
    settle()
    untilStill(bubble)
    precondition(moving(bubble).isEmpty, "\(moving(bubble))")
    precondition(bubble.menu!.items.map { $0.title } == ["Copy"] && bubble.menu!.items[0].target === bubble)
    // A click puts it away.
    bubble.mouseDown(with: NSEvent())
    precondition(!bubble.isUp && bubble.timer?.isValid != true)
    patient { !bubble.panel.isVisible }
    precondition(!bubble.panel.isVisible)
    // It goes by itself, but not while the pointer is on it.
    at = NSPoint(x: 305, y: 305)
    bubble.say("Done!", for: 0.05) { _ in NSPoint(x: 300, y: 300) }
    settle(0.4)
    precondition(bubble.isUp)
    at = .zero
    settle(1.3)
    patient { !bubble.panel.isVisible }
    precondition(!bubble.isUp && !bubble.panel.isVisible)
    // While nothing was touched since it came, perhaps nobody has seen it: it waits, but not for ever.
    idle = 900
    bubble.say("Done!", for: 0.05) { _ in NSPoint(x: 300, y: 300) }
    settle(1.4)
    precondition(bubble.isUp, "nobody has touched anything yet")
    time += 10; idle = 3
    settle(1.3)
    patient { !bubble.panel.isVisible }
    precondition(!bubble.isUp, "somebody is there and had the time to read it")
    idle = 900
    bubble.say("Done!", for: 0.05) { _ in NSPoint(x: 300, y: 300) }
    time += Bubble.patience
    settle(1.3)
    patient { !bubble.panel.isVisible }
    precondition(!bubble.isUp, "not for ever")
    idle = 0
    // On a dark window the line around it is what one sees of it.
    let line = NSColor(cgColor: bubble.layer!.borderColor!)!
    precondition(bubble.layer!.borderWidth >= 1.5 && line.alphaComponent >= 0.9 && notice.layer!.borderWidth >= 1)
    // A question stays for its minute, or until something is answered: a new request takes it away.
    run = Process()
    ended("Which one do you mean, Priya Sharma or Priya Verma?", 0)
    precondition(asked && bubble.isUp && (59...60).contains(bubble.timer!.fireDate.timeIntervalSinceNow))
    show("")
    precondition(!bubble.isUp && !notice.isUp)

    // A notice is right under the island, also when that moves, and one that changes stays in place.
    show("Stopped listening.")
    precondition(notice.isUp && !bubble.isUp && notice.panel.frame.maxY == panel.frame.minY - 8 && abs(notice.panel.frame.midX - panel.frame.midX) <= 1)
    settle()
    show("Downloading · 41%")
    untilStill(notice)
    precondition(moving(notice).isEmpty && notice.text == "Downloading · 41%" && abs(notice.panel.frame.midX - panel.frame.midX) <= 1)
    panel.setFrameOrigin(NSPoint(x: 100, y: 500))
    notice.settle()
    precondition(notice.panel.frame.maxY == 492)
    layout()
    show("")

    // Hidden and shown together with the island, if that was a moment ago and nobody put it away.
    reply("Done! 🎉")
    hide()
    patient { !bubble.panel.isVisible }
    precondition(!bubble.isUp && !bubble.panel.isVisible)
    time += 20
    unhide()
    precondition(bubble.isUp && bubble.text == "Done! 🎉")
    hide()
    time += 61
    unhide()
    precondition(!bubble.isUp)
    reply("Done! 🎉")
    bubble.close()
    hide(); unhide()
    precondition(!bubble.isUp)
    // Fewer movements: it only fades in.
    untilStill(bubble)
    Island.still = { true }
    reply("Done! 🎉")
    precondition(moving(bubble).isEmpty)
  }
}

/// Pictures of the island and its bubbles on a light and a dark desktop: `--check-look`. They are
/// drawn from the layers, in `build/look`; the shadow of a bubble comes from the system and is only
/// drawn here like it.
extension Composer {
  func checkLook() throws {
    try FileManager.default.createDirectory(atPath: "build/look", withIntermediateDirectories: true)
    func drawn(_ view: NSView) -> NSImage {
      RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.3))
      let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(view.bounds.width * 2), pixelsHigh: Int(view.bounds.height * 2), bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
      let context = NSGraphicsContext(bitmapImageRep: rep)!.cgContext
      context.scaleBy(x: 2, y: 2)
      view.layer!.render(in: context)
      rep.size = view.bounds.size
      let image = NSImage(size: view.bounds.size)
      image.addRepresentation(rep)
      return image
    }
    func save(_ name: String, _ size: NSSize, _ scale: CGFloat = 2, _ draw: () -> Void) throws {
      let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width * scale), pixelsHigh: Int(size.height * scale), bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
      NSGraphicsContext.saveGraphicsState()
      NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
      NSGraphicsContext.current!.cgContext.scaleBy(x: scale, y: scale)
      draw()
      NSGraphicsContext.restoreGraphicsState()
      try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "build/look/" + name + ".png"))
      print("build/look/" + name + ".png")
    }
    func desktop(_ dark: Bool, _ rect: NSRect) {
      let colours = dark ? [NSColor(srgbRed: 0.08, green: 0.10, blue: 0.16, alpha: 1), NSColor(srgbRed: 0.02, green: 0.02, blue: 0.04, alpha: 1)]
        : [NSColor(srgbRed: 0.80, green: 0.87, blue: 0.96, alpha: 1), NSColor(srgbRed: 0.97, green: 0.95, blue: 0.92, alpha: 1)]
      NSGradient(colors: colours)!.draw(in: rect, angle: -60)
    }
    func shadowed(_ image: NSImage, _ at: NSPoint) {
      NSGraphicsContext.saveGraphicsState()
      let shadow = NSShadow()
      shadow.shadowColor = NSColor.black.withAlphaComponent(0.4)
      shadow.shadowBlurRadius = 30
      shadow.shadowOffset = NSSize(width: 0, height: -10)
      shadow.set()
      image.draw(at: at, from: .zero, operation: .sourceOver, fraction: 1)
      NSGraphicsContext.restoreGraphicsState()
    }
    panel.orderFrontRegardless()

    var states: [(String, NSImage)] = []
    func keep(_ name: String) { states.append((name, drawn(island))) }
    keep("resting")
    mic.turn(.hears, "Stop listening")
    keep("listening, quiet")
    island.near(true)
    keep("listening, the pointer at the mark")
    island.shut.light(true)
    keep("listening, the pointer at the way out")
    island.near(false)
    for level in [0.3, 0.5, 0.9, 0.7] { mic.hear(level) }
    keep("listening, a voice")
    placeholder("I didn’t catch that. Say it again?")
    keep("listening, asks")
    placeholder(Self.quoted("ask him how he is doing", 26) + " For me?")
    keep("heard, and not sure that it was for it")
    placeholder(Self.quoted("maybe we should take the other one with the red cover", 26) + " For me?")
    keep("the same, with a long sentence")
    run = Process()
    mic.turn(.stop, "Stop request")
    for line in ["Thinking…", "Working…", "Drawing…", "Playing…", "Got it", "Paused for you…", "Waiting for you…", "Stopping…"] {
      placeholder(line)
      keep("working: " + line)
    }
    placeholder("Waiting for a new message…")
    watch(true)
    keep("watches a chat")
    watch(false)
    placeholder("Working…", filler: true)
    started = ProcessInfo.processInfo.systemUptime
    layout()
    keep("working on something small")
    run = nil
    rest()
    island.mark.tick()
    keep("done, and plain to see")
    island.mark.untick()
    mic.turn(.hears, "Stop listening")
    for level in [0.7, 0.4, 0.8, 0.6] { mic.hear(level) }
    heardAt = now
    placeholder("find a cheap blue pen and put it")
    keep("listening, the words so far")
    rest()
    startTyping()
    keep("typing, empty")
    field.stringValue = "find a cheap blue pen and put it in the cart"
    field.currentEditor()?.selectedRange = NSRange(location: 44, length: 0)
    keep("typing, with text")
    island.near(true)
    keep("typing, the pointer at the mark")
    island.near(false)
    for dark in [false, true] {
      let row: CGFloat = 58, size = NSSize(width: 520, height: row * CGFloat(states.count) + 20)
      try save("island-" + (dark ? "dark" : "light"), size) {
        desktop(dark, NSRect(origin: .zero, size: size))
        for (i, state) in states.enumerated() {
          let at = NSPoint(x: (size.width - state.1.size.width) / 2, y: size.height - row * CGFloat(i + 1))
          state.1.draw(at: at, from: .zero, operation: .sourceOver, fraction: 1)
        }
      }
    }

    try lookBoard()

    // The bubbles by themselves.
    let long = "I went through the first page of results and compared the prices, the ratings and the delivery dates. The cheapest one that arrives "
      + "before Monday is the blue gel pen for 45 rupees, with 4.3 stars from more than two thousand people. The next best is a pack of five for 160, "
      + "which is cheaper per pen but comes a day later. I did not order anything yet: say the word and I will put one of them in your cart."
    let replies = [("28°C and clear in Lisbon, 31° at most today ☀️", "open-meteo.com"), ("Your blue pen is in the cart 🛒 It costs ₹45 and comes tomorrow.", ""),
                   ("Found two people called Priya 🙂 Which one do you mean, Priya Sharma or Priya from work?", ""), (long, "")]
    var said: [NSImage] = []
    for (text, site) in replies { reply(text, from: site); said.append(drawn(bubble)) }
    var notes: [NSImage] = []
    for text in ["Stopped listening.", "Say “stop listening” to turn off the microphone"] { show(text); notes.append(drawn(notice)) }
    for dark in [false, true] {
      let size = NSSize(width: 850, height: 470)
      try save("bubbles-" + (dark ? "dark" : "light"), size) {
        desktop(dark, NSRect(origin: .zero, size: size))
        var y = size.height
        for image in said.prefix(3) + notes { y -= image.size.height + 24; shadowed(image, NSPoint(x: 30, y: y)) }
        shadowed(said[3], NSPoint(x: 390, y: size.height - 24 - said[3].size.height))
      }
    }

    // Its questions, with the island above them.
    var asked: [(NSImage, NSImage)] = []
    field.stringValue = ""
    stopTyping()
    run = Process()
    mic.turn(.stop, "Stop request")
    for (question, about, line) in [("Place this order for ₹699?", "", Self.yesOrNo), ("Send this to Anna?", "“I will be ten minutes late, please start without me. The slides are in the shared folder.”", Self.yesByName),
                                    ("This command can destroy something. Run it?", "rm -rf build/output", Self.yesTyped)] {
      reply(question, about: about, for: 60)
      placeholder(line)
      asked.append((drawn(island), drawn(bubble)))
    }
    run = nil
    rest()
    for dark in [false, true] {
      let size = NSSize(width: 420, height: 430)
      try save("questions-" + (dark ? "dark" : "light"), size) {
        desktop(dark, NSRect(origin: .zero, size: size))
        var y = size.height - 14
        for (island, words) in asked {
          y -= island.size.height
          island.draw(at: NSPoint(x: (size.width - island.size.width) / 2, y: y), from: .zero, operation: .sourceOver, fraction: 1)
          y -= words.size.height + 14
          shadowed(words, NSPoint(x: (size.width - words.size.width) / 2, y: y))
          y -= 18
        }
      }
    }

    // The whole screen: where things are, and how much of it they take.
    let screen = NSRect(x: 0, y: 0, width: 1512, height: 982), visible = NSRect(x: 0, y: 61, width: 1512, height: 888)
    let resting = states[0].1, working = states[6].1
    for (name, dark, window, at, picture, words) in [
      ("window-left", false, NSRect(x: 60, y: 120, width: 980, height: 780), NSPoint(x: 500, y: 400), resting, said[1]),
      ("window-right", true, NSRect(x: 480, y: 100, width: 1000, height: 800), NSPoint(x: 900, y: 300), resting, said[2]),
      ("full-screen", false, visible, NSPoint(x: 700, y: 400), working, said[1]),
      ("full-screen-pointer-right", true, visible, NSPoint(x: 1300, y: 700), resting, said[3])] {
      try save("screen-" + name, screen.size, 1) {
        desktop(dark, screen)
        shadowed(NSImage(size: window.size, flipped: false) { rect in
          NSColor(white: dark ? 0.13 : 1, alpha: 1).setFill()
          NSBezierPath(roundedRect: rect, xRadius: 11, yRadius: 11).fill()
          NSColor(white: dark ? 0.19 : 0.93, alpha: 1).setFill()
          NSBezierPath(roundedRect: NSRect(x: 0, y: rect.maxY - 52, width: rect.width, height: 52), xRadius: 11, yRadius: 11).fill()
          for i in 0..<18 { NSBezierPath(rect: NSRect(x: 40, y: rect.maxY - 110 - CGFloat(i) * 36, width: rect.width * [0.8, 0.7, 0.76, 0.4][i % 4], height: 10)).fill() }
          return true
        }, window.origin)
        NSColor(white: dark ? 0.1 : 0.98, alpha: 0.7).setFill()
        NSRect(x: 0, y: visible.maxY, width: screen.width, height: screen.maxY - visible.maxY).fill()
        let island = NSRect(x: screen.midX - picture.size.width / 2, y: visible.maxY - 6 - 36, width: picture.size.width, height: 36)
        picture.draw(in: island)
        shadowed(words, Bubble.place(words.size, in: visible, beside: window, pointer: at, island: island))
        NSCursor.arrow.image.draw(at: NSPoint(x: at.x - 4, y: at.y - 18), from: .zero, operation: .sourceOver, fraction: 1)
      }
    }
  }
}

extension Composer {
  private func checkRunner() -> URL {
    guard let executable = Bundle.main.executableURL else { fatalError("Check bundle has no executable") }
    return executable.deletingLastPathComponent().appendingPathComponent("openfall-runner")
  }
  private func installRunner(_ script: String, at runner: URL) {
    do {
      try script.write(to: runner, atomically: true, encoding: .utf8)
      try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: runner.path)
    } catch { fatalError("Could not install the check runner (error \((error as NSError).code))") }
  }

  /// What was asked for a later time, with an engine that is only a list here.
  func checkLater() {
    let names = ["a.part", "b.CRDOWNLOAD", "c.download", "d.tmp", "note", ".note.part", "final"]
    precondition(Signals.complete(names, suffix: "") == ["final"])
    var arrivals = Signals.Arrivals(seen: [1])
    let one = Signals.Stamp(size: 1, seconds: 1, nanos: 0)
    let two = Signals.Stamp(size: 2, seconds: 1, nanos: 0)
    let three = Signals.Stamp(size: 2, seconds: 1, nanos: 1)
    precondition(arrivals.scan([1: one, 2: one], at: 0).isEmpty)
    precondition(arrivals.scan([1: two, 2: two], at: 2).isEmpty)
    precondition(arrivals.scan([2: three], at: 4).isEmpty)
    precondition(arrivals.scan([2: three], at: 6) == [2])
    precondition(arrivals.scan([2: three], at: 8).isEmpty)
    setupDefaults.removeObject(forKey: "openfall.automatic")
    askLater = { precondition($0 == ["timers"]); return "[]" }
    resetAutomatic()
    planLater()
    wakeLater(in: 0)
    startLater()
    precondition(waiting().isEmpty && laterTimer == nil && signals == nil && !island.watching)

    // Window watch decisions and made-up starter closure (also when automatic is off).
    let wRow = { (id: Int, paused: Bool) -> Due in
      Due(["id": id, "at": 0.0, "text": "export done", "remind": true, "paused": paused, "event": ["kind": "window", "name": "", "suffix": ""]])!
    }
    let sync = Self.windowWatchSync(rows: [wRow(10, false), wRow(11, true), wRow(12, false), wRow(13, false), wRow(14, false)], running: [10, 11, 99], pendingHits: [13])
    precondition(sync.start == [12] && sync.stop == [11, 99])
    precondition(Self.windowWatchOutcome(line: "matched", retries: 0) == .match)
    precondition(Self.windowWatchOutcome(line: "closed", retries: 0) == .cancel("That window was closed, so I stopped watching it."))
    precondition(Self.windowWatchOutcome(line: nil, retries: 0) == .retry)
    if case .cancel = Self.windowWatchOutcome(line: nil, retries: 1) {} else { preconditionFailure("second death must cancel") }

    let prevStarter = startWindowWatch
    defer { startWindowWatch = prevStarter; stopAllWindowWatches() }
    var startedWatches = [Int](), stoppedWatches = [Int](), watchCallbacks: [Int: (String?) -> Void] = [:]
    startWindowWatch = { id, done in
      startedWatches.append(id)
      watchCallbacks[id] = done
      return { stoppedWatches.append(id) }
    }
    var winList: [[String: Any]] = [
      ["id": 41, "at": 0.0, "when": "When export done", "text": "export done", "remind": true, "event": ["kind": "window", "name": "", "suffix": ""]],
      ["id": 42, "at": 0.0, "when": "When build done", "text": "build done", "remind": true, "event": ["kind": "window", "name": "", "suffix": ""]],
    ]
    var winCancelled = [String]()
    timers = true
    askLater = { a in
      func json(_ v: Any) -> String { String(decoding: try! JSONSerialization.data(withJSONObject: v), as: UTF8.self) }
      switch a[0] {
      case "timers": return json(winList)
      case "event": guard let i = winList.firstIndex(where: { "\($0["id"]!)" == a[1] }) else { return "" }; return json(winList.remove(at: i))
      case "cancel": winCancelled += a.dropFirst(); winList.removeAll { "\($0["id"]!)" == a[1] }; return ""
      default: return ""
      }
    }
    let audioBeforeWin = SoundUse.now
    let beforeWin = (Self.attended, agents, agent, suppressUntil)
    SoundUse.now = { SoundUse() }
    Self.attended = { true }
    agents = try! JSONDecoder().decode([AgentChoice].self, from: Data(Self.sampleAgents.utf8))
    agent = agents[0].id
    suppressUntil = -1000
    finishAccess()
    planLater()
    precondition(startedWatches == [41, 42] && signals == nil)
    // Matched row goes through windowHits -> event claim -> begin(due), even with automatic off.
    watchCallbacks[41]?("matched")
    precondition(windowHits == [41])
    startLater()
    precondition(windowHits.isEmpty && bubble.isUp && bubble.text.contains("export done") && winList.count == 1)
    // Unexpected death retries once, then cancels and replies.
    watchCallbacks[42]?(nil)
    precondition(startedWatches == [41, 42, 42] && winCancelled.isEmpty)
    watchCallbacks[42]?(nil)
    precondition(winCancelled == ["42"] && winList.isEmpty && bubble.isUp)
    SoundUse.now = audioBeforeWin
    (Self.attended, agents, agent, suppressUntil) = beforeWin
    stopAllWindowWatches()
    timers = false

    setupDefaults.set(true, forKey: "openfall.automatic")
    signals = Signals()
    defer { setupDefaults.removeObject(forKey: "openfall.automatic"); resetAutomatic() }
    var list: [[String: Any]] = [], cancelled = [String]()
    askLater = { a in
      func json(_ v: Any) -> String { String(decoding: try! JSONSerialization.data(withJSONObject: v), as: UTF8.self) }
      switch a[0] {
      case "timers": return "[]"
      case "list": return json(list)
      case "take": guard let i = list.firstIndex(where: { ($0["at"] as! Double) <= Date().timeIntervalSince1970 }) else { return "" }; return json(list.remove(at: i))
      default: cancelled += a.dropFirst(); list.removeAll { "\($0["id"]!)" == a[1] }; return ""
      }
    }
    func add(_ id: Int, _ text: String, ago: Double, remind: Bool = false, place: [String: Any]? = nil) {
      list.append(["id": id, "at": (Date().timeIntervalSince1970 - ago).rounded(), "when": "6:42 PM", "text": text, "remind": remind, "late": ago, "place": place ?? NSNull()])
    }
    let audio = SoundUse.now
    defer { SoundUse.now = audio }
    SoundUse.now = { SoundUse() }
    for option: NSApplication.PresentationOptions in [.hideDock, .hideMenuBar, .fullScreen] {
      precondition(Self.presenting(option, captured: false))
    }
    precondition(Self.presenting([], captured: true) && !Self.presenting([], captured: false))
    let before = (Self.attended, agents, agent)
    defer { (Self.attended, agents, agent) = before }
    Self.attended = { true }
    agents = try! JSONDecoder().decode([AgentChoice].self, from: Data(Self.sampleAgents.utf8))
    agent = agents[0].id
    finishAccess()
    testVoiceSubmissions = []
    planLater()
    precondition(laterTimer == nil, "nothing waits, so nothing looks")
    let row = Due(["id": 9, "at": 0.0, "text": "open Ink", "event": ["kind": "open", "name": "Quill"]])!
    signals?.update([row], self)
    for _ in 0..<15 { signals?.send("open", "Quill") }
    precondition(signals?.pending.count == 1)
    suppressUntil = now + 3
    startLater()
    precondition(signals?.pending.count == 1 && laterTimer!.fireDate.timeIntervalSinceNow > 2)
    signals?.expire(Date().timeIntervalSince1970 + 60)
    suppressUntil = -1000
    signals?.fired(row)
    signals?.send("open", "Quill")
    precondition(signals?.pending.isEmpty == true)
    signals?.send("quit", "Quill")
    signals?.send("open", "Quill")
    precondition(signals?.pending.count == 1)
    wokeLater()
    precondition(signals?.pending.isEmpty == true && suppressUntil > now)
    suppressUntil = -1000
    add(1, "send hi to Ana", ago: -3600)
    planLater()
    precondition(laterTimer!.fireDate.timeIntervalSinceNow < 301, "the clock may be set meanwhile")
    startLater()
    precondition(testVoiceSubmissions.isEmpty && list.count == 1, "not before its time")
    precondition(waiting().map { $0.when + " · " + $0.text } == ["6:42 PM · send hi to Ana"])
    Board(self).press(#selector(cancelLater(_:)), String(waiting()[0].id))
    precondition(cancelled == ["1"] && list.isEmpty && laterTimer == nil)

    add(2, "send this to Ana", ago: 2, place: ["app": "Slack", "window": "general"])
    // Somebody types, or the screen is locked: it waits, and is not crossed off.
    field.stringValue = "op"; startLater(); field.stringValue = ""
    Self.attended = { false }; startLater(); Self.attended = { true }
    precondition(laterTimer == nil)
    SoundUse.now = { SoundUse(call: true) }
    startLater()
    precondition(testVoiceSubmissions.isEmpty && list.count == 1 && laterTimer == nil)
    SoundUse.now = { SoundUse() }
    planLater()
    precondition(laterTimer != nil)
    startLater()
    precondition(testVoiceSubmissions.count == 1 && testVoiceSubmissions[0].contains("Slack") && testVoiceSubmissions[0].hasSuffix("send this to Ana") && list.isEmpty)

    add(3, "call mum", ago: 4000, remind: true)
    startLater()
    precondition(bubble.isUp && bubble.text.contains("6:42 PM") && testVoiceSubmissions.count == 1 && !asked, "a reminder is told, however late")
    add(4, "open the news", ago: 4000)
    startLater()
    precondition(testVoiceSubmissions.count == 1 && asked && task == "open the news" && list.isEmpty, "too late: they are asked")
    asked = false
    add(5, "send this to Ben", ago: 4000, place: ["app": "Slack"])
    startLater()
    precondition(testVoiceSubmissions.count == 1 && !asked && list.isEmpty)
    // Put away: it comes back for it, with the microphone closed.
    listening = true
    dismiss()
    add(6, "open youtube", ago: 1)
    startLater()
    precondition(!away && !listening && testVoiceSubmissions.last == "open youtube")
    // A watch over a chat can go on for hours: a reminder is told meanwhile, and for a task it ends.
    run = Process(); self.cancelled = false; watch(true)
    add(7, "take the cake out", ago: 1, remind: true)
    startLater()
    precondition(!self.cancelled && watches && bubble.text.contains("take the cake out"), bubble.text)
    add(8, "send hi to Ben", ago: 1)
    startLater()
    precondition(self.cancelled && leftWatch && list.count == 1 && testVoiceSubmissions.last == "open youtube")
    ended("Stopped.", 0)
    startLater()
    precondition(testVoiceSubmissions.last == "send hi to Ben" && list.isEmpty && !leftWatch)
  }
  private static let sampleAgents = """
  [{"id":"test","name":"Test","route":"native","available":true,"models":[]},{"id":"agy","name":"Outside","route":"mcp","available":true,"models":[]}]
  """

  /// The window of the first start comes back where it was, and shows what is allowed as that changes.
  /// The window of the first start, pressed through like a person would.
  func checkWelcome() {
    let attended = Self.attended, audio = SoundUse.now
    defer { Self.attended = attended; SoundUse.now = audio }
    Self.attended = { true }
    SoundUse.now = { SoundUse() }
    var guide: Guide { accessPanel!.contentView as! Guide }
    var opened: Bool { accessPanel?.isVisible == true }
    func press(_ button: NSButton) { button.performClick(nil); settle(0.05) }
    func rows(_ on: Set<String>) -> [(String, String, Bool)] { accessRows.map { ($0.0, $0.1, on.contains($0.1)) } }
    func ai(_ id: String, _ name: String, _ ready: Bool = true) -> AgentChoice { AgentChoice(id: id, name: name, route: id == "local" ? "local" : "builtin", available: ready, models: [], hint: nil, usual: nil) }
    func label(_ button: NSButton) -> String { button.accessibilityLabel() ?? "" }
    func low() -> CGFloat { guide.page.subviews.filter { !($0 is Demo) }.map(\.frame.maxY).max()! }
    let local = ai("local", "Direct commands only")
    // An engine for these checks: it says how a request ends, after a moment.
    let runner = checkRunner(), paper = runner.path + ".asked"
    for left in [paper, paper + ".ai"] { try? FileManager.default.removeItem(atPath: left) }
    installRunner("""
      #!/bin/sh
      while IFS= read -r line; do
        case "$line" in
          "Explain"*) echo "$line" >> '\(paper)'; sleep 0.4; printf '\\001from \\n' >&2; echo 441; exit 0;;
          "Compare"*) echo "$line" >> '\(paper)'; sleep 0.2; echo "That did not work"; exit 1;;
          "Paint"*) echo "$line" >> '\(paper)'; [ -f '\(paper).ai' ] && { echo "Painted"; exit 0; }; printf '\\001needs-ai again\n' >&2; echo "OpenAI refused your key. Put in a new one, or pick another AI." >&2; exit 1;;
          "Send"*) echo "$line" >> '\(paper)'; printf '\\001needs-ai\n' >&2; echo "OpenAI refused your key. Put in a new one, or pick another AI." >&2; exit 1;;
          "type"*) echo "$line" >> '\(paper)'; echo "Enable Accessibility for desktop control." >&2; exit 77;;
        esac
      done
      """, at: runner)
    // It is started the way the real one is.
    Composer.testEngine = nil
    let before = UserDefaults.standard.string(forKey: "openfall.agent")
    defer { Composer.testEngine = { nil }; if let before { UserDefaults.standard.set(before, forKey: "openfall.agent") } else { UserDefaults.standard.removeObject(forKey: "openfall.agent") } }
    for key in ["openfall.setup.step", "openfall.setup.tour", "openfall.welcome.v3", "openfall.auto"] { setupDefaults.removeObject(forKey: key) }
    Self.lacks = true
    know([ai("openai", "OpenAI API"), ai("codex", "Codex"), ai("chatgpt", "ChatGPT", false), ai("claude", "Claude Code", false), local])
    chooseAuto()
    precondition(agent == "openai" && autoAgent)

    // The very first start: the whole way, and no island yet.
    restoreSetup()
    precondition(opened && step == .hello && touring && settingUp && !panel.isVisible)
    precondition(label(guide.back) == "Skip" && label(guide.next) == "Let’s go" && guide.next.keyEquivalent == "\r" && !guide.dots.isHidden && guide.dots.accessibilityLabel() == "Step 1 of 4")
    precondition(!accessPanel!.isFloatingPanel && accessPanel!.level == .normal && accessPanel!.title == "Welcome to Openfall")
    // A click in the Dock, or the shortcut, brings the window and no island.
    _ = applicationShouldHandleReopen(NSApp, hasVisibleWindows: true)
    summon()
    precondition(opened && !panel.isVisible && step == .hello)

    press(guide.next)
    precondition(step == .access && guide.page.permits.map(\.key) == ["Accessibility", "ScreenCapture", "Microphone", "SpeechRecognition"] && label(guide.back) == "Back")
    renderAccess(rows([]))
    precondition(label(guide.next) == "Later" && guide.next.look == .soft && guide.page.permits.allSatisfy { !$0.allow.isHidden })
    // Only the button of a row can be pressed.
    let row = guide.page.permits[0], card = row.superview!
    precondition(card.hitTest(card.convert(NSPoint(x: row.frame.minX + 90, y: row.frame.midY), to: card.superview)) !== row && row.hitTest(NSPoint(x: row.frame.maxX - 40, y: row.frame.midY)) === row.allow)
    renderAccess(rows(["Accessibility", "ScreenCapture"]))
    precondition(label(guide.next) == "Continue" && guide.next.look == .main && guide.page.permits.map(\.allow.isHidden) == [true, true, false, false])
    precondition(guide.page.permits[0].accessibilityLabel() == "Accessibility, allowed")
    precondition(low() <= Page.floor && guide.page.picture!.scene == .permit("Screen Recording", on: true))

    // Which AI: the best one that is ready, or the one that is pressed.
    press(guide.next)
    func picked() -> [String] { guide.page.choices.filter(\.on).map(\.id) }
    precondition(step == .brain && guide.page.choices.map(\.id) == ["auto", "openai", "codex", "chatgpt"] && picked() == ["auto"], "\(guide.page.choices.map(\.id))")
    press(guide.page.choices[2])
    precondition(agent == "codex" && !autoAgent && picked() == ["codex"])
    // Not signed in yet: pressing it opens the sign-in and picks nothing.
    precondition(guide.page.choices[3].isEnabled && guide.page.choices[3].accessibilityRole() == .button && guide.page.choices[3].accessibilityHelp()!.contains("Sign in"))
    press(guide.page.choices[3])
    precondition(agent == "codex" && picked() == ["codex"])
    press(guide.page.choices[0])
    precondition(agent == "openai" && autoAgent && picked() == ["auto"])
    // They sign in to another one meanwhile, or nothing is ready.
    know([ai("codex", "Codex"), ai("claude", "Claude Code"), ai("gemini", "Gemini"), ai("ollama", "Ollama"), local])
    present(.brain)
    precondition(guide.page.choices.count == 4 && guide.page.choices.allSatisfy(\.isEnabled) && label(guide.next) == "Continue")
    let menu = NSMenuItem(); menu.representedObject = "ollama"; chooseAgent(menu)
    present(.brain)
    precondition(guide.page.choices.map(\.id) == ["auto", "codex", "claude", "ollama"] && picked() == ["ollama"], "the one from the menu is there too")
    precondition(low() <= Page.floor, "\(low()) of \(Page.floor)")
    chooseAuto()
    know([ai("codex", "Codex", false), local])
    present(.brain)
    precondition(guide.page.choices.map(\.isEnabled) == [true, true, false] && label(guide.next) == "Later" && guide.next.look == .soft && picked() == ["auto"])
    know([ai("openai", "OpenAI API"), local])
    chooseAuto()

    // The last page: the island is up and works, and the window stays.
    press(guide.next)
    precondition(step == .trial && opened && !settingUp && panel.isVisible && label(guide.next) == "Done" && guide.dots.accessibilityLabel() == "Step 4 of 4")
    precondition(freeForLater, "a reminder can come here too")
    let tries = guide.page.trials
    press(tries[0])
    precondition(run != nil && !guide.back.isEnabled && !tries[1].isEnabled && opened, "one at a time")
    press(guide.back)
    precondition(step == .trial && run != nil)
    patient { run == nil }
    settle(0.05)
    precondition(run == nil && tries.map(\.went) == [true, false, false] && guide.back.isEnabled && tries[1].isEnabled && opened && bubble.isUp && bubble.text.contains("441"), bubble.text)
    press(tries[1])
    patient { run == nil }
    settle(0.05)
    precondition(!tries[1].went && opened && bubble.text.contains("did not work"), "no tick for what did not work")
    // A request that needs what is not allowed yet: that page, and then the request is there again.
    sendRequest("type hello", spoken: false)
    patient { run == nil }
    settle(0.05)
    precondition(step == .access && touring && opened && !panel.isVisible && !notice.isUp && !bubble.isUp && field.stringValue == "type hello" && typing)
    precondition(afterAccess == nil && !canResumeAccess("Accessibility", untouched: true))
    renderAccess(rows(["Accessibility", "ScreenCapture"]))
    precondition(run == nil && step == .access && touring)
    press(guide.next); press(guide.next)
    precondition(step == .trial && panel.isVisible && typing && field.stringValue == "type hello")
    field.stringValue = ""
    stopTyping()

    // The AI does not go on: that page says why, and what was asked goes on when it is set right.
    func asked(_ what: String) -> Int { ((try? String(contentsOfFile: paper, encoding: .utf8)) ?? "").components(separatedBy: what).count - 1 }
    sendRequest("Paint a door", spoken: false)
    patient { run == nil }
    settle(0.05)
    precondition(step == .brain && touring && opened && guide.page.subtitle!.stringValue.contains("refused your key") && label(guide.next) == "Try again" && asked("Paint") == 1, label(guide.next))
    precondition(low() <= Page.floor, "\(low()) of \(Page.floor)")
    // One that is no good says so there, and nothing goes on.
    keyCame(nil, "Gemini refused this key. Copy it again and paste it whole.")
    precondition(step == .brain && guide.page.subtitle!.stringValue.contains("Copy it again") && run == nil && afterBrain != nil)
    FileManager.default.createFile(atPath: paper + ".ai", contents: nil)
    defer { try? FileManager.default.removeItem(atPath: paper + ".ai") }
    press(guide.next)
    patient { run == nil && asked("Paint") == 2 }
    settle(0.05)
    precondition(step == .trial && brainTrouble == nil && afterBrain == nil && bubble.text.contains("Painted"), bubble.text)
    // Something of it was done already: it is not asked a second time.
    sendRequest("Send the drawing", spoken: false)
    patient { run == nil }
    settle(0.05)
    precondition(step == .brain && afterBrain == nil && label(guide.next) == "Continue", "\(label(guide.next)) \(asked("Send")) \(bubble.text) | \(running.count) \(owner == nil) \(away) \(cancelled) \(notice.text)")
    press(guide.next)
    settle(0.1)
    precondition(step == .trial && run == nil && asked("Send") == 1)

    // Back, and on again. What it said comes back with it.
    press(guide.back)
    precondition(step == .brain && settingUp && !panel.isVisible && !freeForLater)
    press(guide.back); press(guide.back)
    precondition(step == .hello && label(guide.back) == "Skip")
    // Quit in the middle: it goes on there the next time.
    press(guide.next)
    let old = accessPanel!
    accessPanel = nil
    accessTimer?.invalidate()
    old.orderOut(nil)
    (step, touring) = (.hello, false)
    restoreSetup()
    precondition(step == .access && touring && opened)

    // The red button, and Done, end it. Nothing of it comes again.
    _ = windowShouldClose(accessPanel!)
    settle(0.3)
    precondition(accessPanel == nil && panel.isVisible && accessTimer == nil && setupDefaults.object(forKey: "openfall.setup.step") == nil && setupDefaults.bool(forKey: "openfall.welcome.v3"))
    Self.lacks = false
    vanish()
    restoreSetup()
    precondition(accessPanel == nil && panel.isVisible)

    // From the menu. Skipping leaves nothing out that it cannot do without.
    welcome()
    precondition(step == .hello && opened && !panel.isVisible)
    press(guide.back)
    precondition(accessPanel == nil && panel.isVisible, "nothing is missing")
    Self.lacks = true
    welcome()
    press(guide.back)
    precondition(step == .access && !touring && guide.back.isHidden && guide.dots.isHidden && opened)
    renderAccess(rows([]))
    precondition(label(guide.next) == "Later")
    renderAccess(rows(["Accessibility", "ScreenCapture"]))
    precondition(label(guide.next) == "Done")
    press(guide.next)
    precondition(accessPanel == nil && panel.isVisible)
    // After an update only what it forgot.
    vanish()
    restoreSetup()
    precondition(step == .access && !touring && opened)

    // Closed with its window open, and with the help for System Settings: nothing is left on the screen.
    func left() -> [String] { NSApp.windows.filter { $0.isVisible && !($0 === ghost.panel) && $0.className != "NSStatusBarWindow" }.map { $0.title + $0.className } }
    showDragHelp("ScreenCapture")
    precondition(dragHelp != nil && !opened)
    dismiss()
    patient { left().isEmpty }
    precondition(away && accessPanel == nil && dragHelp == nil && left().isEmpty, "\(left())")
    summon()
    precondition(!away && step == .access && opened && !panel.isVisible, "it says what is missing")
    finishAccess()
    Self.lacks = false
    welcome()
    let dismissed = accessPanel!
    dismiss()
    patient { left().isEmpty }
    precondition(dismissed.delegate == nil && dismissed.contentView == nil)
    precondition(left().isEmpty, "\(left())")
    summon()
    precondition(panel.isVisible && accessPanel == nil)
    // Nothing of a closed window is kept, and its film does not go on somewhere.
    weak var gone: NSPanel?
    weak var film: NSView?
    autoreleasepool {
      welcome()
      gone = accessPanel
      film = guide.page.subviews.first { $0 is Demo }
      precondition(film != nil)
      settle(0.1)
      finishAccess()
    }
    patient { gone == nil && film == nil }
    precondition(gone == nil)
    precondition(film == nil)
    let asked = (try? String(contentsOfFile: paper, encoding: .utf8)) ?? ""
    precondition(asked == "Explain how an eclipse works\nCompare this year’s three best films\ntype hello\nPaint a door\nPaint a door\nSend the drawing\n", asked)
  }
  func checkResume() {
    restoreSetup()
    precondition(step == .access && touring && accessPanel?.isVisible == true && !panel.isVisible)
    let guide = accessPanel!.contentView as! Guide
    func rows(_ first: Bool, _ second: Bool = false) -> [(String, String, Bool)] { [("Accessibility", "Accessibility", first), ("Screen Recording", "ScreenCapture", second)] }
    let permit = guide.page.permits[0]
    precondition(permit.key == "Accessibility")
    renderAccess(rows(true))
    precondition(permit.on == true && permit.allow.isHidden)
    for _ in 0..<40 { precondition(renderAccess(rows(true)) == 0) }
    precondition(renderAccess(rows(false)) == 1)
    precondition(permit.on == false && !permit.allow.isHidden && guide.next.accessibilityLabel() == "Later")
    precondition(renderAccess(rows(true, true)) == 2 && guide.next.accessibilityLabel() == "Continue" && guide.next.look == .main)
    finishAccess()
    precondition(setupDefaults.object(forKey: "openfall.setup.step") == nil && panel.isVisible && accessPanel == nil)
  }

  /// Auto mode: only a click in its window switches it on, a word ends it, and the engine hears of both.
  func checkAuto() {
    var time = 100_000.0, windows: [NSAlert] = [], click = false
    Ear.clock = { time }
    Composer.attended = { true }
    Composer.allowed = { true }
    SoundUse.now = { SoundUse() }
    Island.still = { false }
    Composer.warns = { windows.append($0); return click }
    setupDefaults.removeObject(forKey: "openfall.auto")
    agents = try! JSONDecoder().decode([AgentChoice].self, from: Data(Self.sampleAgents.utf8))
    agent = "test"
    finishAccess()
    precondition(!auto && !island.auto, "nobody has it who did not want it")

    for said in ["auto mode on", "Turn on auto mode.", "Openfall, turn on auto mode", "switch to auto mode please", "enable automatic mode", "go into auto mode", "automode on", "auto-mode on", "auto mode chalu karo", "Auto mode", "can you turn on auto mode", "I want auto mode"] {
      precondition(Self.autoWish(said) == true, said)
    }
    for said in ["auto mode off", "Turn auto mode off.", "stop auto mode", "turn off auto mode now", "disable automatic mode", "exit auto mode", "auto mode band karo", "don’t use auto mode", "I don't want auto mode", "no auto mode", "automode off"] {
      precondition(Self.autoWish(said) == false, said)
    }
    for said in ["", "auto", "mode on", "what is auto mode", "explain auto mode", "turn on dark mode", "open the auto mode settings", "set the car to auto mode in the game", "search for auto mode", "turn on the auto mode of my camera", "auto mode is not working",
                 "turn on auto mode and order it", "is auto mode on", "how do I turn off auto mode in word", "turn off the auto save mode", "put the washing machine in automatic mode"] {
      precondition(Self.autoWish(said) == nil, said)
    }

    func typed(_ text: String) { startTyping(); field.stringValue = text; submit(); settle(0.05) }
    func row() -> NSMenuItem { menuNeedsUpdate(checkMenu); return checkMenu.items.first { $0.title == "Auto mode" }! }
    func quiet() { testTold = []; show(""); bubble.close() }
    // Typed, said and in the menu it only opens the window. Escape is Cancel, and no key is Turn On.
    unhide()
    quiet()
    typed("turn on auto mode")
    precondition(windows.count == 1 && !auto && testTold.isEmpty && run == nil && !typing && field.stringValue.isEmpty)
    precondition(windows[0].buttons.map(\.title) == ["Turn On", "Cancel"] && windows[0].buttons.map(\.keyEquivalent) == ["", "\u{1b}"])
    precondition(["never types passwords", "never pays twice", "cannot be undone", "Auto mode off"].allSatisfy(windows[0].informativeText.localizedCaseInsensitiveContains))
    listenOn()
    time += 1
    heard("turn on auto mode"); settle(0.05)
    precondition(windows.count == 2 && !auto && testVoiceSubmissions.isEmpty && listening, "\(windows.count) \(testVoiceSubmissions)")
    precondition(row().state == .off && row().isEnabled && row().action == #selector(toggleAuto))
    toggleAuto(); toggleAuto(); settle(0.05)
    precondition(windows.count == 3 && !auto, "one window at a time")
    // A click, and it is on: to be seen, and kept for the next time.
    click = true
    toggleAuto(); settle(0.05)
    precondition(auto && setupDefaults.bool(forKey: "openfall.auto") && testTold == ["auto on"] && island.auto && notice.text.hasPrefix("Auto mode is on") && row().state == .on)
    precondition(island.mark.accessibilityLabel()!.contains("Auto mode is on") && island.toolTip != nil)
    quiet()
    typed("auto mode on")
    precondition(windows.count == 4 && notice.text.contains("Auto mode is on") && testTold.isEmpty, "it is on already")

    // The first thing that each engine hears. Not one that only looks at a picture, nor an agent that comes from outside.
    let runner = checkRunner(), paper = runner.path + ".heard"
    installRunner("#!/bin/sh\nexec cat > '\(paper)'\n", at: runner)
    func hears(_ picture: Data? = nil, _ then: (Pipe) -> Void = { _ in }) -> String {
      Composer.testEngine = nil
      defer { Composer.testEngine = { nil } }
      guard let (p, input, dir) = spawn(picture) else { fatalError("Auto check could not start the check runner") }
      warm = (p, input, agent + "|" + model, dir)
      then(input)
      warm = nil
      Self.write("hello", to: input)
      try? input.fileHandleForWriting.close()
      Launches.shared.drain()
      p.waitUntilExit()
      guard p.terminationStatus == 0, let heard = try? String(contentsOfFile: paper, encoding: .utf8) else { fatalError("Auto check runner did not record its input") }
      return heard
    }
    precondition(hears() == "\u{1}auto on\nhello\n" && hears(Data()) == "hello\n")
    agent = "agy"
    precondition(auto && !autoWorks && !island.auto && hears() == "hello\n" && !row().isEnabled, "an agent from outside asks as ever, and the island does not say anything else")
    offerAuto(); settle(0.05)
    precondition(windows.count == 4 && notice.text.contains("cannot use auto mode"))
    agent = "test"
    precondition(autoWorks && island.auto)

    // Off is one word, at any time, in whichever way it was heard: also in the middle of a task, which goes on.
    time += 60
    run = Process(); cancelled = false; startedAt = time - 60
    quiet()
    heard("auto mode of", also: ["auto mode off"])
    precondition(!auto && !island.auto && testTold.filter { !["hold", "go"].contains($0) } == ["auto off"] && run != nil && !cancelled && added.isEmpty && notice.text.hasPrefix("Auto mode is off"), "\(testTold)")
    quiet()
    toggleAuto(); settle(0.05)
    precondition(auto && testTold == ["auto on"] && run != nil, "on as well")
    // While a question is open it is no answer to it.
    wonder("{\"n\":7,\"question\":\"Place this order for ₹699?\",\"about\":\"Amazon\"}")
    quiet()
    field.stringValue = "auto mode off"; submit()
    precondition(!auto && testTold == ["auto off"] && asking?.n == 7 && field.stringValue.isEmpty, "\(testTold)")
    settled(7)
    // The engine that waits for the next request hears of it too.
    ended("Okay", 0)
    setAuto(true)
    precondition(hears(nil) { _ in setAuto(false) } == "\u{1}auto on\n\u{1}auto off\nhello\n")

    // What waited for its time: nobody is asked whether it may still be done, up to two hours late.
    setAuto(true)
    listenOff("checked")
    func late(_ seconds: Double, _ place: String = "") -> Bool {
      let before = testVoiceSubmissions.count
      asked = false
      begin(Due(["id": 1, "at": Date().timeIntervalSince1970 - seconds, "when": "6:42 PM", "text": "open the news", "remind": false, "late": seconds, "place": place.isEmpty ? NSNull() : ["app": place]])!)
      precondition(!asked, "nothing is asked")
      return testVoiceSubmissions.count > before
    }
    precondition(late(10) && late(4000) && !late(3 * 3600) && bubble.text.contains("Ask me again"))
    precondition(!late(4000, "Slack"), "where they were then is long gone")
    setAuto(false)
    setupDefaults.removeObject(forKey: "openfall.auto")
    escape()
    checkBackgroundCards()
    checkBoard()
    checkLookSettings()
    func escape() { _ = control(field, textView: NSTextView(), doCommandBy: #selector(NSResponder.cancelOperation(_:))) }
  }

  /// The window: its numbers, the words that open it, and that the menu stayed short.
  func checkBoard() {
    func task(_ day: String, _ end: String, _ seconds: Double?) -> Board.Done { .init(id: UUID().uuidString, day: day, time: "10:30", how: "spoken", agent: "codex", asked: "open notes", end: end, said: "", seconds: seconds) }
    let tasks = [task("2026-12-31", "done", 4), task("2026-12-31", "stopped", 90), task("2026-12-31", "done", 8), task("2026-12-30", "done", 30)]
    precondition(Board.usual(tasks) == 8 && Board.usual([tasks[1]]) == nil && Board.usual(Array(tasks.prefix(3))) == 6)
    precondition([0.44, 9.97, 59.6, 225.4, 7260].map(Board.span) == ["0.4 s", "10 s", "1 min 0 s", "3 min 45 s", "2 h 1 min"], "\([0.44, 9.97, 59.6, 225.4, 7260].map(Board.span))")
    precondition(Board.money(0, unknown: false) == "$0.00" && Board.money(0.004, unknown: false) == "under $0.01" && Board.money(1.5, unknown: true) == "at least $1.50")
    let board = Board(self), day = { Board.Cost(day: $0, requests: 1, usd: 0, tokens: 1, unknown: false) }
    board.take(tasks, ["2026-12-29", "2026-12-30", "2026-12-31"].map(day), [], [], "Be short.")
    precondition(board.columns.map { [$0.done, $0.rest] } == [[0, 0], [1, 0], [2, 1]])
    // What is being written stays when the window looks again.
    board.wishes = "Be short. Be kind."
    board.take(tasks, [], [], [], "Be short.")
    precondition(board.wishes == "Be short. Be kind.")
    for said in ["Open Openfall settings", "show me the Openfall settings please", "open your settings in Openfall"] { precondition(Self.boardWish(said) == .agent, said) }
    for said in ["show my Openfall activity", "open the Openfall window", "Openfall, show your history"] { precondition(Self.boardWish(said) == .activity, said) }
    for said in ["open settings", "open the display settings", "open Openfall", "show my history", "open Openfall settings and turn on auto mode", "Openfall, open the settings of Firefox", ""] { precondition(Self.boardWish(said) == nil, said) }
    menuNeedsUpdate(checkMenu)
    precondition(checkMenu.items.filter { !$0.isSeparatorItem }.count <= 10 && checkMenu.items.allSatisfy { $0.submenu == nil }, "\(checkMenu.items.map(\.title))")
    precondition(checkMenu.items.contains { $0.title == "Settings and activity…" && $0.action == #selector(openWindow(_:)) })
  }
  /// Every page of the window, light and dark, into build/look.
  func lookBoard() throws {
    let board = Board(self), today = Calendar.current.startOfDay(for: Date())
    let day = { (back: Int) in Board.dayFormat.string(from: Calendar.current.date(byAdding: .day, value: -back, to: today)!) }
    let asked = ["Open my calendar and tell me what is on Friday", "What is the weather in Pune tomorrow", "Find a used bicycle under 8000 rupees and compare the first five", "Play chess against the computer until you win", "Rename the photos from Goa by date", "Turn on dark mode"]
    var tasks: [Board.Done] = []
    for (back, count) in [5, 3, 0, 7, 9, 4, 6, 2, 0, 0, 8, 5, 3, 4].enumerated() {
      for i in 0..<count {
        let end = (back + i) % 5 == 3 ? "not done" : (back + i * 3) % 7 == 5 ? "stopped" : "done"
        tasks.append(.init(id: "\(back)-\(i)", day: day(back), time: String(format: "%02d:%02d", 21 - i, (i * 17 + back * 7) % 60), how: "spoken", agent: "codex", asked: asked[(back + i) % asked.count], end: end, said: end == "done" ? "All set" : end == "stopped" ? "You stopped it" : "The page wanted a sign-in", seconds: [2.4, 11, 48, 225.4, 6.1, 0.8][(back + i) % 6]))
      }
    }
    let days = (0..<14).reversed().map { Board.Cost(day: day($0), requests: 3, usd: $0 % 3 == 0 ? 0.013 : 0.004, tokens: 900, unknown: false) }
    (agents, menuState) = ([AgentChoice(id: "codex", name: "Codex", route: "builtin", available: true, models: ["gpt-6-luna"], hint: nil, usual: "gpt-6-luna"), AgentChoice(id: "chatgpt", name: "ChatGPT", route: "builtin", available: false, models: [], hint: nil, usual: nil)],
      ["mode": "run", "memory": true, "spending": "$0.03 of $5.00", "extension": "on (connected)", "notes": ["Notes": "Write in short lines"], "tools": ["enabled": true, "servers": [["name": "calendar", "enabled": true, "read_only": true, "kind": "https"]]], "workflows": [["name": "weekly report", "params": ["week"]]], "routines": []])
    agent = "codex"
    // Without the list on the left: its glass is drawn by the system and not in a picture.
    let size = NSSize(width: 606, height: 760), window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = NSHostingView(rootView: BoardDetail(board: board).frame(width: size.width, height: size.height).background(Color(nsColor: .windowBackgroundColor)))
    window.orderFrontRegardless()
    func shoot(_ name: String, _ dark: Bool) throws {
      window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
      settle(0.5)
      let all = window.contentView!, seen = all.bitmapImageRepForCachingDisplay(in: all.bounds)!
      all.cacheDisplay(in: all.bounds, to: seen)
      try seen.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "build/look/window-\(name).png"))
    }
    board.loaded = true
    try shoot("empty", false)
    board.take(tasks, days, ["You are vegetarian", "Your shop is Amazon.in"], ["good morning"], "Answer in short sentences.")
    for page in Board.Page.allCases { board.page = page; try shoot("\(page)", false) }
    board.page = .activity
    try shoot("activity-dark", true)
    board.page = .look
    try shoot("look-dark", true)
    window.orderOut(nil)
  }

  /// Look settings (colour, word size, cursor speed), voice commands, contrast, and My instructions.
  func checkLookSettings() {
    let prevColor = setupDefaults.object(forKey: "openfall.look.color")
    let prevSize = setupDefaults.object(forKey: "openfall.look.size")
    let prevSpeed = setupDefaults.object(forKey: "openfall.look.speed")
    let prevOverlay = Self.sendLookOverlay
    let prevWrite = Self.writeLookFile
    defer {
      if let prevColor { setupDefaults.set(prevColor, forKey: "openfall.look.color") } else { setupDefaults.removeObject(forKey: "openfall.look.color") }
      if let prevSize { setupDefaults.set(prevSize, forKey: "openfall.look.size") } else { setupDefaults.removeObject(forKey: "openfall.look.size") }
      if let prevSpeed { setupDefaults.set(prevSpeed, forKey: "openfall.look.speed") } else { setupDefaults.removeObject(forKey: "openfall.look.speed") }
      Self.sendLookOverlay = prevOverlay
      Self.writeLookFile = prevWrite
    }

    // 1. Damaged or unknown stored values fall back to usual (usual, usual, usual).
    setupDefaults.set("magenta", forKey: "openfall.look.color")
    setupDefaults.set("giant", forKey: "openfall.look.size")
    setupDefaults.set("warp", forKey: "openfall.look.speed")
    precondition(lookColor == "usual" && lookSize == "usual" && lookSpeed == "usual")

    // 2. First colour is "usual", and all 7 chosen colour swatches meet WCAG AA (>= 4.5:1) contrast.
    precondition(Self.lookColors.count == 8 && Self.lookColors[0].id == "usual")
    func lum(_ r: Double, _ g: Double, _ b: Double) -> Double {
      func ch(_ c: Double) -> Double { c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4) }
      return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    }
    for c in Self.lookColors.dropFirst() {
      let l1 = lum(c.rgb.0, c.rgb.1, c.rgb.2)
      let l2 = c.lightInk ? lum(1, 1, 1) : lum(17.0 / 255.0, 17.0 / 255.0, 17.0 / 255.0)
      let ratio = (max(l1, l2) + 0.05) / (min(l1, l2) + 0.05)
      precondition(ratio >= 4.5, "contrast failed for \(c.id): \(ratio)")
    }

    // 3. Speed never exceeds a landing time; calm slows only flights without a landing time.
    precondition(abs(Self.lookFlightDuration(base: 0.25, hasLand: true, speed: "calm") - 0.25) < 1e-9)
    precondition(abs(Self.lookFlightDuration(base: 0.25, hasLand: true, speed: "usual") - 0.25) < 1e-9)
    precondition(Self.lookFlightDuration(base: 0.25, hasLand: true, speed: "fast") < 0.25)
    precondition(Self.lookFlightDuration(base: 0.25, hasLand: false, speed: "calm") > 0.25)
    precondition(abs(Self.lookFlightDuration(base: 0.25, hasLand: false, speed: "usual") - 0.25) < 1e-9)
    precondition(Self.lookFlightDuration(base: 0.25, hasLand: false, speed: "fast") < 0.25)

    // 4. Voice commands match clear Look phrases and reject look-alikes.
    for (said, want) in [
      ("make the cursor blue", LookWish.color("blue")),
      ("make the cursor orange", .color("orange")),
      ("Openfall, cursor green please", .color("green")),
      ("change cursor color to purple", .color("purple")),
      ("default cursor color", .color("usual")),
      ("normal cursor colour", .color("usual")),
      ("usual cursor colour", .color("usual")),
      ("your drawings in blue", .color("blue")),
      ("make your drawings teal", .color("teal")),
      ("bigger notes", .size("large")),
      ("smaller notes", .size("small")),
      ("larger notes", .size("large")),
      ("normal notes", .size("usual")),
      ("make your notes bigger", .size("large")),
      ("make your notes smaller", .size("small")),
      ("openfall's text larger", .size("large")),
      ("your usual note size", .size("usual")),
      ("calm cursor", .speed("calm")),
      ("slow down the cursor", .speed("calm")),
      ("faster cursor", .speed("fast")),
      ("usual cursor speed", .speed("usual")),
    ] {
      precondition(Self.lookWish(said) == want, said)
    }
    for nope in [
      "", "blue", "draw a blue circle", "draw a blue arrow to Save", "highlight it in blue",
      "open Notes", "make a bigger note in Notes", "take notes", "delete my notes",
      "move the cursor to the blue button", "make the cursor blue and open Safari",
      "what color is the cursor", "why is the cursor slow", "make the text bigger in Word",
      "search for blue cursor", "make the text bigger", "openfall make the text bigger", "make the words smaller",
      "make the text on the screen larger", "make the labels bigger", "make the captions yellow",
      "make the drawings blue", "change the text size to large", "turn the notes green",
      "make my notes bigger", "make it bigger", "move the cursor down", "put the cursor at the end",
      "set the pointer speed in System Settings to fast", "make the pointer bigger in the accessibility settings",
    ] {
      precondition(Self.lookWish(nope) == nil, nope)
    }

    // 5. Changing Look via switches() updates settings, writes bridge file, and sends sample to overlay.
    var sent: [(String, String, String, Bool)] = []
    var written: [(String, String, String)] = []
    Self.sendLookOverlay = { c, s, sp, sample in sent.append((c, s, sp, sample)) }
    Self.writeLookFile = { c, s, sp in written.append((c, s, sp)) }
    precondition(switches("make the cursor blue"))
    precondition(lookColor == "blue" && sent.last?.0 == "blue" && sent.last?.3 == true && written.last?.0 == "blue")
    precondition(switches("bigger notes"))
    precondition(lookSize == "large" && sent.last?.1 == "large" && sent.last?.3 == true)
    precondition(switches("calm cursor"))
    precondition(lookSpeed == "calm" && sent.last?.2 == "calm" && sent.last?.3 == true)

    // 5. My instructions are cut at 1,500 characters.
    precondition(Board.clipped("  " + String(repeating: "a", count: 1600)).count == 1500 && Board.clipped(" \n") == "")
  }

  func checkBackgroundCards() {
    // Background requests always start their own task and do not hijack foreground requests.
    precondition(Destination.isBackgroundText("Compare these three laptops in the background"))
    precondition(Destination.route("Compare these three laptops in the background", ["Open Notes"]) == .start)
    precondition(Destination.route("Open Calculator", ["Compare these three laptops in the background"]) == .start)

    var nowMs: UInt64 = 1000
    var stopped: [String] = []
    var taken: [(String, String)] = []
    var givenBack: [String] = []
    precondition(BgCardController.level(.done, aside: false) == .normal && BgCardController.level(.running, aside: false) == .floating)
    precondition(BgCardController.level(.running, aside: true) == .screenSaver)
    let ctrl = BgCardController(
      onStop: { stopped.append($0) },
      onTakeOver: { taken.append(($0, $1)) },
      onGiveBack: { givenBack.append($0) },
      clockMs: { nowMs }
    )
    ctrl.addWaiting(id: "t1", title: "Compare laptops")
    precondition(ctrl.deck.card("t1")?.state == .waiting)
    precondition(ctrl.handleWire("\u{1}bg start {\"id\":\"t1\",\"title\":\"Compare laptops\",\"step\":\"Opening reviews\"}"))
    precondition(ctrl.deck.card("t1")?.state == .running)

    let f1 = Data([1, 2, 3, 4]).base64EncodedString()
    let f2 = Data([5, 6, 7, 8]).base64EncodedString()
    nowMs = 1100
    precondition(ctrl.handleWire("\u{1}bg update {\"id\":\"t1\",\"step\":\"Reading specs\",\"url\":\"https://a.example.org\",\"frame\":\"\(f1)\"}"))
    // Identical frame while still: ignored.
    nowMs = 2000
    precondition(!ctrl.handleWire("\u{1}bg update {\"id\":\"t1\",\"step\":\"Reading specs\",\"url\":\"https://a.example.org\",\"frame\":\"\(f1)\"}"))
    // Changed frame too soon: throttled.
    nowMs = 1200
    precondition(!ctrl.handleWire("\u{1}bg update {\"id\":\"t1\",\"step\":\"Reading specs\",\"url\":\"https://a.example.org\",\"frame\":\"\(f2)\"}"))
    // Changed frame after interval: accepted.
    nowMs = 1600
    precondition(ctrl.handleWire("\u{1}bg update {\"id\":\"t1\",\"step\":\"Battery\",\"url\":\"https://b.example.org\",\"frame\":\"\(f2)\"}"))
    precondition(ctrl.deck.card("t1")?.frameJPEG == Data([5, 6, 7, 8]))

    // Pause for takeover, resume on give back, finish with answer + sources.
    precondition(ctrl.handleWire("\u{1}bg paused {\"id\":\"t1\",\"url\":\"https://b.example.org\"}"))
    precondition(ctrl.deck.card("t1")?.state == .pausedForUser)
    precondition(ctrl.handleWire("\u{1}bg resumed {\"id\":\"t1\"}"))
    precondition(ctrl.deck.card("t1")?.state == .running)
    precondition(ctrl.handleWire("\u{1}bg done {\"id\":\"t1\",\"ok\":true,\"answer\":\"Model B lasts longest.\",\"sources\":[\"https://a.example.org\",\"https://b.example.org\"]}"))
    precondition(ctrl.deck.card("t1")?.state == .done)
    precondition(ctrl.deck.card("t1")?.sources == ["https://a.example.org", "https://b.example.org"])

    precondition(!Destination.isBackgroundText("Play lofi music in the background"))
    precondition(!Destination.isBackgroundText("Remove the tree in the background"))
    precondition(!Destination.isBackgroundText("Open an article about black holes in the background"))
    precondition(Destination.isBackgroundText("Open three shops and compare laptops in the background"))
    for own in ["what time is it in Tokyo?", "What's the weather in Pune", "who invented gravity?", "hey, how far is Goa from Mumbai", "can you tell me what is 18% of 2340"] { precondition(Destination.route(own, ["keep playing snake"]) == .start, own) }
    for mine in ["what is the score?", "who is winning", "what move did you play", "how about Tuesday", "what is it doing", "why did you take the Queen", "how about 3 instead", "what does snake mean", "play faster", "what is the cheapest one", "who is this", "where is my cart"] { precondition(Destination.route(mine, ["keep playing snake"]) == .more(0), mine) }
    // A finished card keeps its answer; one that was cut off never stays "running".
    ctrl.ended("t1")
    precondition(ctrl.deck.card("t1")?.state == .done)
    ctrl.addWaiting(id: "t9", title: "Cut off")
    ctrl.ended("t9")
    precondition(ctrl.deck.card("t9")?.state == .stopped)
    precondition(ctrl.handleWire("\u{1}bg gone {\"id\":\"t9\"}") && ctrl.deck.card("t9") == nil)

    // Stacking layout in lower-right corner without overlap.
    ctrl.addWaiting(id: "t2", title: "Task 2")
    ctrl.addWaiting(id: "t3", title: "Task 3")
    let rects = ctrl.deck.layoutRects(in: NSRect(x: 0, y: 0, width: 1440, height: 900))
    precondition(rects.count == 3)
    precondition(rects[0].1.maxX == 1440 - 16 && rects[0].1.minY == 16)
    precondition(rects[1].1.minY == rects[0].1.maxY + 10)
    precondition(rects[2].1.minY == rects[1].1.maxY + 10)
    // A card without a page has no empty box in it, and one with a page shows it large.
    precondition(BgCard(id: "a", title: "", step: "", state: .running).height < 100)
    precondition(BgCard(id: "a", title: "", step: "", frameJPEG: Data([1]), state: .running).height > 200)
    _ = (stopped, taken, givenBack)
  }
}

/// How finished each recording sounds: `--check-turn smart_turn.mlmodelc recording.wav …`.
func checkTurn(_ paths: [String]) {
  let turn = Turn(URL(fileURLWithPath: paths[0]))
  while !turn.ready { usleep(20_000) }
  for path in paths.dropFirst() {
    let file = try! AVAudioFile(forReading: URL(fileURLWithPath: path))
    let all = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(file.length))!
    try! file.read(into: all)
    let out = AVAudioPCMBuffer(pcmFormat: Mic.format, frameCapacity: AVAudioFrameCount(Double(file.length) * 16_000 / file.processingFormat.sampleRate) + 32)!
    var given = false
    AVAudioConverter(from: file.processingFormat, to: Mic.format)!.convert(to: out, error: nil) { _, status in
      status.pointee = given ? .endOfStream : .haveData
      defer { given = true }
      return given ? nil : all
    }
    let samples = Array(UnsafeBufferPointer(start: out.floatChannelData![0], count: Int(out.frameLength))), begun = Date()
    print(String(format: "%.2f %.1f ms %@", turn.finished(samples) ?? -1, Date().timeIntervalSince(begun) * 1000, (path as NSString).lastPathComponent))
  }
}
#endif

#if CHECK_UI
func checkVoiceTyping() {
  var board = [["plain": "old", "formatted": "bold"], ["picture": "dots"]]
  let saved = board
  var change = 1, later: (() -> Void)?
  func paste() -> Bool {
    TemporaryPaste.send(board, stage: { board = [["plain": "new"]]; change += 1; return change },
      change: { change }, restore: { board = $0 }, later: { later = $0 }, post: { board == [["plain": "new"]] })
  }
  precondition(paste())
  later?()
  precondition(board == saved)
  precondition(paste())
  board = [["plain": "newer"]]
  change += 1
  later?()
  precondition(board == [["plain": "newer"]])
  let latest = board
  precondition(!TemporaryPaste.send(board, stage: { board = []; change += 1; return change },
    change: { change }, restore: { board = $0 }, later: { _ in preconditionFailure() }, post: { false }))
  precondition(board == latest)
  precondition(!VoiceTyping.long(String(repeating: "word ", count: 40)))
  precondition(VoiceTyping.long(String(repeating: "word ", count: 41)))
  typealias Field = VoiceTyping.Field
  let original = Field(value: "🌻 old tail", selection: NSRange(location: 3, length: 3))
  var field = original, other = false, forbidden = false, writes = 0
  var clipboard = "kept"
  let mode = VoiceTyping(original, now: 0, read: {
    if forbidden { return .forbidden }
    return other ? .moved : .here(field)
  }, replace: { expected, selected, words in
    precondition(expected == field && !other && !forbidden)
    field = selected.replacing(words)
    writes += 1
    return .direct
  }, copy: { clipboard = $0; return true })
  mode.pressed = 1
  precondition(!mode.released(1.299) && !mode.silent(9) && mode.silent(9.3))
  mode.pressed = 10
  precondition(!mode.silent(21) && mode.released(21))
  mode.pressed = 1
  precondition(mode.released(1.3))
  precondition(mode.receive("uh open the document") == .wrote("open the document"))
  precondition(field.value == "🌻 open the document tail" && clipboard == "kept")
  precondition(mode.receive("scratch that.") == .wrote("Removed") && field.value == original.value)
  precondition(mode.receive("scratch that") == .ignored && writes == 2)
  precondition(mode.receive("new paragraph") == .wrote("\n\n"))
  precondition(mode.receive("um, hello.") == .wrote("Hello."))
  precondition(mode.receive("there") == .wrote(" There"))
  precondition(mode.receive("stop typing today") == .wrote(" stop typing today"))
  precondition(mode.receive("Stop typing!") == .stop)
  forbidden = true
  precondition(mode.receive("private") == .failed && clipboard == "kept" && writes == 6)
  forbidden = false
  other = true
  precondition(mode.receive("outside") == .copied && clipboard == " outside" && writes == 6)
  let stale = VoiceTyping(original, now: 0, read: { .here(original) },
    replace: { _, _, _ in writes += 1; return .direct }, copy: { _ in preconditionFailure() })
  precondition(stale.receive("once") == .failed && writes == 7)
  stale.read = { .unavailable }
  precondition(stale.receive("missing") == .failed && writes == 7)
  stale.read = { .here(field) }
  stale.copy = { clipboard = $0; return true }
  precondition(stale.receive("moved") == .failed && clipboard == " outside" && writes == 8)
  precondition(VoiceTyping.format("hello\nworld", after: "") == "Hello\nworld")
  precondition(VoiceTyping.format("你 好 日 本 ก ข", after: "文") == "你好日本กข")
  precondition(!VoiceCommand.starts("type what is on the list into the note"))
  let hidden = Field(value: "", selection: .init(location: 0, length: 0), opaque: true)
  var events: UInt32 = 0, edits: [String] = []
  let blind = VoiceTyping(hidden, now: 0, read: { .here(hidden) }, replace: { _, target, words in
    edits.append(words.isEmpty ? (target.value as NSString).substring(with: target.selection) : words)
    return .pasted
  }, copy: { _ in preconditionFailure() })
  blind.activity = { [events] }
  precondition(blind.receive("hello") == .wrote("Hello") && !blind.pasted)
  precondition(blind.receive("world") == .wrote(" world"))
  precondition(blind.receive("scratch that") == .wrote("Removed") && edits == ["Hello"," world"," world"])
  precondition(blind.receive("again") == .wrote(" again"))
  events += 1
  precondition(blind.receive("scratch that") == .ignored && edits.count == 4)
  precondition(blind.receive("next") == .wrote("Next"))
  precondition(blind.receive("stop recording") == .wrote(" stop recording"))
  precondition(VoiceTyping.format("blue", after: "(") == "blue")
  precondition(VoiceTyping.format("blue", after: "a\n  ") == "Blue")
  precondition(VoiceTyping.format("uh, um.", after: "a") == "")
  precondition(VoiceTyping.format("次", after: "文。") == "次")
  precondition(VoiceTyping.format("umbrella", after: "") == "Umbrella")
  precondition(VoiceCommand.parse("Type what I say.") == .start)
  precondition(VoiceCommand.parse("please type what I say tomorrow") == nil)
  precondition(VoiceCommand.parse("arrête d'écrire") == .stop)
  precondition(VoiceTyping.hints(Data(#"{"facts":[null,"my project is called Sky Pond."]}"#.utf8)) == ["Sky Pond"])
  precondition(VoiceTyping.hints(Data(#"{"off":true,"facts":["named Stone"]}"#.utf8)).isEmpty)
  precondition(VoiceTyping.hints(Data("{".utf8)).isEmpty)
}

func checkRecording() {
  precondition(RecordingCommand.read("record my screen") == .start(.init(window: false, seconds: 600, microphone: false)))
  precondition(RecordingCommand.read("Please record this window for 20 seconds with my voice.") ==
    .start(.init(window: true, seconds: 20, microphone: true)))
  precondition(RecordingCommand.read("record this window for twenty seconds") ==
    .start(.init(window: true, seconds: 20, microphone: false)))
  precondition(RecordingCommand.read("record my screen while you open Sketchbook") ==
    .start(.init(window: false, seconds: 600, microphone: false, task: "open Sketchbook")))
  precondition(RecordingCommand.read("record while you open Sketchbook") ==
    .start(.init(window: false, seconds: 600, microphone: false, task: "open Sketchbook")))
  precondition(RecordingCommand.read("stop recording!") == .stop)
  precondition(RecordingCommand.read("record this window for 0 seconds") == .badLength)
  for text in ["record my screen?", "how do I record my screen", "remind me to record my screen",
               "type record my screen", "record my screen resolution", "play music in the background",
               "stop recording new entries", "it said record my screen", "record while you work?",
               "record my screen\nwith my voice", "record this song for 20 seconds"] {
    precondition(RecordingCommand.read(text) == nil, text)
  }
  precondition(RecordingReference.words("send it") && RecordingReference.words("put it on the desktop"))
  precondition(!RecordingReference.words("what is a screen recording"))
  let responses = Data(#"[[0,"blocked",10],[1,"blocked",10],[2,"blocked",12],[3,"allowed",12],[4,"unavailable",14],[5,"blocked",15]]"#.utf8)
  let windows = try! JSONDecoder().decode([RecordingWindow].self, from: responses)
  let (apps, hidden) = RecordingWindow.exclusions(windows, own: 15)
  precondition(apps == [10, 15] && hidden == [2, 4])
  precondition(RecordingWindow.exclusions([], own: 15).1.isEmpty)
  var segments = RecordingSegments()
  let first = Data([1, 2]), second = Data([3, 4])
  precondition(segments.hold(first, checked: 7) && segments.hold(second, checked: 8))
  precondition(segments.take(checked: 8) == nil)
  precondition(segments.take(checked: 9) == first)
  precondition(segments.take(checked: 9) == nil)
  segments.discard()
  precondition(segments.take(checked: 10) == nil && segments.isEmpty)
}
#endif
