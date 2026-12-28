use super::*;
use horizon::{
    api::Service,
    protocol::Message,
    session::{Config, Event, Link},
    transport::Route,
    video::{Pixels, Profile},
};
use tokio::sync::oneshot;

fn registered(db: &mut Store, name: &str) -> String {
    db.execute(
        "setup",
        "setup",
        &json!({"action":"register","organization":name,"name":"Owner"}),
    )
    .unwrap()["credential"]
        .as_str()
        .unwrap()
        .into()
}
#[test]
fn organization_isolation_and_revocation() -> Result<()> {
    let mut db = Store::open(":memory:")?;
    let a = registered(&mut db, "A");
    let b = registered(&mut db, "B");
    let call = |db: &mut Store, key: &str, v: Value| db.execute(key, "setup", &v);
    let group = call(&mut db, &a, json!({"action":"group","name":"Lab"}))?["id"].clone();
    let tech = call(
        &mut db,
        &a,
        json!({"action":"member","role":"technician","name":"Ada"}),
    )?;
    let key = tech["credential"].as_str().unwrap();
    let assignment = json!({"action":"assign","member":tech["id"],"group":group});
    assert!(call(&mut db, &b, assignment.clone()).is_err());
    call(&mut db, &a, assignment)?;
    let invite = call(&mut db, &a, json!({"action":"invite","group":group}))?;
    let enroll = || json!({"action":"enroll","name":"Office"});
    let code = invite["invitation"].as_str().unwrap();
    let device = call(&mut db, code, enroll())?;
    let device_key = device["credential"].as_str().unwrap();
    assert!(call(&mut db, code, enroll()).is_err());
    let other = call(
        &mut db,
        &b,
        json!({"action":"member","role":"technician","name":"Ada"}),
    )?;
    let other_key = other["credential"].as_str().unwrap();
    let request = json!({"action":"ticket","device":device["device"],"fingerprint":"abc"});
    assert!(call(&mut db, other_key, request.clone()).is_err());
    assert_eq!(
        call(&mut db, other_key, json!({"action":"devices"}))?,
        json!([])
    );
    assert!(call(&mut db, other_key, json!({"action":"audit"})).is_err());
    let ticket = call(&mut db, key, request)?;
    let mut verify = json!({"action":"verify","ticket":ticket["ticket"],"fingerprint":"bad"});
    assert!(call(&mut db, device_key, verify.clone()).is_err());
    verify["fingerprint"] = json!("abc");
    let verified = call(&mut db, device_key, verify.clone())?;
    assert_eq!(verified["technician"], "Ada");
    assert!(call(&mut db, device_key, verify).is_err());
    call(
        &mut db,
        device_key,
        json!({"action":"approved","session":verified["session"]}),
    )?;
    call(&mut db, &a, json!({"action":"revoke","member":tech["id"]}))?;
    assert!(call(
        &mut db,
        device_key,
        json!({"action":"check","session":verified["session"]})
    )
    .is_err());
    assert_eq!(call(&mut db, &b, json!({"action":"history"}))?, json!([]));
    assert!(call(&mut db, key, json!({"action":"devices"})).is_err());
    Ok(())
}
#[test]
fn migration_is_idempotent() -> Result<()> {
    let path = env::temp_dir().join(format!("horizon-{}.db", token()?));
    let mut db = Store::open(&path)?;
    let owner = registered(&mut db, "Test");
    drop(db);
    let mut db = Store::open(&path)?;
    assert_eq!(
        db.execute(&owner, "setup", &json!({"action":"members"}))?[0]["role"],
        "owner"
    );
    drop(db);
    fs::remove_file(path)?;
    Ok(())
}

#[test]
fn future_schema_refused() -> Result<()> {
    let path = env::temp_dir().join(format!("horizon-{}.db", token()?));
    rusqlite::Connection::open(&path)?.execute_batch("PRAGMA user_version=77")?;
    assert!(Store::open(&path).is_err());
    fs::remove_file(path)?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn managed_approval_and_live_revocation() -> Result<()> {
    let id = Identity::new()?;
    let api = TcpListener::bind("127.0.0.1:0").await?;
    let relay = TcpListener::bind("127.0.0.1:0").await?;
    let app = App::lab()?;
    let metrics = app.metrics();
    let mut owner = Service {
        address: api.local_addr()?.to_string(),
        certificate: encode(&id.cert),
        credential: app.bootstrap.as_ref().clone(),
    };
    let route = Route {
        address: relay.local_addr()?.to_string(),
        relay_cert: encode(&id.cert),
    };
    let (tx, rx) = oneshot::channel();
    let server = tokio::spawn(serve(api, relay, acceptor(&id, None, false)?, app, async {
        let _ = rx.await;
    }));
    let registration = owner
        .call(json!({"action":"register","organization":"Tutorial","name":"Owner"}))
        .await?;
    owner.credential = registration["credential"].as_str().unwrap().into();
    let technician = owner
        .call(json!({"action":"member","role":"technician","name":"Ada"}))
        .await?;
    let group = owner
        .call(json!({"action":"group","name":"Office"}))
        .await?;
    let assignment = json!({"action":"assign","group":group["id"],"member":technician["id"]});
    owner.call(assignment.clone()).await?;
    owner
        .call(json!({"action":"set_policy","hybrid":true,"control":false}))
        .await?;
    let enrollment = owner
        .call(json!({"action":"invite","group":group["id"]}))
        .await?;
    let mut device = owner.clone();
    device.credential = enrollment["invitation"].as_str().unwrap().into();
    let enrolled = device
        .call(json!({"action":"enroll","name":"Desk"}))
        .await?;
    device.credential = enrolled["credential"].as_str().unwrap().into();
    let mut tech = owner.clone();
    tech.credential = technician["credential"].as_str().unwrap().into();
    let config = |company| Config {
        route: route.clone(),
        company: Some(company),
        device: enrolled["device"].as_i64().unwrap(),
        strict: true,
        input_available: true,
    };
    let mut host = Link::start(config(device), None);
    let Some(Event::Invitation(code)) = timeout(HANDSHAKE, host.events.recv()).await? else {
        panic!("missing invite")
    };
    timeout(HANDSHAKE, async {
        while metrics.waiting() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    let mut viewer = Link::start(config(tech), Some(code));
    assert!(
        matches!(timeout(HANDSHAKE,host.events.recv()).await?,Some(Event::Peer{technician:Some(name),control:false,..}) if name=="Ada")
    );
    host.commands.send(Message::View).await?;
    assert!(matches!(
        timeout(HANDSHAKE, viewer.events.recv()).await?,
        Some(Event::Peer { .. })
    ));
    assert!(matches!(
        timeout(HANDSHAKE, viewer.events.recv()).await?,
        Some(Event::Control(Message::View))
    ));
    assert_eq!(
        owner.call(json!({"action":"history"})).await?[0]["state"],
        "active"
    );
    let mut remove = assignment;
    remove["action"] = json!("unassign");
    owner.call(remove).await?;
    assert!(matches!(
        timeout(Duration::from_secs(14), host.events.recv()).await?,
        Some(Event::Closed(_))
    ));
    assert!(host.closed());
    assert_eq!(
        owner.call(json!({"action":"history"})).await?[0]["state"],
        "revoked"
    );
    let _ = tx.send(());
    server.await??;
    Ok(())
}
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn real_https_and_relay() -> Result<()> {
    let id = Identity::new()?;
    let api = TcpListener::bind("127.0.0.1:0").await?;
    let relay = TcpListener::bind("127.0.0.1:0").await?;
    let service = Service {
        address: api.local_addr()?.to_string(),
        certificate: encode(&id.cert),
        credential: "setup".into(),
    };
    let route = Route {
        address: relay.local_addr()?.to_string(),
        relay_cert: encode(&id.cert),
    };
    let app = App {
        db: Arc::new(Mutex::new(Store::open(":memory:")?)),
        bootstrap: Arc::new("setup".into()),
        relay: Arc::default(),
    };
    let metrics = app.relay.clone();
    let (tx, rx) = oneshot::channel();
    let server = tokio::spawn(serve(api, relay, acceptor(&id, None, false)?, app, async {
        let _ = rx.await;
    }));
    let org = service
        .call(json!({"action":"register","name":"A","organization":"Lab"}))
        .await?;
    assert!(org["credential"].is_string());
    assert!(service.call(json!({"action":"members"})).await.is_err());
    let config = || Config {
        input_available: true,
        route: route.clone(),
        strict: true,
        company: None,
        device: 0,
    };
    let mut host = Link::start(config(), None);
    let Some(Event::Invitation(invite)) = host.events.recv().await else {
        panic!("host failed")
    };
    timeout(HANDSHAKE, async {
        while metrics.waiting() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    let mut viewer = Link::start(config(), Some(invite));
    for link in [&mut host, &mut viewer] {
        assert!(matches!(
            timeout(HANDSHAKE, link.events.recv()).await?,
            Some(Event::Peer { .. })
        ));
    }
    let profile = Profile {
        regions: true,
        ..Profile::BALANCED
    };
    let pixels = Pixels::scale(64, 32, profile, |_| [10, 20, 30]);
    host.source.send_replace(Some((pixels.clone(), profile)));
    assert!(timeout(Duration::from_millis(200), viewer.remote.changed())
        .await
        .is_err());
    host.commands.send(Message::View).await?;
    timeout(HANDSHAKE, viewer.remote.changed()).await??;
    assert_eq!(viewer.remote.borrow().as_ref().unwrap().width, 64);
    let input = Message::Input {
        epoch: 1,
        event: horizon::protocol::Input::Scroll(120),
    };
    // The host network worker must discard premature and revoked inputs,
    // even if a viewer bypasses its UI. AskControl is an ordered barrier.
    viewer.commands.send(input.clone()).await?;
    viewer.commands.send(Message::AskControl).await?;
    assert!(matches!(
        timeout(HANDSHAKE, host.events.recv()).await?,
        Some(Event::Control(Message::AskControl))
    ));
    host.commands.send(Message::Grant { epoch: 1 }).await?;
    for _ in 0..3 {
        if matches!(
            timeout(HANDSHAKE, viewer.events.recv()).await?,
            Some(Event::Control(Message::Grant { epoch: 1 }))
        ) {
            break;
        }
    }
    viewer.commands.send(input.clone()).await?;
    assert!(matches!(
        timeout(HANDSHAKE, host.events.recv()).await?,
        Some(Event::Control(Message::Input { epoch: 1, .. }))
    ));
    host.commands.send(Message::Revoke).await?;
    assert!(matches!(
        timeout(HANDSHAKE, viewer.events.recv()).await?,
        Some(Event::Control(Message::Revoke))
    ));
    viewer.commands.send(input).await?;
    viewer.commands.send(Message::AskControl).await?;
    assert!(matches!(
        timeout(HANDSHAKE, host.events.recv()).await?,
        Some(Event::Control(Message::AskControl))
    ));
    host.commands.send(Message::Pause).await?;
    timeout(HANDSHAKE, viewer.remote.changed()).await??;
    assert!(viewer.remote.borrow().is_none());
    host.commands.send(Message::View).await?;
    host.source.send_replace(Some((pixels, profile)));
    timeout(HANDSHAKE, viewer.remote.changed()).await??;
    assert_eq!(viewer.stats.borrow().sequence, 2);
    host.commands.send(Message::End).await?;
    timeout(HANDSHAKE, async {
        while metrics.active.load(Relaxed) != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await?;
    assert_eq!(metrics.waiting(), 0);
    assert_eq!(metrics.completed.load(Relaxed), 1);
    assert_eq!(metrics.errors.load(Relaxed), 0);
    let _ = tx.send(());
    server.await??;
    Ok(())
}
