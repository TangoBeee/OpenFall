use super::*;
use crate::{capture::shot::{Shot,Thumb,jpeg_size}, engine::risk::Gesture};

pub(super) struct Screen {
    request: Value,
    nodes: Vec<Node>,
    scroll: Vec<bool>,
}

impl Screen {
    pub fn read(package:&str, window:i32, mut call:impl FnMut(Value)->Result<Value>) -> Result<Self> {
        let mut request = json!({"op":"tree","package":package,"window":window});
        let data = call(request.clone())?;
        request["ticket"] = json!(data["ticket"].as_u64().ok_or(BLOCK)?);
        let tree:Tree = serde_json::from_value(data).map_err(|_| BLOCK)?;
        let scroll = tree.nodes.iter().map(|n| n.scroll).collect();
        let mut nodes = convert(tree,package,window)?;
        if nodes.iter().any(|n| n.edit) {
            request["op"] = json!("values");
            let values = call(request.clone())?;
            for n in nodes.iter_mut().filter(|n| n.edit) {
                n.value = values[id(n)?].as_str().ok_or(BLOCK)?.into();
            }
        }
        Ok(Self { request,nodes,scroll })
    }

    pub fn nodes(&self) -> Vec<Node> { self.nodes.clone() }

    pub fn action(&self, index:Option<usize>, op:&Op) -> Result<Value> {
        if let Op::Key(k) = op {
            let k = k.to_ascii_lowercase();
            if matches!(k.as_str(), "back" | "home" | "recents" | "notifications") {
                return Ok(json!({"op": k}));
            }
        }
        let mut q = self.request.clone();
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
            Op::Key(k) if n.edit && n.focused && matches!(k.to_ascii_lowercase().as_str(),"enter"|"return") => "enter",
            _ => return Err(BLOCK.into()),
        });
        Ok(q)
    }

    pub fn hit(&self,(x,y):(f64,f64)) -> Option<&Node> {
        self.nodes.iter().rev().find(|n| n.rect.is_some_and(|[l,t,w,h]| x>=l && x<l+w && y>=t && y<t+h))
    }

    pub fn gesture(&self,kind:Option<Gesture>,from:(f64,f64),to:Option<(f64,f64)>) -> Result<Value> {
        let mut q = self.request.clone();
        q["x"] = json!(from.0); q["y"] = json!(from.1);
        if let Some(n) = self.hit(from) { q["id"] = json!(id(n)?); }
        q["op"] = json!(match (kind,to) {
            (Some(Gesture::Drag),Some((x,y))) => { q["tx"] = json!(x); q["ty"] = json!(y); "drag" }
            (Some(Gesture::RightClick),None) => "long",
            (None,None) => "tap",
            _ => return Err(BLOCK.into()),
        });
        Ok(q)
    }

    pub fn picture(&self,call:impl FnOnce(Value)->Result<Value>,full:bool) -> Result<Shot> {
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
        for nav in ["back","home","recents","notifications"] {
            assert_eq!(s.action(None,&Op::Key(nav.into())).unwrap()["op"],nav);
        }
        assert!(s.action(None,&Op::Key("ctrl+a".into())).is_err());
    }

    #[test]
    fn stale_and_picture() {
        let s = Screen::read("ink",7,|_| Ok(tree("Pay",false))).unwrap();
        assert!(s.action(Some(1),&Op::Click).is_err());
        let q = s.gesture(Some(Gesture::RightClick),(12.,20.),None).unwrap();
        assert_eq!((&q["ticket"],&q["id"]),(&json!(51),&json!("0.0")));
        assert!(s.picture(|_| Err(BLOCK.into()),true).is_err());
        let rgb = crate::capture::shot::Rgb {w:16,h:16,px:vec![42;768]};
        let jpeg = rgb.shot([0.,0.,16.,16.],true).unwrap().jpeg;
        let image = s.picture(|q| {
            assert_eq!(q["ticket"],51);
            Ok(json!({"rect":[0,0,16,16],"jpeg":crate::capture::shot::base64(&jpeg),"thumb":"AQIDBA=="}))
        },true).unwrap();
        assert_eq!(image.thumb.px,[1,2,3,4]);
        assert_eq!(image.jpeg,jpeg);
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
}
