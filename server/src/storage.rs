use anyhow::{bail, ensure, Context, Result};
use horizon::{
    security::{hash, token},
    video::milliseconds,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};
use std::path::Path;

pub struct Store(Connection);
fn now() -> i64 {
    (milliseconds() / 1000) as i64
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = v[key].as_str().context("missing value")?.trim();
    ensure!(
        !s.is_empty() && s.len() <= 100 && !s.chars().any(char::is_control),
        "invalid value"
    );
    Ok(s)
}
fn number(v: &Value, key: &str) -> Result<i64> {
    v[key].as_i64().filter(|id| *id > 0).context("invalid ID")
}
fn event(tx: &Transaction, org: i64, actor: &str, action: &str, entity: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO audit(org,actor,action,entity,at) VALUES(?,?,?,?,?)",
        params![org, actor, action, entity, now()],
    )?;
    Ok(())
}
fn list(tx: &Transaction, org: i64, sql: &str) -> Result<Value> {
    let mut stmt = tx.prepare(sql)?;
    let rows = stmt.query_map([org], |row| row.get::<_, String>(0))?;
    let mut items = Vec::new();
    for row in rows {
        items.push(serde_json::from_str::<Value>(&row?)?);
    }
    Ok(Value::Array(items))
}
impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA busy_timeout=2000; PRAGMA journal_mode=WAL;",
        )?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match version {
            0 => {
                let tx = db.transaction()?;
                tx.execute_batch(include_str!("schema.sql"))?;
                tx.commit()?;
            }
            1 | 2 => {}
            _ => bail!("unknown database version"),
        }
        if version < 2 {
            let tx = db.transaction()?;
            tx.execute_batch(
                "ALTER TABLE organizations ADD COLUMN sharing INTEGER NOT NULL DEFAULT 0;
                              PRAGMA user_version=2;",
            )?;
            tx.commit()?;
        }
        Ok(Self(db))
    }
    pub fn execute(&mut self, credential: &str, bootstrap: &str, v: &Value) -> Result<Value> {
        let action = field(v, "action")?;
        let tx = self.0.transaction()?;
        let digest = hash(credential);
        tx.execute("DELETE FROM invites WHERE expires<=?", [now()])?;
        tx.execute("UPDATE sessions SET state='expired',ended=?,ticket=NULL WHERE ended IS NULL AND expires<=?",[now(),now()])?;
        let response = match action {
            "register" => {
                ensure!(
                    !bootstrap.is_empty() && digest == hash(bootstrap),
                    "registration denied"
                );
                tx.execute(
                    "INSERT INTO organizations(name) VALUES(?)",
                    [field(v, "organization")?],
                )?;
                let org = tx.last_insert_rowid();
                let key = token()?;
                tx.execute(
                    "INSERT INTO members(org,name,role,digest) VALUES(?,?,'owner',?)",
                    params![org, field(v, "name")?, hash(&key)],
                )?;
                event(&tx, org, "owner", action, org)?;
                json!({"org":org,"credential":key})
            }
            "enroll" => {
                let (org, team): (i64, i64) = tx.query_row(
                    "DELETE FROM invites WHERE digest=? AND expires>? RETURNING org,team",
                    params![digest, now()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let key = token()?;
                tx.execute(
                    "INSERT INTO devices(org,name,team,digest) VALUES(?,?,?,?)",
                    params![org, field(v, "name")?, team, hash(&key)],
                )?;
                let device = tx.last_insert_rowid();
                event(&tx, org, "device", action, device)?;
                json!({"device":device,"credential":key})
            }
            "verify" | "check" | "finish" | "approved" => device_action(&tx, &digest, action, v)?,
            _ => member_action(&tx, &digest, action, v)?,
        };
        tx.commit()?;
        Ok(response)
    }
}
fn member_action(tx: &Transaction, digest: &str, action: &str, v: &Value) -> Result<Value> {
    let (member, org, role): (i64, i64, String) = tx.query_row(
        "SELECT id,org,role FROM members WHERE digest=? AND active=1",
        [digest],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let actor = format!("member {member}");
    let admin = role == "admin" || role == "owner";
    if action == "profile" {
        return Ok(json!({"id":member,"organization":org,"role":role}));
    }
    if action == "devices" {
        if role == "technician" {
            let mut stmt=tx.prepare("SELECT d.id,d.name,d.team FROM devices d JOIN assignments a ON a.team=d.team AND a.org=d.org WHERE d.org=? AND d.active=1 AND a.member=? LIMIT 200")?;
            let items=stmt.query_map([org,member],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"group":r.get::<_,i64>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
            return Ok(json!(items));
        }
        ensure!(admin || role == "auditor", "denied");
        return list(tx,org,"SELECT json_object('id',id,'name',name,'group',team,'active',active) FROM devices WHERE org=? ORDER BY id DESC LIMIT 200");
    }
    if action == "ticket" {
        ensure!(role == "technician", "technician required");
        let device = number(v, "device")?;
        let ticket = token()?;
        let count=tx.execute("INSERT INTO sessions(org,device,member,fingerprint,ticket,created,expires)
            SELECT d.org,d.id,a.member,?,?,?,? FROM devices d JOIN assignments a ON a.team=d.team AND a.org=d.org
            WHERE d.active=1 AND d.org=? AND d.id=? AND a.member=?",params![field(v,"fingerprint")?,hash(&ticket),now(),now()+120,org,device,member])?;
        ensure!(count == 1, "unassigned device");
        event(tx, org, &actor, action, device)?;
        return Ok(json!({"ticket":ticket}));
    }
    ensure!(admin || role == "auditor", "restricted");
    match action{
        "members"=>return list(tx,org,"SELECT json_object('id',id,'name',name,'role',role,'active',active) FROM members WHERE org=? LIMIT 200"),
        "groups"=>return list(tx,org,"SELECT json_object('id',id,'name',name) FROM groups WHERE org=? LIMIT 200"),
        "audit"=>return list(tx,org,"SELECT json_object('at',at,'actor',actor,'action',action,'id',entity) FROM audit WHERE org=? ORDER BY id DESC LIMIT 200"),
        "history"=>return list(tx,org,"SELECT json_object('session',id,'device',device,'technician',member,'created',created,'state',state,'ended',ended) FROM sessions WHERE org=? ORDER BY id DESC LIMIT 200"),
        "assignments"=>return list(tx,org,"SELECT json_object('member',member,'group',team) FROM assignments WHERE org=? LIMIT 200"),
        "policy"=>return list(tx,org,"SELECT json_object('hybrid',hybrid,'control',control,'sharing',sharing) FROM organizations WHERE id=?"),
        _=>ensure!(admin,"read only")
    }
    let mut result = json!({"ok":true});
    let id = match action {
        "member" => {
            let new_role = field(v, "role")?;
            ensure!(
                matches!(new_role, "technician" | "employee" | "auditor")
                    || (role == "owner" && new_role == "admin"),
                "invalid role"
            );
            let key = token()?;
            tx.execute(
                "INSERT INTO members(org,name,role,digest) VALUES(?,?,?,?)",
                params![org, field(v, "name")?, new_role, hash(&key)],
            )?;
            result = json!({"id":tx.last_insert_rowid(),"credential":key});
            tx.last_insert_rowid()
        }
        "change_role" => {
            ensure!(role == "owner", "owner required");
            let id = number(v, "member")?;
            let next = field(v, "role")?;
            ensure!(
                matches!(next, "admin" | "technician" | "employee" | "auditor"),
                "invalid role"
            );
            ensure!(tx.execute("UPDATE members SET role=? WHERE org=? AND id=? AND active=1 AND role!='owner' AND role!=?",params![next,org,id,next])?==1,"protected or unchanged member");
            tx.execute(
                "DELETE FROM assignments WHERE org=? AND member=?",
                [org, id],
            )?;
            tx.execute("UPDATE sessions SET state='revoked',ended=?,ticket=NULL WHERE org=? AND member=? AND ended IS NULL",[now(),org,id])?;
            id
        }
        "move_device" => {
            let id = number(v, "device")?;
            let group = number(v, "group")?;
            ensure!(tx.execute("UPDATE devices SET team=? WHERE org=? AND id=? AND active=1 AND team!=? AND EXISTS(SELECT 1 FROM groups WHERE id=? AND org=?)",[group,org,id,group,group,org])?==1,"device or group unavailable");
            tx.execute("UPDATE sessions SET state='revoked',ended=?,ticket=NULL WHERE org=? AND device=? AND ended IS NULL",[now(),org,id])?;
            id
        }
        "group" => {
            tx.execute(
                "INSERT INTO groups(org,name) VALUES(?,?)",
                params![org, field(v, "name")?],
            )?;
            result = json!({"id":tx.last_insert_rowid()});
            tx.last_insert_rowid()
        }
        "invite" => {
            let group = number(v, "group")?;
            let invite = token()?;
            ensure!(
                tx.execute(
                    "INSERT INTO invites SELECT ?,org,id,? FROM groups WHERE org=? AND id=?",
                    params![hash(&invite), now() + 600, org, group]
                )? == 1,
                "group unavailable"
            );
            result = json!({"invitation":invite,"lifetime_seconds":600});
            group
        }
        "assign" | "unassign" => {
            let group = number(v, "group")?;
            let technician = number(v, "member")?;
            let count = if action == "assign" {
                tx.execute("INSERT INTO assignments SELECT m.org,m.id,g.id FROM members m JOIN groups g ON m.org=g.org WHERE m.org=? AND m.id=? AND m.active=1 AND m.role='technician' AND g.id=?",params![org,technician,group])?
            } else {
                let count = tx.execute(
                    "DELETE FROM assignments WHERE org=? AND member=? AND team=?",
                    [org, technician, group],
                )?;
                tx.execute("UPDATE sessions SET state='revoked',ended=?,ticket=NULL WHERE org=? AND member=? AND ended IS NULL AND device IN (SELECT id FROM devices WHERE team=?)",[now(),org,technician,group])?;
                count
            };
            ensure!(count == 1, "assignment refused");
            technician
        }
        "revoke" => {
            let id = number(v, "member")?;
            ensure!(tx.execute("UPDATE members SET active=0 WHERE org=? AND id=? AND role!='owner' AND (role!='admin' OR ?='owner')",params![org,id,role])?==1,"protected member");
            tx.execute("UPDATE sessions SET state='revoked',ended=?,ticket=NULL WHERE org=? AND member=? AND ended IS NULL",[now(),org,id])?;
            id
        }
        "remove" => {
            let id = number(v, "device")?;
            ensure!(
                tx.execute(
                    "UPDATE devices SET active=0 WHERE org=? AND id=?",
                    [org, id]
                )? == 1,
                "unknown device"
            );
            tx.execute("UPDATE sessions SET state='revoked',ended=?,ticket=NULL WHERE org=? AND device=? AND ended IS NULL",[now(),org,id])?;
            id
        }
        "set_policy" => {
            ensure!(role == "owner", "owner required");
            tx.execute(
                "UPDATE organizations SET hybrid=?,control=?,sharing=? WHERE id=?",
                params![
                    v["hybrid"].as_bool().context("hybrid")?,
                    v["control"].as_bool().context("control")?,
                    v["sharing"].as_bool().unwrap_or(false),
                    org
                ],
            )?;
            org
        }
        _ => bail!("unsupported action"),
    };
    event(tx, org, &actor, action, id)?;
    Ok(result)
}
fn device_action(tx: &Transaction, digest: &str, action: &str, v: &Value) -> Result<Value> {
    let (device,org,hybrid,control,sharing):(i64,i64,bool,bool,bool)=tx.query_row("SELECT d.id,d.org,o.hybrid,o.control,o.sharing FROM devices d JOIN organizations o ON o.id=d.org WHERE d.digest=? AND d.active=1",[digest],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    let id = if action == "verify" {
        let ticket = hash(field(v, "ticket")?);
        tx.query_row("UPDATE sessions SET ticket=NULL,state='pending',expires=? WHERE org=? AND device=? AND ticket=? AND fingerprint=? AND expires>? AND ended IS NULL RETURNING id",params![now()+90,org,device,ticket,field(v,"fingerprint")?,now()],|r|r.get(0))?
    } else {
        number(v, "session")?
    };
    let name:String=tx.query_row("SELECT m.name FROM sessions s JOIN members m ON m.id=s.member AND m.org=s.org
        JOIN devices d ON d.id=s.device AND d.org=s.org JOIN assignments a ON a.team=d.team AND a.member=m.id AND a.org=s.org
        WHERE s.org=? AND s.device=? AND s.id=? AND m.active=1 AND s.ended IS NULL AND s.state IN ('pending','active') AND s.expires>?",[org,device,id,now()],|r|r.get(0)).optional()?.context("access revoked")?;
    if action == "approved" {
        ensure!(
            tx.execute(
                "UPDATE sessions SET state='active',expires=? WHERE id=? AND state='pending'",
                [now() + 3600, id]
            )? == 1,
            "not pending"
        );
    }
    if action == "finish" {
        tx.execute(
            "UPDATE sessions SET state='ended',ended=? WHERE id=?",
            [now(), id],
        )?;
    }
    if action != "check" {
        event(tx, org, &format!("device {device}"), action, id)?;
    }
    Ok(json!({"technician":name,"session":id,"hybrid":hybrid,"control":control,"sharing":sharing}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_enrollment_and_read_only_roles() -> Result<()> {
        let mut db = Store::open(":memory:")?;
        let org = db.execute(
            "setup",
            "setup",
            &json!({"action":"register","organization":"Clinic","name":"Owner"}),
        )?;
        let owner = org["credential"].as_str().unwrap();
        let group = db.execute(
            owner,
            "setup",
            &json!({"action":"group","name":"Clinic PCs"}),
        )?;
        let invite = db.execute(
            owner,
            "setup",
            &json!({"action":"invite","group":group["id"]}),
        )?;
        db.0.execute("UPDATE invites SET expires=0", [])?;
        assert!(db
            .execute(
                invite["invitation"].as_str().unwrap(),
                "setup",
                &json!({"action":"enroll","name":"PC"})
            )
            .is_err());
        for role in ["employee", "auditor"] {
            let member = db.execute(
                owner,
                "setup",
                &json!({"action":"member","role":role,"name":role}),
            )?;
            let key = member["credential"].as_str().unwrap();
            assert!(db
                .execute(key, "setup", &json!({"action":"group","name":"Forbidden"}))
                .is_err());
            assert_eq!(
                db.execute(key, "setup", &json!({"action":"audit"})).is_ok(),
                role == "auditor"
            );
        }
        Ok(())
    }
}
