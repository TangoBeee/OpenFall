import Foundation

// Trains the model of Meant.swift: logistic regression over its pieces.
//   train <lines.tsv> <meant.bin>              lines come from data.py
//   score <meant.bin> <column> <file.tsv>...   the share of lines above each limit
let args = CommandLine.arguments
func rows(_ path: String) -> [[Substring]] {
  try! String(contentsOfFile: path, encoding: .utf8).split(separator: "\n").map { $0.split(separator: "\t", omittingEmptySubsequences: false) }
}
if args[1] == "score" {
  let model = Meant(URL(fileURLWithPath: args[2])), column = Int(args[3])!, limits = [0.3, 0.5, 0.6, 0.7, 0.8, 0.9, 0.95]
  print("above:".padding(toLength: 34, withPad: " ", startingAt: 0), limits.map { String(format: "%6.2f", $0) }.joined())
  for path in args.dropFirst(4) { for after in [false, true] {
    let scores = rows(path).filter { $0.count > column }.map { model.score(String($0[column]), after: after) ?? 0 }
    let name = (after ? "   just after a request" : "\((path as NSString).lastPathComponent) (\(scores.count))")
    print(name.padding(toLength: 34, withPad: " ", startingAt: 0), limits.map { l in String(format: "%5.1f%%", 100 * Double(scores.filter { $0 >= l }.count) / Double(max(1, scores.count))) }.joined())
  } }
  exit(0)
}
struct Line { var pieces: [UInt32] = [], label: Float = 0, weight: Float = 0 }
struct Shared<T>: @unchecked Sendable { let value: T }
let source = rows(args[2])
var lines = [Line](repeating: Line(), count: source.count)
lines.withUnsafeMutableBufferPointer {
  let to = Shared(value: $0)
  DispatchQueue.concurrentPerform(iterations: source.count) { i in
    let r = source[i]
    if r.count == 3 { to.value[i] = Line(pieces: Meant.pieces(String(r[2])), label: Float(r[0])!, weight: Float(r[1])!) }
  }
}
lines.removeAll { $0.pieces.isEmpty }

/// Follow-ups (label 2) are left out for the first head and requests for the second.
func learn(_ all: [Line], after: Bool) -> Data {
  let lines = after ? all : all.filter { $0.label != 2 }
  var w = [Float](repeating: 0, count: Meant.size), seen = [Float](repeating: 1e-4, count: Meant.size), b: Float = 0, bSeen: Float = 1e-4
  var order = Array(lines.indices)
  let decay: Float = 2e-7
  for pass in 1...6 {
    order.shuffle()
    var loss = 0.0
    for i in order {
      let l = lines[i], norm = 1 / Float(l.pieces.count).squareRoot(), want: Float = l.label > 0 ? 1 : 0
      var z = b
      for p in l.pieces { z += w[Int(p)] * norm }
      let y = 1 / (1 + exp(-z)), g = (y - want) * l.weight
      loss -= Double(l.weight * log(max(1e-7, want == 1 ? y : 1 - y)))
      bSeen += g * g
      b -= 0.1 * g / bSeen.squareRoot()
      for p in l.pieces {
        let k = Int(p), step = g * norm + decay * w[k]
        seen[k] += step * step
        w[k] -= 0.3 * step / seen[k].squareRoot()
      }
    }
    print(after ? "after a request:" : "out of the blue:", "pass \(pass)", String(format: "loss %.4f", loss / Double(lines.count)))
  }
  // One byte for each: the few largest are cut a little so that the rest keep their detail.
  let scale = w.map(abs).sorted()[Int(Double(w.count) * 0.9995)] / 127
  var out = Data()
  for v in [scale, b] { withUnsafeBytes(of: v.bitPattern.littleEndian) { out.append(contentsOf: $0) } }
  out.append(contentsOf: w.map { UInt8(bitPattern: Int8(max(-127, min(127, ($0 / scale).rounded())))) })
  return out
}
var heads = [Data(), Data()]
heads.withUnsafeMutableBufferPointer {
  let to = Shared(value: $0), all = Shared(value: lines)
  DispatchQueue.concurrentPerform(iterations: 2) { to.value[$0] = learn(all.value, after: $0 == 1) }
}
try! (heads[0] + heads[1]).write(to: URL(fileURLWithPath: args[3]))
print("saved", heads[0].count + heads[1].count, "bytes from", lines.count, "lines")
