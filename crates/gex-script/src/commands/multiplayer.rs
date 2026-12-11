//! Engine commands: multiplayer. Hosting and joining games over the network, shared objects, and events between players' games. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "HOST_GAME" => {
            let port = num_arg(&a, 0, crate::net::DEFAULT_PORT as f64);
            if !(1.0..=65535.0).contains(&port) {
                return err("HOST_GAME's port is a number from 1 to 65535");
            }
            crate::net::host(st, port as u16).or_else(err)?;
            Ok(Value::Null)
        }
        "JOIN_GAME" => {
            let addr = match a.first() {
                None | Some(Value::Null) => "localhost".to_string(),
                _ => text_arg(name, &a, 0)?,
            };
            let (host, port) = crate::wire::split_address(&addr, num_arg(&a, 1, crate::net::DEFAULT_PORT as f64) as u16);
            crate::net::join(st, &host, port).or_else(err)?;
            Ok(Value::Null)
        }
        "LEAVE_GAME" => {
            for id in crate::net::leave(st) {
                st.queue.push_back(Pending::Destroy(id));
            }
            Ok(Value::Null)
        }
        "ONLINE" => Ok(Value::Bool(st.net.as_ref().is_some_and(|n| !n.joining()))),
        "IS_HOST" => Ok(Value::Bool(st.net.as_ref().is_some_and(|n| n.host))),
        "MY_ID" => Ok(num(st.net.as_ref().map(|n| n.me).unwrap_or(0) as f64)),
        "PLAYERS" => {
            let mut p: Vec<u32> = st.net.as_ref().map(|n| n.players.clone()).unwrap_or_default();
            p.sort();
            Ok(list_table(p.into_iter().map(|i| num(i as f64)).collect()))
        }
        "SENDER" => Ok(st.net.as_ref().and_then(|n| n.sender).map(|i| num(i as f64)).unwrap_or(Value::Null)),
        "NET_EMIT" => {
            let ev = text_arg(name, &a, 0)?;
            crate::net::send_event(st, None, &ev, &a[1..]).or_else(err)?;
            Ok(Value::Null)
        }
        "NET_SEND" => {
            let to = match a.first() {
                Some(v @ Value::Num(_)) => as_f64(v).unwrap_or(0.0) as u32,
                _ => return err("NET_SEND needs a player number first (from PLAYERS, SENDER or on_player_joined)"),
            };
            let ev = text_arg(name, &a, 1)?;
            let me = st.net.as_ref().map(|n| n.me);
            if me == Some(to) {
                st.queue.push_back(Pending::Event { target: None, handler: format!("on_{}", ev), args: a[2..].to_vec() });
            } else {
                crate::net::send_event(st, Some(to), &ev, &a[2..]).or_else(err)?;
            }
            Ok(Value::Null)
        }
        "NET_SPAWN" => {
            let (a, vars) = spawn_vars(&a);
            let a = &a[..];
            let res = text_arg(name, a, 0)?;
            let parent = match a.get(4) {
                None | Some(Value::Null) => st.tree.root,
                v => Some(target(st, v)?),
            };
            let project = st.project.clone();
            let id = blueprint::instance(&mut st.tree, parent, &res, &|p: &str| project.read_text(p)).map_err(|e| jlb::value::fault(e.0))?;
            let t = &mut st.tree.objects[id].transform;
            t.position.x = num_arg(a, 1, t.position.x as f64) as f32;
            t.position.y = num_arg(a, 2, t.position.y as f64) as f32;
            t.position.z = num_arg(a, 3, t.position.z as f64) as f32;
            crate::net::spawned(st, id, &res);
            st.queue.push_back(Pending::Created(id, vars));
            Ok(id_value(id))
        }
        "NET_SYNC" => {
            let id = target(st, a.first())?;
            crate::net::sync(st, id).or_else(err)?;
            Ok(Value::Null)
        }
        "OWNER" => {
            let id = target(st, a.first())?;
            let me = st.net.as_ref().map(|n| n.me).unwrap_or(0);
            Ok(num(crate::net::shared_root(st, id).and_then(|(_, net)| st.net.as_ref()?.owner_of(&net)).unwrap_or(me) as f64))
        }
        "IS_MINE" => {
            let id = target(st, a.first())?;
            let Some(n) = st.net.as_ref() else { return Ok(Value::Bool(true)) };
            let owner = crate::net::shared_root(st, id).and_then(|(_, net)| n.owner_of(&net));
            Ok(Value::Bool(owner.is_none_or(|o| o == n.me)))
        }
        "SET_OWNER" => {
            let id = target(st, a.first())?;
            let p = match a.get(1) {
                Some(v @ Value::Num(_)) => as_f64(v).unwrap_or(0.0) as u32,
                _ => return err("SET_OWNER needs a player number"),
            };
            if st.net.is_none() {
                return Ok(Value::Null);
            }
            crate::net::set_owner(st, id, p).or_else(err)?;
            Ok(Value::Null)
        }
        "NET_ID" => {
            let id = target(st, a.first())?;
            Ok(crate::net::shared_root(st, id).filter(|(r, _)| *r == id).map(|(_, n)| Value::text(&n)).unwrap_or(Value::Null))
        }
        "NET_OBJECT" => {
            let n = text_arg(name, &a, 0)?;
            Ok(crate::net::net_object(st, &n).map(id_value).unwrap_or(Value::Null))
        }
        "MY_ADDRESS" => Ok(crate::wire::local_ip().map(|s| Value::text(&s)).unwrap_or(Value::Null)),
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
