use super::*;
use crate::agent::parts::Plan;
use std::{cell::RefCell,rc::Rc};

#[derive(Debug)]
struct Group {
    plan: Plan,
    results: Vec<Option<Result<String,String>>>,
}

impl Drop for Group {
    fn drop(&mut self) { crate::engine::acting_lock::remove_balance(&self.plan.pool,false); }
}

#[derive(Clone,Debug)]
pub(super) struct Slot(Rc<RefCell<Group>>,usize);

impl Slot {
    pub(super) fn ready(&self) -> bool {
        let g = self.0.borrow();
        g.results.iter().enumerate().all(|(i,r)| g.plan.parts[self.1].needs & (1<<i)==0 || matches!(r,Some(Ok(_))))
    }

    fn finish(&self, result: Result<String,String>) -> Option<String> {
        let mut g = self.0.borrow_mut();
        if g.results[self.1].is_some() { return None; }
        g.results[self.1] = Some(result);
        let mut failed = 0;
        for i in 0..g.results.len() {
            if g.plan.parts[i].needs & failed != 0 { g.results[i] = Some(Err("skipped".into())); }
            if matches!(g.results[i],Some(Err(_))) { failed |= 1<<i; }
        }
        if g.results.iter().any(Option::is_none) { return None; }
        Some(g.plan.parts.iter().zip(&g.results).map(|(p,r)| {
            let line = match r.as_ref().unwrap() { Ok(s)|Err(s) => s };
            format!("{} — {}",p.label,line.chars().take(120).collect::<String>())
        }).collect::<Vec<_>>().join("\n"))
    }
}

impl Work {
    pub fn part_wire(&self) -> Option<String> {
        let Slot(group,n) = self.slot.as_ref()?;
        let g = group.borrow();
        let data = g.results.iter().enumerate().filter(|(i,_)| g.plan.parts[*n].needs & (1<<i)!=0)
            .filter_map(|(i,r)| Some(format!("{} — {}",g.plan.parts[i].label,r.as_ref()?.as_ref().ok()?)))
            .collect::<Vec<_>>().join("\n");
        let mut wire = format!("\u{1}part {}",serde_json::json!([g.plan.pool,data,g.plan.parts[*n].scope]));
        if let Some(question) = &self.question {
            wire.push_str(&format!("\n\u{1}asked {}",serde_json::json!({"task":self.last_text,"question":question})));
        }
        Some(wire)
    }

    pub fn part_label(&self) -> Option<String> {
        let Slot(group,i) = self.slot.as_ref()?;
        Some(group.borrow().plan.parts[*i].label.clone())
    }

    pub fn grouped(&self) -> bool { self.slot.is_some() }
}

impl Tasks {
    pub fn continuing(&mut self,id:&str,plan:Plan) -> Vec<TaskCmd> {
        let Some(w) = self.running.iter_mut().find(|w|w.id==id && !w.cancelled && !w.grouped()) else { return vec![] };
        let spoken = w.spoken;
        let group = Rc::new(RefCell::new(Group { results:vec![None;plan.parts.len()],plan }));
        w.slot = Some(Slot(group.clone(),0));
        w.last_text = group.borrow().plan.parts[0].text.clone();
        for (i,p) in group.borrow().plan.parts.iter().enumerate().skip(1) {
            let mut job = Work::new(self.make_id(),p.text.clone(),spoken);
            job.slot = Some(Slot(group.clone(),i));
            self.backlog.push(job);
        }
        self.resume()
    }

    fn prune(&mut self) {
        self.backlog.retain(|w| w.slot.as_ref().is_none_or(|Slot(g,i)| g.borrow().results[*i].is_none()));
    }

    pub(super) fn drop_waiting(&mut self, pos:usize) -> Vec<TaskCmd> {
        let job = self.backlog.remove(pos);
        let answer = job.slot.and_then(|s| s.finish(Err("stopped".into())));
        self.prune();
        answer.map(TaskCmd::Say).into_iter().collect()
    }

    // Called before on_finished releases the process slot.
    pub fn complete(&mut self, id:&str, message:&str) -> Option<Option<String>> {
        let w = self.running.iter_mut().find(|w| w.id==id)?;
        if let Some(plan) = w.plan.take().filter(|_| !w.cancelled && w.success && w.slot.is_none()) {
            let spoken = w.spoken;
            let count = plan.parts.len();
            let group = Rc::new(RefCell::new(Group { plan, results:vec![None;count] }));
            for (i,p) in group.borrow().plan.parts.iter().enumerate() {
                let mut job = Work::new(self.make_id(),p.text.clone(),spoken);
                job.slot = Some(Slot(group.clone(),i));
                self.backlog.push(job);
            }
            return Some(None);
        }
        if w.grouped() && w.asks && w.success && !w.cancelled {
            let prompt = format!("{}. {message}",w.label());
            let mut pending = w.clone();
            pending.question = Some(message.chars().take(300).collect());
            pending.success = false;
            pending.asks = false;
            pending.confirmation = None;
            self.backlog.push(pending);
            return Some(Some(prompt));
        }
        let slot = w.slot.take()?;
        let result = if w.cancelled { Err("stopped".into()) } else if w.success && !message.is_empty() {
            Ok(message.chars().take(300).collect())
        } else { Err("failed".into()) };
        let answer = slot.finish(result);
        self.prune();
        Some(answer)
    }
}

impl Work {
    pub fn short_label(&self) -> String {
        if self.grouped() || self.label()=="Private task" { return self.label(); }
        let name = crate::agent::parts::label(&self.last_text);
        if name=="Task" { format!("Task {}", self.colour+1) } else { name }
    }

    pub fn tint(&self) -> [u8;3] {
        [[100,217,255],[255,180,95],[203,171,255]][self.colour]
    }
}
