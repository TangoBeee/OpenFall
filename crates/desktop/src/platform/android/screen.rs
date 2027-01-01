use super::*;
use crate::{capture::shot::{Shot,Thumb,jpeg_size}, engine::risk::Gesture};

pub(super) struct Screen {
    request: Value,
    nodes: Vec<Node>,
    scroll: Vec<bool>,
    clean: bool,
    pub left_out: crate::engine::session::Truncation,
}

impl Screen {
    pub fn read(package:&str, window:i32, mut call:impl FnMut(Value)->Result<Value>) -> Result<Self> {
        let mut request = json!({"op":"tree","package":package,"window":window});
        let data = call(request.clone())?;
        request["ticket"] = json!(data["ticket"].as_u64().ok_or(BLOCK)?);
        let tree:Tree = serde_json::from_value(data).map_err(|_| BLOCK)?;
        let left_out = crate::engine::session::Truncation { truncated:!tree.complete, above:tree.above, below:tree.below, ..Default::default() };
        let (mut nodes, scroll, clean) = convert(tree, package, window)?;
        if nodes.iter().any(|n| n.edit) {
            request["op"] = json!("values");
            let values = call(request.clone())?;
            for n in nodes.iter_mut().filter(|n| n.edit) {
                n.value = values[id(n)?].as_str().ok_or(BLOCK)?.into();
            }
        }
        Ok(Self { request, nodes, scroll, clean, left_out })
    }

    /// All of the page, what is out of view included, and whether that is surely all of it. What fields
    /// hold is known only of those in view.
    pub fn whole(&self, call:impl FnOnce(Value)->Result<Value>) -> Result<(Vec<Node>,bool)> {
        let (package, window) = (self.request["package"].as_str().ok_or(BLOCK)?, self.request["window"].as_i64().ok_or(BLOCK)? as i32);
        let tree:Tree = serde_json::from_value(call(json!({"op":"every","package":package,"window":window}))?).map_err(|_| BLOCK)?;
        let complete = tree.complete;
        let mut nodes = convert(tree, package, window)?.0;
        for n in nodes.iter_mut().filter(|n| n.edit) {
            if let Some(seen) = self.nodes.iter().find(|s| s.edit && s.key == n.key && s.name == n.name && s.role == n.role && s.rect == n.rect) {
                n.value.clone_from(&seen.value);
            }
        }
        Ok((nodes, complete))
    }

    /// Scroll that thing into view: it is still there, under the same name.
    pub fn bring(&self, n:&Node, call:impl FnOnce(Value)->Result<Value>) -> Result<bool> {
        let q = json!({"op":"bring","package":self.request["package"],"window":self.request["window"],"id":id(n)?,"name":n.name});
        Ok(call(q)?.as_bool() == Some(true))
    }

    /// Nothing in it that may not be in a picture.
    #[cfg(target_os = "android")]
    pub fn clean(&self) -> bool { self.clean }

    pub fn nodes(&self) -> Vec<Node> { self.nodes.clone() }

    pub fn action(&self, index:Option<usize>, op:&Op) -> Result<Value> {
        let mut q = self.request.clone();
        if let Op::Key(k) = op {
            let k = k.to_ascii_lowercase();
            if system_key(&k).is_some() || touch_key(&k) {
                q["op"] = json!(k);
                return Ok(q);
            }
        }
        let i = match index {
            Some(i) => i,
            None if matches!(op,Op::Scroll(_)) => self.scroll.iter().rposition(|s| *s).ok_or(BLOCK)?,
            None if matches!(op,Op::Type(_) | Op::Key(_)) => self.nodes.iter().position(|n| n.focused && n.edit).ok_or(BLOCK)?,
            _ => return Err(BLOCK.into()),
        };
        let n = self.nodes.get(i).filter(|n| n.enabled).ok_or(BLOCK)?;
        q["id"] = json!(id(n)?);
        q["op"] = json!(match op {
            Op::Click => "click",
            Op::Focus => "focus",
            Op::Scroll(d) if *d != 0 => { q["down"] = json!(*d > 0); "scroll" }
            Op::Fill(t) | Op::Type(t) if n.edit => {
                q["text"] = json!(t);
                if matches!(op,Op::Fill(_)) { "fill" } else { "type" }
            }
            Op::Key(k) if n.edit && n.focused && matches!(k.to_ascii_lowercase().as_str(),"enter"|"return"|"search") => "enter",
            Op::Key(k) if n.edit && n.focused && matches!(k.to_ascii_lowercase().as_str(),"tab"|"next") => "next",
            Op::Key(k) if n.edit && n.focused && matches!(k.to_ascii_lowercase().as_str(),"backspace"|"delete") => "delete",
            Op::Key(k) if n.edit && n.focused => match clipboard_key(k) {
                Some('a') => "selectall",
                Some('c') => "copy",
                _ => return Err(BLOCK.into()),
            },
            _ => return Err(BLOCK.into()),
        });
        Ok(q)
    }

    pub fn perform(&self,index:Option<usize>,op:&Op,mut call:impl FnMut(Value)->Result<Value>) -> Result<()> {
        // Each click scans again. Only the original, unspent ticket can authorize it.
        match call(self.action(index,op)?) {
            Err(e) if e == STALE && matches!(op,Op::Click) => call(self.action(index,op)?).map(drop),
            result => result.map(drop),
        }
    }

    pub fn hit(&self,(x,y):(f64,f64)) -> Option<&Node> {
        self.nodes.iter().rev().find(|n| n.rect.is_some_and(|[l,t,w,h]| x>=l && x<l+w && y>=t && y<t+h))
    }

    pub fn gesture(&self,kind:Option<Gesture>,from:(f64,f64),to:Option<(f64,f64)>) -> Result<Value> {
        if !self.clean { return Err(BLOCK.into()); }
        let mut q = self.request.clone();
        q["x"] = json!(from.0); q["y"] = json!(from.1);
        if let Some(n) = self.hit(from) { q["id"] = json!(id(n)?); }
        q["op"] = json!(match (kind,to) {
            (Some(Gesture::Drag),Some((x,y))) => { q["tx"] = json!(x); q["ty"] = json!(y); "drag" }
            (Some(Gesture::RightClick),None) => "long",
            (Some(Gesture::DoubleClick),None) => "doubletap",
            (None,None) => "tap",
            _ => return Err(BLOCK.into()),
        });
        Ok(q)
    }

    pub fn picture(&self,call:impl FnOnce(Value)->Result<Value>,full:bool) -> Result<Shot> {
        if !self.clean { return Err(BLOCK.into()); }
        let mut q = self.request.clone();
        q["op"] = json!("picture");
        let data = call(q)?;
        let jpeg = decode(&data["jpeg"])?;
        let size = jpeg_size(&jpeg).ok_or(BLOCK)?;
        let rect = serde_json::from_value(data["rect"].clone()).map_err(|_| BLOCK)?;
        let thumb = Thumb { w:(size.0 as usize/8).max(1),h:(size.1 as usize/8).max(1),px:decode(&data["thumb"])? };
        if thumb.w*thumb.h != thumb.px.len() { return Err(BLOCK.into()); }
        Ok(Shot { jpeg:if full {jpeg} else {vec![]},size,rect,thumb,taken:Some(std::time::Instant::now()),whole:None })
    }

    #[cfg(any(test, target_os = "android"))]
    pub fn picture_rgb(&self, call: impl FnOnce(Value) -> Result<Value>) -> Result<(crate::capture::shot::Rgb, [f64; 4])> {
        let shot = self.picture(call, true)?;
        let rgb = crate::capture::shot::Rgb::from_jpeg(&shot.jpeg).ok_or(BLOCK)?;
        Ok((rgb, shot.rect))
    }
}

pub(super) fn clipboard_key(k:&str) -> Option<char> {
    use crate::platform::keys::{parse, Key};
    let chord = parse(k).ok()?;
    if !chord.mods.shift && !chord.mods.alt && (chord.mods.cmd || chord.mods.ctrl) {
        if let Key::Char(c @ ('a' | 'c' | 'v')) = chord.key { return Some(c); }
    }
    None
}

fn id(n:&Node) -> Result<&str> { n.key.split_once('/').map(|p| p.1).ok_or_else(|| BLOCK.into()) }

fn decode(value:&Value) -> Result<Vec<u8>> {
    let (mut out,mut acc,mut bits) = (vec![],0u32,0);
    for c in value.as_str().ok_or(BLOCK)?.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c-b'A', b'a'..=b'z' => c-b'a'+26, b'0'..=b'9' => c-b'0'+52,
            b'+' => 62, b'/' => 63, _ => return Err(BLOCK.into()),
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::session::{Desktop,Session,Step};
    use std::{cell::Cell,rc::Rc};

    fn tree(name:&str,edit:bool) -> Value {
        json!({"package":"ink","window":7,"public":true,"ticket":51,"nodes":[{
            "id":"0.0","name":name,"role":if edit {"textfield"} else {"button"},"value":"",
            "focused":edit,"selected":false,"enabled":true,"edit":edit,"sensitive":false,
            "click":true,"bounds":[0,0,100,50]}]})
    }

    #[test]
    fn stale_click_rescans_once_with_original_ticket() {
        for (error, recover, count) in [
            ("The Android window or control changed. Observe again.",true,2),
            ("The Android window or control changed. Observe again.",false,2),
            (LOST,false,1), (BLOCK,false,1), ("Android could not do that.",false,1),
        ] {
            let s = Screen::read("ink",7,|_| Ok(tree("Apply",false))).unwrap();
            let mut calls = 0;
            let result = s.perform(Some(0),&Op::Click,|q| {
                assert_eq!(q,json!({"op":"click","package":"ink","window":7,"ticket":51,"id":"0.0"}));
                calls += 1;
                if recover && calls == 2 { Ok(Value::Null) } else { Err(error.into()) }
            });
            assert_eq!(calls,count);
            assert_eq!(result.is_ok(),recover);
        }
    }

    #[test]
    fn whole_page_is_told_apart_from_what_is_in_view() {
        let mut v = tree("Topic",true);
        (v["above"],v["below"]) = (json!(2),json!(30));
        let s = Screen::read("ink",7,|q| Ok(if q["op"]=="tree" { v.clone() } else { json!({"0.0":"hats"}) })).unwrap();
        assert_eq!((s.left_out.above,s.left_out.below,s.left_out.truncated),(2,30,false));
        let mut all = tree("Topic",true);
        let mut far = tree("Straw hat",false)["nodes"][0].clone();
        (far["id"],far["bounds"]) = (json!("0.9"),json!([0,4000,100,4050]));
        all["nodes"].as_array_mut().unwrap().push(far);
        for complete in [true,false] {
            all["complete"] = json!(complete);
            let (nodes,surely) = s.whole(|q| { assert_eq!((&q["op"],&q["window"]),(&json!("every"),&json!(7))); Ok(all.clone()) }).unwrap();
            assert_eq!((nodes[0].value.as_str(),nodes[1].name.as_str(),surely),("hats","Straw hat",complete));
            assert!(s.bring(&nodes[1],|q| { assert_eq!((&q["id"],&q["name"]),(&json!("0.9"),&json!("Straw hat"))); Ok(json!(true)) }).unwrap());
        }
    }

    #[test]
    fn recycled_field_does_not_inherit_the_previous_answer() {
        let s = Screen::read("ink",7,|q| Ok(if q["op"] == "tree" { tree("Topic",true) } else { json!({"0.0":"hats"}) })).unwrap();
        let (nodes,_) = s.whole(|_| Ok(tree("City",true))).unwrap();
        assert!(nodes[0].value.is_empty());
    }

    #[test]
    fn stale_text_is_never_replayed() {
        let s = Screen::read("ink",7,|q| Ok(if q["op"] == "tree" { tree("Topic",true) } else { json!({"0.0":""}) })).unwrap();
        let mut calls = 0;
        assert!(s.perform(Some(0),&Op::Type("Sky".into()),|_| {
            calls += 1;
            Err(STALE.into())
        }).is_err());
        assert_eq!(calls,1);
    }

    #[test]
    fn blocked_before_values() {
        for label in ["Card number","Enter PIN","Security code","Password","CVV","Verification code"] {
            assert!(Screen::read("ink",7,|q| {
                assert_eq!(q["op"],"tree");
                Ok(tree(label,true))
            }).is_err());
        }
        for res_id in ["app:id/creditCardNumber","app:id/pinCode","app:id/securityCode"] {
            let mut v = tree("Input",true);
            v["nodes"][0]["label"] = json!(res_id);
            assert!(Screen::read("ink",7,|q| {
                assert_eq!(q["op"],"tree");
                Ok(v.clone())
            }).is_err());
        }
        for msg in ["Android protects this secure window. Access blocked.","Android could not verify window protection. Access blocked."] {
            assert!(Screen::read("ink",7,|_| Err(msg.into())).err().unwrap().contains("blocked"));
        }
        let s = Screen::read("ink",7,|q| Ok(if q["op"]=="tree" {tree("Topic",true)} else {json!({"0.0":"Sky"})})).unwrap();
        assert_eq!(s.nodes()[0].value,"Sky");
        assert_eq!(s.action(None,&Op::Type("!".into())).unwrap()["id"],"0.0");
        assert_eq!(s.action(None,&Op::Key("Enter".into())).unwrap()["op"],"enter");
        assert_eq!(s.action(None,&Op::Key("search".into())).unwrap()["op"],"enter");
        assert_eq!(s.action(None,&Op::Key("next".into())).unwrap()["op"],"next");
        assert_eq!(s.action(None,&Op::Key("backspace".into())).unwrap()["op"],"delete");
        for nav in ["back","home","recents","notifications","quicksettings","splitscreen","camera","files","event","swiperight","pinchin"] {
            let request = s.action(None,&Op::Key(nav.into())).unwrap();
            assert_eq!(request["op"],nav);
            assert_eq!(request["ticket"],tree("Topic",true)["ticket"]);
            assert_eq!(request["window"],7);
        }
        assert_eq!(s.action(None,&Op::Key("ctrl+a".into())).unwrap()["op"],"selectall");
        assert_eq!(s.action(None,&Op::Key("cmd+c".into())).unwrap()["op"],"copy");
        assert!(s.action(None,&Op::Key("ctrl+shift+c".into())).is_err());
        assert_eq!(clipboard_key("ctrl+v"),Some('v'));
    }

    #[test]
    fn number_fields_and_page_around_hidden() {
        // Normal number fields are allowed; card/bank/code/PIN and unlabelled edit fields are hidden.
        for ok in ["Quantity", "Date", "Height", "Verify sum"] {
            let s = Screen::read("ink", 7, |q| {
                Ok(if q["op"] == "tree" { tree(ok, true) } else { json!({"0.0": "12"}) })
            }).unwrap();
            assert_eq!(s.nodes()[0].name, ok);
            assert_eq!(s.nodes()[0].value, "12");
        }
        for bad in ["IBAN", "Routing number", "Bank account", "Sort code", "SMS code", "Card expiry", ""] {
            assert!(Screen::read("ink", 7, |q| {
                assert_eq!(q["op"], "tree", "values must not be read for {bad}");
                Ok(tree(bad, true))
            }).is_err(), "{bad} must be hidden");
        }
        // A page with one hidden field is still read and used around it, with picture refused.
        let mixed = json!({"package":"ink","window":7,"public":true,"ticket":51,"nodes":[
            {"id":"0.0","name":"Quantity","role":"textfield","value":"","focused":false,"selected":false,"enabled":true,"edit":true,"sensitive":false,"click":true,"bounds":[0,0,100,40]},
            {"id":"0.1","name":"Card number","role":"textfield","value":"","focused":false,"selected":false,"enabled":true,"edit":true,"sensitive":false,"click":true,"bounds":[0,50,100,90]},
            {"id":"0.2","name":"Public","role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,100,100,140]}
        ]});
        let s = Screen::read("ink", 7, |q| {
            Ok(if q["op"] == "tree" { mixed.clone() } else { json!({"0.0": "3"}) })
        }).unwrap();
        let names: Vec<_> = s.nodes().into_iter().map(|n| n.name).collect();
        assert_eq!(names, vec!["Quantity", "Public"]);
        assert_eq!(s.action(Some(0), &Op::Fill("5".into())).unwrap()["id"], "0.0");
        assert_eq!(s.action(Some(1), &Op::Click).unwrap()["id"], "0.2");
        assert!(s.picture(|_| panic!("picture must be refused when a hidden field is present"), true).is_err());
    }

    #[test]
    fn stale_and_picture() {
        let s = Screen::read("ink",7,|_| Ok(tree("Pay",false))).unwrap();
        assert!(s.action(Some(1),&Op::Click).is_err());
        let q = s.gesture(Some(Gesture::RightClick),(12.,20.),None).unwrap();
        assert_eq!((&q["ticket"],&q["id"],&q["op"]),(&json!(51),&json!("0.0"),&json!("long")));
        let d = s.gesture(Some(Gesture::DoubleClick),(12.,20.),None).unwrap();
        assert_eq!((&d["ticket"],&d["id"],&d["op"]),(&json!(51),&json!("0.0"),&json!("doubletap")));
        assert!(s.picture(|_| Err(BLOCK.into()),true).is_err());
        let rgb = crate::capture::shot::Rgb {w:16,h:16,px:vec![42;768]};
        let jpeg = rgb.shot([0.,0.,16.,16.],true).unwrap().jpeg;
        let image = s.picture(|q| {
            assert_eq!(q["ticket"],51);
            Ok(json!({"rect":[0,0,16,16],"jpeg":crate::capture::shot::base64(&jpeg),"thumb":"AQIDBA=="}))
        },true).unwrap();
        assert_eq!(image.thumb.px,[1,2,3,4]);
        assert_eq!(image.jpeg,jpeg);
        let (decoded, rect) = s.picture_rgb(|q| {
            assert_eq!(q["ticket"],51);
            Ok(json!({"rect":[0,0,16,16],"jpeg":crate::capture::shot::base64(&jpeg),"thumb":"AQIDBA=="}))
        }).unwrap();
        assert_eq!((decoded.w, decoded.h, rect), (16, 16, [0., 0., 16., 16.]));
        assert_eq!(decoded.px.len(), 16 * 16 * 3);
    }

    #[derive(Default)]
    struct Phone {
        app:String, name:String, screen:Option<Screen>, sent:Rc<Cell<usize>>,
    }
    impl Desktop for Phone {
        fn app(&self) -> String { self.app.clone() }
        fn attach(&mut self,_:Option<&str>) -> Result<()> { Ok(()) }
        fn resolve(&self,name:&str) -> Result<String> { Ok(name.into()) }
        fn open(&mut self,name:&str) -> Result<()> { self.app = name.into(); Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            let s = Screen::read("ink",7,|_| {
                let mut v = tree(&self.name,false);
                let mut status = v["nodes"][0].clone();
                status["id"] = json!("0.1");
                status["role"] = json!("text");
                status["click"] = json!(false);
                status["name"] = json!(format!("Stars {}",self.sent.get()));
                status["bounds"] = json!([0,60,100,90]);
                v["nodes"].as_array_mut().unwrap().push(status);
                Ok(v)
            })?;
            let n = s.nodes();
            self.screen = Some(s);
            Ok(n)
        }
        fn perform(&mut self,i:Option<usize>,op:&Op) -> Result<()> {
            let q = self.screen.take().ok_or(BLOCK)?.action(i,op)?;
            assert_eq!(q["op"],"click");
            self.sent.set(self.sent.get()+1);
            Ok(())
        }
    }

    #[derive(Default)]
    struct Stop { stopped:Cell<bool>,asks:Cell<usize> }
    impl Gate for Stop {
        fn check(&self) -> Result<()> { if self.stopped.get() { Err("Stopped".into()) } else { Ok(()) } }
        fn ask(&self,_:&str,_:&str) -> Result<()> { self.asks.set(self.asks.get()+1); Err("Denied".into()) }
    }
    fn start(name:&str,gate:&Stop) -> (Session,Rc<Cell<usize>>) {
        let desk = Phone {app:"Ink".into(),name:name.into(),..Default::default()};
        let sent = desk.sent.clone();
        let mut s = Session::new(Box::new(desk),true);
        s.observe(None,gate).unwrap();
        (s,sent)
    }
    const TAP:Step = Step::Click {id:1,expect:None};

    #[test]
    fn invisible_formatting_cannot_hide_consent() {
        for name in ["S\u{200b}end","D\u{2060}elete","P\u{ad}ay","B\u{feff}uy","C\u{200e}all","S\u{34f}end","P\u{61c}ay","B\u{e0100}uy"] {
            let gate = Stop::default();
            let (mut s,sent) = start(name,&gate);
            let _ = s.run(&TAP,&gate);
            assert_eq!((gate.asks.get(),sent.get()),(1,0),"{name:?}");
        }
    }

    #[test]
    fn send_and_stop() {
        let gate = Stop::default();
        let (mut s,sent) = start("Send",&gate);
        assert!(s.run(&TAP,&gate).is_err());
        assert_eq!((gate.asks.get(),sent.get()),(1,0));
        let (mut s,sent) = start("Star",&gate);
        s.run(&TAP,&gate).unwrap();
        gate.stopped.set(true);
        assert!(s.run(&TAP,&gate).is_err());
        assert_eq!(sent.get(),1);
    }

    #[test]
    fn ten_steps_three_apps() {
        let gate = Stop::default();
        let (mut s,sent) = start("Star",&gate);
        for step in 0..10 {
            let next = match step {
                3 => Step::Open {app:"Pebble".into()},
                6 => Step::Open {app:"Fern".into()},
                _ => TAP,
            };
            let proof = s.run(&next,&gate).unwrap();
            assert_eq!(proof["verified"],true,"step {step}: {proof}");
        }
        assert_eq!((s.app_name(),sent.get()),("Fern".into(),8));
    }

    #[test]
    fn agent_loop_batches_steps_across_apps() {
        struct Script { replies: Vec<&'static str>, calls: usize }
        impl crate::providers::Model for Script {
            fn label(&self) -> String { "mock".into() }
            fn turn(&mut self, _: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
                let r = self.replies[self.calls];
                self.calls += 1;
                on_text(r);
                Ok(r.into())
            }
        }
        struct BatchPhone { app: String, topic: String, stars: Rc<Cell<usize>>, screen: Option<Screen> }
        impl Desktop for BatchPhone {
            fn app(&self) -> String { self.app.clone() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
            fn open(&mut self, name: &str) -> Result<()> { self.app = name.into(); self.topic.clear(); Ok(()) }
            fn read(&mut self) -> Result<Vec<Node>> {
                let pkg = self.app.to_lowercase();
                let s = Screen::read(&pkg, 7, |q| {
                    if q["op"] == "values" { return Ok(json!({"0.0": self.topic})); }
                    Ok(json!({"package":pkg,"window":7,"public":true,"ticket":51,"nodes":[
                        {"id":"0.0","name":"Topic","role":"textfield","value":"","focused":true,"selected":false,"enabled":true,"edit":true,"sensitive":false,"click":true,"bounds":[0,0,100,40]},
                        {"id":"0.1","name":"Save","role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,50,100,90]},
                        {"id":"0.2","name":format!("{} {} {}",self.app,self.topic,self.stars.get()),"role":"text","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":false,"bounds":[0,100,100,130]}
                    ]}))
                })?;
                let n = s.nodes();
                self.screen = Some(s);
                Ok(n)
            }
            fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
                let q = self.screen.take().ok_or(BLOCK)?.action(i, op)?;
                match q["op"].as_str() {
                    Some("fill") => self.topic = q["text"].as_str().unwrap().into(),
                    Some("click") => self.stars.set(self.stars.get() + 1),
                    _ => return Err(BLOCK.into()),
                }
                Ok(())
            }
        }
        let gate = Stop::default();
        let stars = Rc::new(Cell::new(0));
        let desk = BatchPhone { app: "Ink".into(), topic: String::new(), stars: stars.clone(), screen: None };
        let mut s = Session::new(Box::new(desk), true);
        let mut model = Script {
            replies: vec![
                "fill 1 \"One\"\nclick 2\nopen \"Pebble\"\n",
                "fill 1 \"Two\"\nclick 2\nopen \"Fern\"\n",
                "fill 1 \"Three\"\nclick 2\nfill 1 \"Four\"\nclick 2\n",
                "done \"Saved across three apps\"",
            ],
            calls: 0,
        };
        let out = crate::agent::run(&mut s, &gate, "save notes across Ink, Pebble and Fern", &mut model).unwrap();
        assert!(out.ok, "{}", out.message);
        assert_eq!((s.app_name(), stars.get(), model.calls), ("Fern".into(), 4, 4));
    }

    #[test]
    fn engine_two_page_flow() {
        struct Script { history: Vec<String>, calls: usize }
        impl crate::providers::Model for Script {
            fn label(&self) -> String { "mock".into() }
            fn turn(&mut self, prompt: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
                self.history.push(prompt.into());
                let find = |name: &str| -> Option<String> {
                    let needle = format!("\"{name}\"");
                    for msg in self.history.iter().rev() {
                        for line in msg.lines() {
                            if line.starts_with("Removed:") { continue; }
                            let items: Vec<&str> = if let Some(rest) = line.strip_prefix("Added: ").or_else(|| line.strip_prefix("Changed: ")) {
                                rest.split(" | ").collect()
                            } else {
                                vec![line]
                            };
                            for item in items {
                                if let Some(rest) = item.strip_prefix('#') {
                                    let mut parts = rest.splitn(3, ' ');
                                    let id = parts.next()?;
                                    let _role = parts.next()?;
                                    let tail = parts.next()?;
                                    if tail.starts_with(&needle) { return Some(id.into()); }
                                }
                            }
                        }
                        if msg.contains("Elements now (") || msg.contains("Elements now:") || msg.contains("Elements (") {
                            return None;
                        }
                    }
                    None
                };
                let latest = self.history.last().unwrap();
                let s = self.calls;
                self.calls += 1;
                let r = match s {
                    0 => format!("fill {} \"Sky\"", find("Topic").expect(&format!("step 0 Topic in:\n{latest}"))),
                    1 => format!("fill {} \"4\"", find("Quantity").expect(&format!("step 1 Quantity in:\n{latest}"))),
                    2 => format!("click {}", find("Star").expect(&format!("step 2 Star in:\n{latest}"))),
                    3 => format!("click {}", find("More").expect(&format!("step 3 More in:\n{latest}"))),
                    4 => format!("fill {} \"Blue\"", find("Note").expect(&format!("step 4 Note in:\n{latest}"))),
                    5 => format!("click {}", find("Urgent").expect(&format!("step 5 Urgent in:\n{latest}"))),
                    6 => format!("click {}", find("Apply").expect(&format!("step 6 Apply in:\n{latest}"))),
                    7 => format!("click {}", find("Back").expect(&format!("step 7 Back in:\n{latest}"))),
                    8 => format!("fill {} \"Sky 2\"", find("Topic").expect(&format!("step 8 Topic in:\n{latest}"))),
                    9 => format!("click {}", find("Send").expect(&format!("step 9 Send in:\n{latest}"))),
                    _ => "done \"Stopped\"".into(),
                };
                on_text(&r);
                Ok(r)
            }
        }
        struct TwoPage {
            page: usize,
            topic: String,
            qty: String,
            star: bool,
            note: String,
            urgent: bool,
            applied: bool,
            sends: Rc<Cell<usize>>,
            screen: Option<Screen>,
        }
        impl Desktop for TwoPage {
            fn app(&self) -> String { "Pebble Fixture".into() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn instance(&self) -> Result<Option<crate::platform::Identity>> {
                Ok(Some(crate::platform::Identity::new(0, 0, "org.openfall.fixture".into(), (10 + self.page).to_string())))
            }
            fn rebind(&mut self) -> Result<()> { self.screen = None; Ok(()) }
            fn read(&mut self) -> Result<Vec<Node>> {
                let win = (10 + self.page) as i32;
                let s = Screen::read("org.openfall.fixture", win, |q| {
                    if q["op"] == "values" {
                        return Ok(if self.page == 0 {
                            json!({"0.1": self.topic, "0.2": self.qty})
                        } else {
                            json!({"0.1": self.note})
                        });
                    }
                    let nodes = if self.page == 0 {
                        json!([
                            {"id":"0.0","name":format!("Sent {}", self.sends.get()),"role":"text","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":false,"bounds":[0,0,200,30]},
                            {"id":"0.1","name":"Topic","role":"textfield","value":"","focused":false,"selected":false,"enabled":true,"edit":true,"sensitive":false,"click":true,"bounds":[0,40,200,80]},
                            {"id":"0.2","name":"Quantity","role":"textfield","value":"","focused":false,"selected":false,"enabled":true,"edit":true,"sensitive":false,"click":true,"bounds":[0,90,200,130]},
                            {"id":"0.3","name":"Star","role":"switch","value":if self.star {"on"} else {"off"},"focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,140,200,180]},
                            {"id":"0.4","name":"More","role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,190,200,230]},
                            {"id":"0.5","name":if self.sends.get() == 0 {"Send".into()} else {format!("Count {}", self.sends.get())},"role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,240,200,280]}
                        ])
                    } else {
                        json!([
                            {"id":"0.0","name":"Details page","role":"text","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":false,"bounds":[0,0,200,30]},
                            {"id":"0.1","name":"Note","role":"textfield","value":"","focused":false,"selected":false,"enabled":true,"edit":true,"sensitive":false,"click":true,"bounds":[0,40,200,80]},
                            {"id":"0.2","name":"Urgent","role":"switch","value":if self.urgent {"on"} else {"off"},"focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,90,200,130]},
                            {"id":"0.3","name":if self.applied {"Applied"} else {"Apply"},"role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,140,200,180]},
                            {"id":"0.4","name":"Back","role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,190,200,230]}
                        ])
                    };
                    Ok(json!({"package":"org.openfall.fixture","window":win,"public":true,"ticket":51,"nodes":nodes}))
                })?;
                let n = s.nodes();
                self.screen = Some(s);
                Ok(n)
            }
            fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
                let q = self.screen.take().ok_or(BLOCK)?.action(i, op)?;
                match (self.page, q["op"].as_str(), q["id"].as_str()) {
                    (0, Some("fill"), Some("0.1")) => self.topic = q["text"].as_str().unwrap().into(),
                    (0, Some("fill"), Some("0.2")) => self.qty = q["text"].as_str().unwrap().into(),
                    (0, Some("click"), Some("0.3")) => self.star = !self.star,
                    (0, Some("click"), Some("0.4")) => self.page = 1,
                    (0, Some("click"), Some("0.5")) => self.sends.set(self.sends.get() + 1),
                    (1, Some("fill"), Some("0.1")) => self.note = q["text"].as_str().unwrap().into(),
                    (1, Some("click"), Some("0.2")) => self.urgent = !self.urgent,
                    (1, Some("click"), Some("0.3")) => self.applied = true,
                    (1, Some("click"), Some("0.4")) => self.page = 0,
                    _ => return Err(BLOCK.into()),
                }
                Ok(())
            }
        }
        let gate = Stop::default();
        let sends = Rc::new(Cell::new(0));
        let desk = TwoPage { page: 0, topic: String::new(), qty: String::new(), star: false, note: String::new(), urgent: false, applied: false, sends: sends.clone(), screen: None };
        let req1 = "Fill the form, update the details page, and send, ask me first";
        let mut s = Session::new(Box::new(desk), true);
        s.user_request = req1.into();
        let mut model = Script { history: vec![], calls: 0 };
        let out = crate::agent::run(&mut s, &gate, req1, &mut model);
        assert!(out.is_err(), "Send should be denied");
        assert_eq!(gate.asks.get(), 1);
        assert_eq!(sends.get(), 0);
        assert!(model.calls >= 10, "calls={}", model.calls);

        // Run 2: click Send and allow -> count becomes 1.
        #[derive(Default)]
        struct Allow { asks: Cell<usize> }
        impl Gate for Allow {
            fn check(&self) -> Result<()> { Ok(()) }
            fn ask(&self, _: &str, _: &str) -> Result<()> { self.asks.set(self.asks.get() + 1); Ok(()) }
        }
        let allow = Allow::default();
        let desk2 = TwoPage { page: 0, topic: "Sky 2".into(), qty: "4".into(), star: true, note: "Blue".into(), urgent: true, applied: true, sends: sends.clone(), screen: None };
        let req2 = "Send the form, ask me first";
        let mut s2 = Session::new(Box::new(desk2), true);
        s2.user_request = req2.into();
        let mut model2 = Script { history: vec![], calls: 9 };
        let out2 = crate::agent::run(&mut s2, &allow, req2, &mut model2).unwrap();
        assert!(out2.ok, "{}", out2.message);
        assert_eq!(allow.asks.get(), 1);
        assert_eq!(sends.get(), 1);
    }

    #[test]
    fn stale_action_and_window_move_clear_fresh() {
        let gate = Stop::default();
        let clicks2 = Rc::new(Cell::new(0));
        let win_cell = Rc::new(Cell::new(7i32));
        let fail_cell = Rc::new(Cell::new(false));
        struct SharedPhone {
            win: Rc<Cell<i32>>,
            fail_once: Rc<Cell<bool>>,
            clicks: Rc<Cell<usize>>,
            screen: Option<Screen>,
        }
        impl Desktop for SharedPhone {
            fn app(&self) -> String { "Ink".into() }
            fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
            fn resolve(&self, name: &str) -> Result<String> { Ok(name.into()) }
            fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
            fn instance(&self) -> Result<Option<crate::platform::Identity>> {
                Ok(Some(crate::platform::Identity::new(0, 0, "ink".into(), self.win.get().to_string())))
            }
            fn rebind(&mut self) -> Result<()> { self.screen = None; Ok(()) }
            fn read(&mut self) -> Result<Vec<Node>> {
                let win = self.win.get();
                let label = if win == 7 { "Star" } else { "Apply" };
                let s = Screen::read("ink", win, |_| {
                    Ok(json!({"package":"ink","window":win,"public":true,"ticket":51,"nodes":[
                        {"id":"0.0","name":label,"role":"button","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":true,"bounds":[0,0,100,40]},
                        {"id":"0.1","name":format!("Count {}", self.clicks.get()),"role":"text","value":"","focused":false,"selected":false,"enabled":true,"edit":false,"sensitive":false,"click":false,"bounds":[0,50,100,80]}
                    ]}))
                })?;
                let n = s.nodes();
                self.screen = Some(s);
                Ok(n)
            }
            fn perform(&mut self, i: Option<usize>, op: &Op) -> Result<()> {
                let _q = self.screen.take().ok_or(BLOCK)?.action(i, op)?;
                if self.fail_once.replace(false) {
                    return Err("The Android window or control changed. Observe again.".into());
                }
                self.clicks.set(self.clicks.get() + 1);
                Ok(())
            }
        }
        // Case 1: perform consumes self.screen and fails with stale within 60ms of prior step.
        // catch_up must re-read so the next step gets a fresh screen instead of failing with BLOCK.
        let desk = SharedPhone { win: win_cell.clone(), fail_once: fail_cell.clone(), clicks: clicks2.clone(), screen: None };
        let mut s = Session::new(Box::new(desk), true);
        s.observe(None, &gate).unwrap();
        s.run(&TAP, &gate).unwrap();
        fail_cell.set(true);
        assert!(s.run(&TAP, &gate).is_err());
        s.catch_up(false, &gate).unwrap();
        s.run(&TAP, &gate).unwrap();
        assert_eq!(clicks2.get(), 2);

        // Case 2: window moves within 60ms of prior step -> sync_instance clears nodes ->
        // catch_up must re-read the new window so listed() has "Apply" (not empty).
        win_cell.set(8);
        let err = s.run(&TAP, &gate).unwrap_err();
        assert!(err.contains("is no longer on screen"), "{err}");
        s.catch_up(false, &gate).unwrap();
        let rows = s.listed(20).join("\n");
        assert!(rows.contains("\"Apply\""), "expected Apply after catch_up, got: {rows:?}");
    }
}
