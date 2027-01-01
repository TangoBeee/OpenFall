import Foundation

struct Composer { let agent = "test", model = "" }
final class Process {
  static let started = DispatchSemaphore(value: 0), stopped = DispatchSemaphore(value: 0)
  static var onMain = true
  var executableURL: URL?, arguments: [String]?, standardOutput: Pipe?, standardInput: Pipe?
  var terminationHandler: ((Process) -> Void)?
  var isRunning = false
  func run() throws {
    Self.onMain = Thread.isMainThread
    isRunning = true
    Self.started.signal()
  }
  func terminate() { Self.stopped.signal() }
}

@main struct WatchLaunchCheck {
  static func main() {
    let stop = Composer().spawnWindowWatch(1) { _ in exit(1) }!
    guard Process.started.wait(timeout: .now() + 2) == .success, !Process.onMain else {
      print("Window watch did not start off the main thread")
      exit(1)
    }
    stop()
    guard Process.stopped.wait(timeout: .now() + 2) == .success else { exit(1) }
    print("watch_launch_and_stop passed")
  }
}
