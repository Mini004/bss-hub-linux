//! Planter time advances only while the game is observed online. Wall time stays separate.
use serde::{Deserialize,Serialize};
use anyhow::Result;
#[derive(Default,Serialize,Deserialize)]
pub struct Clock { pub at:u64, pub offline:u64, pub online:bool, pub uncertain:bool, #[serde(default)] pub epoch:u64 }
impl Clock {
    pub fn time(&self, wall:u64)->u64 {
        let unseen=wall.saturating_sub(self.at);
        wall.saturating_sub(self.offline).saturating_sub(if self.online {unseen.saturating_sub(15)} else {unseen})
    }
    pub fn update(&mut self, online:bool, wall:u64) {
        let delta=wall.saturating_sub(self.at);
        if delta>15 && self.online {self.epoch=self.time(wall);}
        self.offline+=if self.online {delta.saturating_sub(15)} else {delta};
        if delta>15 && self.online {self.uncertain=true;}
        self.at=wall;self.online=online;
    }
}
fn file()->std::path::PathBuf {crate::nav::AltConf::file().with_file_name("presence.json")}
pub fn load()->Clock {
    let mut c:Clock=std::fs::read(file()).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or(Clock {at:crate::kill::unix_now(),uncertain:true,..Default::default()});
    c.uncertain |= crate::kill::unix_now().saturating_sub(c.at)>15;
    if c.epoch==0 {c.epoch=c.time(crate::kill::unix_now());}
    c
}
pub fn uncertain(placed:u64)->bool {let c=load();placed<c.epoch || crate::kill::unix_now().saturating_sub(c.at)>15}
pub fn tick(online:bool)->Result<()> {
    let mut c=load();c.update(online,crate::kill::unix_now());
    if crate::planter::load_state().is_empty() {c.uncertain=false;}
    let p=file();std::fs::create_dir_all(p.parent().unwrap())?;
    let tmp=p.with_extension(format!("{}.tmp",std::process::id()));
    std::fs::write(&tmp,serde_json::to_vec(&c)?)?;std::fs::rename(tmp,p)?;Ok(())
}
#[cfg(test)] mod tests {use super::*;
#[test]fn offline_time_and_missing_observations_freeze_growth(){
 let mut c=Clock{at:100,online:true,..Default::default()};c.update(false,110);
 assert_eq!(c.time(210),110);c.update(true,210);assert_eq!(c.time(215),115);
 assert_eq!(c.time(300),125);c.update(true,300);assert_eq!(c.time(300),125);assert!(c.uncertain);
}}
