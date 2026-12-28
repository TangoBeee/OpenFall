import Foundation

@main
struct MiniCheck {
  static func main() {
    if CommandLine.arguments.dropFirst() == ["--mini-js"] { MiniJavaScript.serve(); return }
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
    let html = String(decoding: doc.document, as: UTF8.self)
    precondition(!html.contains("function step") && !html.contains("<img"))
    let calc = MiniJavaScript(doc.code)!
    precondition(MiniResult.decode(calc.step("input", fields: ["bill": "25"], notes: "")!)?.text == ["amount": "5.00"])
    print("mini_calculator_uses_only_form_inputs passed")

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
    let importing = MiniJavaScript("""
      var outcome = "pending";
      function step(event) {
        if (event === "start") import("https://sealed.invalid/plugin.js").then(
          () => { outcome = "loaded"; }, () => { outcome = "blocked"; });
        return {text:{out:outcome}};
      }
      """)!
    _ = importing.step("start", fields: [:], notes: "")
    precondition(MiniResult.decode(importing.step("tick", fields: [:], notes: "")!)?.text?["out"] == "blocked")
    print("mini_javascript_has_no_browser_file_clipboard_or_engine_apis passed")

    let notes = MiniJavaScript("""
      function step(event, fields, notes) {
        return {text:{out:notes}, notes:fields.item, after:250};
      }
      """)!
    let result = MiniResult.decode(notes.step("start", fields: ["item": "cord"], notes: "hat")!)!
    precondition(result.notes == "cord" && result.text?["out"] == "hat" && result.after == 250)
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
    precondition(child.terminationStatus == 0 && MiniResult.decode(Data(base64Encoded: base64)!)?.text == ["amount": "10.00"])
    print("mini_worker_pipe_runs_without_an_app_or_window passed")
  }
}
