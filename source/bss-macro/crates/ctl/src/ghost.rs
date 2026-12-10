//! Recovery ledger for planters missing from our saved slots. No game-memory access.
//! Route/check/search: Natro nm_gotoPlanter + nm_searchForE (094f9c7, GPL-3.0).
//! Observations alone never grant harvest ownership. A matching macro placement intent or
//! durable confirmed placement permits full-only recovery; other sightings stay read-only.
use crate::{nav::{AltConf,Nav},planter::{self,Placed}};
use anyhow::{bail,Result};
use bss_path::Action;
use serde::{Deserialize,Serialize};
use std::collections::BTreeMap;

#[derive(Clone,Default,Serialize,Deserialize)]
pub struct Found {pub planter:String,pub field:String,pub seen_at:u64,#[serde(default)]pub verified:bool,#[serde(default)]pub user_confirmed:bool,#[serde(default)]pub macro_owned:bool}
#[derive(Default,Serialize,Deserialize)]
#[serde(default)]
pub struct Ledger {
    pub reported_total:u32,
    pub found:BTreeMap<String,Found>,
    pub history:Vec<String>,
    pub checked:BTreeMap<String,u64>,
    pub scan_requested:bool,
    /// Active confirmed macro placements, retained even if the slot file is lost.
    pub placements:BTreeMap<String,String>,
    pub last_sweep:u64,
    /// Last inventory check of the managed records (`auto::tend`), wall time.
    pub last_inventory:u64,
}
fn file()->std::path::PathBuf {AltConf::file().with_file_name("planter-recovery.json")}
pub fn load()->Ledger {
    match std::fs::read(file()) {
        Ok(b)=>serde_json::from_slice(&b).unwrap_or(Ledger{reported_total:3,..Default::default()}),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ledger::default(),
        Err(_)=>Ledger{reported_total:3,..Default::default()},
    }
}
fn save(s:&Ledger)->Result<()> {
    let p=file();std::fs::create_dir_all(p.parent().unwrap())?;
    let tmp=p.with_extension(format!("{}.tmp",std::process::id()));
    std::fs::write(&tmp,serde_json::to_vec_pretty(s)?)?;std::fs::rename(tmp,p)?;Ok(())
}
pub fn report(total:u32)->Result<()> {
    if total>3 {bail!("the reported total must be 0..3");}
    let mut s=load();s.reported_total=total;s.scan_requested=true;s.checked.clear();save(&s)
}
pub fn request_scan()->Result<()> {let mut s=load();s.scan_requested=true;s.checked.clear();save(&s)}
/// Operator confirmation is labelled separately from a screen-derived field check.
pub fn confirm(field:&str)->Result<()> {
    let mut s=load();let p=s.found.get_mut(field).ok_or_else(||anyhow::anyhow!("no observed planter there"))?;
    if p.seen_at==0 {bail!("a placement attempt is not an observed planter");}
    p.verified=true;p.user_confirmed=true;save(&s)
}
/// Explicit human confirmation, never inferred from a missing E prompt.
pub fn forget(field:&str)->Result<()> {
    if !load().found.contains_key(field) {bail!("no recovered planter recorded there");}
    harvested(field)
}
pub fn remember(plots:&BTreeMap<u32,Placed>)->Result<()> {
    let mut s=load();
    s.remember_placements(plots);
    save(&s)
}
/// File-only bootstrap/reconciliation; never moves a character or harvests.
pub fn sync()->Result<()> {
    let mut s=load();s.sync_missing(&planter::load_state(),crate::kill::unix_now());
    if s.found.values().any(|p|p.macro_owned && !p.verified) {s.checked.clear();s.scan_requested=true;}
    save(&s)
}
/// Clear a pending placement only after its managed state was atomically committed.
pub fn committed(plots:&BTreeMap<u32,Placed>)->Result<()> {
    let mut s=load();s.found.retain(|_,p|p.seen_at!=0 || !plots.values().any(|v|v.field==p.field && v.planter==p.planter));
    if s.unknown(plots)==0 && s.unmanaged(plots,false)==0 {s.scan_requested=false;}
    save(&s)
}
/// The user set the slots on the dashboard: they are now the whole truth about what is down
/// (Natro has nothing else). Sightings, the reported total, pending checks and the one-hour
/// placement cap all go; the confirmed placements become exactly the slots. The old ledger is kept
/// once as `planter-recovery.before-slots.json`.
pub fn user_slots(plots:&BTreeMap<u32,Placed>)->Result<()> {
    let backup=file().with_file_name("planter-recovery.before-slots.json");
    if !backup.exists() && file().exists() {std::fs::copy(file(),&backup)?;}
    let mut s=load();
    s.found.clear();s.reported_total=0;s.checked.clear();s.scan_requested=false;
    s.placements=plots.values().map(|p|(p.planter.clone(),p.field.clone())).collect();
    save(&s)?;
    let p=AltConf::file().with_file_name("planter_cap");
    match std::fs::remove_file(p) {Err(e) if e.kind()!=std::io::ErrorKind::NotFound=>Err(e.into()),_=>Ok(())}
}
pub fn harvested(field:&str)->Result<()> {
    let mut s=load();s.clear_harvest(field);save(&s)?;
    let p=AltConf::file().with_file_name("planter_cap");
    match std::fs::remove_file(p) {Err(e) if e.kind()!=std::io::ErrorKind::NotFound=>Err(e.into()),_=>Ok(())}
}
impl Ledger {
    fn remember_placements(&mut self,plots:&BTreeMap<u32,Placed>) {
        for p in plots.values() {
            self.history.retain(|f|f!=&p.field);self.history.push(p.field.clone());
            self.placements.insert(p.planter.clone(),p.field.clone());
        }
    }
    fn missing(&self,plots:&BTreeMap<u32,Placed>)->Vec<(String,String)> {
        self.placements.iter().filter(|(name,field)|!plots.values().any(|p|&p.planter==*name && &p.field==*field))
            .map(|(name,field)|(name.clone(),field.clone())).collect()
    }
    fn sync_missing(&mut self,plots:&BTreeMap<u32,Placed>,now:u64) {
        self.remember_placements(plots);
        self.found.retain(|_,p|!plots.values().any(|v|v.field==p.field && v.planter==p.planter));
        for (planter,field) in self.missing(plots) {
            if let Some(p)=self.found.values_mut().find(|p|p.planter==planter && p.field==field) {
                p.macro_owned=true;
            } else {
                self.found.insert(field.clone(),Found{planter,field:field.clone(),macro_owned:true,..Default::default()});
                self.checked.remove(&field);self.scan_requested=true;
            }
        }
        // An exhausted search is retried automatically, without discarding occupancy.
        let unresolved=self.found.values().any(|p|p.macro_owned && !p.verified) || self.unknown(plots)>0;
        if unresolved && !self.scan_requested && now.saturating_sub(self.last_sweep)>=600 {
            self.checked.clear();self.scan_requested=true;
        }
    }
    fn clear_harvest(&mut self,field:&str) {
        self.found.remove(field);self.placements.retain(|_,f|f!=field);
        self.reported_total=self.reported_total.saturating_sub(1);
        if self.found.is_empty() && self.reported_total==0 {self.scan_requested=false;}
    }
    fn expected_total(&self,plots:&BTreeMap<u32,Placed>)->usize {
        (self.reported_total as usize).max(plots.len()+self.missing(plots).len()).min(3)
    }
    pub fn unknown(&self,plots:&BTreeMap<u32,Placed>)->usize {
        let located=plots.len()+self.unmanaged(plots,true);
        self.expected_total(plots).saturating_sub(located)
    }
    pub fn reserved(&self,plots:&BTreeMap<u32,Placed>)->usize {
        self.expected_total(plots).saturating_sub(plots.len()).max(self.unmanaged(plots,false)).min(3usize.saturating_sub(plots.len()))
    }
    fn unmanaged(&self,plots:&BTreeMap<u32,Placed>,observed_only:bool)->usize {
        self.found.values().filter(|f|(!observed_only || f.seen_at>0) && !plots.values().any(|p|p.field==f.field || p.planter==f.planter))
            .map(|p|p.planter.as_str()).collect::<std::collections::BTreeSet<_>>().len()
    }
}
/// Ours, at most every 30 min (each count opens the item list); replaces the dashboard's "I removed
/// it". Reads the inventory count of every recorded planter. When every copy is in the inventory
/// although a record says it is planted, its field is looked at now (read-only): a ghost record
/// goes when no prompt is there. Managed slots are returned with their count; the caller's harvest
/// step looks there (waiting for full) and drops the record on `NoPrompt`.
pub fn inventory_sweep(n:&mut Nav,_paths:&dyn Fn(&str)->Result<Vec<Action>>)->Result<(BTreeMap<u32,(u32,u32)>,Vec<String>)> {
    let mut slots=BTreeMap::new();let mut lines=vec![];
    let now=crate::kill::unix_now();let s=load();
    if now.saturating_sub(s.last_inventory)<1800 {return Ok((slots,lines));}
    let plots=planter::load_state();
    for (slot,p) in &plots {
        if let Some((have,owned))=planter::all_in_inventory(n,&p.planter)? {
            lines.push(serde_json::json!({"planter":p.planter,"field":p.field,"inventory":format!("{have}/{owned}"),"next":"look in the field"}).to_string());
            slots.insert(*slot,(have,owned));
        }
    }
    // (sightings outside the slots are no longer looked after: the slots are the whole record)
    let mut s=load();s.last_inventory=now;save(&s)?;
    Ok((slots,lines))
}
/// A ghost whose field showed no prompt: when every copy of its planter is in the inventory it
/// was removed (by hand or harvested) or never placed, so the record goes. Read-only.
fn stale_by_inventory(n:&mut Nav,field:&str)->Result<Option<String>> {
    let Some(p)=load().found.get(field).cloned() else{return Ok(None)};
    if planter::load_state().values().any(|v|v.planter==p.planter) {return Ok(None);}
    let Some((have,owned))=planter::all_in_inventory(n,&p.planter)? else{return Ok(None)};
    harvested(field)?;
    Ok(Some(serde_json::json!({"ghost_stale":p.planter,"field":field,"inventory":format!("{have}/{owned}"),"record":"cleared"}).to_string()))
}
pub fn uncertain_placement(planter:&str,field:&str)->Result<()> {
    let mut s=load();s.found.entry(field.into()).or_insert(Found{planter:planter.into(),field:field.into(),macro_owned:true,..Default::default()});
    s.checked.remove(field);s.scan_requested=true;save(&s)
}
pub fn rejected_placement(field:&str)->Result<()> {
    let mut s=load();if s.found.get(field).is_some_and(|p|p.seen_at==0) {s.found.remove(field);}save(&s)
}
pub fn retry_allowed(cfg:&AltConf,planter:&str,field:&str)->bool {
    let s=load();let plots=planter::load_state();retry_policy(cfg,&s,&plots,planter,field)
}
fn retry_policy(cfg:&AltConf,s:&Ledger,plots:&BTreeMap<u32,Placed>,planter:&str,field:&str)->bool {
    let intended=s.found.get(field).is_some_and(|p|p.planter==planter && p.macro_owned);
    intended && plots.len()<3 && !plots.values().any(|p|p.planter==planter || p.field==field)
        && cfg.planters_owned.iter().any(|p|p==planter) && !planter::ONE_TIME.contains(&planter)
        && !cfg.planter_avoid.iter().any(|f|f==field) && crate::boost::accessible(field,cfg.bees)
        && (cfg.planter_fields.is_empty() || cfg.planter_fields.iter().any(|f|f==field))
        && if cfg.planter_mode=="auto" {
            crate::auto::priorities(cfg).iter().any(|(nectar,_)|Some(nectar.as_str())==crate::auto::nectar_of(field))
        } else {planter::wanted(cfg).iter().any(|(_,p,f)|p==planter && f==field)}
}
fn retry_missing(n:&mut Nav,field:&str,path:&[Action])->Result<Option<String>> {
    let s=load();let Some(p)=s.found.get(field).cloned() else{return Ok(None)};
    if !retry_allowed(&n.cfg,&p.planter,field) {return Ok(None);}
    let Some(hours)=planter::grow_hours(&p.planter,field) else{return Ok(None)};
    let mut nectar=None;let mut est=0.0;let mut wait=hours*3600.0;
    if n.cfg.planter_mode=="auto" {
        if let Some(name)=crate::auto::nectar_of(field) {
            if let Some(row)=crate::auto::table(field).iter().find(|r|r.0==p.planter) {
                let levels=crate::auto::levels(n,&[name.to_string()])?;
                let projected=levels[name]+planter::load_state().values().filter(|p|p.nectar.as_deref()==Some(name)).map(|p|p.est).sum::<f64>();
                let min=crate::auto::priorities(&n.cfg).iter().find(|(k,_)|k==name).map_or(0.0,|(_,v)|*v);
                let (secs,value)=crate::auto::harvest_plan(&n.cfg.planter_harvest,*row,projected,min);
                wait=secs as f64;est=value;nectar=Some(name.to_string());
            }
        }
    } else if n.cfg.planter_harvest!="full" {
        wait=n.cfg.planter_harvest.parse::<f64>().unwrap_or(hours).min(hours)*3600.0;
    }
    let r=planter::retry_placement(n,&p.planter,field,path,hours)?;
    if let planter::Placing::Landed(here)=&r {planter::record_landed(&p.planter,here,planter::unix_now())?;}
    if matches!(r,planter::Placing::Placed) {
        let mut plots=planter::load_state();let slot=(1..=3).find(|i|!plots.contains_key(i)).ok_or_else(||anyhow::anyhow!("no free slot after retry"))?;
        let now=planter::unix_now();
        plots.insert(slot,Placed{planter:p.planter.clone(),field:field.into(),placed_at:now,harvest_at:now+wait as u64,nectar,est,user:false});
        planter::save_state(&plots)?;
    }
    Ok(Some(serde_json::json!({"ghost_retry":p.planter,"field":field,"place":format!("{r:?}")}).to_string()))
}
pub fn view()->serde_json::Value {
    let s=load();let plots=planter::load_state();
    let found=s.found.values().filter(|p|!plots.values().any(|v|v.field==p.field || v.planter==p.planter)).collect::<Vec<_>>();
    serde_json::json!({"reported_total":s.reported_total,"unknown":s.unknown(&plots),"reserved":s.reserved(&plots),"found":found,"checked":s.checked,"scan_requested":s.scan_requested})
}
fn fields(cfg:&AltConf,s:&Ledger,last:&str)->Vec<String> {
    let mut out=vec![];
    for f in s.found.values().map(|p|p.field.as_str()).chain(s.history.iter().rev().map(String::as_str))
        .chain(last.lines().filter_map(|l|l.split_once('=').map(|(_,f)|f)))
        .chain(cfg.planter_fields.iter().map(String::as_str))
        .chain(cfg.planter_avoid.iter().map(String::as_str)) {
        if crate::nav::FIELDS.contains(&f) && crate::boost::accessible(f,cfg.bees) && !out.iter().any(|x|x==f) {out.push(f.to_string());}
    }
    // A manual planter may be outside the placement allow-list. Inspect remaining
    // accessible fields only after the remembered/configured candidates.
    for f in crate::nav::FIELDS {
        if crate::boost::accessible(f,cfg.bees) && !out.iter().any(|x|x==f) {out.push(f.to_string());}
    }
    // Protected planters still occupy game slots. Inspect them last, read-only;
    // adoption/planting/harvesting retain their separate hard keep-away gates.
    out.sort_by_key(|f|cfg.planter_avoid.contains(f));
    out
}
pub fn prompt_name(text:&str)->Option<String> {
    let low:String=text.chars().filter(|c|c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect();
    if !low.contains("harvest") || low.contains("trade") {return None;}
    planter::PLANTERS.iter().chain(["FestivePlanter","StickerPlanter"].iter())
        .find(|p|low.contains(&p.to_ascii_lowercase())).map(|p|p.to_string())
}
fn observation(n:&mut Nav,planter:String,route_field:&str)->Result<Found> {
    // The spiral can cross a field edge. Never authorise recovery harvesting from a
    // route label alone: read the game's independent Honey-from-field notification.
    let before=notice_lines(n)?;
    let mut actual=None;let mut repeated=0;
    for _ in 0..15 {
        n.gather_probe(2.0)?;
        let mut unchanged_expected=false;
        for line in notice_lines(n)?.iter().rev() {
            if let Some(field)=notice_field(line) {
                if before.contains(line) {
                    if field==route_field {unchanged_expected=true;}
                } else {actual=Some(field);}
            }
            if actual.is_some() {break;}
        }
        // Equal Honey amounts can produce identical notifications. Two post-probe
        // readings matching the route field are evidence too; text need not change.
        repeated=if unchanged_expected {repeated+1}else{0};
        if actual.is_none() && repeated>=2 {actual=Some(route_field);}
        if actual.is_some() {break;}
    }
    Ok(Found{planter,field:actual.unwrap_or(route_field).into(),seen_at:crate::kill::unix_now(),verified:actual.is_some(),user_confirmed:false,macro_owned:false})
}
pub fn notice_lines(n:&mut Nav)->Result<Vec<String>> {
    let p=std::env::temp_dir().join(format!("bss-ghost-field-{}.pgm",std::process::id()));
    let f=n.s.capture(Some((n.w-430,n.h-140,430,140)))?;
    let mut bytes=format!("P5\n{} {}\n255\n",f.width,f.height).into_bytes();
    // Same white-text threshold as prompt OCR: native white-on-blue notifications
    // can be invisible to Tesseract's default colour-page segmentation.
    for y in f.y0..f.y0+f.height as i32 {for x in f.x0..f.x0+f.width as i32 {
        bytes.push(if f.rgb(x,y).is_some_and(|c|c.iter().all(|v|*v>=216)) {0}else{255});
    }}
    std::fs::write(&p,bytes)?;
    let lines=crate::quest::ocr(&p,11);let _=std::fs::remove_file(p);
    Ok(lines?.into_iter().map(|l|l.0).collect())
}
fn notice_field(text:&str)->Option<&'static str> {
    let names=[("sunflower","sunflowerfield"),("dandelion","dandelionfield"),("mushroom","mushroomfield"),("blueflower","blueflowerfield"),("clover","cloverfield"),("strawberry","strawberryfield"),("spider","spiderfield"),("bamboo","bamboofield"),("pineapple","pineapplepatch"),("stump","stumpfield"),("cactus","cactusfield"),("pumpkin","pumpkinpatch"),("pinetree","pinetreeforest"),("rose","rosefield"),("mountaintop","mountaintopfield"),("pepper","pepperpatch"),("coconut","coconutfield")];
    let text:String=text.chars().filter(|c|c.is_ascii_alphabetic()).flat_map(char::to_lowercase).collect();
    if !text.contains("honey") || text.contains("trade") {return None;}
    // The full field name is the discriminator; OCR may spell "from" as "trom".
    names.iter().find(|(_,name)|text.contains(name)).map(|(field,_)|*field)
}
/// The field the character stands in, from the game's "+Honey (from ... Field)" notices while
/// swinging the tool (up to ~30 s); None when no notice named a field.
pub fn field_here(n:&mut Nav,route_field:&str)->Result<Option<String>> {
    let p=observation(n,String::new(),route_field)?;
    Ok(p.verified.then_some(p.field))
}
pub fn verify_field(n:&mut Nav,field:&str)->Result<bool> {
    let p=observation(n,String::new(),field)?;
    Ok(p.verified && p.field==field && !n.cfg.planter_avoid.contains(&p.field))
}
pub fn inspect(n:&mut Nav,field:&str,out:&[Action])->Result<Option<Found>> {
    crate::farm::status(format!("Ghost planters: checking {field}"));
    n.go_home()?;n.shift_lock_off()?;n.key_delay=0;n.run_actions(out)?;n.release();
    if !planter::search_field_for_e(n)? {return Ok(None);}
    for _ in 0..3 {
        let text=crate::quest::banner_text(n)?;
        if let Some(planter)=prompt_name(&text) {return Ok(Some(observation(n,planter,field)?));}
        for p in planter::PLANTERS {if n.planter_label(p)? {return Ok(Some(observation(n,p.into(),field)?));}}
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Ok(None)
}
fn record(s:&mut Ledger,mut p:Found) {
    p.macro_owned |= s.placements.get(&p.planter)==Some(&p.field)
        || s.found.values().any(|old|old.planter==p.planter && old.field==p.field && old.macro_owned);
    if s.found.values().any(|old|old.planter==p.planter && old.verified && !p.verified) {return;}
    s.found.retain(|_,old|old.planter!=p.planter);s.found.insert(p.field.clone(),p);
}
pub fn check(n:&mut Nav,field:&str,path:&[Action])->Result<()> {
    let found=inspect(n,field,path)?;let mut s=load();
    s.checked.insert(field.into(),crate::kill::unix_now());
    if let Some(p)=&found {record(&mut s,p.clone());}
    save(&s)?;println!("{}",serde_json::json!({"ghost_check":field,"found":found,"miss_means":"unconfirmed"}));Ok(())
}
/// One bounded field per automatic planter round; explicit dashboard scan checks the candidates.
/// A miss means unconfirmed, never proof of an empty field or a free slot.
pub fn reconcile(n:&mut Nav,paths:&dyn Fn(&str)->Result<Vec<Action>>,all:bool)->Result<Vec<String>> {
    let mut s=load();let mut lines=vec![];
    s.sync_missing(&planter::load_state(),crate::kill::unix_now());save(&s)?;
    let cfg=n.cfg.clone();
    let due=|s:&Ledger,field:&str|s.found.get(field).is_some_and(|p|p.macro_owned && adoptable(&cfg,p)
        && crate::kill::unix_now().saturating_sub(*s.checked.get(field).unwrap_or(&0))>=600);
    if !all && !s.scan_requested && s.unknown(&planter::load_state())==0 && !s.found.keys().any(|f|due(&s,f)) {return Ok(lines);}
    let last=std::fs::read_to_string(AltConf::file().with_file_name("planter_last")).unwrap_or_default();
    for field in fields(&n.cfg,&s,&last) {
        if !all && s.checked.contains_key(&field) && !due(&s,&field) {continue;}
        let found=match paths(&field).and_then(|p|inspect(n,&field,&p)) {
            Ok(p)=>p,
            Err(e)=>{
                n.release();
                if !n.in_game()? {return Err(e);}
                let line=serde_json::json!({"ghost_check":field,"error":e.to_string(),"miss_means":"unconfirmed"}).to_string();
                if all {println!("{line}");}else{lines.push(line);}
                s.checked.insert(field.clone(),crate::kill::unix_now());save(&s)?;
                if !all {return Ok(lines);}else{continue;}
            }
        };
        s.checked.insert(field.clone(),crate::kill::unix_now());
        if let Some(p)=&found {record(&mut s,p.clone());}
        let line=serde_json::json!({"ghost_check":field,"found":found,"miss_means":"unconfirmed"}).to_string();
        if all {println!("{line}");} else {lines.push(line);}
        save(&s)?;
        if !all && found.is_none() {
            if let Some(line)=retry_missing(n,&field,&paths(&field)?)? {lines.push(line);s=load();}
        }
        if found.is_none() {
            if let Some(line)=stale_by_inventory(n,&field)? {
                if all {println!("{line}");} else {lines.push(line);}
                s=load();
            }
        }
        if !all && s.found.get(&field).is_some_and(|p|p.macro_owned && adoptable(&n.cfg,p)) {
            let line=recover(n,&field,&paths(&field)?,false)?;
            if all {println!("{line}");}else{lines.push(line);}
            s=load();
        }
        if (s.reported_total>0 || (!all && found.is_some())) && s.unknown(&planter::load_state())==0 {s.scan_requested=false;break;}
        if !all {return Ok(lines);}
    }
    s.scan_requested=false;s.last_sweep=crate::kill::unix_now();save(&s)?;Ok(lines)
}
pub fn adopt(field:&str,cfg:&AltConf)->Result<()> {
    let mut s=load();let p=s.found.get(field).ok_or_else(||anyhow::anyhow!("no observed planter in that field"))?;
    if !adoptable(cfg,p) {bail!("unverified, protected, consumable or unowned planter cannot be adopted");}
    let mut plots=planter::load_state();
    if plots.values().any(|v|v.field==field || v.planter==p.planter) {bail!("planter or field already tracked");}
    let slot=(1..=3).find(|i|!plots.contains_key(i)).ok_or_else(||anyhow::anyhow!("no free managed slot"))?;
    // Unknown placement time: never invent growth or allow an automatic early harvest.
    plots.insert(slot,Placed{planter:p.planter.clone(),field:field.into(),placed_at:0,harvest_at:planter::unix_now(),nectar:None,est:0.0,user:false});
    planter::save_state(&plots)?;s=load();s.found.remove(field);save(&s)
}
/// Explicit recovery/harvest request. The operator authorises this observed permanent
/// planter; protected fields and unverified locations remain blocked.
pub fn recover(n:&mut Nav,field:&str,path:&[Action],early:bool)->Result<String> {
    let s=load();let p=s.found.get(field).ok_or_else(||anyhow::anyhow!("no recovered planter recorded there"))?;
    if !adoptable(&n.cfg,p) {bail!("recovery needs an observed, verified, owned permanent planter outside protected fields");}
    let r=planter::harvest(n,&p.planter,field,path,early)?;
    if matches!(r,planter::Harvest::Harvested) {
        let mut plots=planter::load_state();plots.retain(|_,v|v.field!=field || v.planter!=p.planter);
        planter::save_state(&plots)?;harvested(field)?;
    }
    Ok(serde_json::json!({"recover":p.planter,"field":field,"result":format!("{r:?}")}).to_string())
}
fn adoptable(cfg:&AltConf,p:&Found)->bool {
    p.seen_at>0 && p.verified && !cfg.planter_avoid.contains(&p.field) && cfg.planters_owned.contains(&p.planter)
        && !planter::ONE_TIME.contains(&p.planter.as_str())
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn ghosts_reserve_capacity_and_misses_do_not_erase_them() {
        let mut s=Ledger{reported_total:3,..Default::default()};let mut plots=BTreeMap::new();
        assert_eq!(s.reserved(&plots),3);
        s.found.insert("bamboo".into(),Found{field:"bamboo".into(),planter:"TackyPlanter".into(),..Default::default()});
        assert_eq!(s.unknown(&plots),3,"an attempted placement is not a located planter");
        s.found.insert("bamboo".into(),Found{field:"bamboo".into(),planter:"TackyPlanter".into(),seen_at:1,verified:true,user_confirmed:false,macro_owned:false});
        s.checked.insert("mushroom".into(),10);assert_eq!(s.unknown(&plots),2);assert_eq!(s.reserved(&plots),3);
        plots.insert(1,Placed{planter:"TackyPlanter".into(),field:"bamboo".into(),placed_at:0,harvest_at:0,nectar:None,est:0.0,user:false});
        assert_eq!(s.reserved(&plots),2);
    }
    #[test] fn recovery_uses_hints_first_and_preserves_keep_away() {
        let mut cfg=AltConf::load();cfg.bees=22;cfg.planter_avoid=vec!["sunflower".into()];cfg.planter_fields=vec!["bamboo".into(),"pepper".into()];
        let s=Ledger{history:vec!["sunflower".into(),"dandelion".into()],..Default::default()};
        let candidates=fields(&cfg,&s,"comforting=bamboo");
        assert_eq!(&candidates[..2],&["dandelion","bamboo"]);
        assert_eq!(candidates.last().unwrap(),"sunflower");assert!(!candidates.iter().any(|f|f=="pepper"));
        assert_eq!(prompt_name("Harvest the Blue Clay Planter (It's still growing)"),Some("BlueClayPlanter".into()));
        assert_eq!(prompt_name("Send Trade Request to Blue Clay Planter"),None);
        assert_eq!(prompt_name("Plastic Planter"),None);
    }
    #[test] fn adoption_requires_verified_location_and_does_not_grant_protected_ownership() {
        let mut cfg=AltConf::load();cfg.planters_owned=vec!["CandyPlanter".into(),"PaperPlanter".into()];cfg.planter_avoid=vec!["coconut".into()];
        let mut p=Found{planter:"CandyPlanter".into(),field:"bamboo".into(),seen_at:1,verified:true,..Default::default()};
        assert!(adoptable(&cfg,&p));p.verified=false;assert!(!adoptable(&cfg,&p));
        p.verified=true;p.field="coconut".into();assert!(!adoptable(&cfg,&p));
        p.field="bamboo".into();p.planter="PaperPlanter".into();assert!(!adoptable(&cfg,&p));
        p.planter="FestivePlanter".into();assert!(!adoptable(&cfg,&p));
        assert!(crate::presence::uncertain(0));
    }
    #[test] fn observations_only_inherit_ownership_from_the_same_placement_intent() {
        let mut s=Ledger::default();s.found.insert("bamboo".into(),Found{planter:"CandyPlanter".into(),field:"bamboo".into(),macro_owned:true,..Default::default()});
        record(&mut s,Found{planter:"CandyPlanter".into(),field:"bamboo".into(),seen_at:10,verified:true,..Default::default()});
        assert!(s.found["bamboo"].macro_owned);
        record(&mut s,Found{planter:"CandyPlanter".into(),field:"rose".into(),seen_at:20,verified:true,..Default::default()});
        assert!(!s.found["rose"].macro_owned);assert_eq!(s.found.len(),1);
    }
    #[test] fn real_notification_ocr_identifies_the_full_field_name() {
        assert_eq!(notice_field("+608 Honey (trom Strawberry Field?"),Some("strawberry"));
        assert_eq!(notice_field("+9 Honey (from Pine Tree Forest)"),Some("pinetree"));
        assert_eq!(notice_field("Collect pollen from Strawberry Field"),None);
        assert_eq!(notice_field("Honey (from unknown field)"),None);
    }
    fn plot(name:&str,field:&str)->Placed {Placed{planter:name.into(),field:field.into(),placed_at:100,harvest_at:200,nectar:None,est:0.0,user:false}}
    #[test] fn confirmed_placements_survive_slot_loss_and_do_not_resurrect_after_harvest() {
        let plots=BTreeMap::from([(1,plot("CandyPlanter","strawberry")),(2,plot("BlueClayPlanter","pinetree"))]);
        let mut s=Ledger::default();s.remember_placements(&plots);
        let mut s:Ledger=serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let empty=BTreeMap::new();assert_eq!(s.reserved(&empty),2);
        s.sync_missing(&empty,1000);assert!(s.scan_requested);assert_eq!(s.unknown(&empty),2);
        assert!(s.found["strawberry"].macro_owned);assert_eq!(s.found["strawberry"].seen_at,0);
        record(&mut s,Found{planter:"CandyPlanter".into(),field:"strawberry".into(),seen_at:1001,verified:true,..Default::default()});
        assert!(s.found["strawberry"].macro_owned);
        s.found.get_mut("strawberry").unwrap().macro_owned=false;s.sync_missing(&empty,1001);
        assert!(s.found["strawberry"].macro_owned,"confirmed registry also claims an older read-only sighting");
        // Actual callers commit removed slots before clearing the durable ownership.
        s.remember_placements(&empty);s.clear_harvest("strawberry");s.sync_missing(&empty,1002);
        assert!(!s.found.contains_key("strawberry"));assert!(!s.placements.contains_key("CandyPlanter"));assert_eq!(s.reserved(&empty),1);
        s.clear_harvest("pinetree");s.sync_missing(&empty,1003);assert_eq!(s.reserved(&empty),0);assert!(!s.scan_requested);
    }
    #[test] fn unresolved_search_retries_without_a_manual_request() {
        let mut s=Ledger::default();let empty=BTreeMap::new();s.placements.insert("PesticidePlanter".into(),"strawberry".into());
        s.sync_missing(&empty,1000);s.checked.insert("strawberry".into(),1000);s.scan_requested=false;s.last_sweep=1000;
        s.sync_missing(&empty,1599);assert!(!s.scan_requested);assert!(s.checked.contains_key("strawberry"));
        s.sync_missing(&empty,1600);assert!(s.scan_requested);assert!(s.checked.is_empty());assert_eq!(s.reserved(&empty),1);
    }
    #[test] fn safe_retry_only_repeats_owned_permanent_intents_in_enabled_fields() {
        let mut cfg=AltConf::load();cfg.bees=50;cfg.planter_mode="auto".into();cfg.nectars=vec!["refreshing:80".into()];
        cfg.planters_owned=vec!["PesticidePlanter".into(),"PaperPlanter".into()];cfg.planter_fields=vec![];cfg.planter_avoid=vec!["coconut".into()];
        let mut s=Ledger::default();s.found.insert("strawberry".into(),Found{planter:"PesticidePlanter".into(),field:"strawberry".into(),macro_owned:true,..Default::default()});
        let empty=BTreeMap::new();assert!(retry_policy(&cfg,&s,&empty,"PesticidePlanter","strawberry"));
        assert!(!retry_policy(&cfg,&s,&BTreeMap::from([(1,plot("PesticidePlanter","strawberry"))]),"PesticidePlanter","strawberry"));
        s.found.get_mut("strawberry").unwrap().macro_owned=false;assert!(!retry_policy(&cfg,&s,&empty,"PesticidePlanter","strawberry"));
        s.found.get_mut("strawberry").unwrap().macro_owned=true;cfg.planter_avoid.push("strawberry".into());assert!(!retry_policy(&cfg,&s,&empty,"PesticidePlanter","strawberry"));
        cfg.planter_avoid.clear();cfg.nectars.clear();assert!(!retry_policy(&cfg,&s,&empty,"PesticidePlanter","strawberry"));
        cfg.nectars=vec!["refreshing:80".into()];s.found.get_mut("strawberry").unwrap().planter="PaperPlanter".into();assert!(!retry_policy(&cfg,&s,&empty,"PaperPlanter","strawberry"));
    }
    #[test] fn saved_ledgers_without_the_inventory_time_still_load() {
        let s:Ledger=serde_json::from_str(r#"{"reported_total":2,"last_sweep":5}"#).unwrap();
        assert_eq!((s.reported_total,s.last_sweep,s.last_inventory),(2,5,0));
    }
}
