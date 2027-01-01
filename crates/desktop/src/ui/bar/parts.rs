use super::*;

impl Bar {
    pub(super) fn colours(&self) {
        self.cursor.jobs(self.tasks.running.iter().map(|j| (j.id.clone(), j.short_label(), j.tint())).collect());
        for job in &self.tasks.running {
            if self.tasks.running.len()==1 && !job.shared { continue; }
            if let Some(p) = self.procs.get(&job.id) {
                let name = if self.tasks.running.len()>1 { job.short_label() } else { String::new() };
                let _ = p.tx.send(Tell::Wire(format!("\u{1}colour {}",serde_json::json!([name,job.tint()]))));
            }
        }
    }
}
