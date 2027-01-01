import Foundation
import JavaScriptCore

@main
struct MiniCheck {
  /// Starts a page that a model wrote, fills its fields, and presses each of its buttons.
  static func tryPage(_ file: String) -> Int32 {
    guard let html = try? String(contentsOfFile: file, encoding: .utf8), let page = MiniMarkup.parse(html) else { print("not accepted"); return 1 }
    guard let runtime = MiniJavaScript(page.code) else { print("no step function"); return 1 }
    var notes = "", fields: [String: Any] = [:]
    for id in page.inputs { fields[id] = html.range(of: "type=\"checkbox\"") != nil && html.range(of: "id=\"\(id)\"[^>]*checkbox|checkbox\"[^>]*id=\"\(id)\"", options: .regularExpression) != nil ? true as Any : "3" }
    let person = fields
    var typed = false
    for event in ["start", "input"] + page.buttons.filter { !$0.contains("reset") && !$0.contains("clear") }.sorted() + ["tick", "start"] + page.buttons.sorted() {
      guard let data = runtime.step(event, fields: fields, notes: notes), let result = MiniResult.decode(data) else { print("failed at \(event)"); return 1 }
      notes = result.notes ?? notes
      fields.merge(result.filled(page)) { $1 }
      // Then they type; at the second start the window was closed in between.
      if event == "start", notes.isEmpty || !typed { fields = person; typed = true }
      print("\(event): \(result.shown(page)) fills \(result.filled(page).values.map { "\($0)" }.sorted())\(result.after.map { " again in \($0) ms" } ?? "")")
    }
    return 0
  }
  static func main() {
    if CommandLine.arguments.dropFirst() == ["--mini-js"] { MiniJavaScript.serve(); return }
    if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--page" { exit(tryPage(CommandLine.arguments[2])) }
    func page(_ body: String, _ js: String = "function step() { return {}; }") -> String {
      "<html><body>\(body)<script><![CDATA[\(js)]]></script></body></html>"
    }
    let calculator = """
      function step(event, fields) {
        return {text: {amount: (Number(fields.bill) * .2).toFixed(2)}};
      }
      """
    let doc = MiniMarkup.parse(page("""
      <h1>Tip</h1><label for="bill">Bill</label><input id="bill" type="number" />
      <output id="amount" /><p>&lt;img src="https://sealed.invalid/"&gt;</p>
      """, calculator))!
    precondition(doc.inputs == ["bill"] && doc.outputs == ["amount"])
    let html = String(decoding: doc.document(sources: ["results.example", "<lookalike>"]), as: UTF8.self)
    precondition(html.contains("</main><p>Web sources consulted: results.example, &lt;lookalike&gt;</p>"))
    precondition(!html.contains("function step") && !html.contains("<img"))
    let checked = MiniMarkup.parse(page(#"<input id="packed" type="checkbox" value="true"/>"#))!
    precondition(String(decoding: checked.document(), as: UTF8.self).contains(" checked>"))
    let calc = MiniJavaScript(doc.code)!
    precondition(MiniResult.decode(calc.step("input", fields: ["bill": "25"], notes: "")!)?.shown(doc) == ["amount": "5.00"])
    print("mini_calculator_uses_only_form_inputs passed")

    let form = JSContext()!
    let restored = form.evaluateScript("""
      const entry = {id: 'entry', type: 'text', value: '', defaultValue: ''};
      const marked = {id: 'marked', type: 'checkbox', checked: false, defaultChecked: false};
      const output = {textContent: 'Ready'};
      let fields;
      const document = {
        addEventListener() {},
        querySelectorAll(selector) { return selector === 'output[id]' ? [output] : [entry, marked]; }
      };
      const webkit = {messageHandlers: {mini: {postMessage(message) { fields = message.fields; }}}};
      \(MiniWindow.bridge)
      miniSend('start');
      entry.value = 'stale preview';
      marked.checked = true;
      output.textContent = 'stale result';
      miniSend('start', true);
      fields.entry === '' && fields.marked === false && output.textContent === 'Ready';
      """)
    precondition(restored?.toBool() == true)
    print("mini_restarting_preview_restores_initial_controls passed")

    let bad = [
      #"<img src="https://sealed.invalid/" />"#, #"<img src="file:///sealed" />"#,
      #"<link rel="stylesheet" href="https://sealed.invalid/" />"#,
      #"<meta http-equiv="refresh" content="0;url=https://sealed.invalid/" />"#,
      #"<svg><image href="https://sealed.invalid/"/></svg>"#,
      #"<div style="background:url(https://sealed.invalid/)">x</div>"#,
      #"<iframe src="https://sealed.invalid/" />"#, #"<iframe srcdoc="&lt;script&gt;" />"#,
      #"<a target="_blank" href="https://sealed.invalid/">Open</a>"#,
      #"<a href="data:text/plain,hello" download="note">Download</a>"#,
      #"<form action="https://sealed.invalid/"><button id="send">Send</button></form>"#,
      #"<input id="local" type="file" />"#, #"<input id="local" type="&#102;ile" />"#,
      #"<button id="clip" onclick="navigator.clipboard.readText()">Read</button>"#,
      #"<button id="open" formaction="https://sealed.invalid/">Open</button>"#,
      #"<div xmlns="http://www.w3.org/1999/xhtml">x</div>"#,
      #"<script src="https://sealed.invalid/"/>"#,
      #"<object data="https://sealed.invalid/" />"#, #"<base href="file:///sealed/" />"#,
      #"<video poster="https://sealed.invalid/" />"#,
    ]
    for markup in bad { precondition(MiniMarkup.parse(page(markup)) == nil, markup) }
    let xml = #"<!DOCTYPE html [<!ENTITY remote SYSTEM "file:///sealed">]><html><body>&remote;</body></html>"#
    precondition(MiniMarkup.parse(xml) == nil)
    precondition(MiniMarkup.accepts(URLRequest(url: MiniMarkup.url)))
    var post = URLRequest(url: MiniMarkup.url); post.httpMethod = "POST"
    precondition(!MiniMarkup.accepts(post))
    for url in ["https://sealed.invalid", "wss://sealed.invalid", "file:///sealed", "data:text/html,test", "openfall-mini://view/elsewhere", "openfall-mini://view/page?other"] {
      precondition(!MiniMarkup.accepts(URLRequest(url: URL(string: url)!)))
    }
    for directive in ["default-src 'none'", "connect-src 'none'", "form-action 'none'", "frame-src 'none'", "script-src 'none'"] {
      precondition(html.contains(directive))
    }
    print("mini_markup_rejects_resource_navigation_download_and_file_paths passed")

    let escapes = [
      "fetch('https://sealed.invalid')", "new XMLHttpRequest()", "new WebSocket('wss://sealed.invalid')",
      "new RTCPeerConnection()", "new webkitRTCPeerConnection()", "navigator.sendBeacon('https://sealed.invalid')",
      "new EventSource('https://sealed.invalid')", "new WebTransport('https://sealed.invalid')",
      "new Worker('https://sealed.invalid')",
      "open('https://sealed.invalid')", "window.open('https://sealed.invalid')", "window.location = 'file:///sealed'",
      "document.createElement('a').click()", "new FileReader()", "showOpenFilePicker()", "require('fs')",
      "navigator.clipboard.readText()", "navigator.clipboard.writeText('x')",
      "webkit.messageHandlers.mini.postMessage({event:'execute'})", "localStorage.getItem('secret')",
    ]
    for expression in escapes {
      let worker = MiniJavaScript("function step() { \(expression); return {text:{out:'escaped'}}; }")!
      precondition(worker.step("start", fields: [:], notes: "") == nil, expression)
    }
    let out = MiniMarkup.parse(page("<output id=\"out\"/><input id=\"item\"/><input id=\"packed\" type=\"checkbox\"/>"))!
    let importing = MiniJavaScript("""
      var outcome = "pending";
      function step(event) {
        if (event === "start") import("https://sealed.invalid/plugin.js").then(
          () => { outcome = "loaded"; }, () => { outcome = "blocked"; });
        return {text:{out:outcome}};
      }
      """)!
    _ = importing.step("start", fields: [:], notes: "")
    precondition(MiniResult.decode(importing.step("tick", fields: [:], notes: "")!)?.shown(out)["out"] == "blocked")
    print("mini_javascript_has_no_browser_file_clipboard_or_engine_apis passed")

    let notes = MiniJavaScript("""
      function step(event, fields, notes) {
        return {text:{out:notes}, notes:fields.item, after:250};
      }
      """)!
    let result = MiniResult.decode(notes.step("start", fields: ["item": "cord"], notes: "hat")!)!
    precondition(result.notes == "cord" && result.shown(out)["out"] == "hat" && result.after == 250)
    // Saved ticks and values come back; numbers are shown as they are; what the page does not have is passed over.
    let back = MiniResult.decode(Data(#"{"text":{"out":3,"item":"rope","none":"x"},"fields":{"packed":true,"out":"no"}}"#.utf8))!
    precondition(back.shown(out) == ["out": "3"] && back.filled(out).count == 2)
    precondition(back.filled(out)["packed"] as? Bool == true && back.filled(out)["item"] as? String == "rope")
    precondition(notes.step("start", fields: ["item": String(repeating: "é", count: 2049)], notes: "") == nil)
    precondition(MiniMarkup.parse(page("<output id=\"_mini_status\"/>")) == nil)
    precondition(MiniResult.decode(Data(#"{"after":0}"#.utf8)) == nil)
    print("mini_notes_and_timer_are_bounded passed")

    let child = Process(), toChild = Pipe(), fromChild = Pipe()
    child.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
    child.arguments = ["--mini-js"]
    child.standardInput = toChild
    child.standardOutput = fromChild
    try! child.run()
    let program = try! JSONEncoder().encode(calculator)
    let call = Data(#"{"event":"input","fields":{"bill":"50"},"notes":""}"#.utf8)
    toChild.fileHandleForWriting.write(program + Data([10]) + call + Data([10]))
    try! toChild.fileHandleForWriting.close()
    let line = fromChild.fileHandleForReading.readDataToEndOfFile()
    child.waitUntilExit()
    let base64 = try! JSONDecoder().decode(String.self, from: line)
    precondition(child.terminationStatus == 0 && MiniResult.decode(Data(base64Encoded: base64)!)?.shown(doc) == ["amount": "10.00"])
    print("mini_worker_pipe_runs_without_an_app_or_window passed")
  }
}
