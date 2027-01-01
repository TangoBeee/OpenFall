// Compile with Tasks.swift alone. The fake runners only have pipes.
import Foundation

struct SoundUse { static let muted = true }
enum Ear {
  static func bare(_ text: String) -> String { text.lowercased() }
  static func isStop(_ text: String) -> Bool { text == "stop" }
}
final class Composer {
  var watchRecorder: Bool?, signals: Bool?
  var automatic = false, watching = false
  var island: Composer { self }
  var work = Work(), running = [Work](), backlog = [Work](), unanswered = [Work]()
  var choice: (line: String, jobs: [Work])?
  var owner: Work?, asking: String?
  var unsure = false, fed = false, listening = false, hearings = [String]()
  var run: Process? { work.run }
  var progress: String { work.progress }
  var sounds: Composer { self }
  var speaker: Composer { self }
  var call: Bool { false }
  func say(_ s: String, then: () -> Void) { preconditionFailure() }
  func show(_ s: String) { preconditionFailure(s) }
  func mention(_ s: String) { precondition(s.contains("waiting")) }
  func placeholder(_ s: String, filler: Bool) {}
  func reply(_ s: String) { precondition(s.contains("Which task")) }
  func wonder(_ s: String) { asking = s }
  func dropWarm() { fed = false }
  func launch(_ text: String, _ image: Data?, spoken: Bool) {
    work.shared = true
    work.lastText = text
    work.run = Process()
    work.pipe = Pipe()
    running.insert(work, at: 0)
    precondition(running.count <= 3)
  }
  func stopCurrent() { work.cancelled = true }
  func tell(_ line: String) { work.pipe!.fileHandleForWriting.write(Data(line.utf8)) }
  func add(_ line: String, _ others: [String]) { work.added.append((line,false)) }
}

@main struct Checks {
  static func main() {
    var power = TaskPower()
    precondition(power.update(running: true, plugged: true) == .hold)
    precondition(power.update(running: true, plugged: true) == nil)
    precondition(power.update(running: true, plugged: false) == .warn)
    precondition(power.update(running: true, plugged: false) == nil)
    precondition(power.update(running: true, plugged: true) == .hold)
    precondition(power.update(running: false, plugged: true) == .release)
    let jobs = ["keep chatting", "keep playing", "scroll the journal"]
    let cases: [(Destination,[String])] = [
      (.all, ["stop", "STOP!", "stop all", "stop both", "please stop", "stop everything"]),
      (.stop(1), ["stop the game","please stop playing","Stop PLAYING."]),
      (.stop(0), ["stop the chat","stop chatting"]),
      (.stop(2), ["stop the journal"]),
      (.more(0), ["the other one","again", "more", "do it again", "in the chat say stop the game", "in the chat write journal", "in chat reply hello", "keep chatting"]),
      (.more(1), ["play better", "in the game move left", "keep playing", "restart the game"]),
      (.more(2), ["scroll a little more", "scroll up", "in the journal find trees"]),
      (.start, ["also check time", "meanwhile open a map", "also play a song", "open a document", "set a timer", "find the weather", "calculate two plus two", "please search the library"]),
      (.which, ["send that", "stop the other one", "stop the music", "in the wrong task say chat", "game and chat", "change it", "उसे बदलो"])
    ]
    for (want, lines) in cases {
      for line in lines { precondition(Destination.route(line, jobs) == want, line) }
    }
    precondition(Destination.split("open X and search Y").count == 1)
    precondition(Destination.split("say keep playing and keep chatting").count == 1)
    precondition(Destination.route("faster", Array(jobs.prefix(2))) == .more(1))
    precondition(Destination.route("faster", ["read a book","check time"]) == .more(0))
    for line in ["also add a coke", "open the second link", "find the next page", "read more", "what happened"] {
      precondition(Destination.route(line, ["shopping"]) == .more(0))
    }
    let stopping = Composer()
    stopping.route("read", spoken: false)
    stopping.stopRun()
    stopping.route("keep playing and keep chatting", spoken: true)
    precondition(stopping.running.count == 1 && stopping.backlog.count == 2)
    let solo = Composer()
    solo.route("shop", spoken: false)
    solo.fed = true
    solo.stopRun()
    precondition(!solo.fed)
    solo.route("open a book", spoken: false)
    precondition(solo.backlog.count == 1 && solo.running.count == 1)
    solo.running.removeFirst().run = nil
    solo.resumeTasks()
    precondition(solo.running.count == 1 && solo.work.lastText == "open a book")
    solo.route("meanwhile check time", spoken: false)
    precondition(solo.taskLine?.contains("check time") == true)
    for line in ["incognito window","open private window","open InPrivate"] {
      solo.work.lastText = line
      precondition(solo.work.label == "Private task")
    }
    let c = Composer()
    func send(_ line: String) { c.route(line, spoken: true) }
    send("keep playing and keep chatting")
    precondition(c.running.count == 2)
    let chat = c.running[0], game = c.running[1]
    precondition(chat.id != game.id && chat.pipe !== game.pipe && game.run !== chat.run)
    send("faster")
    send("change it")
    precondition(c.choice != nil && chat.added.isEmpty)
    send("the chat")
    precondition(game.added.map(\.line) == ["faster"] && chat.added.map(\.line) == ["change it"])
    game.acted = 4
    chat.acted = 3
    send("the other one")
    precondition(game.added.last?.line == "the other one")
    send("move it")
    send("the second one")
    precondition(chat.added.last?.line == "move it")
    game.confirmation = "1"
    chat.confirmation = "1"
    c.nextQuestion()
    precondition(c.owner === chat)
    c.work = game
    c.answerOwner("no 1")
    c.asking = nil
    c.nextQuestion()
    precondition(c.owner === game)
    c.work = chat
    c.answerOwner("yes 1")
    for (job, expected) in [(chat,"no 1"),(game,"yes 1")] {
      try! job.pipe!.fileHandleForWriting.close()
      precondition(job.pipe!.fileHandleForReading.readDataToEndOfFile() == Data(expected.utf8))
    }
    send("also check time")
    send("open a document")
    send("meanwhile read a book")
    precondition(c.backlog.count == 2)
    send("stop the game")
    precondition(game.cancelled && !chat.cancelled)
    c.running.removeAll { $0 === game }
    game.run = nil
    c.resumeTasks()
    precondition(c.running.first?.lastText == "open a document" && c.backlog.count == 1)
    send("stop")
    precondition(c.backlog.isEmpty && c.running.allSatisfy(\.cancelled))
    let independent = Composer()
    independent.route("keep playing and keep chatting", spoken: false)
    let survivor = independent.running[1]
    let failed = independent.running.removeFirst()
    failed.progress = "Reading"
    survivor.progress = "Writing"
    failed.run = nil
    independent.resumeTasks()
    precondition(independent.progress == "Writing")
    independent.route("faster", spoken: true)
    precondition(independent.work === survivor && survivor.added.last?.line == "faster" && !survivor.cancelled)
    print("Passed", cases.flatMap { $0.1 }.count, "routes, split, speed, isolation, answers, FIFO and stops")
  }
}
