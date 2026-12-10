//! Hub-local Tad sync: a short lease on the main's visually detected boosted field.
//! Coordination transport is ours (Natro's single-process BoostChaser supplies the field
//! choice). No game chat, account identifiers, memory access or new network listener.

use crate::nav::AltConf;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const LEASE_SECS: u64 = 30;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lease {
    pub source: u32,
    pub field: String,
    pub issued: u64,
    pub expires: u64,
}

impl Lease {
    pub fn valid(&self, cfg: &AltConf, now: u64) -> bool {
        cfg.tad_role == "follower" && cfg.tad_source != 0 && self.source == cfg.tad_source
            && self.issued <= now && self.expires > now
            && self.expires > self.issued && self.expires - self.issued <= LEASE_SECS
            && crate::boost::accessible(&self.field, cfg.bees)
    }
}

pub fn assignment(cfg: &AltConf) -> Option<Lease> {
    let bytes = std::fs::read(AltConf::file().with_file_name("tad.json")).ok()?;
    let lease: Lease = serde_json::from_slice(&bytes).ok()?;
    lease.valid(cfg, crate::kill::unix_now()).then_some(lease)
}

/// Hub writes this as the follower's Linux user; does not open the screen or input devices.
pub fn receive(args: &[String]) -> Result<()> {
    if args.len() != 3 { bail!("sync SOURCE FIELD|none EXPIRES"); }
    let source: u32 = args[0].parse()?;
    let cfg = AltConf::load();
    if cfg.tad_role != "follower" || source == 0 || source != cfg.tad_source { bail!("this alt is not following that source"); }
    let path = AltConf::file().with_file_name("tad.json");
    if args[1] == "none" {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => return Ok(()),
        }
    }
    let at = crate::kill::unix_now();
    let lease = Lease { source, field: args[1].clone(), issued: at, expires: args[2].parse()? };
    if !lease.valid(&cfg, at) { bail!("expired, oversized or inaccessible Tad sync assignment"); }
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(&lease)?)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// A running synced gather also observes setting changes, lease expiry and a new source field.
pub fn changed(source: u32, field: &str) -> bool {
    let cfg = AltConf::load();
    cfg.tad_source != source || assignment(&cfg).is_none_or(|l| l.field != field)
}

/// A follower on its fallback field must notice a newly published boost too.
pub fn arrived(field: &str) -> bool {
    let cfg = AltConf::load();
    assignment(&cfg).is_some_and(|lease| should_interrupt(&cfg, &lease, crate::kill::unix_now(), field))
}

fn should_interrupt(cfg: &AltConf, lease: &Lease, now: u64, current: &str) -> bool {
    lease.valid(cfg, now) && current != lease.field
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_assignment_only_interrupts_a_different_field() {
        let mut cfg = AltConf::load(); cfg.tad_role="follower".into(); cfg.tad_source=2; cfg.bees=46;
        let lease=Lease{source:2,field:"rose".into(),issued:100,expires:130};
        assert!(should_interrupt(&cfg,&lease,110,"pinetree"));
        assert!(!should_interrupt(&cfg,&lease,110,"rose"));
        assert!(!should_interrupt(&cfg,&lease,130,"pinetree"));
        cfg.tad_role="off".into();
        assert!(!should_interrupt(&cfg,&lease,110,"pinetree"));
        cfg.tad_role="follower".into(); cfg.tad_source=1;
        assert!(!should_interrupt(&cfg,&lease,110,"pinetree"));
    }

    #[test]
    fn lease_fails_closed_on_expiry_source_clock_and_gate() {
        let mut cfg = AltConf::load(); cfg.tad_role = "follower".into(); cfg.tad_source = 2; cfg.bees = 50;
        let mut l = Lease { source: 2, field: "pinetree".into(), issued: 100, expires: 130 };
        assert!(l.valid(&cfg, 100)); assert!(l.valid(&cfg, 129));
        for role in ["off", "main"] { cfg.tad_role=role.into(); assert!(!l.valid(&cfg,100)); }
        cfg.tad_role="follower".into();
        assert!(!l.valid(&cfg, 130)); assert!(!l.valid(&cfg, 99));
        l.expires = 131; assert!(!l.valid(&cfg, 100)); l.expires = 130;
        cfg.tad_source = 1; assert!(!l.valid(&cfg, 110));
        cfg.tad_source = 0; assert!(!l.valid(&cfg, 110));
        cfg.tad_source = 2; cfg.bees = 1; assert!(!l.valid(&cfg, 110));
        l.field = "sunflower".into(); assert!(l.valid(&cfg, 110));
        l.field = "invalid".into(); assert!(!l.valid(&cfg, 110));
        l.expires = 90; assert!(!l.valid(&cfg, 110));
    }
}
