// Keep screen data and suggested sources out of the person's instructions.
use super::parts::Part;

#[derive(Debug)]
pub(super) struct Items {
    request: String,
    count: usize,
    shops: bool,
    listed: Vec<String>,
    workers: usize,
}

impl Items {
    pub(super) fn requested(text:&str, agents:Option<usize>) -> Option<Self> {
        let low = text.trim_end_matches(['.','?','!']).to_ascii_lowercase();
        let words: Vec<_> = low.split_whitespace().collect();
        let workers = agents.unwrap_or(3);
        if agents.is_some() && matches!(words.first(),Some(&("research"|"compare"|"review"|"check"))) && text.contains(',') && !text.contains(':') {
            let listed:Vec<_> = text.split_once(' ')?.1.trim_end_matches(['.','?','!']).split(',')
                .flat_map(|s|s.trim().trim_start_matches("and ").split(" and ")).map(|s|s.trim().to_owned()).collect();
            return (2..=60).contains(&listed.len()).then(|| Self { request:text.into(), count:listed.len(), listed, workers, shops:false });
        }
        let (number, shops) = match &words[..] {
            ["enter"|"review"|"check", "these", count, noun] if noun.ends_with('s') => (*count,false),
            ["compare"|"research", "these", count, noun] if agents.is_some() && noun.ends_with('s') => (*count,false),
            ["compare", .., "in"|"at"|"across", count, "shops"|"stores"|"sites"] => (*count,true),
            _ => return None,
        };
        let count = match number { "two"=>2,"three"=>3,"four"=>4,"five"=>5,_=>number.parse().ok()? };
        (2..=60).contains(&count).then(|| Self { request:text.into(),count,shops,listed:vec![],workers })
    }

    pub(super) fn prompt(&self) -> String {
        let what = if !self.listed.is_empty() { "names exactly as requested, in order" } else if self.shops { "distinct shop names for this comparison" } else { "stable unique item IDs exactly as listed on screen, in order" };
        format!("\nIf all {} {what} are known, you may reply just parts followed by their JSON string array. Never use control numbers. Otherwise act normally.",self.count)
    }

    pub(super) fn assign(&self, names:Vec<String>, rows:&[String], mut parts:Vec<Part>) -> Option<Vec<Part>> {
        if names.len()!=self.count || !self.listed.is_empty() && names!=self.listed { return None; }
        let mut seen = std::collections::HashSet::new();
        for name in &names {
            if name.is_empty() || name.len()>48 || !name.chars().all(|c| c.is_alphanumeric() || " .-_".contains(c)) { return None; }
            let key: String = name.chars().filter(|c|c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
            if key.is_empty() || !seen.insert(key) { return None; }
            if !self.shops && self.listed.is_empty() && rows.iter().filter(|row|
                row.match_indices(name).any(|(i,_)| {
                    let token = |c:char| c.is_alphanumeric() || "-_.".contains(c);
                    !row[..i].ends_with(token) && !row[i+name.len()..].starts_with(token)
                })).count()!=1 { return None; }
        }
        let at = parts.iter().position(|p|p.text==self.request)?;
        let k = self.count.min(self.workers).min(5-parts.len());
        let needs = parts[at].needs;
        let slices = (0..k).map(|i| {
            let assigned = &names[i*self.count/k..(i+1)*self.count/k];
            let noun = if self.shops { "Shops" } else { "Items" };
            Part { text:self.request.clone(), needs, scope:assigned.to_vec(), label:format!("{noun} {}",i+1) }
        });
        parts.splice(at..=at,slices);
        for (i,p) in parts.iter_mut().enumerate().skip(at+k) {
            if p.needs!=0 { p.needs = (1<<i)-1; }
        }
        Some(parts)
    }
}
