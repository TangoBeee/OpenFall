#[cfg(feature = "realtime")]
use super::*;

#[test]
fn dictate_accepts_no_arguments() {
    assert!(crate::cli::dictate::dictate_command(&["dictate".into()]).unwrap());
    assert!(crate::cli::dictate::dictate_command(&["dictate".into(), "extra".into()]).is_err());
    assert!(!crate::cli::dictate::dictate_command(&["live".into()]).unwrap());
}

#[cfg(feature = "realtime")]
#[test]
fn tool_schemas_and_voice_lines_cover_desktop_steps() {
    let mcp = crate::mcp::tools(false);
    let live = crate::voice::realtime::tools();
    let a = &mcp["tools"][1]["inputSchema"]["properties"];
    let b = &live[0]["parameters"]["properties"];
    assert_eq!(a["mode"], b["mode"]);
    let ops = |v: &Value| v["steps"]["items"]["properties"]["op"]["enum"].as_array().unwrap().clone();
    assert_eq!(ops(a), ops(b));
    for op in ["numbers","select_number","point","zoom","zoom_at","hold","release",
        "double_click","right_click","hover","drag","click_at","double_click_at","right_click_at","hover_at","drag_at","sketch","copytype","cell","menu","run","web"] {
        assert!(ops(a).contains(&json!(op)));
        let args = json!({"op":op,"id":1,"to":2,"x":1,"y":2,"w":3,"h":4,"to_x":5,"to_y":6,"label":"test","text":"=D7/4","cell":"D8","shapes":"line 0 0 90 50; dot 5 5"});
        let line = crate::voice::realtime::to_line(op, &args.to_string()).unwrap();
        assert_eq!(crate::engine::lines::parse(&line).unwrap().unwrap().step(&|_,_| unreachable!()).unwrap(),
            Step::from_json(&args).unwrap(), "{op}");
    }
    assert_eq!(crate::voice::realtime::lines_for("act", r#"{"mode":"dry-run","steps":[{"op":"hold","key":"shift"}]}"#),
        ["mode dry-run", "hold key shift"]);
}

#[cfg(feature = "realtime")]
#[test]
fn browser_tools_require_safe_navigation_and_review() {
    let tools = crate::mcp::tools(false);
    for name in ["browser_observe", "browser_act"] {
        assert!(tools["tools"].as_array().unwrap().iter().any(|t| t["name"] == name));
    }
    let mut s = notes();
    let deny = Ask::new(false);
    let call = crate::mcp::call;
    let url = json!({"url":"https://example.com/"});
    assert!(call(&mut s, "browser_observe", &url, &deny).is_err());
    s.demo = false;
    assert!(call(&mut s, "browser_observe", &json!({"url":"file:///tmp/example"}), &deny).is_err());
    assert!(call(&mut s, "browser_act", &json!({"op":"click","id":"1"}), &deny).is_err());
    assert!(deny.1.borrow().is_empty());
    assert!(call(&mut s, "browser_observe", &url, &deny).is_err());
    assert_eq!(deny.1.borrow().len(), 1);
    assert!(s.browser.is_none());
}
