use super::*;
use crate::agent::parts::{Division,Plan};
use crate::ui::tasks::{Tasks,TaskCmd,Confirm};
use std::time::{Instant,Duration};

fn plan(line:&str) -> Plan {
    let mut d = Division::default();
    d.allowed = true;
    d.prepare(line);
    if d.ready.is_none() {
        let answer:String = d.candidates.iter().map(|p|if p.needs==0 {'0'} else {'*'}).collect();
        assert!(d.proposed(&format!("parts {answer}")),"{line}");
    }
    Plan { parts:d.ready.unwrap(), pool:String::new() }
}

fn start(line:&str) -> Tasks {
    let mut t = Tasks::default();
    t.start_task(line,false);
    let w = &mut t.running[0];
    let id = w.id.clone();
    w.plan = Some(plan(line));
    w.success = true;
    assert_eq!(t.complete(&id,""),Some(None));
    t.on_finished(&id);
    t
}

fn finish(t:&mut Tasks, i:usize, ok:bool, text:&str) -> Option<String> {
    let w = &mut t.running[i];
    let id = w.id.clone();
    w.success = ok;
    let answer = t.complete(&id,text).unwrap();
    t.on_finished(&id);
    answer
}

#[test]
fn overlapping_desktops_and_dependency() {
    let mut t = start("find fares and check weather then mail me the summary");
    assert_eq!((t.running.len(),t.backlog.len()),(2,1));
    use std::sync::{Arc,Mutex,Condvar};
    #[derive(Default)]
    struct Timing {
        count:Mutex<usize>,
        both:Condvar,
        intervals:Mutex<Vec<(Instant,Instant)>>,
    }
    struct Slow(Notes,Arc<Timing>);
    impl Desktop for Slow {
        fn app(&self) -> String { self.0.app() }
        fn read(&mut self) -> Result<Vec<Node>> { self.0.read() }
        fn attach(&mut self,name:Option<&str>) -> Result<()> { self.0.attach(name) }
        fn open(&mut self,name:&str) -> Result<()> { self.0.open(name) }
        fn perform(&mut self,id:Option<usize>,op:&Op) -> Result<()> {
            let begin = Instant::now();
            let mut count = self.1.count.lock().unwrap();
            *count += 1;
            self.1.both.notify_all();
            let (count,timeout) = self.1.both.wait_timeout_while(count,Duration::from_secs(2),|n| *n<2).unwrap();
            drop(count);
            assert!(!timeout.timed_out(),"actions were serialized");
            self.0.perform(id,op)?;
            std::thread::sleep(Duration::from_millis(5));
            self.1.intervals.lock().unwrap().push((begin,Instant::now()));
            Ok(())
        }
    }
    let timing = Arc::new(Timing::default());
    let threads:Vec<_> = t.running.iter().map(|job| {
        let share = timing.clone();
        let value = job.label();
        std::thread::spawn(move || {
            let mut s = Session::new(Box::new(Slow(Notes::default(),share)),true);
            s.observe(None,&Allow).unwrap();
            s.run(&Step::Fill { id:1, text:value.clone() },&Allow).unwrap();
            assert!(ids(&s).join(" ").contains(&value));
        })
    }).collect();
    for thread in threads { thread.join().unwrap(); }
    let times = timing.intervals.lock().unwrap();
    assert_eq!(times.len(),2);
    let overlap = times[0].1.min(times[1].1).duration_since(times[0].0.max(times[1].0));
    eprintln!("Overlapping desktop input: {overlap:?}");
    assert!(overlap>=Duration::from_millis(5),"{overlap:?}");
    assert!(finish(&mut t,0,true,"32 coins").is_none());
    assert_eq!((t.running.len(),t.backlog.len()),(1,1));
    assert!(finish(&mut t,0,true,"Clear").is_none());
    let data = t.running[0].part_wire().unwrap();
    assert!(data.contains("32 coins") && data.contains("Clear"));
    let mut s = notes();
    let (_,results,_):(String,String,Vec<String>) = serde_json::from_str(data.strip_prefix("\u{1}part ").unwrap()).unwrap();
    s.division.data = results;
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies:vec!["done \"Mail drafted\""],prompts:prompts.clone() };
    crate::agent::run(&mut s,&Allow,"summarize the results",&mut model).unwrap();
    assert!(prompts.borrow()[0].contains("32 coins") && prompts.borrow()[0].contains("Clear"));
    let report = finish(&mut t,0,true,"Sent").unwrap();
    assert!(report.contains("Sent") && report.contains("32 coins"));
}

#[test]
fn stops_failures_questions_and_new_work() {
    let mut initial = Tasks::default();
    initial.route("find flights",false);
    initial.route("meanwhile check the weather",false);
    assert_eq!(initial.running.len(),2);
    assert_ne!(initial.running[0].tint(),initial.running[1].tint());
    let line = "find flights and check weather then mail me the summary";
    let mut t = start(line);
    let id = t.running[0].id.clone();
    t.on_confirm(&id,Confirm{n:1,question:"Proceed?".into(),about:"".into()});
    assert!(t.display_question().unwrap().1.contains("flights"));
    assert_eq!(t.route("stop the flight one",false),vec![TaskCmd::Stop(id)]);
    assert!(finish(&mut t,0,false,"").is_none());
    assert!(t.backlog.is_empty());
    let summary = finish(&mut t,0,true,"Rain").unwrap();
    assert!(summary.contains("stopped") && summary.contains("Rain") && summary.contains("skipped"));
    let mut t = start(line);
    finish(&mut t,0,false,"");
    assert!(finish(&mut t,0,true,"Snow").unwrap().contains("flights — failed"));
    let mut t = start(line);
    t.route("meanwhile open a notebook",false);
    assert_eq!(t.running.len(),3);
    assert_eq!(t.route("stop",false).len(),3);
    assert!(t.backlog.is_empty());
}

#[test]
fn batch_covers_once() {
    let list = (1..=30).map(|i|format!("item{i}")).collect::<Vec<_>>().join(", ");
    let mut t = start(&format!("enter these 30 orders: {list} and check weather"));
    assert_eq!((t.running.len(),t.backlog.len()),(3,1));
    assert_eq!(t.running.iter().map(|w|w.last_text.split_once(": ").unwrap().1).collect::<Vec<_>>().join(", "),list);
    assert!(finish(&mut t,1,true,"Ten").is_none());
    assert_eq!(t.running.last().unwrap().last_text,"check weather");
}

#[test]
fn same_first_call() {
    for (request,reply) in [("read my note","done \"Draft\""),("read my note and check weather","parts 00"),("read my note and check weather","done \"Draft\"")] {
        let mut s = notes();
        s.division.allowed=true;
        s.division.prepare(request);
        let prompts = Rc::new(RefCell::new(vec![]));
        let mut model = Script { replies:vec![reply],prompts:prompts.clone() };
        let result = crate::agent::run(&mut s,&Allow,request,&mut model).unwrap();
        assert_eq!(prompts.borrow().len(),1);
        assert_eq!(result.message=="Starting tasks.",reply=="parts 00");
        assert_eq!(prompts.borrow()[0].contains("parts 001"),request.contains(" and "));
    }
}

#[test]
fn stable_assignments() {
    let mut d = Division::default();
    d.allowed=true;
    d.prepare("enter these 30 orders");
    let names:Vec<_>=(1..=30).map(|i|format!("ID-{i}")).collect();
    d.prompt(&mut String::new(),&names.join("\n"));
    assert!(d.proposed(&format!("parts {}",serde_json::json!(names))));
    let parts = d.ready.unwrap();
    assert_eq!(parts.len(),3);
    assert_eq!(parts.into_iter().flat_map(|p|p.scope).collect::<Vec<_>>(), names);
    let mut mixed = Division::default();
    mixed.allowed=true;
    mixed.prepare("enter these 30 orders and check weather then draft the summary");
    mixed.prompt(&mut String::new(),&names.join("\n"));
    assert!(mixed.proposed(&format!("parts {}",serde_json::json!(names))));
    let mixed = mixed.ready.unwrap();
    assert_eq!(mixed.len(),4);
    assert_eq!(mixed[3].needs,7);
    assert_eq!(mixed[2].needs,0);
    assert_eq!(mixed.iter().flat_map(|p|p.scope.clone()).collect::<Vec<_>>(),names);
    for ok in [true,false] {
        let mut d = Division::default();
        d.allowed=true;
        d.prepare("compare this laptop in four shops");
        let names = if ok { ["Orchid","Quartz","Birch","Fern"] } else { ["Orchid","Quartz","Birch","birch"] };
        assert_eq!(d.proposed(&format!("parts {}",serde_json::json!(names))),ok);
        if ok {
            let parts=d.ready.unwrap();
            assert_eq!(parts.iter().flat_map(|p|p.scope.clone()).collect::<Vec<_>>(),names);
            assert!(parts.iter().all(|p| !p.text.contains("Orchid")));
        }
    }
}

#[test]
fn words_and_limits() {
    let p = plan("find the cheapest flight make a packing list in Notes and check the weather there");
    assert_eq!(p.parts.len(),3);
    let p = plan("find the cheapest flight, make a packing list in Notes and check the weather there");
    assert_eq!(p.parts.iter().map(|p|p.label.as_str()).collect::<Vec<_>>(),["flight","packing list","weather"]);
    for line in ["check weather","find my check book","write a note saying find costs and check time","check fares and check fares","check weather and find maps if it rains","find a file and delete it","find fares and check hotels for under $200","check fares and ask me before booking"] {
        let mut d = Division::default();
        d.allowed=true;
        d.prepare(line);
        assert!(d.ready.is_none() && d.candidates.is_empty(),"{line}");
    }
    let p = plan("find fares and check weather, API budget $1");
    assert_eq!(p.parts[1].text,"check weather");
}

#[test]
fn question_waits_for_its_own_answer() {
    let mut t = start("find flights and check weather then mail me the summary");
    t.running[0].asks=true;
    assert_eq!(finish(&mut t,0,true,"Which city?").unwrap(),"flights. Which city?");
    assert_eq!(t.running.len(),1);
    let commands = t.route("flights to Willow Bay",false);
    assert!(commands.iter().any(|c| matches!(c,TaskCmd::Start { line,.. } if line=="flights to Willow Bay")));
    let wire = t.running[1].part_wire().unwrap();
    assert!(wire.contains("Which city?") && wire.contains("find flights"));
    finish(&mut t,1,true,"12 coins");
    finish(&mut t,0,true,"Clear");
    assert!(t.running[0].part_wire().unwrap().contains("12 coins"));
}

#[test]
fn final_sentences() {
    for (certain,lines) in [(false,&[
        "search for running shoes and find the cheapest","check my email and find the invoice",
        "look up flights to Goa and compare prices","find a pasta recipe and make a shopping list",
        "research electric cars and write a summary","research electric cars and list the pros and cons",
        "check the calendar and find a free hour","open a map and play music","book a room and order lunch",
        "add bread and turn on the lights","remind me to walk and check fares","find fares check weather",
        "research bikes and compare prices","check forecasts then find routes","find a cheaper one",
        "compare these four laptops","research X, Y and Z","check fares and check fares",
    ][..]),(true,&[
        "check weather and find trains at the same time","at the same time check fares and open a map",
        "find flights meanwhile check weather","find fares and meanwhile check news",
        "in parallel check prices and play music","open a map and check news in parallel",
        "check maps and separately find trains","separately check news and find fares",
        "use two agents to check weather and find hotels","use three agents for check news and find maps",
        "check news and find hotels with 2 agents","with 2 agents check prices and find maps",
        "enter these orders: AA, BB","review these reports: north, south","translate these words: blue, green"
    ][..])] {
        for line in lines {
            let mut d = Division::default();
            d.allowed=true;
            d.prepare(line);
            assert_eq!(d.ready.is_some(),certain,"{line}");
            if !certain && (line.contains(" and ") || line.contains(" then ")) && !line.contains("X,") && !line.ends_with("check fares") {
                assert_eq!(d.candidates.len(),2,"{line}");
            }
        }
    }
    let mut d=Division::default();
    d.allowed=true;
    d.prepare("check fares and check news and write a summary");
    assert!(d.proposed("parts 002"));
    assert_eq!(d.ready.unwrap()[2].needs,2);
    for (line,names,n) in [("use two agents to compare these four laptops",vec!["Blue","Red","Grey","White"],2),
        ("research X, Y and Z with 3 agents",vec!["X","Y","Z"],3)] {
        let mut d=Division::default();
        d.allowed=true;
        d.prepare(line);
        d.prompt(&mut String::new(),"Blue\nRed\nGrey\nWhite");
        assert!(d.proposed(&format!("parts {}",serde_json::json!(names))),"{line}");
        let parts=d.ready.unwrap();
        assert_eq!(parts.len(),n);
        assert_eq!(parts.into_iter().flat_map(|p|p.scope).collect::<Vec<_>>(),names);
    }
}

#[test]
fn follow_up_and_owner() {
    use crate::voice::ear::{Listener,BarVoiceContext,BarVoiceAction,EarEvent};
    use crate::ui::tasks::Answer;
    let mut t = Tasks::default();
    t.route("shop for groceries",true);
    for line in ["also add milk","also send it to me","find a cheaper one","check the second result","compare the first two","find the red version","research another","calculate total"] {
        assert!(matches!(&t.route(line,true)[..],[TaskCmd::More{..}]),"{line}");
    }
    for q in ["Pay 20 coins?","Send this message?","Delete this file?"] {
        let mut t=start("find flights meanwhile check weather");
        let [a,b] = [0,1].map(|i|t.running[i].id.clone());
        for id in [&a,&b] { t.on_confirm(id,Confirm{n:1,question:q.into(),about:String::new()}); }
        let (owner,prompt)=t.display_question().unwrap();
        assert_eq!(prompt,format!("flights. {q}"));
        let ctx=BarVoiceContext { running_count:2,asking:Some((owner.owner.clone(),1,prompt)),inside:true,..Default::default() };
        let mut ear=Listener::default();
        ear.turn_on(0.);
        ear.on_event(EarEvent::SpeechStarted,2.,&ctx);
        let yes=Answer::Yes{softly:false};
        assert_eq!(ear.on_event(EarEvent::Final("yes".into()),3.,&ctx),vec![BarVoiceAction::Answer{id:a.clone(),n:1,answer:yes.clone()}]);
        assert_eq!(t.answer_active(yes.clone()),vec![TaskCmd::Answer{id:a,n:1,answer:yes}]);
        assert_eq!(t.display_question().unwrap().0.owner,b);
    }
}

#[test]
fn early_runner_keeps_its_slot() {
    let line="open example.org and check weather";
    let mut s=notes();
    let early=crate::agent::early::split("open example.org",true,&s).done;
    assert_eq!(early.len(),1);
    s.steps=1;
    s.division.allowed=true;
    s.division.prepare(line);
    crate::agent::parts::keep_first(&mut s,&early,false);
    assert!(s.division.continuing);
    let prompts=Rc::new(RefCell::new(vec![]));
    let mut model=Script{replies:vec!["parts 00"],prompts:prompts.clone()};
    let out=crate::agent::run(&mut s,&Allow,line,&mut model).unwrap();
    assert!(out.message.contains("example.org"));
    assert_eq!(s.steps,1);
    assert_eq!(prompts.borrow().len(),1);
    let mut t=Tasks::default();
    t.start_task(line,true);
    let id=t.running[0].id.clone();
    let cmds=t.continuing(&id,plan(line));
    assert_eq!(t.running[0].id,id);
    assert_eq!(cmds.iter().filter(|c|matches!(c,TaskCmd::Start{..})).count(),1);
    assert_eq!(t.running[1].last_text,"check weather");
}

#[test]
fn public_only() {
    use crate::agent::parts::public_read;
    assert!(public_read("check weather"));
    for line in ["check my email","open the cart","find a form","check weather using a tool","read my news","order lunch","check a public account","check news on the reader"] {
        assert!(!public_read(line),"{line}");
    }
}

#[test]
fn comparison_needs_the_whole_list() {
    let mut d = Division::default();
    d.allowed = true;
    d.prepare("compare prices: blue, green");
    assert!(d.ready.is_none() && d.candidates.is_empty());
}
